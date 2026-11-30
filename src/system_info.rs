//! Operating-system and hardware information (Linux first; other platforms degrade to "Unavailable").

use std::fs;
use std::process::Command;

pub const UNAVAILABLE: &str = "Unavailable";

/// (process-name fragment, pretty name)
const KNOWN_TERMINALS: &[(&str, &str)] = &[
    ("gnome-terminal", "GNOME Terminal"),
    ("ptyxis", "Ptyxis"),
    ("konsole", "Konsole"),
    ("xfce4-terminal", "XFCE Terminal"),
    ("mate-terminal", "MATE Terminal"),
    ("lxterminal", "LXTerminal"),
    ("qterminal", "QTerminal"),
    ("alacritty", "Alacritty"),
    ("kitty", "kitty"),
    ("wezterm", "WezTerm"),
    ("ghostty", "Ghostty"),
    ("foot", "foot"),
    ("terminator", "Terminator"),
    ("tilix", "Tilix"),
    ("urxvt", "rxvt-unicode"),
    ("xterm", "XTerm"),
    ("terminology", "Terminology"),
    ("windowsterminal", "Windows Terminal"),
    ("conhost", "Windows Console"),
];

// --------------------------------------------------------------- formatting

/// 1536 -> "1.5 KiB".
pub fn format_bytes(num: f64) -> String {
    let units = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = if num.is_finite() && num > 0.0 { num } else { 0.0 };
    for (i, unit) in units.iter().enumerate() {
        if value < 1024.0 || i == units.len() - 1 {
            if i == 0 {
                return format!("{} B", value as u64);
            }
            return format!("{:.1} {}", value, unit);
        }
        value /= 1024.0;
    }
    format!("{:.1} TiB", value)
}

/// 9420 -> "2 hours, 37 minutes".
pub fn format_uptime(seconds: u64) -> String {
    let days = seconds / 86_400;
    let hours = (seconds % 86_400) / 3_600;
    let minutes = (seconds % 3_600) / 60;
    let mut parts: Vec<String> = Vec::new();
    for (value, name) in [(days, "day"), (hours, "hour"), (minutes, "minute")] {
        if value > 0 {
            parts.push(format!("{} {}{}", value, name, if value == 1 { "" } else { "s" }));
        }
    }
    if parts.is_empty() {
        "less than a minute".to_string()
    } else {
        parts.join(", ")
    }
}

// ------------------------------------------------------------------ parsers

fn read_trim(path: &str) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    let t = text.trim();
    if t.is_empty() {
        None
    } else {
        Some(t.to_string())
    }
}

fn run_cmd(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

fn parse_pretty_name(text: &str) -> Option<String> {
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("PRETTY_NAME=") {
            let name = rest.trim().trim_matches(|c: char| c == '"' || c == '\'').trim();
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }
    }
    None
}

fn parse_cpu_name(text: &str) -> Option<String> {
    for key in ["model name", "Model", "Hardware", "cpu model"] {
        for line in text.lines() {
            if let Some((k, v)) = line.split_once(':') {
                if k.trim() == key {
                    let name = v.split_whitespace().collect::<Vec<&str>>().join(" ");
                    if !name.is_empty() {
                        return Some(name);
                    }
                }
            }
        }
    }
    None
}

fn parse_meminfo_kib(text: &str, key: &str) -> Option<u64> {
    for line in text.lines() {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim() == key {
                return v.split_whitespace().next()?.parse::<u64>().ok();
            }
        }
    }
    None
}

/// `df -Pk` output -> (used bytes, total bytes).
fn parse_df(text: &str) -> Option<(u64, u64)> {
    let line = text.lines().nth(1)?;
    let f: Vec<&str> = line.split_whitespace().collect();
    let n = f.len();
    if n < 6 {
        return None;
    }
    let blocks = f[n - 5].parse::<u64>().ok()?;
    let used = f[n - 4].parse::<u64>().ok()?;
    Some((used.saturating_mul(1024), blocks.saturating_mul(1024)))
}

