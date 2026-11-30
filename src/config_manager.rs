//! Load, validate and save the JSON configuration.

use crate::json::{self, Value};
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const COLOR_MODES: [&str; 2] = ["solid", "gradient"];
pub const LAYOUTS: [&str; 3] = ["compact", "boxed", "stacked"];
pub const MAX_USERNAME: usize = 24;
/// Settings from older versions that are ignored without a warning.
const LEGACY_KEYS: [&str; 1] = ["ascii_style"];

#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub username: String,
    pub color_mode: String,
    pub solid_color: String,
    pub gradient_colors: Vec<String>,
    pub greeting: String,
    pub show_ascii: bool,
    pub show_system_info: bool,
    pub layout: String,
}

fn system_user() -> String {
    env::var("USER")
        .or_else(|_| env::var("USERNAME"))
        .or_else(|_| env::var("LOGNAME"))
        .map(|s| s.trim().to_uppercase())
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "USER".to_string())
}

impl Default for Config {
    fn default() -> Config {
        Config {
            username: system_user().chars().take(MAX_USERNAME).collect(),
            color_mode: "gradient".to_string(),
            solid_color: "cyan".to_string(),
            gradient_colors: vec!["purple".to_string(), "pink".to_string()],
            greeting: "auto".to_string(),
            show_ascii: true,
            show_system_info: true,
            layout: "compact".to_string(),
        }
    }
}

// -------------------------------------------------------------------- paths

/// Folder holding `config.json` (and the optional `library/` override).
pub fn config_dir() -> PathBuf {
    let non_empty = |key: &str| env::var_os(key).filter(|v| !v.is_empty());
    if let Some(x) = non_empty("XDG_CONFIG_HOME") {
        return PathBuf::from(x).join("roezfetchrs");
    }
    if cfg!(windows) {
        if let Some(a) = non_empty("APPDATA") {
            return PathBuf::from(a).join("roezfetchrs");
        }
    }
    if let Some(h) = non_empty("HOME") {
        return PathBuf::from(h).join(".config").join("roezfetchrs");
    }
    PathBuf::from(".")
}

pub fn default_path() -> PathBuf {
    config_dir().join("config.json")
}

pub fn config_exists(path: &Path) -> bool {
    path.is_file()
}

// ---------------------------------------------------------------- validation

fn choice(key: &str, val: &Value, allowed: &[&str], current: &str, warnings: &mut Vec<String>) -> Option<String> {
    if let Value::Str(s) = val {
        let low = s.trim().to_lowercase();
        if allowed.contains(&low.as_str()) {
            return Some(low);
        }
    }
    warnings.push(format!(
        "Invalid '{}': {} (use {}); using '{}'.",
        key,
        val.describe(),
        allowed.join(", "),
        current
    ));
    None
}

fn boolean(key: &str, val: &Value, current: bool, warnings: &mut Vec<String>) -> Option<bool> {
    if let Value::Bool(b) = val {
        return Some(*b);
    }
    warnings.push(format!(
        "Invalid '{}': {} (use true or false); using {}.",
        key,
        val.describe(),
        current
    ));
    None
}

/// Clean config plus warnings. Invalid values fall back to their defaults.
pub fn validate(raw: &Value, color_check: &dyn Fn(&str) -> bool) -> (Config, Vec<String>) {
    let mut cfg = Config::default();
    let mut warnings: Vec<String> = Vec::new();

    let members = match raw {
        Value::Object(m) => m,
        _ => {
            return (
                cfg,
                vec!["Config root must be a JSON object; using defaults.".to_string()],
            )
        }
    };

    for (key, val) in members {
        match key.as_str() {
            "username" => match val {
                Value::Str(s) if !s.trim().is_empty() => {
                    let name = s.trim();
                    if name.chars().count() > MAX_USERNAME {
                        warnings.push(format!("'username' longer than {} characters; truncated.", MAX_USERNAME));
                        cfg.username = name.chars().take(MAX_USERNAME).collect();
                    } else {
                        cfg.username = name.to_string();
                    }
                }
                other => warnings.push(format!(
                    "Invalid 'username': {}; using '{}'.",
                    other.describe(),
                    cfg.username
                )),
            },
            "color_mode" => {
                if let Some(v) = choice("color_mode", val, &COLOR_MODES, &cfg.color_mode, &mut warnings) {
                    cfg.color_mode = v;
                }
            }
            "layout" => {
                if let Some(v) = choice("layout", val, &LAYOUTS, &cfg.layout, &mut warnings) {
                    cfg.layout = v;
                }
            }
            "show_ascii" => {
                if let Some(v) = boolean("show_ascii", val, cfg.show_ascii, &mut warnings) {
                    cfg.show_ascii = v;
                }
            }
            "show_system_info" => {
                if let Some(v) = boolean("show_system_info", val, cfg.show_system_info, &mut warnings) {
                    cfg.show_system_info = v;
                }
            }
            "solid_color" => match val {
                Value::Str(s) if color_check(s) => cfg.solid_color = s.trim().to_lowercase(),
                other => warnings.push(format!(
                    "Invalid 'solid_color': {}; using '{}'.",
                    other.describe(),
                    cfg.solid_color
                )),
            },
            "gradient_colors" => {
                let mut good: Vec<String> = Vec::new();
                if let Value::Array(items) = val {
                    for item in items {
                        match item {
                            Value::Str(s) if color_check(s) => good.push(s.trim().to_lowercase()),
                            other => warnings.push(format!("Invalid gradient color {} ignored.", other.describe())),
                        }
                    }
                }
                if good.len() >= 2 {
                    cfg.gradient_colors = good;
                } else {
                    warnings.push("'gradient_colors' needs at least 2 valid colors; using defaults.".to_string());
                }
            }
            "greeting" => match val {
                Value::Str(s) if !s.trim().is_empty() => cfg.greeting = s.trim().to_string(),
                other => warnings.push(format!("Invalid 'greeting': {}; using 'auto'.", other.describe())),
            },
            k if LEGACY_KEYS.contains(&k) => {}
            other => warnings.push(format!("Unknown setting '{}' ignored.", other)),
        }
    }

    (cfg, warnings)
}

