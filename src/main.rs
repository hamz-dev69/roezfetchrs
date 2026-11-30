//! ROEZFETCHRS - personalized terminal identity & system dashboard.

mod ascii_renderer;
mod color_engine;
mod config_manager;
mod dashboard;
mod greeting;
mod json;
mod setup;
mod system_info;

use color_engine::Support;
use config_manager::Config;
use dashboard::Env;
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};

const VERSION: &str = env!("CARGO_PKG_VERSION");

const HELP: &str = "\
ROEZFETCHRS - personalized terminal identity & system dashboard

USAGE:
    roezfetchrs [OPTIONS]

OPTIONS:
        --setup          Run the interactive setup again
        --config <PATH>  Use a different config file
        --no-color       Disable colors
        --width <N>      Force the terminal width
    -V, --version        Print version
    -h, --help           Print this help

The config lives in ~/.config/roezfetchrs/config.json (or $XDG_CONFIG_HOME).
";

#[derive(Debug, Default, PartialEq)]
struct Args {
    setup: bool,
    config: Option<PathBuf>,
    no_color: bool,
    width: Option<usize>,
    show_help: bool,
    show_version: bool,
}

fn parse_width(text: &str) -> Result<usize, String> {
    match text.trim().parse::<usize>() {
        Ok(n) if n > 0 => Ok(n),
        _ => Err(format!("invalid width '{}'", text)),
    }
}

fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut parsed = Args::default();
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        match arg {
            "--setup" => parsed.setup = true,
            "--no-color" => parsed.no_color = true,
            "--version" | "-V" => parsed.show_version = true,
            "--help" | "-h" => parsed.show_help = true,
            "--config" => {
                i += 1;
                match args.get(i) {
                    Some(v) => parsed.config = Some(PathBuf::from(v)),
                    None => return Err("--config needs a path".to_string()),
                }
            }
            "--width" => {
                i += 1;
                match args.get(i) {
                    Some(v) => parsed.width = Some(parse_width(v)?),
                    None => return Err("--width needs a number".to_string()),
                }
            }
            _ => {
                if let Some(v) = arg.strip_prefix("--config=") {
                    parsed.config = Some(PathBuf::from(v));
                } else if let Some(v) = arg.strip_prefix("--width=") {
                    parsed.width = Some(parse_width(v)?);
                } else {
                    return Err(format!("unknown option '{}'", arg));
                }
            }
        }
        i += 1;
    }
    Ok(parsed)
}

#[cfg(unix)]
fn stty_columns() -> Option<usize> {
    use std::process::{Command, Stdio};
    let tty = std::fs::File::open("/dev/tty").ok()?;
    let out = Command::new("stty")
        .arg("size")
        .stdin(Stdio::from(tty))
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let n = text.split_whitespace().nth(1)?.parse::<usize>().ok()?;
    if n > 0 {
        Some(n)
    } else {
        None
    }
}

#[cfg(not(unix))]
fn stty_columns() -> Option<usize> {
    None
}

fn terminal_width(forced: Option<usize>) -> usize {
    if let Some(w) = forced {
        return w;
    }
    if let Ok(v) = std::env::var("COLUMNS") {
        if let Ok(n) = v.trim().parse::<usize>() {
            if n > 0 {
                return n;
            }
        }
    }
    if std::io::stdout().is_terminal() {
        if let Some(n) = stty_columns() {
            return n;
        }
    }
    80
}

fn library_dir_for(config_path: &Path) -> Option<PathBuf> {
    config_path.parent().map(|p| p.join("library"))
}