/// Parent PID from `/proc/<pid>/stat` ("pid (comm) state ppid ...").
fn parse_stat_ppid(stat: &str) -> Option<u32> {
    let (_, rest) = stat.rsplit_once(')')?;
    rest.split_whitespace().nth(1)?.parse::<u32>().ok()
}

fn terminal_from_names(names: &[String]) -> Option<String> {
    for name in names {
        let low = name.to_lowercase().replace(".exe", "");
        for (fragment, pretty) in KNOWN_TERMINALS.iter() {
            if low.contains(*fragment) {
                return Some(pretty.to_string());
            }
        }
    }
    None
}

// ------------------------------------------------------------------ getters

fn get_os() -> Option<String> {
    if let Ok(text) = fs::read_to_string("/etc/os-release") {
        if let Some(name) = parse_pretty_name(&text) {
            return Some(name);
        }
    }
    match std::env::consts::OS {
        "linux" => Some("Linux".to_string()),
        "windows" => Some("Windows".to_string()),
        "macos" => Some("macOS".to_string()),
        "" => None,
        other => Some(other.to_string()),
    }
}

fn get_hostname() -> Option<String> {
    read_trim("/proc/sys/kernel/hostname")
        .or_else(|| read_trim("/etc/hostname"))
        .or_else(|| std::env::var("HOSTNAME").ok().filter(|s| !s.trim().is_empty()))
        .or_else(|| std::env::var("COMPUTERNAME").ok().filter(|s| !s.trim().is_empty()))
        .or_else(|| run_cmd("hostname", &[]))
}

fn get_kernel() -> Option<String> {
    if let Some(release) = read_trim("/proc/sys/kernel/osrelease") {
        return Some(format!("Linux {}", release));
    }
    run_cmd("uname", &["-sr"])
}

fn get_uptime() -> Option<String> {
    let text = fs::read_to_string("/proc/uptime").ok()?;
    let secs = text.split_whitespace().next()?.parse::<f64>().ok()?;
    if !secs.is_finite() || secs < 0.0 {
        return None;
    }
    Some(format_uptime(secs as u64))
}

fn get_cpu() -> Option<String> {
    let name = match fs::read_to_string("/proc/cpuinfo") {
        Ok(text) => parse_cpu_name(&text),
        Err(_) => None,
    };
    let name = name.or_else(|| run_cmd("sysctl", &["-n", "machdep.cpu.brand_string"]))?;
    let name = name.split_whitespace().collect::<Vec<&str>>().join(" ");
    if name.is_empty() {
        return None;
    }
    match std::thread::available_parallelism() {
        Ok(n) => Some(format!("{} ({})", name, n.get())),
        Err(_) => Some(name),
    }
}

fn get_memory() -> Option<String> {
    let text = fs::read_to_string("/proc/meminfo").ok()?;
    let total = parse_meminfo_kib(&text, "MemTotal")?.saturating_mul(1024);
    let avail = parse_meminfo_kib(&text, "MemAvailable")
        .or_else(|| parse_meminfo_kib(&text, "MemFree"))?
        .saturating_mul(1024);
    let used = total.saturating_sub(avail);
    Some(format!("{} / {}", format_bytes(used as f64), format_bytes(total as f64)))
}

fn get_storage() -> Option<String> {
    let text = run_cmd("df", &["-Pk", "/"])?;
    let (used, total) = parse_df(&text)?;
    Some(format!("{} / {}", format_bytes(used as f64), format_bytes(total as f64)))
}

#[cfg(unix)]
fn parent_pid() -> Option<u32> {
    Some(std::os::unix::process::parent_id())
}

#[cfg(not(unix))]
fn parent_pid() -> Option<u32> {
    None
}

/// Names of this process's ancestors, nearest first (Linux `/proc`).
fn parent_names() -> Vec<String> {
    let mut names = Vec::new();
    let mut pid = match parent_pid() {
        Some(p) => p,
        None => return names,
    };
    for _ in 0..12 {
        let comm = match read_trim(&format!("/proc/{}/comm", pid)) {
            Some(c) => c,
            None => break,
        };
        let ppid = fs::read_to_string(format!("/proc/{}/stat", pid))
            .ok()
            .and_then(|s| parse_stat_ppid(&s));
        names.push(comm);
        match ppid {
            Some(p) if p > 1 => pid = p,
            _ => break,
        }
    }
    names
}