// ------------------------------------------------------------------ load/save

fn file_label(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// Load config from disk. A missing file gives defaults; a broken file gives defaults plus a warning.
pub fn load_config(path: &Path, color_check: &dyn Fn(&str) -> bool) -> (Config, Vec<String>) {
    if !path.is_file() {
        return (Config::default(), Vec::new());
    }
    let label = file_label(path);
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            return (
                Config::default(),
                vec![format!("Cannot read {}: {}; using defaults.", label, e)],
            )
        }
    };
    match json::parse(&text) {
        Ok(raw) => validate(&raw, color_check),
        Err(e) => (
            Config::default(),
            vec![format!("{} is not valid JSON ({}); using defaults.", label, e)],
        ),
    }
}

pub fn to_json(cfg: &Config) -> String {
    let gradient: Vec<String> = cfg.gradient_colors.iter().map(|c| json::quote(c)).collect();
    let mut s = String::from("{\n");
    s.push_str(&format!("    \"username\": {},\n", json::quote(&cfg.username)));
    s.push_str(&format!("    \"color_mode\": {},\n", json::quote(&cfg.color_mode)));
    s.push_str(&format!("    \"solid_color\": {},\n", json::quote(&cfg.solid_color)));
    s.push_str(&format!("    \"gradient_colors\": [{}],\n", gradient.join(", ")));
    s.push_str(&format!("    \"greeting\": {},\n", json::quote(&cfg.greeting)));
    s.push_str(&format!("    \"show_ascii\": {},\n", cfg.show_ascii));
    s.push_str(&format!("    \"show_system_info\": {},\n", cfg.show_system_info));
    s.push_str(&format!("    \"layout\": {}\n", json::quote(&cfg.layout)));
    s.push_str("}\n");
    s
}

