//! ASCII glyph library and banner rendering.
//!
//! Art style: solid block letters (`█`) with a box-drawing shadow (`╗ ║ ╝ ╚ ═`).
//! Glyphs are 6 rows tall and touch each other (the shadow column is part of the glyph).
//!
//! The glyph files in `library/letters` and `library/numbers` are compiled into the binary,
//! so a single copied executable works anywhere. Files with the same names inside
//! `<config dir>/library/letters|numbers` override the built-in ones at runtime.

use std::collections::HashMap;
use std::fs;
use std::path::Path;

pub const SUPPORTED: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
const DEFAULT_HEIGHT: usize = 6;
const DEFAULT_WIDTH: usize = 8;
/// Columns for a space between words.
const SPACE: usize = 4;

const EMBEDDED: [(char, &str); 36] = [
    ('A', include_str!("../library/letters/A.txt")),
    ('B', include_str!("../library/letters/B.txt")),
    ('C', include_str!("../library/letters/C.txt")),
    ('D', include_str!("../library/letters/D.txt")),
    ('E', include_str!("../library/letters/E.txt")),
    ('F', include_str!("../library/letters/F.txt")),
    ('G', include_str!("../library/letters/G.txt")),
    ('H', include_str!("../library/letters/H.txt")),
    ('I', include_str!("../library/letters/I.txt")),
    ('J', include_str!("../library/letters/J.txt")),
    ('K', include_str!("../library/letters/K.txt")),
    ('L', include_str!("../library/letters/L.txt")),
    ('M', include_str!("../library/letters/M.txt")),
    ('N', include_str!("../library/letters/N.txt")),
    ('O', include_str!("../library/letters/O.txt")),
    ('P', include_str!("../library/letters/P.txt")),
    ('Q', include_str!("../library/letters/Q.txt")),
    ('R', include_str!("../library/letters/R.txt")),
    ('S', include_str!("../library/letters/S.txt")),
    ('T', include_str!("../library/letters/T.txt")),
    ('U', include_str!("../library/letters/U.txt")),
    ('V', include_str!("../library/letters/V.txt")),
    ('W', include_str!("../library/letters/W.txt")),
    ('X', include_str!("../library/letters/X.txt")),
    ('Y', include_str!("../library/letters/Y.txt")),
    ('Z', include_str!("../library/letters/Z.txt")),
    ('0', include_str!("../library/numbers/0.txt")),
    ('1', include_str!("../library/numbers/1.txt")),
    ('2', include_str!("../library/numbers/2.txt")),
    ('3', include_str!("../library/numbers/3.txt")),
    ('4', include_str!("../library/numbers/4.txt")),
    ('5', include_str!("../library/numbers/5.txt")),
    ('6', include_str!("../library/numbers/6.txt")),
    ('7', include_str!("../library/numbers/7.txt")),
    ('8', include_str!("../library/numbers/8.txt")),
    ('9', include_str!("../library/numbers/9.txt")),
];

/// Letters folded onto their base letter (accents are dropped).
const FOLD_GROUPS: [(&str, char); 19] = [
    ("ÀÁÂÃÄÅĀĂĄ", 'A'),
    ("ÇĆĈĊČ", 'C'),
    ("ĎĐ", 'D'),
    ("ÈÉÊËĒĔĖĘĚ", 'E'),
    ("ĜĞĠĢ", 'G'),
    ("ĤĦ", 'H'),
    ("ÌÍÎÏĨĪĬĮİ", 'I'),
    ("Ĵ", 'J'),
    ("Ķ", 'K'),
    ("ĹĻĽĿŁ", 'L'),
    ("ÑŃŅŇ", 'N'),
    ("ÒÓÔÕÖØŌŎŐ", 'O'),
    ("ŔŖŘ", 'R'),
    ("ŚŜŞŠ", 'S'),
    ("ŢŤŦ", 'T'),
    ("ÙÚÛÜŨŪŬŮŰŲ", 'U'),
    ("Ŵ", 'W'),
    ("ÝŶŸ", 'Y'),
    ("ŹŻŽ", 'Z'),
];

struct Glyph {
    rows: Vec<String>,
    width: usize,
}

pub struct AsciiRenderer {
    glyphs: HashMap<char, Glyph>,
    height: usize,
    placeholder: Glyph,
    unicode_ok: bool,
    /// Library problems (unreadable or missing files).
    pub warnings: Vec<String>,
    /// Characters of the last `render` call that have no glyph.
    pub skipped: Vec<char>,
}