fn run() -> i32 {
    let argv: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let args = match parse_args(&argv) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("roezfetchrs: {}", e);
            eprintln!("Try 'roezfetchrs --help'.");
            return 2;
        }
    };
    if args.show_help {
        print!("{}", HELP);
        return 0;
    }
    if args.show_version {
        println!("ROEZFETCHRS {}", VERSION);
        return 0;
    }

    let support = if args.no_color { Support::None } else { color_engine::detect_support() };
    let path = args.config.clone().unwrap_or_else(config_manager::default_path);
    let env = Env {
        cols: terminal_width(args.width),
        support,
        hour: greeting::local_hour(),
        unicode_ok: ascii_renderer::terminal_supports_unicode(),
        library_dir: library_dir_for(&path),
    };

    let mut notes: Vec<String> = Vec::new();
    let (mut cfg, warnings) = config_manager::load_config(&path, &color_engine::is_valid_color);
    notes.extend(warnings);
    let first_run = !config_manager::config_exists(&path);

    if args.setup || first_run {
        if std::io::stdin().is_terminal() && std::io::stdout().is_terminal() {
            match setup::run_setup(&cfg, &env) {
                Ok((new_cfg, save)) => {
                    cfg = new_cfg;
                    if save {
                        match config_manager::save_config(&cfg, &path) {
                            Ok(saved) => println!("Saved to {}\n", saved.display()),
                            Err(e) => eprintln!("Could not save configuration: {}\n", e),
                        }
                    } else {
                        println!();
                    }
                }
                Err(_) => {
                    eprintln!("Setup cancelled; using defaults for this run.\n");
                    cfg = Config::default();
                }
            }
        } else if first_run {
            notes.push(
                "No config found and no interactive terminal: using defaults (run `roezfetchrs --setup` to create one)."
                    .to_string(),
            );
        } else {
            notes.push("--setup needs an interactive terminal.".to_string());
        }
    }

    let (lines, render_notes) = dashboard::build_dashboard(&cfg, &env, None);
    notes.extend(render_notes);
    for note in &notes {
        eprintln!("{}", color_engine::dim(&format!("roezfetchrs: {}", note), support));
    }

    let mut out = lines.join("\n");
    out.push('\n');
    let mut stdout = std::io::stdout();
    let _ = stdout.write_all(out.as_bytes());
    let _ = stdout.flush();
    0
}

fn main() {
    std::process::exit(run());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn no_arguments() {
        assert_eq!(parse_args(&[]).unwrap(), Args::default());
    }

    #[test]
    fn all_flags() {
        let a = parse_args(&args(&["--setup", "--no-color", "--width", "90", "--config", "my.json"])).unwrap();
        assert!(a.setup && a.no_color);
        assert_eq!(a.width, Some(90));
        assert_eq!(a.config, Some(PathBuf::from("my.json")));
        assert!(!a.show_help && !a.show_version);
    }

    #[test]
    fn equals_forms_and_short_flags() {
        let a = parse_args(&args(&["--width=70", "--config=/tmp/c.json", "-h", "-V"])).unwrap();
        assert_eq!(a.width, Some(70));
        assert_eq!(a.config, Some(PathBuf::from("/tmp/c.json")));
        assert!(a.show_help && a.show_version);
    }

    #[test]
    fn bad_arguments() {
        for bad in [
            vec!["--nope"],
            vec!["--width"],
            vec!["--width", "abc"],
            vec!["--width", "0"],
            vec!["--width=-3"],
            vec!["--config"],
            vec!["extra"],
        ] {
            assert!(parse_args(&args(&bad)).is_err(), "{:?}", bad);
        }
    }

    #[test]
    fn forced_width_wins() {
        assert_eq!(terminal_width(Some(123)), 123);
        assert!(terminal_width(None) > 0);
    }

    #[test]
    fn library_dir_sits_next_to_config() {
        assert_eq!(
            library_dir_for(Path::new("/home/u/.config/roezfetchrs/config.json")),
            Some(PathBuf::from("/home/u/.config/roezfetchrs/library"))
        );
        assert_eq!(library_dir_for(Path::new("config.json")), Some(PathBuf::from("library")));
    }

    #[test]
    fn help_mentions_every_option() {
        for flag in ["--setup", "--config", "--no-color", "--width", "--version", "--help"] {
            assert!(HELP.contains(flag), "{}", flag);
        }
    }

    #[test]
    fn version_is_set() {
        assert_eq!(VERSION, "1.0.0");
    }
}