/// Write the config atomically (temp file + rename), creating parent folders.
pub fn save_config(cfg: &Config, path: &Path) -> io::Result<PathBuf> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    fs::write(&tmp, to_json(cfg))?;
    fs::rename(&tmp, path)?;
    Ok(path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color_engine::is_valid_color;

    fn parse(text: &str) -> Value {
        json::parse(text).unwrap()
    }

    fn temp_file(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("roezfetchrs-config-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&dir);
        dir.join("nested").join("config.json")
    }

    fn cleanup(path: &Path) {
        if let Some(nested) = path.parent() {
            if let Some(root) = nested.parent() {
                let _ = fs::remove_dir_all(root);
            }
        }
    }

    #[test]
    fn defaults_are_valid() {
        let cfg = Config::default();
        assert!(!cfg.username.is_empty());
        assert!(cfg.username.chars().count() <= MAX_USERNAME);
        assert!(COLOR_MODES.contains(&cfg.color_mode.as_str()));
        assert!(LAYOUTS.contains(&cfg.layout.as_str()));
        assert!(is_valid_color(&cfg.solid_color));
        assert!(cfg.gradient_colors.len() >= 2);
        // the defaults round-trip through validation without warnings
        let (back, warn) = validate(&parse(&to_json(&cfg)), &is_valid_color);
        assert_eq!(back, cfg);
        assert!(warn.is_empty(), "{:?}", warn);
    }

    #[test]
    fn missing_file_gives_defaults() {
        let path = temp_file("missing");
        let (cfg, warn) = load_config(&path, &is_valid_color);
        assert_eq!(cfg, Config::default());
        assert!(warn.is_empty());
        assert!(!config_exists(&path));
    }

    #[test]
    fn save_and_load_roundtrip() {
        let path = temp_file("roundtrip");
        let mut cfg = Config::default();
        cfg.username = "ROEZ".to_string();
        cfg.color_mode = "solid".to_string();
        cfg.solid_color = "red".to_string();
        cfg.layout = "boxed".to_string();
        cfg.greeting = "Hi \"{username}\"\\ ✓".to_string();
        cfg.gradient_colors = vec!["#ff8800".to_string(), "blue".to_string(), "pink".to_string()];
        cfg.show_ascii = false;
        let saved = save_config(&cfg, &path).unwrap();
        assert_eq!(saved, path);
        assert!(config_exists(&path));
        assert!(!path.with_file_name("config.json.tmp").exists());
        let (loaded, warn) = load_config(&path, &is_valid_color);
        assert_eq!(loaded, cfg);
        assert!(warn.is_empty(), "{:?}", warn);
        cleanup(&path);
    }

    #[test]
    fn example_config_is_valid() {
        let (cfg, warn) = validate(&parse(include_str!("../config.example.json")), &is_valid_color);
        assert!(warn.is_empty(), "{:?}", warn);
        assert_eq!(cfg.username, "ROEZ");
        assert_eq!(cfg.color_mode, "gradient");
        assert_eq!(cfg.gradient_colors, vec!["purple".to_string(), "pink".to_string()]);
        assert_eq!(cfg.layout, "compact");
        assert!(cfg.show_ascii && cfg.show_system_info);
    }

    #[test]
    fn invalid_json_gives_defaults_and_warning() {
        let path = temp_file("badjson");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{ not json").unwrap();
        let (cfg, warn) = load_config(&path, &is_valid_color);
        assert_eq!(cfg, Config::default());
        assert_eq!(warn.len(), 1);
        assert!(warn[0].contains("not valid JSON"), "{:?}", warn);
        assert!(path.exists(), "a broken config must never be overwritten");
        cleanup(&path);
    }

    #[test]
    fn invalid_values_fall_back() {
        let raw = parse(
            r#"{"username": "", "color_mode": "rainbow", "solid_color": "nope", "gradient_colors": ["red"],
                "greeting": 5, "show_ascii": "yes", "layout": "huge", "extra": 1}"#,
        );
        let (cfg, warn) = validate(&raw, &is_valid_color);
        assert_eq!(cfg, Config::default());
        assert_eq!(warn.len(), 8, "{:?}", warn);
    }

    #[test]
    fn non_object_root() {
        let (cfg, warn) = validate(&parse("[1, 2]"), &is_valid_color);
        assert_eq!(cfg, Config::default());
        assert_eq!(warn.len(), 1);
    }

    #[test]
    fn legacy_ascii_style_is_ignored_silently() {
        let (cfg, warn) = validate(&parse(r#"{"ascii_style": "wide", "username": "ROEZ"}"#), &is_valid_color);
        assert!(warn.is_empty(), "{:?}", warn);
        assert_eq!(cfg.username, "ROEZ");
    }

    #[test]
    fn partial_gradient_keeps_valid_entries() {
        let (cfg, warn) = validate(&parse(r##"{"gradient_colors": ["red", "oops", "#00f"]}"##), &is_valid_color);
        assert_eq!(cfg.gradient_colors, vec!["red".to_string(), "#00f".to_string()]);
        assert_eq!(warn.len(), 1);
    }

    #[test]
    fn gradient_not_a_list() {
        let (cfg, warn) = validate(&parse(r#"{"gradient_colors": "red"}"#), &is_valid_color);
        assert_eq!(cfg.gradient_colors, Config::default().gradient_colors);
        assert_eq!(warn.len(), 1);
    }

    #[test]
    fn choices_are_case_insensitive_and_trimmed() {
        let raw = parse(r#"{"color_mode": " SOLID ", "layout": "Boxed", "solid_color": " RED ", "greeting": "  hi  "}"#);
        let (cfg, warn) = validate(&raw, &is_valid_color);
        assert!(warn.is_empty(), "{:?}", warn);
        assert_eq!(cfg.color_mode, "solid");
        assert_eq!(cfg.layout, "boxed");
        assert_eq!(cfg.solid_color, "red");
        assert_eq!(cfg.greeting, "hi");
    }

    #[test]
    fn long_username_truncated() {
        let long = "X".repeat(50);
        let raw = parse(&format!("{{\"username\": \"{}\"}}", long));
        let (cfg, warn) = validate(&raw, &is_valid_color);
        assert_eq!(cfg.username.chars().count(), MAX_USERNAME);
        assert_eq!(warn.len(), 1);
    }

    #[test]
    fn booleans_must_be_booleans() {
        let (cfg, warn) = validate(&parse(r#"{"show_ascii": false, "show_system_info": 0}"#), &is_valid_color);
        assert!(!cfg.show_ascii);
        assert!(cfg.show_system_info);
        assert_eq!(warn.len(), 1);
    }

    #[test]
    fn config_dir_ends_with_app_name() {
        let dir = config_dir();
        assert!(
            dir.ends_with("roezfetchrs") || dir == PathBuf::from("."),
            "{}",
            dir.display()
        );
        assert!(default_path().ends_with("config.json"));
    }
}