fn get_terminal() -> Option<String> {
    let non_empty = |key: &str| std::env::var(key).ok().filter(|v| !v.trim().is_empty());
    if non_empty("WT_SESSION").is_some() {
        return Some("Windows Terminal".to_string());
    }
    if let Some(prog) = non_empty("TERM_PROGRAM") {
        let pretty = match prog.as_str() {
            "vscode" => "VS Code".to_string(),
            "Apple_Terminal" => "Terminal.app".to_string(),
            "iTerm.app" => "iTerm2".to_string(),
            _ => prog,
        };
        return Some(pretty);
    }
    if let Some(found) = terminal_from_names(&parent_names()) {
        return Some(found);
    }
    if let Some(term) = non_empty("TERM") {
        return Some(term);
    }
    if cfg!(windows) {
        Some("Windows Console".to_string())
    } else {
        None
    }
}

// ------------------------------------------------------------------ collect

pub type Getter = fn() -> Option<String>;

/// Ordered (label, value) pairs; a failed lookup becomes "Unavailable".
pub fn collect_with(fields: &[(&str, Getter)]) -> Vec<(String, String)> {
    fields
        .iter()
        .map(|(label, getter)| {
            let value = match getter() {
                Some(v) if !v.trim().is_empty() => v.trim().to_string(),
                _ => UNAVAILABLE.to_string(),
            };
            (label.to_string(), value)
        })
        .collect()
}

