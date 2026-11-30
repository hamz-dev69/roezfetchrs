//! Solid and gradient ANSI colouring with true-colour / 256 / 16 / none fallbacks.

use std::io::IsTerminal;

pub type Rgb = (u8, u8, u8);

pub const RESET: &str = "\x1b[0m";

/// Tuned for dark terminal backgrounds (readable, not pure primaries).
pub const NAMED: [(&str, Rgb); 10] = [
    ("red", (255, 85, 85)),
    ("green", (80, 250, 123)),
    ("blue", (90, 150, 255)),
    ("cyan", (80, 220, 240)),
    ("magenta", (230, 90, 230)),
    ("yellow", (250, 220, 80)),
    ("white", (240, 240, 240)),
    ("purple", (160, 100, 255)),
    ("pink", (255, 110, 180)),
    ("orange", (255, 150, 50)),
];

pub const SOLID_COLORS: [&str; 7] = ["red", "green", "blue", "cyan", "magenta", "yellow", "white"];

pub const GRADIENT_PRESETS: [(&str, [&str; 2]); 4] = [
    ("Purple to Pink", ["purple", "pink"]),
    ("Blue to Cyan", ["blue", "cyan"]),
    ("Red to Orange", ["red", "orange"]),
    ("Green to Cyan", ["green", "cyan"]),
];

