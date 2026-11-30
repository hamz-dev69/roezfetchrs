//! Interactive first-run setup.

use crate::color_engine::{self, GRADIENT_PRESETS, NAMED, SOLID_COLORS};
use crate::config_manager::{Config, LAYOUTS, MAX_USERNAME};
use crate::dashboard::{self, Env};
use std::io::{self, BufRead, Write};

/// Input ended (Ctrl+D / closed stdin) before the setup finished.
#[derive(Debug)]
pub struct Aborted;

const LAYOUT_HELP: [&str; 3] = [
    "ASCII + info side by side",
    "side by side, info inside a box",
    "everything in one vertical column",
];

fn ask(prompt: &str, default: &str) -> Result<String, Aborted> {
    if default.is_empty() {
        print!("{}: ", prompt);
    } else {
        print!("{} [{}]: ", prompt, default);
    }
    let _ = io::stdout().flush();
    let mut line = String::new();
    match io::stdin().lock().read_line(&mut line) {
        Ok(0) | Err(_) => {
            println!();
            Err(Aborted)
        }
        Ok(_) => {
            let value = line.trim();
            if value.is_empty() {
                Ok(default.to_string())
            } else {
                Ok(value.to_string())
            }
        }
    }
}

/// Numbered menu; `default` is 1-based. Returns the 0-based index.
fn choose(title: &str, options: &[String], default: usize) -> Result<usize, Aborted> {
    println!("{}", title);
    for (i, option) in options.iter().enumerate() {
        println!("  {}) {}", i + 1, option);
    }
    loop {
        let raw = ask("Choose", &default.to_string())?;
        if let Ok(n) = raw.parse::<usize>() {
            if n >= 1 && n <= options.len() {
                return Ok(n - 1);
            }
        }
        println!("  Enter a number from 1 to {}.", options.len());
    }
}

fn capitalize(word: &str) -> String {
    let mut chars = word.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// Run the 6-step setup. Returns the new config and whether to save it.
pub fn run_setup(current: &Config, env: &Env) -> Result<(Config, bool), Aborted> {
    let support = env.support;
    let cyan = color_engine::named("cyan").unwrap_or((80, 220, 240));
    let head = color_engine::paint("ROEZFETCHRS setup", cyan, support, true);
    let mut base = current.clone();

    loop {
        let mut cfg = base.clone();
        println!("\n{}  (Ctrl+D to cancel)\n", head);

        // 1. username
        loop {
            let name = ask("1/6 Username (shown as ASCII art)", &cfg.username)?;
            if name.chars().count() <= MAX_USERNAME {
                if !name.is_empty() {
                    cfg.username = name;
                }
                break;
            }
            println!("  Max {} characters.", MAX_USERNAME);
        }

        // 2. color mode
        println!();
        let mode_default = if cfg.color_mode == "gradient" { 2 } else { 1 };
        let mode = choose(
            "2/6 Color mode",
            &["Solid color".to_string(), "Gradient".to_string()],
            mode_default,
        )?;
        cfg.color_mode = String::from(if mode == 0 { "solid" } else { "gradient" });

        // 3. colors
        println!();
        if mode == 0 {
            let labels: Vec<String> = SOLID_COLORS
                .iter()
                .map(|c| {
                    let rgb = color_engine::named(c).unwrap_or((255, 255, 255));
                    color_engine::paint(&capitalize(c), rgb, support, false)
                })
                .collect();
            let default = SOLID_COLORS
                .iter()
                .position(|c| *c == cfg.solid_color.as_str())
                .map(|i| i + 1)
                .unwrap_or(4);
            let idx = choose("3/6 Solid color", &labels, default)?;
            cfg.solid_color = SOLID_COLORS[idx].to_string();
        } else {
            let mut labels: Vec<String> = Vec::new();
            for (name, stops) in GRADIENT_PRESETS.iter() {
                let stop_names: Vec<String> = stops.iter().map(|s| s.to_string()).collect();
                let scheme = color_engine::build_scheme("gradient", "cyan", &stop_names);
                let painted = color_engine::colorize_lines(&[name.to_string()], &scheme, support);
                labels.push(painted.into_iter().next().unwrap_or_else(|| name.to_string()));
            }
            labels.push("Custom (your own colors)".to_string());
            let idx = choose("3/6 Gradient", &labels, 1)?;
            if idx < GRADIENT_PRESETS.len() {
                cfg.gradient_colors = GRADIENT_PRESETS[idx].1.iter().map(|s| s.to_string()).collect();
            } else {
                loop {
                    let raw = ask(
                        "  Colors, comma separated (names or #hex, at least 2)",
                        &cfg.gradient_colors.join(", "),
                    )?;
                    let parts: Vec<String> = raw
                        .split(',')
                        .map(|p| p.trim().to_string())
                        .filter(|p| !p.is_empty())
                        .collect();
                    let bad: Vec<String> = parts
                        .iter()
                        .filter(|p| !color_engine::is_valid_color(p))
                        .cloned()
                        .collect();
                    if parts.len() >= 2 && bad.is_empty() {
                        cfg.gradient_colors = parts.iter().map(|p| p.to_lowercase()).collect();
                        break;
                    }
                    let known: Vec<&str> = NAMED.iter().map(|(n, _)| *n).collect();
                    let problem = if bad.is_empty() {
                        "need at least 2 colors".to_string()
                    } else {
                        bad.join(", ")
                    };
                    println!("  Invalid: {}. Known names: {}", problem, known.join(", "));
                }
            }
        }

        // 4. greeting
        println!();
        let is_auto = cfg.greeting.eq_ignore_ascii_case("auto");
        let g = choose(
            "4/6 Greeting",
            &["Automatic (time-based)".to_string(), "Custom text".to_string()],
            if is_auto { 1 } else { 2 },
        )?;
        if g == 0 {
            cfg.greeting = "auto".to_string();
        } else {
            let default = if is_auto {
                "Welcome back, {username}!".to_string()
            } else {
                cfg.greeting.clone()
            };
            cfg.greeting = ask("  Greeting ({username} and {greeting} are replaced)", &default)?;
        }

        // 5. layout
        println!();
        let layout_labels: Vec<String> = LAYOUTS
            .iter()
            .zip(LAYOUT_HELP.iter())
            .map(|(name, help)| format!("{:<8} - {}", name, help))
            .collect();
        let layout_default = LAYOUTS.iter().position(|l| *l == cfg.layout.as_str()).map(|i| i + 1).unwrap_or(1);
        let layout_idx = choose("5/6 Dashboard layout", &layout_labels, layout_default)?;
        cfg.layout = LAYOUTS[layout_idx].to_string();

        // 6. preview + save
        println!("\n6/6 Preview\n");
        let (lines, _) = dashboard::build_dashboard(&cfg, env, None);
        println!("{}\n", lines.join("\n"));
        let answer = ask("Save this configuration? [y]es / [n]o (use once) / [r]estart", "y")?.to_lowercase();
        if answer.starts_with('r') {
            base = cfg;
            continue;
        }
        let save = answer.starts_with('y');
        return Ok((cfg, save));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capitalize_words() {
        assert_eq!(capitalize("cyan"), "Cyan");
        assert_eq!(capitalize(""), "");
        assert_eq!(capitalize("éclair"), "Éclair");
    }

    #[test]
    fn layout_help_matches_layouts() {
        assert_eq!(LAYOUT_HELP.len(), LAYOUTS.len());
    }
}