pub fn collect() -> Vec<(String, String)> {
    let fields: [(&str, Getter); 8] = [
        ("OS", get_os as Getter),
        ("Host", get_hostname as Getter),
        ("Kernel", get_kernel as Getter),
        ("Uptime", get_uptime as Getter),
        ("CPU", get_cpu as Getter),
        ("Memory", get_memory as Getter),
        ("Storage", get_storage as Getter),
        ("Terminal", get_terminal as Getter),
    ];
    collect_with(&fields)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boom() -> Option<String> {
        None
    }

    fn blank() -> Option<String> {
        Some("   ".to_string())
    }

    fn fine() -> Option<String> {
        Some(" X ".to_string())
    }

    #[test]
    fn collect_has_all_fields_in_order() {
        let rows = collect();
        let labels: Vec<&str> = rows.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(labels, ["OS", "Host", "Kernel", "Uptime", "CPU", "Memory", "Storage", "Terminal"]);
        for (k, v) in &rows {
            assert!(!v.is_empty(), "{}", k);
        }
    }

    #[test]
    fn failing_getters_are_unavailable() {
        let rows = collect_with(&[("CPU", boom as Getter), ("OS", fine as Getter), ("Host", blank as Getter)]);
        assert_eq!(
            rows,
            vec![
                ("CPU".to_string(), "Unavailable".to_string()),
                ("OS".to_string(), "X".to_string()),
                ("Host".to_string(), "Unavailable".to_string()),
            ]
        );
    }

    #[test]
    fn format_bytes_units() {
        assert_eq!(format_bytes(0.0), "0 B");
        assert_eq!(format_bytes(512.0), "512 B");
        assert_eq!(format_bytes(1024.0), "1.0 KiB");
        assert_eq!(format_bytes(1536.0), "1.5 KiB");
        assert_eq!(format_bytes(1024.0 * 1024.0 * 1024.0), "1.0 GiB");
        assert_eq!(format_bytes(1024f64.powi(4) * 3.0), "3.0 TiB");
        assert_eq!(format_bytes(1024f64.powi(5)), "1024.0 TiB");
        assert_eq!(format_bytes(-5.0), "0 B");
        assert_eq!(format_bytes(f64::NAN), "0 B");
    }

    #[test]
    fn format_uptime_text() {
        assert_eq!(format_uptime(2 * 3600 + 37 * 60), "2 hours, 37 minutes");
        assert_eq!(format_uptime(86_400 + 60), "1 day, 1 minute");
        assert_eq!(format_uptime(5), "less than a minute");
        assert_eq!(format_uptime(0), "less than a minute");
        assert_eq!(format_uptime(3 * 86_400 + 5 * 3600), "3 days, 5 hours");
        assert_eq!(format_uptime(59 * 60 + 59), "59 minutes");
    }

    #[test]
    fn os_release_parsing() {
        assert_eq!(
            parse_pretty_name("NAME=Ubuntu\nPRETTY_NAME=\"Ubuntu 22.04 LTS\"\nID=ubuntu\n"),
            Some("Ubuntu 22.04 LTS".to_string())
        );
        assert_eq!(parse_pretty_name("PRETTY_NAME='Kali GNU/Linux Rolling'"), Some("Kali GNU/Linux Rolling".to_string()));
        assert_eq!(parse_pretty_name("NAME=x"), None);
        assert_eq!(parse_pretty_name("PRETTY_NAME=\"\""), None);
    }

    #[test]
    fn cpuinfo_parsing() {
        let x86 = "processor\t: 0\nvendor_id\t: GenuineIntel\nmodel name\t: Intel(R)  Core(TM) i5-8365U CPU @ 1.60GHz\n";
        assert_eq!(parse_cpu_name(x86), Some("Intel(R) Core(TM) i5-8365U CPU @ 1.60GHz".to_string()));
        let arm = "processor\t: 0\nModel\t\t: Raspberry Pi 4 Model B Rev 1.4\n";
        assert_eq!(parse_cpu_name(arm), Some("Raspberry Pi 4 Model B Rev 1.4".to_string()));
        assert_eq!(parse_cpu_name("processor : 0\n"), None);
    }

    #[test]
    fn meminfo_parsing() {
        let text = "MemTotal:        8123456 kB\nMemFree:          123456 kB\nMemAvailable:    4000000 kB\n";
        assert_eq!(parse_meminfo_kib(text, "MemTotal"), Some(8_123_456));
        assert_eq!(parse_meminfo_kib(text, "MemAvailable"), Some(4_000_000));
        assert_eq!(parse_meminfo_kib(text, "Nope"), None);
        assert_eq!(parse_meminfo_kib("MemTotal: abc kB", "MemTotal"), None);
    }

    #[test]
    fn df_parsing() {
        let text = "Filesystem     1024-blocks      Used Available Capacity Mounted on\n/dev/sdc        263174212   7000000 242000000       3% /\n";
        assert_eq!(parse_df(text), Some((7_000_000 * 1024, 263_174_212 * 1024)));
        assert_eq!(parse_df("Filesystem 1024-blocks\n"), None);
        assert_eq!(parse_df(""), None);
        let spaced = "Filesystem 1024-blocks Used Available Capacity Mounted on\nmy disk 100 40 60 40% /\n";
        assert_eq!(parse_df(spaced), Some((40 * 1024, 100 * 1024)));
    }

    #[test]
    fn stat_ppid_parsing() {
        assert_eq!(parse_stat_ppid("1234 (bash) S 1200 1234 1234 0 -1"), Some(1200));
        assert_eq!(parse_stat_ppid("99 (my (weird) name) R 42 1 1 0"), Some(42));
        assert_eq!(parse_stat_ppid("garbage"), None);
    }

    #[test]
    fn terminal_name_matching() {
        let names = vec!["zsh".to_string(), "gnome-terminal-".to_string(), "systemd".to_string()];
        assert_eq!(terminal_from_names(&names), Some("GNOME Terminal".to_string()));
        assert_eq!(terminal_from_names(&["WindowsTerminal.exe".to_string()]), Some("Windows Terminal".to_string()));
        assert_eq!(terminal_from_names(&["bash".to_string(), "sshd".to_string()]), None);
        assert_eq!(terminal_from_names(&[]), None);
    }
}
