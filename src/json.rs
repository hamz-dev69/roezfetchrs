//! Minimal JSON reader/writer (std only). Enough for the flat config file.

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Number(f64),
    Str(String),
    Array(Vec<Value>),
    Object(Vec<(String, Value)>),
}

impl Value {
    /// Short JSON-like text for warning messages.
    pub fn describe(&self) -> String {
        match self {
            Value::Null => "null".to_string(),
            Value::Bool(b) => b.to_string(),
            Value::Number(n) => n.to_string(),
            Value::Str(s) => quote(s),
            Value::Array(items) => {
                let parts: Vec<String> = items.iter().map(|v| v.describe()).collect();
                format!("[{}]", parts.join(", "))
            }
            Value::Object(_) => "{...}".to_string(),
        }
    }
}

/// JSON string literal (with surrounding quotes) for `s`.
pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Parse a complete JSON document.
pub fn parse(input: &str) -> Result<Value, String> {
    let mut p = Parser {
        chars: input.chars().collect(),
        pos: 0,
    };
    p.skip_ws();
    let v = p.value(0)?;
    p.skip_ws();
    if p.pos < p.chars.len() {
        return Err(p.err("unexpected trailing characters"));
    }
    Ok(v)
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
}

impl Parser {
    fn err(&self, msg: &str) -> String {
        let end = self.pos.min(self.chars.len());
        let line = self.chars[..end].iter().filter(|c| **c == '\n').count() + 1;
        format!("{} (line {})", msg, line)
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            if c.is_whitespace() {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn expect(&mut self, c: char) -> Result<(), String> {
        if self.peek() == Some(c) {
            self.pos += 1;
            Ok(())
        } else {
            Err(self.err(&format!("expected '{}'", c)))
        }
    }

    fn value(&mut self, depth: usize) -> Result<Value, String> {
        if depth > 32 {
            return Err(self.err("nesting too deep"));
        }
        match self.peek() {
            None => Err(self.err("unexpected end of input")),
            Some('{') => self.object(depth),
            Some('[') => self.array(depth),
            Some('"') => {
                let s = self.string()?;
                Ok(Value::Str(s))
            }
            Some('t') => self.literal("true", Value::Bool(true)),
            Some('f') => self.literal("false", Value::Bool(false)),
            Some('n') => self.literal("null", Value::Null),
            Some(c) if c == '-' || c.is_ascii_digit() => self.number(),
            Some(_) => Err(self.err("unexpected character")),
        }
    }

    fn literal(&mut self, word: &str, val: Value) -> Result<Value, String> {
        for expected in word.chars() {
            if self.peek() == Some(expected) {
                self.pos += 1;
            } else {
                return Err(self.err("invalid literal"));
            }
        }
        Ok(val)
    }

    fn number(&mut self) -> Result<Value, String> {
        let start = self.pos;
        while let Some(c) = self.peek() {
            if c.is_ascii_digit() || c == '-' || c == '+' || c == '.' || c == 'e' || c == 'E' {
                self.pos += 1;
            } else {
                break;
            }
        }
        let text: String = self.chars[start..self.pos].iter().collect();
        match text.parse::<f64>() {
            Ok(n) => Ok(Value::Number(n)),
            Err(_) => Err(self.err("invalid number")),
        }
    }

    fn hex4(&mut self) -> Result<u32, String> {
        let mut v = 0u32;
        for _ in 0..4 {
            let c = match self.peek() {
                Some(c) => c,
                None => return Err(self.err("short unicode escape")),
            };
            let d = match c.to_digit(16) {
                Some(d) => d,
                None => return Err(self.err("bad hex digit")),
            };
            v = v * 16 + d;
            self.pos += 1;
        }
        Ok(v)
    }

    fn string(&mut self) -> Result<String, String> {
        self.expect('"')?;
        let mut out = String::new();
        loop {
            let c = match self.peek() {
                Some(c) => c,
                None => return Err(self.err("unterminated string")),
            };
            self.pos += 1;
            if c == '"' {
                return Ok(out);
            }
            if c == '\\' {
                let e = match self.peek() {
                    Some(e) => e,
                    None => return Err(self.err("unterminated escape")),
                };
                self.pos += 1;
                match e {
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'b' => out.push('\u{0008}'),
                    'f' => out.push('\u{000C}'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'u' => {
                        let first = self.hex4()?;
                        let code = if (0xD800..0xDC00).contains(&first) {
                            if self.peek() == Some('\\') && self.chars.get(self.pos + 1) == Some(&'u') {
                                self.pos += 2;
                                let second = self.hex4()?;
                                if (0xDC00..0xE000).contains(&second) {
                                    0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00)
                                } else {
                                    return Err(self.err("invalid surrogate pair"));
                                }
                            } else {
                                return Err(self.err("invalid surrogate pair"));
                            }
                        } else {
                            first
                        };
                        match char::from_u32(code) {
                            Some(ch) => out.push(ch),
                            None => return Err(self.err("invalid unicode escape")),
                        }
                    }
                    _ => return Err(self.err("invalid escape")),
                }
            } else if (c as u32) < 0x20 {
                return Err(self.err("control character in string"));
            } else {
                out.push(c);
            }
        }
    }

    fn array(&mut self, depth: usize) -> Result<Value, String> {
        self.expect('[')?;
        let mut items: Vec<Value> = Vec::new();
        self.skip_ws();
        if self.peek() == Some(']') {
            self.pos += 1;
            return Ok(Value::Array(items));
        }
        loop {
            self.skip_ws();
            let v = self.value(depth + 1)?;
            items.push(v);
            self.skip_ws();
            match self.peek() {
                Some(',') => {
                    self.pos += 1;
                }
                Some(']') => {
                    self.pos += 1;
                    return Ok(Value::Array(items));
                }
                _ => return Err(self.err("expected ',' or ']'")),
            }
        }
    }

    fn object(&mut self, depth: usize) -> Result<Value, String> {
        self.expect('{')?;
        let mut members: Vec<(String, Value)> = Vec::new();
        self.skip_ws();
        if self.peek() == Some('}') {
            self.pos += 1;
            return Ok(Value::Object(members));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some('"') {
                return Err(self.err("expected string key"));
            }
            let key = self.string()?;
            self.skip_ws();
            self.expect(':')?;
            self.skip_ws();
            let val = self.value(depth + 1)?;
            members.push((key, val));
            self.skip_ws();
            match self.peek() {
                Some(',') => {
                    self.pos += 1;
                }
                Some('}') => {
                    self.pos += 1;
                    return Ok(Value::Object(members));
                }
                _ => return Err(self.err("expected ',' or '}'")),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_config_like_object() {
        let v = parse(r#"{"username": "ROEZ", "n": 5, "ok": true, "none": null, "list": ["a", "b"]}"#).unwrap();
        match v {
            Value::Object(m) => {
                assert_eq!(m.len(), 5);
                assert_eq!(m[0], ("username".to_string(), Value::Str("ROEZ".to_string())));
                assert_eq!(m[1].1, Value::Number(5.0));
                assert_eq!(m[2].1, Value::Bool(true));
                assert_eq!(m[3].1, Value::Null);
                assert_eq!(
                    m[4].1,
                    Value::Array(vec![Value::Str("a".to_string()), Value::Str("b".to_string())])
                );
            }
            _ => panic!("not an object"),
        }
    }

    #[test]
    fn parses_escapes_and_unicode() {
        let v = parse(r#""a\n\"b\" \u00e9 \ud83d\ude00 \\""#).unwrap();
        assert_eq!(v, Value::Str("a\n\"b\" é 😀 \\".to_string()));
    }

    #[test]
    fn parses_empty_containers() {
        assert_eq!(parse("{}").unwrap(), Value::Object(Vec::new()));
        assert_eq!(parse(" [ ] ").unwrap(), Value::Array(Vec::new()));
    }

    #[test]
    fn rejects_bad_input() {
        for bad in ["", "{", "{\"a\": }", "[1,]", "{} x", "{\"a\" 1}", "\"abc", "tru", "[1 2]", "{'a': 1}"] {
            assert!(parse(bad).is_err(), "should reject {:?}", bad);
        }
    }

    #[test]
    fn error_reports_line() {
        let e = parse("{\n\"a\": ?\n}").unwrap_err();
        assert!(e.contains("line 2"), "{}", e);
    }

    #[test]
    fn quote_escapes() {
        assert_eq!(quote("a\"b\\c\n"), r#""a\"b\\c\n""#);
        assert_eq!(quote("é"), "\"é\"");
        assert_eq!(quote("\u{1}"), "\"\\u0001\"");
    }

    #[test]
    fn quote_roundtrip() {
        let s = "he said \"hi\"\t\\ {username} ╗";
        assert_eq!(parse(&quote(s)).unwrap(), Value::Str(s.to_string()));
    }

    #[test]
    fn describe_values() {
        assert_eq!(Value::Str("x".to_string()).describe(), "\"x\"");
        assert_eq!(Value::Number(5.0).describe(), "5");
        assert_eq!(Value::Bool(false).describe(), "false");
        assert_eq!(
            Value::Array(vec![Value::Str("a".to_string()), Value::Null]).describe(),
            "[\"a\", null]"
        );
    }
}