// ----------------------------------------------------------------- helpers

/// True unless the locale explicitly names a non-UTF-8 charset (e.g. `en_US.ISO-8859-1`).
pub fn locale_is_utf8(value: Option<&str>) -> bool {
    let v = match value {
        Some(v) if !v.is_empty() => v,
        _ => return true,
    };
    match v.split_once('.') {
        Some((_, rest)) => {
            let charset = rest.split('@').next().unwrap_or("").to_lowercase();
            charset == "utf-8" || charset == "utf8"
        }
        None => true,
    }
}

pub fn terminal_supports_unicode() -> bool {
    for key in ["LC_ALL", "LC_CTYPE", "LANG"] {
        if let Ok(v) = std::env::var(key) {
            if !v.is_empty() {
                return locale_is_utf8(Some(&v));
            }
        }
    }
    true
}

fn split_rows(text: &str) -> Vec<String> {
    let cleaned = text.replace('\t', "    ");
    let mut rows: Vec<String> = cleaned.lines().map(|l| l.to_string()).collect();
    while rows.last().map_or(false, |r| r.is_empty()) {
        rows.pop();
    }
    rows
}

fn pad_to(row: &str, width: usize) -> String {
    let n = row.chars().count();
    let mut s = row.to_string();
    if n < width {
        s.push_str(&" ".repeat(width - n));
    }
    s
}

fn make_placeholder(width: usize, height: usize) -> Glyph {
    let width = width.max(2);
    let mut rows = Vec::with_capacity(height);
    for i in 0..height {
        if i == 0 || i + 1 == height {
            rows.push("█".repeat(width));
        } else {
            rows.push(format!("█{}█", " ".repeat(width - 2)));
        }
    }
    Glyph { rows, width }
}

fn fold_upper(c: char) -> Option<char> {
    if c.is_ascii() {
        return Some(c);
    }
    for (set, base) in FOLD_GROUPS.iter() {
        if set.contains(c) {
            return Some(*base);
        }
    }
    None
}

/// Map an input character to library characters (empty when unsupported).
fn resolve(ch: char) -> Vec<char> {
    let mut out = Vec::new();
    for up in ch.to_uppercase() {
        match fold_upper(up) {
            Some(b) if SUPPORTED.contains(b) => out.push(b),
            _ => return Vec::new(),
        }
    }
    out
}

fn load_overrides(dir: &Path, raw: &mut HashMap<char, Vec<String>>, warnings: &mut Vec<String>) {
    for sub in ["letters", "numbers"] {
        let folder = dir.join(sub);
        let entries = match fs::read_dir(&folder) {
            Ok(e) => e,
            Err(_) => continue,
        };
        let mut paths: Vec<_> = entries.filter_map(|e| e.ok()).map(|e| e.path()).collect();
        paths.sort();
        for path in paths {
            let is_txt = path
                .extension()
                .and_then(|e| e.to_str())
                .map_or(false, |e| e.eq_ignore_ascii_case("txt"));
            if !is_txt {
                continue;
            }
            let stem = match path.file_stem().and_then(|s| s.to_str()) {
                Some(s) => s,
                None => continue,
            };
            let mut it = stem.chars();
            let ch = match (it.next(), it.next()) {
                (Some(c), None) => c.to_ascii_uppercase(),
                _ => continue,
            };
            if !SUPPORTED.contains(ch) {
                continue;
            }
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            match fs::read_to_string(&path) {
                Ok(text) => {
                    let rows = split_rows(&text);
                    if rows.is_empty() {
                        warnings.push(format!("Empty glyph file: {}", name));
                    } else {
                        raw.insert(ch, rows);
                    }
                }
                Err(e) => warnings.push(format!("Cannot read {}: {}", name, e)),
            }
        }
    }
}

// ---------------------------------------------------------------- renderer

impl AsciiRenderer {
    /// Built-in glyphs, optionally overridden by files in `override_dir`.
    pub fn new(override_dir: Option<&Path>, unicode_ok: bool) -> AsciiRenderer {
        let mut raw: HashMap<char, Vec<String>> = HashMap::new();
        let mut warnings: Vec<String> = Vec::new();
        for (ch, text) in EMBEDDED.iter() {
            let rows = split_rows(text);
            if rows.is_empty() {
                warnings.push(format!("Empty built-in glyph: {}", ch));
            } else {
                raw.insert(*ch, rows);
            }
        }
        if let Some(dir) = override_dir {
            load_overrides(dir, &mut raw, &mut warnings);
        }
        AsciiRenderer::build(raw, warnings, unicode_ok)
    }