/// xterm-style 16 colours. Black, dark blue and bright black are skipped when
/// quantising so output stays readable on dark backgrounds.
const ANSI16: [Rgb; 16] = [
    (0, 0, 0),
    (205, 0, 0),
    (0, 205, 0),
    (205, 205, 0),
    (0, 0, 238),
    (205, 0, 205),
    (0, 205, 205),
    (229, 229, 229),
    (127, 127, 127),
    (255, 0, 0),
    (0, 255, 0),
    (255, 255, 0),
    (92, 92, 255),
    (255, 0, 255),
    (0, 255, 255),
    (255, 255, 255),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Support {
    TrueColor,
    Ansi256,
    Ansi16,
    None,
}

// ------------------------------------------------------------------ parsing

pub fn named(name: &str) -> Option<Rgb> {
    NAMED.iter().find(|(n, _)| *n == name).map(|(_, c)| *c)
}

/// Name or hex (`#rrggbb`, `#rgb`, `rrggbb`) to RGB.
pub fn parse_color(value: &str) -> Option<Rgb> {
    let v = value.trim().to_lowercase();
    if let Some(c) = named(&v) {
        return Some(c);
    }
    let h = v.trim_start_matches('#');
    if !h.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let full: String = if h.len() == 3 {
        h.chars().flat_map(|c| [c, c]).collect()
    } else if h.len() == 6 {
        h.to_string()
    } else {
        return None;
    };
    let r = u8::from_str_radix(&full[0..2], 16).ok()?;
    let g = u8::from_str_radix(&full[2..4], 16).ok()?;
    let b = u8::from_str_radix(&full[4..6], 16).ok()?;
    Some((r, g, b))
}

pub fn is_valid_color(value: &str) -> bool {
    parse_color(value).is_some()
}

fn luminance(c: Rgb) -> f64 {
    fn lin(v: u8) -> f64 {
        let x = v as f64 / 255.0;
        if x <= 0.03928 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * lin(c.0) + 0.7152 * lin(c.1) + 0.0722 * lin(c.2)
}

fn lift(v: u8) -> u8 {
    (v as f64 + (255.0 - v as f64) * 0.15).round() as u8
}

/// Lighten colours that would be hard to read on a dark background.
pub fn ensure_contrast(c: Rgb) -> Rgb {
    let mut c = c;
    for _ in 0..20 {
        if luminance(c) >= 0.2 {
            break;
        }
        c = (lift(c.0), lift(c.1), lift(c.2));
    }
    c
}

// ---------------------------------------------------------------- detection

/// Decide colour support from an environment lookup and whether stdout is a terminal.
pub fn detect_support_with<F: Fn(&str) -> Option<String>>(env: F, is_tty: bool) -> Support {
    let non_empty = |key: &str| env(key).map_or(false, |v| !v.is_empty());

    if non_empty("NO_COLOR") {
        return Support::None;
    }
    let forced = non_empty("FORCE_COLOR");
    if !is_tty && !forced {
        return Support::None;
    }
    let term = env("TERM").unwrap_or_default().to_lowercase();
    if term == "dumb" {
        return Support::None;
    }
    let colorterm = env("COLORTERM").unwrap_or_default().to_lowercase();
    if colorterm == "truecolor" || colorterm == "24bit" {
        return Support::TrueColor;
    }
    let term_program = env("TERM_PROGRAM").unwrap_or_default();
    if non_empty("WT_SESSION")
        || term_program == "iTerm.app"
        || term_program == "vscode"
        || term_program == "WezTerm"
        || term_program == "ghostty"
    {
        return Support::TrueColor;
    }
    if cfg!(windows) {
        return Support::None;
    }
    if term.contains("256color") {
        return Support::Ansi256;
    }
    if term.contains("direct") {
        return Support::TrueColor;
    }
    if !term.is_empty() {
        return Support::Ansi16;
    }
    if forced {
        Support::Ansi16
    } else {
        Support::None
    }
}

pub fn detect_support() -> Support {
    detect_support_with(|k| std::env::var(k).ok(), std::io::stdout().is_terminal())
}

// -------------------------------------------------------------- quantising

pub fn rgb_to_256(c: Rgb) -> u8 {
    let (r, g, b) = c;
    if r == g && g == b {
        if r < 8 {
            return 16;
        }
        if r > 248 {
            return 231;
        }
        let step = ((r as f64 - 8.0) / 247.0 * 24.0).round() as u32;
        return (232 + step) as u8;
    }
    let q = |v: u8| (v as f64 / 255.0 * 5.0).round() as u32;
    (16 + 36 * q(r) + 6 * q(g) + q(b)) as u8
}

/// Nearest usable ANSI 16 colour as an SGR foreground code (30-37 / 90-97).
pub fn rgb_to_16(c: Rgb) -> u8 {
    let mut best = 1usize;
    let mut best_d = i64::MAX;
    for (i, p) in ANSI16.iter().enumerate() {
        if i == 0 || i == 4 || i == 8 {
            continue;
        }
        let dr = c.0 as i64 - p.0 as i64;
        let dg = c.1 as i64 - p.1 as i64;
        let db = c.2 as i64 - p.2 as i64;
        let d = dr * dr + dg * dg + db * db;
        if d < best_d {
            best_d = d;
            best = i;
        }
    }
    if best < 8 {
        30 + best as u8
    } else {
        90 + (best as u8 - 8)
    }
}

/// SGR parameter string for a foreground colour (empty when colour is off).
pub fn sgr(c: Rgb, support: Support) -> String {
    match support {
        Support::TrueColor => format!("38;2;{};{};{}", c.0, c.1, c.2),
        Support::Ansi256 => format!("38;5;{}", rgb_to_256(c)),
        Support::Ansi16 => rgb_to_16(c).to_string(),
        Support::None => String::new(),
    }
}

// ------------------------------------------------------------------ scheme

/// One stop is a solid colour, two or more make a gradient.
#[derive(Debug, Clone)]
pub struct ColorScheme {
    pub stops: Vec<Rgb>,
}

impl ColorScheme {
    pub fn new(stops: Vec<Rgb>) -> ColorScheme {
        let stops: Vec<Rgb> = stops.into_iter().map(ensure_contrast).collect();
        ColorScheme { stops }
    }

    pub fn accent(&self) -> Rgb {
        self.stops[0]
    }

    pub fn is_gradient(&self) -> bool {
        self.stops.len() > 1
    }

    /// Colour at position `t` in 0.0..=1.0.
    pub fn at(&self, t: f64) -> Rgb {
        if self.stops.len() == 1 {
            return self.stops[0];
        }
        let t = t.max(0.0).min(1.0) * (self.stops.len() - 1) as f64;
        let i = (t as usize).min(self.stops.len() - 2);
        let f = t - i as f64;
        let a = self.stops[i];
        let b = self.stops[i + 1];
        let mix = |x: u8, y: u8| (x as f64 + (y as f64 - x as f64) * f).round() as u8;
        (mix(a.0, b.0), mix(a.1, b.1), mix(a.2, b.2))
    }
}

pub fn build_scheme(mode: &str, solid: &str, gradient: &[String]) -> ColorScheme {
    if mode == "gradient" {
        let stops: Vec<Rgb> = gradient.iter().filter_map(|g| parse_color(g)).collect();
        if stops.len() >= 2 {
            return ColorScheme::new(stops);
        }
    }
    let base = parse_color(solid).or_else(|| named("cyan")).unwrap_or((80, 220, 240));
    ColorScheme::new(vec![base])
}

// ---------------------------------------------------------------- painting

/// Remove SGR escape sequences (`ESC [ ... m`).
pub fn strip_ansi(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            while let Some(&n) = chars.peek() {
                if n == 'm' {
                    chars.next();
                    break;
                }
                if n.is_ascii_digit() || n == ';' {
                    chars.next();
                } else {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

pub fn visible_len(s: &str) -> usize {
    strip_ansi(s).chars().count()
}

pub fn paint(text: &str, c: Rgb, support: Support, bold: bool) -> String {
    let code = sgr(c, support);
    if code.is_empty() {
        return text.to_string();
    }
    let prefix = if bold { "1;" } else { "" };
    format!("\x1b[{}{}m{}{}", prefix, code, text, RESET)
}

pub fn dim(text: &str, support: Support) -> String {
    if support == Support::None {
        text.to_string()
    } else {
        format!("\x1b[2m{}{}", text, RESET)
    }
}

/// Colour a block of text. Gradients run left to right across the block width.
pub fn colorize_lines(lines: &[String], scheme: &ColorScheme, support: Support) -> Vec<String> {
    if support == Support::None || lines.is_empty() {
        return lines.to_vec();
    }
    let width = lines.iter().map(|l| l.chars().count()).max().unwrap_or(1);
    let mut out = Vec::with_capacity(lines.len());
    for line in lines {
        let mut buf = String::new();
        let mut current: Option<String> = None;
        for (x, ch) in line.chars().enumerate() {
            if ch == ' ' {
                buf.push(ch);
                continue;
            }
            let t = if width > 1 { x as f64 / (width - 1) as f64 } else { 0.0 };
            let code = sgr(scheme.at(t), support);
            if current.as_deref() != Some(code.as_str()) {
                buf.push_str("\x1b[");
                buf.push_str(&code);
                buf.push('m');
                current = Some(code);
            }
            buf.push(ch);
        }
        if current.is_some() {
            buf.push_str(RESET);
        }
        out.push(buf);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{HashMap, HashSet};

    fn env_of(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |k: &str| map.get(k).cloned()
    }

    fn s(text: &str) -> String {
        text.to_string()
    }

    #[test]
    fn parse_names_and_hex() {
        assert_eq!(parse_color("CYAN"), named("cyan"));
        assert_eq!(parse_color("  red "), named("red"));
        assert_eq!(parse_color("#ff0000"), Some((255, 0, 0)));
        assert_eq!(parse_color("ff0000"), Some((255, 0, 0)));
        assert_eq!(parse_color("f00"), Some((255, 0, 0)));
        assert_eq!(parse_color("#FFAA00"), Some((255, 170, 0)));
        assert_eq!(parse_color("nope"), None);
        assert_eq!(parse_color(""), None);
        assert_eq!(parse_color("#12345"), None);
        assert_eq!(parse_color("#gggggg"), None);
    }

    #[test]
    fn all_required_colors_exist() {
        for c in ["red", "green", "blue", "cyan", "magenta", "yellow", "white", "purple", "pink", "orange"] {
            assert!(is_valid_color(c), "{}", c);
        }
        for (_, stops) in GRADIENT_PRESETS.iter() {
            for c in stops.iter() {
                assert!(is_valid_color(c), "{}", c);
            }
        }
    }

    #[test]
    fn solid_rendering() {
        let sc = build_scheme("solid", "red", &[]);
        assert!(!sc.is_gradient());
        let out = colorize_lines(&[s("AB"), s("CD")], &sc, Support::TrueColor);
        assert!(out.iter().all(|l| l.contains("\x1b[38;2;") && l.ends_with(RESET)));
        assert_eq!(strip_ansi(&out[0]), "AB");
        assert_eq!(out[0].matches("\x1b[38;2;").count(), 1);
    }

    #[test]
    fn gradient_rendering() {
        let sc = build_scheme("gradient", "cyan", &[s("purple"), s("pink")]);
        assert!(sc.is_gradient());
        let line = colorize_lines(&["█".repeat(10)], &sc, Support::TrueColor).remove(0);
        let codes: HashSet<&str> = line.split("\x1b[").filter(|c| c.starts_with("38;2;")).collect();
        assert!(codes.len() > 3, "{} distinct colours", codes.len());
        assert_eq!(strip_ansi(&line), "█".repeat(10));
        assert_eq!(sc.at(0.0), sc.stops[0]);
        assert_eq!(sc.at(1.0), sc.stops[1]);
    }

    #[test]
    fn multi_stop_gradient() {
        let sc = build_scheme("gradient", "cyan", &[s("red"), s("#00ff00"), s("blue")]);
        assert_eq!(sc.stops.len(), 3);
        assert_eq!(sc.at(0.5), sc.stops[1]);
        assert_eq!(sc.at(0.0), sc.stops[0]);
        assert_eq!(sc.at(1.0), sc.stops[2]);
        assert_eq!(sc.at(7.0), sc.stops[2]);
        assert_eq!(sc.at(-1.0), sc.stops[0]);
    }

    #[test]
    fn bad_gradient_falls_back_to_solid() {
        let sc = build_scheme("gradient", "green", &[s("nope"), s("red")]);
        assert!(!sc.is_gradient());
        assert_eq!(sc.accent(), ensure_contrast(named("green").unwrap()));
        let sc = build_scheme("solid", "nonsense", &[]);
        assert_eq!(sc.accent(), ensure_contrast(named("cyan").unwrap()));
    }

    #[test]
    fn fallbacks() {
        let sc = build_scheme("gradient", "cyan", &[s("purple"), s("pink")]);
        assert!(colorize_lines(&[s("██")], &sc, Support::Ansi256)[0].contains("38;5;"));
        let l16 = colorize_lines(&[s("██")], &sc, Support::Ansi16).remove(0);
        assert!(l16.starts_with("\x1b[3") || l16.starts_with("\x1b[9"), "{:?}", l16);
        assert_eq!(colorize_lines(&[s("██")], &sc, Support::None), vec![s("██")]);
    }

    #[test]
    fn quantising() {
        assert_eq!(rgb_to_256((0, 0, 0)), 16);
        assert_eq!(rgb_to_256((255, 255, 255)), 231);
        assert_eq!(rgb_to_256((255, 0, 0)), 196);
        assert_eq!(rgb_to_256((128, 128, 128)), 244);
        assert_eq!(rgb_to_256((248, 248, 248)), 255);
        assert_eq!(rgb_to_16((255, 0, 0)), 91);
        assert_eq!(rgb_to_16((0, 255, 255)), 96);
        assert_eq!(rgb_to_16((255, 255, 255)), 97);
        // dark colours never map to black / dark blue / bright black
        for c in [(0, 0, 0), (0, 0, 40), (30, 30, 30)] {
            let code = rgb_to_16(c);
            assert!(code != 30 && code != 34 && code != 90, "{:?} -> {}", c, code);
        }
    }

    #[test]
    fn contrast_lifts_dark_colors() {
        let lifted = ensure_contrast((0, 0, 40));
        let sum = lifted.0 as u32 + lifted.1 as u32 + lifted.2 as u32;
        assert!(sum > 40);
        assert_eq!(ensure_contrast((255, 255, 255)), (255, 255, 255));
    }

    #[test]
    #[cfg(not(windows))]
    fn detect_support_table() {
        let d = detect_support_with;
        assert_eq!(d(env_of(&[("COLORTERM", "truecolor"), ("TERM", "xterm")]), true), Support::TrueColor);
        assert_eq!(d(env_of(&[("COLORTERM", "24bit")]), true), Support::TrueColor);
        assert_eq!(d(env_of(&[("TERM", "xterm-256color")]), true), Support::Ansi256);
        assert_eq!(d(env_of(&[("TERM", "xterm")]), true), Support::Ansi16);
        assert_eq!(d(env_of(&[("TERM", "dumb")]), true), Support::None);
        assert_eq!(d(env_of(&[]), true), Support::None);
        assert_eq!(d(env_of(&[("COLORTERM", "truecolor"), ("NO_COLOR", "1")]), true), Support::None);
        assert_eq!(d(env_of(&[("COLORTERM", "truecolor")]), false), Support::None);
        assert_eq!(
            d(env_of(&[("COLORTERM", "truecolor"), ("FORCE_COLOR", "1")]), false),
            Support::TrueColor
        );
        assert_eq!(d(env_of(&[("WT_SESSION", "abc"), ("TERM", "xterm-256color")]), true), Support::TrueColor);
        assert_eq!(d(env_of(&[("TERM_PROGRAM", "vscode")]), true), Support::TrueColor);
        assert_eq!(d(env_of(&[("FORCE_COLOR", "1")]), false), Support::Ansi16);
        assert_eq!(d(env_of(&[("NO_COLOR", "")]), true), Support::None); // TERM unset
    }

    #[test]
    fn strip_and_visible_len() {
        let painted = paint("hello", (1, 2, 3), Support::TrueColor, true);
        assert_ne!(painted, "hello");
        assert_eq!(strip_ansi(&painted), "hello");
        assert_eq!(visible_len(&painted), 5);
        assert_eq!(paint("x", (1, 2, 3), Support::None, true), "x");
        assert_eq!(dim("x", Support::None), "x");
        assert_eq!(strip_ansi(&dim("x", Support::Ansi16)), "x");
        assert_eq!(strip_ansi("plain ╗"), "plain ╗");
    }
}
