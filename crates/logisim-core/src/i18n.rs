//! Port of `LocaleManager` string lookup (English only for now) and `java.util.Properties`.
//!
//! `get` returns the key itself when it is missing (Java: `MissingResourceException` -> key).

use std::collections::HashMap;
use std::sync::OnceLock;

include!(concat!(env!("OUT_DIR"), "/embedded_strings.rs"));

/// Parses the `java.util.Properties` text format (UTF-8 like Java 9+ resource bundles).
pub fn parse_properties(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let mut lines = text.lines();
    while let Some(raw) = lines.next() {
        let mut line = raw.trim_start().to_string();
        if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
            continue;
        }
        // Continuation lines: an odd number of trailing backslashes.
        while line.chars().rev().take_while(|&c| c == '\\').count() % 2 == 1 {
            line.pop();
            match lines.next() {
                Some(next) => line.push_str(next.trim_start()),
                None => break,
            }
        }
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0;
        let mut key = String::new();
        while i < chars.len() {
            let c = chars[i];
            if c == '\\' && i + 1 < chars.len() {
                key.push(unescape_char(&chars, &mut i));
                continue;
            }
            if c == '=' || c == ':' || c == ' ' || c == '\t' || c == '\x0c' {
                break;
            }
            key.push(c);
            i += 1;
        }
        // Skip whitespace, at most one '=' or ':', then whitespace.
        while i < chars.len() && matches!(chars[i], ' ' | '\t' | '\x0c') {
            i += 1;
        }
        if i < chars.len() && matches!(chars[i], '=' | ':') {
            i += 1;
        }
        while i < chars.len() && matches!(chars[i], ' ' | '\t' | '\x0c') {
            i += 1;
        }
        let mut value = String::new();
        while i < chars.len() {
            if chars[i] == '\\' && i + 1 < chars.len() {
                value.push(unescape_char(&chars, &mut i));
            } else {
                value.push(chars[i]);
                i += 1;
            }
        }
        map.insert(key, value);
    }
    map
}

fn unescape_char(chars: &[char], i: &mut usize) -> char {
    // chars[*i] == '\\'
    *i += 1;
    let c = chars[*i];
    *i += 1;
    match c {
        'n' => '\n',
        't' => '\t',
        'r' => '\r',
        'f' => '\x0c',
        'u' => {
            let hex: String = chars[*i..(*i + 4).min(chars.len())].iter().collect();
            *i += hex.len();
            u32::from_str_radix(&hex, 16)
                .ok()
                .and_then(char::from_u32)
                .unwrap_or('\u{fffd}')
        }
        other => other,
    }
}

fn tables() -> &'static HashMap<&'static str, HashMap<String, String>> {
    static T: OnceLock<HashMap<&'static str, HashMap<String, String>>> = OnceLock::new();
    T.get_or_init(|| {
        EMBEDDED
            .iter()
            .map(|(d, t)| (*d, parse_properties(t)))
            .collect()
    })
}

/// A string table for one resource domain, e.g. `"gui/gui"` (Java: `StringUtil.constructor("gui")`).
#[derive(Clone, Copy)]
pub struct Strings {
    domain: &'static str,
}

impl Strings {
    pub const fn new(domain: &'static str) -> Self {
        Strings { domain }
    }

    /// `S.get(key)`: the key itself when missing.
    pub fn get(&self, key: &str) -> String {
        tables()
            .get(self.domain)
            .and_then(|t| t.get(key))
            .cloned()
            .unwrap_or_else(|| key.to_string())
    }

    /// `S.get(key, args...)`: `String.format` with `%s`/`%d`/`%%` substitution.
    pub fn fmt(&self, key: &str, args: &[&dyn std::fmt::Display]) -> String {
        java_format(&self.get(key), args)
    }
}

/// Minimal `String.format`: supports `%s`, `%d`, `%n`, `%%` and numbered `%1$s` forms.
pub fn java_format(fmt: &str, args: &[&dyn std::fmt::Display]) -> String {
    let mut out = String::new();
    let mut next = 0;
    let mut it = fmt.chars().peekable();
    while let Some(c) = it.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let mut spec = String::new();
        while let Some(&n) = it.peek() {
            spec.push(n);
            it.next();
            if n.is_ascii_alphabetic() || n == '%' {
                break;
            }
        }
        match spec.chars().last() {
            Some('%') => out.push('%'),
            Some('n') => out.push('\n'),
            Some(_) => {
                let idx = match spec.split_once('$') {
                    Some((n, _)) => n.parse::<usize>().ok().map(|n| n - 1),
                    None => {
                        next += 1;
                        Some(next - 1)
                    }
                };
                if let Some(a) = idx.and_then(|i| args.get(i)) {
                    out.push_str(&a.to_string());
                }
            }
            None => out.push('%'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn properties_basics() {
        let m = parse_properties("# c\na = b c\nk:v\nlong = x \\\n   y\nu = \\u00e9\\n!\n");
        assert_eq!(m["a"], "b c");
        assert_eq!(m["k"], "v");
        assert_eq!(m["long"], "x y");
        assert_eq!(m["u"], "é\n!");
    }

    #[test]
    fn menu_strings_exist() {
        let s = Strings::new("gui/gui");
        assert_eq!(s.get("fileMenu"), "File");
        assert_eq!(s.get("noSuchKey"), "noSuchKey");
    }
}