    /// Normalise raw glyph rows (equal height, rectangular glyphs) and record problems.
    fn build(raw: HashMap<char, Vec<String>>, mut warnings: Vec<String>, unicode_ok: bool) -> AsciiRenderer {
        let height = raw.values().map(|r| r.len()).max().unwrap_or(DEFAULT_HEIGHT);
        let mut glyphs: HashMap<char, Glyph> = HashMap::new();
        let mut width_counts: HashMap<usize, usize> = HashMap::new();
        for (ch, rows) in raw {
            let width = rows.iter().map(|r| r.chars().count()).max().unwrap_or(0);
            let mut padded: Vec<String> = rows.iter().map(|r| pad_to(r, width)).collect();
            while padded.len() < height {
                padded.push(" ".repeat(width));
            }
            *width_counts.entry(width).or_insert(0) += 1;
            glyphs.insert(ch, Glyph { rows: padded, width });
        }

        let missing: Vec<String> = SUPPORTED
            .chars()
            .filter(|c| !glyphs.contains_key(c))
            .map(|c| c.to_string())
            .collect();
        if !missing.is_empty() {
            warnings.push(format!(
                "Missing ASCII files for: {} (placeholder boxes used)",
                missing.join(", ")
            ));
        }

        let common = width_counts
            .into_iter()
            .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))
            .map(|(w, _)| w)
            .unwrap_or(DEFAULT_WIDTH);

        AsciiRenderer {
            glyphs,
            height,
            placeholder: make_placeholder(common, height),
            unicode_ok,
            warnings,
            skipped: Vec::new(),
        }
    }

    fn glyph(&self, c: char) -> &Glyph {
        self.glyphs.get(&c).unwrap_or(&self.placeholder)
    }

    /// Width in columns of one character's glyph.
    pub fn glyph_width(&self, c: char) -> usize {
        self.glyph(c).width
    }

    /// Width of the widest glyph; the smallest usable banner width.
    pub fn min_width(&self) -> usize {
        let widest = self.glyphs.values().map(|g| g.width).max();
        widest.unwrap_or(self.placeholder.width)
    }

    fn word_width(&self, chars: &[char]) -> usize {
        chars.iter().map(|c| self.glyph(*c).width).sum()
    }

    fn split_word(&self, chars: &[char], max_width: usize) -> Vec<Vec<char>> {
        if self.word_width(chars) <= max_width {
            return vec![chars.to_vec()];
        }
        let mut chunks: Vec<Vec<char>> = Vec::new();
        let mut cur: Vec<char> = Vec::new();
        for &c in chars {
            if !cur.is_empty() {
                let mut trial = cur.clone();
                trial.push(c);
                if self.word_width(&trial) > max_width {
                    chunks.push(std::mem::take(&mut cur));
                }
            }
            cur.push(c);
        }
        if !cur.is_empty() {
            chunks.push(cur);
        }
        chunks
    }

    fn render_line(&self, words: &[Vec<char>]) -> Vec<String> {
        let sep = " ".repeat(SPACE);
        let mut rows = Vec::with_capacity(self.height);
        for r in 0..self.height {
            let mut row = String::new();
            for (wi, word) in words.iter().enumerate() {
                if wi > 0 {
                    row.push_str(&sep);
                }
                for c in word {
                    row.push_str(&self.glyph(*c).rows[r]);
                }
            }
            rows.push(row.trim_end().to_string());
        }
        rows
    }

    fn safe(&self, line: String) -> String {
        if self.unicode_ok {
            return line;
        }
        line.chars()
            .map(|c| {
                if c.is_ascii() {
                    c
                } else {
                    match c {
                        '█' | '▄' | '▀' => '#',
                        '═' => '=',
                        '║' => '|',
                        '╔' | '╗' | '╚' | '╝' => '+',
                        _ => '#',
                    }
                }
            })
            .collect()
    }

    /// Banner lines for `text`. Words that do not fit `max_width` wrap onto extra rows.
    pub fn render(&mut self, text: &str, max_width: Option<usize>) -> Vec<String> {
        self.skipped.clear();
        let mut words: Vec<Vec<char>> = Vec::new();
        for token in text.split_whitespace() {
            let mut chars: Vec<char> = Vec::new();
            for ch in token.chars() {
                let resolved = resolve(ch);
                if resolved.is_empty() {
                    if !self.skipped.contains(&ch) {
                        self.skipped.push(ch);
                    }
                } else {
                    chars.extend(resolved);
                }
            }
            if !chars.is_empty() {
                words.push(chars);
            }
        }
        if words.is_empty() {
            return Vec::new();
        }

        let limit = match max_width {
            Some(w) if w > 0 => w,
            _ => usize::MAX / 4,
        };
        let mut chunks: Vec<Vec<char>> = Vec::new();
        for w in &words {
            chunks.extend(self.split_word(w, limit));
        }

        let mut lines: Vec<Vec<Vec<char>>> = Vec::new();
        let mut cur: Vec<Vec<char>> = Vec::new();
        let mut cur_w = 0usize;
        for chunk in chunks {
            let w = self.word_width(&chunk);
            if !cur.is_empty() && cur_w + SPACE + w > limit {
                lines.push(std::mem::take(&mut cur));
                cur.push(chunk);
                cur_w = w;
            } else if !cur.is_empty() {
                cur_w += SPACE + w;
                cur.push(chunk);
            } else {
                cur.push(chunk);
                cur_w = w;
            }
        }
        if !cur.is_empty() {
            lines.push(cur);
        }

        let mut out: Vec<String> = Vec::new();
        for (i, line_words) in lines.iter().enumerate() {
            if i > 0 {
                out.push(String::new());
            }
            for row in self.render_line(line_words) {
                out.push(self.safe(row));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn renderer() -> AsciiRenderer {
        AsciiRenderer::new(None, true)
    }

    fn word_w(r: &AsciiRenderer, text: &str) -> usize {
        text.chars().map(|c| r.glyph_width(c)).sum()
    }

    fn max_len(lines: &[String]) -> usize {
        lines.iter().map(|l| l.chars().count()).max().unwrap_or(0)
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("roezfetchrs-ascii-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn library_complete() {
        let r = renderer();
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
        assert_eq!(r.height, 6);
        for ch in SUPPORTED.chars() {
            let g = r.glyphs.get(&ch).unwrap_or_else(|| panic!("missing glyph {}", ch));
            assert_eq!(g.rows.len(), 6, "{}", ch);
            for row in &g.rows {
                assert_eq!(row.chars().count(), g.width, "glyph {} has a ragged row", ch);
            }
        }
        assert_eq!(EMBEDDED.len(), 36);
    }

    #[test]
    fn single_character() {
        let mut r = renderer();
        let out = r.render("A", None);
        assert_eq!(out.len(), 6);
        assert_eq!(max_len(&out), r.glyph_width('A'));
        assert_eq!(out[0].trim(), "█████╗");
    }

    #[test]
    fn multiple_characters() {
        let mut r = renderer();
        let out = r.render("ROEZ", None);
        assert_eq!(out.len(), 6);
        assert_eq!(max_len(&out), word_w(&r, "ROEZ"));
        assert_eq!(out[0], "██████╗  ██████╗ ███████╗███████╗");
        assert_eq!(out[5], "╚═╝  ╚═╝ ╚═════╝ ╚══════╝╚══════╝");
    }

    #[test]
    fn lowercase_matches_uppercase() {
        let mut r = renderer();
        let up = r.render("ROEZ", None);
        assert_eq!(r.render("roez", None), up);
    }

    #[test]
    fn spaces_between_words() {
        let mut r = renderer();
        let out = r.render("AB CD", None);
        assert_eq!(max_len(&out), word_w(&r, "AB") + SPACE + word_w(&r, "CD"));
        let one = r.render("A B", None);
        assert_eq!(r.render("A   B", None), one);
        assert_eq!(r.render("  A B  ", None), one);
    }

    #[test]
    fn numbers() {
        let mut r = renderer();
        let out = r.render("2026", None);
        assert_eq!(out.len(), 6);
        assert_eq!(max_len(&out), word_w(&r, "2026"));
        for d in "0123456789".chars() {
            assert_eq!(r.render(&d.to_string(), None).len(), 6, "{}", d);
        }
    }

    #[test]
    fn unsupported_characters_skipped() {
        let mut r = renderer();
        let out = r.render("A-B!", None);
        assert_eq!(r.skipped, vec!['-', '!']);
        assert_eq!(out, r.render("AB", None));
        assert!(r.skipped.is_empty());
    }

    #[test]
    fn accents_folded() {
        let mut r = renderer();
        let e = r.render("E", None);
        assert_eq!(r.render("É", None), e);
        assert_eq!(r.render("é", None), e);
        let ss = r.render("SS", None);
        assert_eq!(r.render("ß", None), ss);
        assert!(r.skipped.is_empty());
    }

    #[test]
    fn empty_or_all_unsupported() {
        let mut r = renderer();
        assert!(r.render("", None).is_empty());
        assert!(r.render("   ", None).is_empty());
        assert!(r.render("---", None).is_empty());
        assert_eq!(r.skipped, vec!['-']);
    }

    #[test]
    fn wrapping() {
        let mut r = renderer();
        let out = r.render("ROEZ", Some(12));
        assert!(out.len() > 6);
        assert!(max_len(&out) <= 12);
        let wide = r.render("ROEZ 2026", Some(40));
        assert!(max_len(&wide) <= 40);
        assert!(wide.contains(&String::new()));
        let fits = r.render("ROEZ", Some(100));
        assert_eq!(fits.len(), 6);
    }

    #[test]
    fn min_width_is_widest_glyph() {
        let r = renderer();
        assert_eq!(r.min_width(), r.glyph_width('M'));
        assert_eq!(r.glyph_width('I'), 3);
    }

    #[test]
    fn missing_glyphs_use_placeholder() {
        let mut raw: HashMap<char, Vec<String>> = HashMap::new();
        for (ch, text) in EMBEDDED.iter() {
            if *ch != 'Q' {
                raw.insert(*ch, split_rows(text));
            }
        }
        let mut r = AsciiRenderer::build(raw, Vec::new(), true);
        assert!(r.warnings.iter().any(|w| w.contains('Q')), "{:?}", r.warnings);
        let out = r.render("AQ", None);
        assert_eq!(out.len(), 6);
        assert!(out[0].contains("████████"));
    }

    #[test]
    fn empty_library_still_renders() {
        let mut r = AsciiRenderer::build(HashMap::new(), Vec::new(), true);
        assert_eq!(r.warnings.len(), 1);
        assert_eq!(r.render("AB", None).len(), 6);
        assert_eq!(r.min_width(), 8);
    }

    #[test]
    fn override_files_replace_builtin_glyphs() {
        let dir = temp_dir("override");
        fs::create_dir_all(dir.join("letters")).unwrap();
        fs::write(dir.join("letters").join("A.txt"), "AB\nCD\n").unwrap();
        fs::write(dir.join("letters").join("readme.txt"), "ignored").unwrap();
        fs::write(dir.join("letters").join("b.TXT"), "").unwrap();
        let mut r = AsciiRenderer::new(Some(&dir), true);
        assert_eq!(r.glyph_width('A'), 2);
        let out = r.render("A", None);
        assert_eq!(out.len(), 6);
        assert_eq!(out[0], "AB");
        assert_eq!(out[1], "CD");
        assert_eq!(out[2], "");
        assert!(r.warnings.iter().any(|w| w.contains("Empty glyph file")), "{:?}", r.warnings);
        assert_eq!(r.glyph_width('B'), 8); // empty override ignored, built-in kept
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_override_dir_is_silent() {
        let r = AsciiRenderer::new(Some(Path::new("/definitely/not/here")), true);
        assert!(r.warnings.is_empty());
    }

    #[test]
    fn ascii_fallback_without_unicode() {
        let mut r = AsciiRenderer::new(None, false);
        let out = r.render("ROEZ 0Q", None);
        for line in &out {
            assert!(line.is_ascii(), "{:?}", line);
        }
        assert_eq!(out[0].chars().next(), Some('#'));
    }

    #[test]
    fn locale_detection() {
        assert!(locale_is_utf8(None));
        assert!(locale_is_utf8(Some("")));
        assert!(locale_is_utf8(Some("en_US.UTF-8")));
        assert!(locale_is_utf8(Some("en_US.utf8")));
        assert!(locale_is_utf8(Some("de_DE.UTF-8@euro")));
        assert!(locale_is_utf8(Some("C")));
        assert!(locale_is_utf8(Some("POSIX")));
        assert!(!locale_is_utf8(Some("en_US.ISO-8859-1")));
        assert!(!locale_is_utf8(Some("ja_JP.eucJP")));
    }
}
