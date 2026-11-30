//! Dashboard layout: ASCII banner, greeting and system information.

use crate::ascii_renderer::AsciiRenderer;
use crate::color_engine::{self, ColorScheme, Support};
use crate::config_manager::Config;
use crate::{greeting, system_info};
use std::path::PathBuf;

/// Columns between the ASCII block and the info block.
pub const GAP: usize = 4;
/// Narrowest useful width for an info value before the layout stacks.
pub const MIN_VALUE: usize = 18;

pub type Info = Vec<(String, String)>;

/// Everything about the outside world the layout depends on.
pub struct Env {
    pub cols: usize,
    pub support: Support,
    pub hour: u32,
    pub unicode_ok: bool,
    pub library_dir: Option<PathBuf>,
}

/// Shorten `text` to at most `width` characters, ending with an ellipsis.
pub fn trunc(text: &str, width: usize, unicode_ok: bool) -> String {
    if width == 0 {
        return String::new();
    }
    if text.chars().count() <= width {
        return text.to_string();
    }
    let ellipsis = if unicode_ok { "…" } else { "." };
    if width == 1 {
        return ellipsis.to_string();
    }
    let mut out: String = text.chars().take(width - 1).collect();
    out.push_str(ellipsis);
    out
}

struct BoxChars {
    tl: char,
    tr: char,
    bl: char,
    br: char,
    h: char,
    v: char,
}

fn box_chars(unicode_ok: bool) -> BoxChars {
    if unicode_ok {
        BoxChars { tl: '╭', tr: '╮', bl: '╰', br: '╯', h: '─', v: '│' }
    } else {
        BoxChars { tl: '+', tr: '+', bl: '+', br: '+', h: '-', v: '|' }
    }
}

fn pad_right(text: &str, width: usize) -> String {
    let n = text.chars().count();
    let mut s = text.to_string();
    if n < width {
        s.push_str(&" ".repeat(width - n));
    }
    s
}

/// Coloured info lines, optionally inside a box.
fn info_block(
    info: &[(String, String)],
    value_width: usize,
    scheme: &ColorScheme,
    support: Support,
    boxed: bool,
    unicode_ok: bool,
) -> Vec<String> {
    if info.is_empty() {
        return Vec::new();
    }
    let accent = scheme.accent();
    let label_w = info.iter().map(|(k, _)| k.chars().count()).max().unwrap_or(0);
    let rows: Vec<(String, String)> = info
        .iter()
        .map(|(k, v)| (k.clone(), trunc(v, value_width, unicode_ok)))
        .collect();
    let inner = rows
        .iter()
        .map(|(_, v)| label_w + 3 + v.chars().count())
        .max()
        .unwrap_or(0);

    let mut lines: Vec<String> = Vec::with_capacity(rows.len());
    for (k, v) in &rows {
        let label = color_engine::paint(&pad_right(k, label_w), accent, support, true);
        let used = label_w + 3 + v.chars().count();
        let mut line = format!("{} : {}", label, v);
        line.push_str(&" ".repeat(inner.saturating_sub(used)));
        lines.push(line);
    }

    if !boxed {
        if support == Support::None {
            for line in lines.iter_mut() {
                *line = line.trim_end().to_string();
            }
        }
        return lines;
    }

    let b = box_chars(unicode_ok);
    let edge = |text: String| color_engine::paint(&text, accent, support, false);
    let horizontal: String = std::iter::repeat(b.h).take(inner + 2).collect();
    let mut out: Vec<String> = Vec::with_capacity(lines.len() + 2);
    out.push(edge(format!("{}{}{}", b.tl, horizontal, b.tr)));
    for line in lines {
        out.push(format!("{} {} {}", edge(b.v.to_string()), line, edge(b.v.to_string())));
    }
    out.push(edge(format!("{}{}{}", b.bl, horizontal, b.br)));
    out
}

/// Place `right` next to `left`; `left_w` is the visible width of the left column.
fn hstack(left: &[String], left_w: usize, right: &[String]) -> Vec<String> {
    let rows = left.len().max(right.len());
    let gap = " ".repeat(GAP);
    let empty = String::new();
    let mut out = Vec::with_capacity(rows);
    for i in 0..rows {
        let l = left.get(i).unwrap_or(&empty);
        let r = right.get(i).unwrap_or(&empty);
        if r.is_empty() {
            out.push(l.clone());
        } else {
            let fill = left_w.saturating_sub(color_engine::visible_len(l));
            let joined = format!("{}{}{}{}", l, " ".repeat(fill), gap, r);
            out.push(joined.trim_end().to_string());
        }
    }
    out
}

/// Build the dashboard. Returns (lines, notes). `info` overrides live system info (tests).
pub fn build_dashboard(cfg: &Config, env: &Env, info: Option<Info>) -> (Vec<String>, Vec<String>) {
    let cols = if env.cols > 0 { env.cols } else { 80 };
    let support = env.support;
    let scheme = color_engine::build_scheme(&cfg.color_mode, &cfg.solid_color, &cfg.gradient_colors);
    let mut notes: Vec<String> = Vec::new();

    let greet = trunc(
        &greeting::build_greeting(&cfg.username, &cfg.greeting, env.hour),
        cols,
        env.unicode_ok,
    );

    let info: Info = if cfg.show_system_info {
        match info {
            Some(i) => i,
            None => system_info::collect(),
        }
    } else {
        Vec::new()
    };

    let boxed = cfg.layout == "boxed";
    let extra: usize = if boxed { 4 } else { 0 };
    let label_w = info.iter().map(|(k, _)| k.chars().count()).max().unwrap_or(0);
    let max_val = info.iter().map(|(_, v)| v.chars().count()).max().unwrap_or(0);

    let mut banner: Vec<String> = Vec::new();
    if cfg.show_ascii {
        let mut renderer = AsciiRenderer::new(env.library_dir.as_deref(), env.unicode_ok);
        if cols < renderer.min_width() {
            banner = vec![cfg.username.to_uppercase().chars().take(cols).collect()];
        } else {
            banner = renderer.render(&cfg.username, Some(cols));
        }
        notes.extend(renderer.warnings.iter().cloned());
        if !renderer.skipped.is_empty() {
            let list: Vec<String> = renderer.skipped.iter().map(|c| c.to_string()).collect();
            notes.push(format!("Skipped unsupported characters in username: {}", list.join(" ")));
        }
    }

    let mut left = color_engine::colorize_lines(&banner, &scheme, support);
    if !banner.is_empty() {
        left.push(String::new());
    }
    left.extend(color_engine::colorize_lines(&[greet.clone()], &scheme, support));
    let left_w = banner
        .iter()
        .map(|l| l.chars().count())
        .chain(std::iter::once(greet.chars().count()))
        .max()
        .unwrap_or(0);

    // 1) side by side when the terminal is wide enough
    if !info.is_empty() && cfg.layout != "stacked" {
        let avail = cols as i64 - left_w as i64 - GAP as i64 - extra as i64 - label_w as i64 - 3;
        if avail >= MIN_VALUE.min(max_val) as i64 {
            let right = info_block(&info, avail.max(1) as usize, &scheme, support, boxed, env.unicode_ok);
            return (hstack(&left, left_w, &right), notes);
        }
    }

    // 2) stacked
    let mut lines = left;
    if !info.is_empty() {
        let value_width = (cols as i64 - label_w as i64 - 3 - extra as i64).max(1) as usize;
        let right = info_block(&info, value_width, &scheme, support, boxed, env.unicode_ok);
        lines.push(String::new());
        lines.extend(right);
    }
    (lines, notes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config_manager::LAYOUTS;

    const GOLDEN_COMPACT: [&str; 8] = [
        "██████╗  ██████╗ ███████╗███████╗    OS       : Test Linux 1.0",
        "██╔══██╗██╔═══██╗██╔════╝╚══███╔╝    Host     : box",
        "██████╔╝██║   ██║█████╗    ███╔╝     Kernel   : Linux 6.1",
        "██╔══██╗██║   ██║██╔══╝   ███╔╝      Uptime   : 2 hours, 37 minutes",
        "██║  ██║╚██████╔╝███████╗███████╗    CPU      : Test CPU 9000 @ 3.0GHz (8)",
        "╚═╝  ╚═╝ ╚═════╝ ╚══════╝╚══════╝    Memory   : 2.1 GiB / 7.7 GiB",
        "                                     Storage  : 120.0 GiB / 476.0 GiB",
        "Good Morning, ROEZ!                  Terminal : XFCE Terminal",
    ];
    const GOLDEN_BOXED: [&str; 10] = [
        "██████╗  ██████╗ ███████╗███████╗    ╭───────────────────────────────────────╮",
        "██╔══██╗██╔═══██╗██╔════╝╚══███╔╝    │ OS       : Test Linux 1.0             │",
        "██████╔╝██║   ██║█████╗    ███╔╝     │ Host     : box                        │",
        "██╔══██╗██║   ██║██╔══╝   ███╔╝      │ Kernel   : Linux 6.1                  │",
        "██║  ██║╚██████╔╝███████╗███████╗    │ Uptime   : 2 hours, 37 minutes        │",
        "╚═╝  ╚═╝ ╚═════╝ ╚══════╝╚══════╝    │ CPU      : Test CPU 9000 @ 3.0GHz (8) │",
        "                                     │ Memory   : 2.1 GiB / 7.7 GiB          │",
        "Good Morning, ROEZ!                  │ Storage  : 120.0 GiB / 476.0 GiB      │",
        "                                     │ Terminal : XFCE Terminal              │",
        "                                     ╰───────────────────────────────────────╯",
    ];
    const GOLDEN_STACKED: [&str; 17] = [
        "██████╗  ██████╗ ███████╗███████╗",
        "██╔══██╗██╔═══██╗██╔════╝╚══███╔╝",
        "██████╔╝██║   ██║█████╗    ███╔╝",
        "██╔══██╗██║   ██║██╔══╝   ███╔╝",
        "██║  ██║╚██████╔╝███████╗███████╗",
        "╚═╝  ╚═╝ ╚═════╝ ╚══════╝╚══════╝",
        "",
        "Good Morning, ROEZ!",
        "",
        "OS       : Test Linux 1.0",
        "Host     : box",
        "Kernel   : Linux 6.1",
        "Uptime   : 2 hours, 37 minutes",
        "CPU      : Test CPU 9000 @ 3.0GHz (8)",
        "Memory   : 2.1 GiB / 7.7 GiB",
        "Storage  : 120.0 GiB / 476.0 GiB",
        "Terminal : XFCE Terminal",
    ];

    fn fake_info() -> Info {
        [
            ("OS", "Test Linux 1.0"),
            ("Host", "box"),
            ("Kernel", "Linux 6.1"),
            ("Uptime", "2 hours, 37 minutes"),
            ("CPU", "Test CPU 9000 @ 3.0GHz (8)"),
            ("Memory", "2.1 GiB / 7.7 GiB"),
            ("Storage", "120.0 GiB / 476.0 GiB"),
            ("Terminal", "XFCE Terminal"),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
    }

    fn env(cols: usize, support: Support) -> Env {
        Env { cols, support, hour: 8, unicode_ok: true, library_dir: None }
    }

    fn cfg(layout: &str, username: &str) -> Config {
        let mut c = Config::default();
        c.username = username.to_string();
        c.layout = layout.to_string();
        c
    }

    fn widest(lines: &[String]) -> usize {
        lines.iter().map(|l| color_engine::visible_len(l)).max().unwrap_or(0)
    }

    #[test]
    fn golden_compact() {
        let (lines, notes) = build_dashboard(&cfg("compact", "ROEZ"), &env(100, Support::None), Some(fake_info()));
        assert!(notes.is_empty(), "{:?}", notes);
        assert_eq!(lines, GOLDEN_COMPACT.to_vec());
    }

    #[test]
    fn golden_boxed() {
        let (lines, _) = build_dashboard(&cfg("boxed", "ROEZ"), &env(100, Support::None), Some(fake_info()));
        assert_eq!(lines, GOLDEN_BOXED.to_vec());
    }

    #[test]
    fn golden_stacked() {
        let (lines, _) = build_dashboard(&cfg("stacked", "ROEZ"), &env(100, Support::None), Some(fake_info()));
        assert_eq!(lines, GOLDEN_STACKED.to_vec());
    }

    #[test]
    fn narrow_terminal_stacks() {
        let (lines, _) = build_dashboard(&cfg("compact", "ROEZ"), &env(40, Support::None), Some(fake_info()));
        assert_eq!(lines, GOLDEN_STACKED.to_vec());
        assert!(widest(&lines) <= 40);
    }

    #[test]
    fn eighty_columns_stays_side_by_side() {
        let (lines, _) = build_dashboard(&cfg("compact", "ROEZ"), &env(80, Support::None), Some(fake_info()));
        let label = format!("{:<8} : ", "OS");
        assert!(lines[0].contains(&label), "{:?}", lines[0]);
        assert!(widest(&lines) <= 80);
    }

    #[test]
    fn long_values_are_truncated_not_wrapped() {
        let mut info = fake_info();
        info[4].1 = "An Extremely Long Processor Model Name That Goes On And On (128)".to_string();
        let (lines, _) = build_dashboard(&cfg("compact", "ROEZ"), &env(80, Support::None), Some(info));
        assert!(widest(&lines) <= 80);
        assert!(lines.iter().any(|l| l.contains('…')), "{:?}", lines);
    }

    #[test]
    fn any_width_never_panics_and_fits() {
        for layout in LAYOUTS.iter() {
            for cols in [0usize, 1, 3, 5, 8, 12, 16, 20, 24, 30, 40, 60, 80, 120, 200] {
                let (lines, _) = build_dashboard(
                    &cfg(layout, "ROEZ 2026"),
                    &env(cols, Support::None),
                    Some(fake_info()),
                );
                assert!(!lines.is_empty());
                if cols >= 24 {
                    assert!(widest(&lines) <= cols, "{} at {} columns: {}", layout, cols, widest(&lines));
                }
            }
        }
    }

    #[test]
    fn visible_width_with_color() {
        let (lines, _) = build_dashboard(&cfg("boxed", "ROEZ"), &env(60, Support::TrueColor), Some(fake_info()));
        assert!(widest(&lines) <= 60);
        assert!(lines.iter().any(|l| l.contains("\x1b[")));
        let (plain, _) = build_dashboard(&cfg("boxed", "ROEZ"), &env(60, Support::None), Some(fake_info()));
        let stripped: Vec<String> = lines.iter().map(|l| color_engine::strip_ansi(l)).collect();
        let plain_trimmed: Vec<String> = plain.iter().map(|l| l.trim_end().to_string()).collect();
        let stripped_trimmed: Vec<String> = stripped.iter().map(|l| l.trim_end().to_string()).collect();
        assert_eq!(stripped_trimmed, plain_trimmed);
    }

    #[test]
    fn gradient_colors_the_banner() {
        let (lines, _) = build_dashboard(&cfg("compact", "ROEZ"), &env(100, Support::TrueColor), Some(fake_info()));
        let first = &lines[0];
        assert!(first.matches("\x1b[38;2;").count() > 5, "{:?}", first);
    }

    #[test]
    fn toggles() {
        let mut c = cfg("compact", "ROEZ");
        c.show_ascii = false;
        let (lines, _) = build_dashboard(&c, &env(100, Support::None), Some(fake_info()));
        assert!(lines[0].starts_with("Good Morning, ROEZ!"));
        assert!(lines[0].contains("OS"));

        let mut c = cfg("compact", "ROEZ");
        c.show_system_info = false;
        let (lines, _) = build_dashboard(&c, &env(100, Support::None), Some(fake_info()));
        assert!(!lines.iter().any(|l| l.contains("Terminal")));
        assert_eq!(lines.len(), 8);

        let mut c = cfg("compact", "ROEZ");
        c.show_system_info = false;
        c.show_ascii = false;
        let (lines, _) = build_dashboard(&c, &env(100, Support::None), Some(fake_info()));
        assert_eq!(lines, vec!["Good Morning, ROEZ!".to_string()]);
    }

    #[test]
    fn unsupported_username_characters_reported() {
        let (lines, notes) = build_dashboard(&cfg("compact", "RO-EZ"), &env(100, Support::None), Some(fake_info()));
        assert!(notes.iter().any(|n| n.contains('-')), "{:?}", notes);
        assert!(lines[0].starts_with("██████╗"));
    }

    #[test]
    fn tiny_terminal_uses_plain_name() {
        let (lines, _) = build_dashboard(&cfg("stacked", "roez"), &env(8, Support::None), Some(fake_info()));
        assert_eq!(lines[0], "ROEZ");
    }

    #[test]
    fn custom_greeting_and_hour() {
        let mut c = cfg("stacked", "ROEZ");
        c.greeting = "Welcome back, {username}!".to_string();
        let (lines, _) = build_dashboard(&c, &env(100, Support::None), Some(fake_info()));
        assert!(lines.contains(&"Welcome back, ROEZ!".to_string()));
        let mut e = env(100, Support::None);
        e.hour = 20;
        let (lines, _) = build_dashboard(&cfg("stacked", "ROEZ"), &e, Some(fake_info()));
        assert!(lines.contains(&"Good Evening, ROEZ!".to_string()));
    }

    #[test]
    fn ascii_fallback_without_unicode() {
        let mut e = env(100, Support::None);
        e.unicode_ok = false;
        let (lines, _) = build_dashboard(&cfg("boxed", "ROEZ"), &e, Some(fake_info()));
        for line in &lines {
            assert!(line.is_ascii(), "{:?}", line);
        }
        assert!(lines[0].contains('+'));
    }

    #[test]
    fn live_system_info_is_used_when_not_overridden() {
        let (lines, _) = build_dashboard(&cfg("stacked", "ROEZ"), &env(120, Support::None), None);
        let text = lines.join("\n");
        assert!(text.contains("Terminal :"), "{}", text);
    }

    #[test]
    fn trunc_behaviour() {
        assert_eq!(trunc("hello", 10, true), "hello");
        assert_eq!(trunc("hello", 5, true), "hello");
        assert_eq!(trunc("hello", 4, true), "hel…");
        assert_eq!(trunc("hello", 1, true), "…");
        assert_eq!(trunc("hello", 0, true), "");
        assert_eq!(trunc("hello", 4, false), "hel.");
        assert_eq!(trunc("héllo wörld", 6, true), "héllo…");
    }
}
