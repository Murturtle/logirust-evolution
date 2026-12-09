//! Port of `gui.hex.HexFile` (the readers and writers of memory image files) and
//! `util.OutputStreamEscaper`: "v2.0 raw", "v3.0 hex words/bytes plain/addressed
//! [big/little-endian]", Binary and ASCII-with-escapes images.
//!
//! NOTE: Java asks the user what to do about warnings (`HexFormatDialog`); the port returns the
//! warnings with the decoded memory and lets the caller decide.

use crate::java;
use crate::std::memcontents::MemContents;
use std::collections::HashMap;

pub const AUTO_FORMAT: &str = "Any data file (auto-detects format)";

/// `HexFile.formatDescriptions`
pub const FORMAT_DESCRIPTIONS: [&str; 11] = [
    "v3.0 hex words addressed",
    "v3.0 hex words plain",
    "v3.0 hex bytes addressed big-endian",
    "v3.0 hex bytes addressed little-endian",
    "v3.0 hex bytes plain big-endian",
    "v3.0 hex bytes plain little-endian",
    "v2.0 raw (run-length-endcoded hex words)",
    "Binary data big-endian",
    "Binary data little-endian",
    "ASCII bytes, with escapes, big-endian",
    "ASCII bytes, with escapes, little-endian",
];

/// `HexFile.headerForFormat`
pub fn header_for_format(desc: &str) -> String {
    if desc.starts_with("Binary") || desc.starts_with("ASCII") {
        String::new()
    } else if desc.starts_with("v2.0 raw") {
        "v2.0 raw\n".to_string()
    } else {
        format!("{desc}\n")
    }
}

// ---- OutputStreamEscaper ----

const ESCAPES: [&str; 12] = [
    "\\0", "\\a", "\\b", "\\t", "\\n", "\\v", "\\f", "\\r", "\\\"", "\\'", "\\?", "\\\\",
];

fn int2hex(n: u32) -> char {
    if n <= 9 {
        (b'0' + n as u8) as char
    } else {
        (b'A' + (n - 10) as u8) as char
    }
}

/// `OutputStreamEscaper.escapeCode`
fn escape_code(b: u32) -> String {
    match b {
        0x00 => ESCAPES[0].into(),
        0x07 => ESCAPES[1].into(),
        0x08 => ESCAPES[2].into(),
        0x09 => ESCAPES[3].into(),
        0x0a => ESCAPES[4].into(),
        0x0b => ESCAPES[5].into(),
        0x0c => ESCAPES[6].into(),
        0x0d => ESCAPES[7].into(),
        0x22 => ESCAPES[8].into(),
        0x27 => ESCAPES[9].into(),
        0x3f => ESCAPES[10].into(),
        0x5c => ESCAPES[11].into(),
        _ => format!("\\x{}{}", int2hex((b >> 4) & 0xf), int2hex(b & 0xf)),
    }
}

/// `OutputStreamEscaper.escape(char)`
pub fn escape_char(b: char) -> String {
    let c = b as u32;
    if (0x20..=0x7E).contains(&c) && b != '\\' {
        b.to_string()
    } else {
        escape_code(c)
    }
}

/// `OutputStreamEscaper.escape(String)`
pub fn escape_str(w: &str) -> String {
    w.chars().map(escape_char).collect()
}

struct Escaper {
    out: String,
    preserve_whitespace: bool,
    text_width: usize,
    col: usize,
    last_char: char,
}

impl Escaper {
    fn new(preserve_whitespace: bool, text_width: usize) -> Escaper {
        Escaper {
            out: String::new(),
            preserve_whitespace,
            text_width,
            col: 0,
            last_char: '\0',
        }
    }

    fn linebreak_char(&mut self, b: char) -> char {
        if b == '\r' || b == '\n' {
            self.col = 0;
        } else {
            self.col += 1;
            if self.col > self.text_width {
                self.out.push('\n');
                self.col = 1;
            }
        }
        self.last_char = b;
        b
    }

    fn linebreak_str(&mut self, esc: String) -> String {
        let n = esc.chars().count();
        if self.col + n > self.text_width {
            self.out.push('\n');
            self.col = 0;
        }
        self.col += n;
        self.last_char = '\0';
        esc
    }

    #[allow(clippy::if_same_then_else)] // mirrors the Java branches
    fn write(&mut self, b: u8) {
        let c = u32::from(b);
        if (0x20..=0x7E).contains(&c) && b != b'\\' {
            let ch = if self.text_width > 0 {
                self.linebreak_char(b as char)
            } else {
                b as char
            };
            self.out.push(ch);
        } else if self.preserve_whitespace && (b == b'\n' || b == b'\r' || b == b'\t') {
            let ch = if self.text_width > 0 {
                self.linebreak_char(b as char)
            } else {
                b as char
            };
            self.out.push(ch);
        } else {
            let s = escape_code(c);
            let s = if self.text_width > 0 {
                self.linebreak_str(s)
            } else {
                s
            };
            self.out.push_str(&s);
        }
    }

    fn finish(mut self) -> String {
        if self.text_width > 0 && self.last_char != '\n' {
            self.out.push('\n');
        }
        self.out
    }
}

// ---- FormatOptions ----

#[derive(Clone, Debug, Default)]
pub struct FormatOptions {
    tags: HashMap<String, String>,
}

impl FormatOptions {
    /// `new FormatOptions(desc)`
    pub fn from_desc(desc: &str) -> Result<FormatOptions, String> {
        let mut f = FormatOptions::default();
        f.parse_format(desc)?;
        Ok(f)
    }

    pub fn parse_format(&mut self, desc: &str) -> Result<(), String> {
        self.tags.clear();
        let mut put = |k: &str, v: &str| {
            self.tags.insert(k.to_string(), v.to_string());
        };
        if desc.starts_with("Binary") {
            let le = desc.ends_with("little-endian");
            put("version", "v3.0");
            put("radix", "binary");
            put("endian", if le { "little-endian" } else { "big-endian" });
            put("size", "bytes");
            put("style", "plain");
        } else if desc.starts_with("ASCII") {
            let le = desc.ends_with("little-endian");
            put("version", "v3.0");
            put("radix", "ascii");
            put("endian", if le { "little-endian" } else { "big-endian" });
            put("size", "bytes");
            put("style", "plain");
        } else if desc.starts_with("v2.0 raw") {
            put("version", "v2.0");
            put("radix", "raw");
            put("size", "words");
            put("style", "rle");
        } else if let Some(msg) = self.parse_header(desc) {
            return Err(format!("{msg}: {desc}"));
        }
        Ok(())
    }

    /// `parseHeader`: `None` when the header is fine, else the first problem.
    pub fn parse_header(&mut self, hdr: &str) -> Option<String> {
        self.tags.clear();
        let t: Vec<&str> = hdr
            .split(|c: char| c.is_whitespace())
            .filter(|s| !s.is_empty())
            .collect();
        if t.is_empty() {
            return Some(
                "File does not contain any header, and appears to contain only whitespace."
                    .to_string(),
            );
        }
        if !t[0].eq_ignore_ascii_case("v2.0") && !t[0].eq_ignore_ascii_case("v3.0") {
            return Some("Hex file header not recognized".to_string());
        }
        self.tags.insert("version".into(), t[0].to_string());
        let mut err: Option<String> = None;
        for tag in &t[1..] {
            let key = match tag.to_lowercase().as_str() {
                "hex" | "raw" => Some("radix"),
                "bytes" | "words" => Some("size"),
                "plain" | "addressed" => Some("style"),
                "little-endian" | "big-endian" => Some("endian"),
                _ => None,
            };
            match key {
                None => {
                    err = err.or_else(|| Some(format!("File header tag '{tag}' not recognized.")))
                }
                Some(k) => {
                    if let Some(cur) = self.tags.get(k).cloned() {
                        if cur.eq_ignore_ascii_case(tag) {
                            err = err.or_else(|| {
                                Some(format!("File header tag '{tag}' appears more than once."))
                            });
                        } else {
                            err = err.or_else(|| {
                                Some(format!("File header tag '{tag}' conflicts with '{cur}'."))
                            });
                        }
                    } else {
                        self.tags.insert(k.to_string(), tag.to_string());
                    }
                }
            }
        }
        err
    }

    fn tagged(&self, key: &str, val: &str) -> bool {
        self.tags
            .get(key)
            .is_some_and(|v| v.eq_ignore_ascii_case(val))
    }

    fn tagged_or_unset(&self, key: &str, val: &str) -> bool {
        self.tags
            .get(key)
            .is_none_or(|v| v.eq_ignore_ascii_case(val))
    }

    fn big_endian(&self) -> bool {
        self.tagged_or_unset("endian", "big-endian")
    }

    fn endian(&self) -> &'static str {
        if self.big_endian() {
            "big-endian"
        } else {
            "little-endian"
        }
    }

    /// `headerToString`
    pub fn header_to_string(&self) -> String {
        if self.tagged("radix", "raw") {
            "v2.0 raw".to_string()
        } else if self.tagged_or_unset("radix", "binary") {
            format!("v3.0 binary {}", self.endian())
        } else if self.tagged("radix", "ascii") {
            format!("v3.0 ascii {}", self.endian())
        } else if self.tagged("size", "words") {
            format!(
                "v3.0 hex words{}",
                self.tags
                    .get("style")
                    .map(|s| format!(" {s}"))
                    .unwrap_or_default()
            )
        } else {
            format!(
                "v3.0 hex bytes{} {}",
                self.tags
                    .get("style")
                    .map(|s| format!(" {s}"))
                    .unwrap_or_default(),
                self.endian()
            )
        }
    }
}

// ---- HexReader ----

/// The result of decoding an image.
#[derive(Debug)]
pub struct Decoded {
    pub mem: MemContents,
    /// `warn(...)` messages, one per line (empty when the decoding was clean)
    pub warnings: String,
    pub num_warnings: i32,
    /// the format that was used (`headerToString`)
    pub format: String,
    /// `memMaxAddr + 1`
    pub num_words: i64,
}

fn hex2int(c: char) -> Option<i64> {
    c.to_digit(16).map(i64::from)
}

fn hex2ulong(s: &str) -> Option<i64> {
    let mut val: i64 = 0;
    for c in s.chars() {
        val = val.wrapping_shl(4).wrapping_add(hex2int(c)?);
    }
    Some(val)
}

fn parse_unsigned_hex(s: &str) -> Option<i64> {
    // Long.parseUnsignedLong(s, 16) then Long.parseLong(s, 16)
    if s.is_empty() {
        return None;
    }
    let s2 = s.strip_prefix('+').unwrap_or(s);
    if let Ok(v) = u64::from_str_radix(s2, 16) {
        return Some(v as i64);
    }
    java_parse_long_radix(s, 16)
}

fn java_parse_long_radix(s: &str, radix: u32) -> Option<i64> {
    i64::from_str_radix(s, radix).ok()
}

struct Reader<'a> {
    opts: FormatOptions,
    raw: &'a [u8],
    /// `BufferedLineReader` over the text: lines split at \n, \r or \r\n
    lines: Vec<String>,
    next_line: usize,
    /// byte position of the raw reader (`readBytes`)
    byte_pos: usize,
    dst: MemContents,
    decoded_word_count: i32,
    warnings: String,
    num_warnings: i32,
    bytes: Vec<u8>,
    mem_addr: i64,
    mem_max_addr: i64,
    mem_addr_frac: i64,
    mem_end: i64,
    mem_width: i32,
    big_endian: bool,
    cur_line_no: i32,
    cur_line: Option<String>,
    cur_words: Option<Vec<String>>,
    cur_word_idx: usize,
    skip_double_spaces: bool,
    rle_count: i64,
    rle_value: i64,
    data: Vec<i64>,
}

fn split_lines(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut lines = Vec::new();
    let mut cur = String::new();
    let mut i = 0;
    let mut pending = false;
    while i < chars.len() {
        let c = chars[i];
        i += 1;
        if c == '\n' || c == '\r' {
            lines.push(std::mem::take(&mut cur));
            pending = false;
            if c == '\r' && i < chars.len() && chars[i] == '\n' {
                i += 1;
            }
        } else {
            cur.push(c);
            pending = true;
        }
    }
    if pending {
        lines.push(cur);
    }
    lines
}

impl<'a> Reader<'a> {
    fn new(raw: &'a [u8], addr_bits: i32, width: i32) -> Reader<'a> {
        let text = String::from_utf8_lossy(raw).to_string();
        let mut dst = MemContents::create(addr_bits, width);
        dst.clear();
        Reader {
            opts: FormatOptions::default(),
            raw,
            lines: split_lines(&text),
            next_line: 0,
            byte_pos: 0,
            mem_end: dst.last_offset(),
            mem_width: dst.width(),
            dst,
            decoded_word_count: 0,
            warnings: String::new(),
            num_warnings: 0,
            bytes: Vec::new(),
            mem_addr: 0,
            mem_max_addr: 0,
            mem_addr_frac: 0,
            big_endian: true,
            cur_line_no: 0,
            cur_line: None,
            cur_words: None,
            cur_word_idx: 0,
            skip_double_spaces: false,
            rle_count: 0,
            rle_value: 0,
            data: vec![0; 4096],
        }
    }

    fn warn(&mut self, msg: String) {
        if self.num_warnings > 0 {
            self.warnings.push('\n');
        }
        if self.cur_line_no > 0 {
            self.warnings
                .push_str(&format!("Line {}: ", self.cur_line_no));
        }
        self.warnings.push_str(&msg);
        self.num_warnings += 1;
    }

    fn reset(&mut self) {
        self.next_line = 0;
        self.byte_pos = 0;
        self.dst.clear();
        self.cur_line_no = 0;
        self.decoded_word_count = 0;
        self.warnings.clear();
        self.num_warnings = 0;
        self.cur_line = None;
        self.cur_words = None;
        self.cur_word_idx = 0;
        self.skip_double_spaces = false;
        self.bytes.clear();
        self.mem_addr = 0;
        self.mem_addr_frac = 0;
        self.mem_max_addr = 0;
        self.mem_end = self.dst.last_offset();
        self.mem_width = self.dst.width();
        self.big_endian = self.opts.big_endian();
    }

    fn read_line(&mut self) -> Option<String> {
        let l = self.lines.get(self.next_line).cloned();
        if l.is_some() {
            self.next_line += 1;
        }
        l
    }

    fn find_nonempty_line(&mut self, skip_header: bool) {
        let mut skip_header = skip_header;
        self.cur_line = None;
        self.cur_words = None;
        self.cur_word_idx = 0;
        while let Some(mut line) = self.read_line() {
            self.cur_line_no += 1;
            if let Some(index) = line.find('#') {
                line.truncate(index);
            }
            if skip_header {
                line = java::trim(&line).to_string();
                if line.is_empty() {
                    continue;
                }
                skip_header = false;
                if line.starts_with('v') {
                    continue;
                }
            }
            if self.skip_double_spaces {
                if let Some(idx) = line.find("  ") {
                    line.truncate(idx);
                }
            }
            let line = java::trim(&line).to_string();
            if line.is_empty() {
                continue;
            }
            let t: Vec<String> = line
                .split(|c: char| c.is_whitespace())
                .filter(|s| !s.is_empty())
                .map(String::from)
                .collect();
            if !t.is_empty() {
                self.cur_line = Some(line);
                self.cur_words = Some(t);
                return;
            }
        }
    }

    fn has_next_word(&mut self) -> bool {
        let need = match &self.cur_words {
            None => true,
            Some(w) => self.cur_word_idx >= w.len(),
        };
        if need {
            self.find_nonempty_line(false);
        }
        self.cur_words.is_some()
    }

    fn next_word(&mut self) -> Option<String> {
        if self.has_next_word() {
            let w = self.cur_words.as_ref().unwrap()[self.cur_word_idx].clone();
            self.cur_word_idx += 1;
            Some(w)
        } else {
            None
        }
    }

    // ---- v2.0 raw ----

    fn subarray(&self, n: usize) -> Vec<i64> {
        if n >= self.data.len() {
            self.data.clone()
        } else {
            self.data[..n].to_vec()
        }
    }

    fn decode_raw(&mut self) {
        self.rle_count = 0;
        self.rle_value = 0;
        let mut offs: i64 = 0;
        self.find_nonempty_line(true);
        while self.rle_count > 0 || self.has_next_word() {
            let v = self.rle_next_vals();
            let end = offs + v.len() as i64 - 1;
            if end > self.mem_max_addr {
                self.mem_max_addr = end;
            }
            if end > self.mem_end {
                if offs <= self.mem_end {
                    let n = (self.mem_end - offs + 1) as usize;
                    let sub = self.subarray(n);
                    self.dst.set_range(offs, &sub);
                }
            } else {
                self.dst.set_range(offs, &v);
            }
            offs += v.len() as i64;
            self.decoded_word_count += v.len() as i32;
        }
    }

    fn rle_next_vals(&mut self) -> Vec<i64> {
        let len = self.data.len() as i64;
        let mut pos: i64 = 0;
        if self.rle_count > 0 {
            let n = (len - pos).min(self.rle_count);
            if n == 1 {
                self.data[pos as usize] = self.rle_value as i32 as i64;
                pos += 1;
                self.rle_count -= 1;
            } else {
                for k in 0..n {
                    self.data[(pos + k) as usize] = self.rle_value;
                }
                pos += n;
                self.rle_count -= n;
            }
        }
        if pos >= len {
            return self.data.clone();
        }
        while let Some(word) = self.next_word() {
            let star = word.find('*');
            if star == Some(0) {
                self.warn(format!(
                    "Run-length encoded token \"{word}\" missing count, use \"count*data\" instead."
                ));
                continue;
            } else if star == Some(word.len() - 1) {
                self.warn(format!(
                    "Run-length encoded token \"{word}\" missing hex data, use \"count*data\" instead."
                ));
                continue;
            }
            let hex_word = match star {
                None => word.as_str(),
                Some(s) => &word[s + 1..],
            };
            match parse_unsigned_hex(hex_word) {
                Some(v) => self.rle_value = v,
                None => {
                    self.warn(format!("\"{hex_word}\" is not valid hex data."));
                    continue;
                }
            }
            match star {
                None => self.rle_count = 1,
                Some(s) => match word[..s].parse::<u64>() {
                    Ok(c) => self.rle_count = c as i64,
                    Err(_) => {
                        self.warn(format!(
                            "\"{}\" is not valid (base-10 decimal) count.",
                            &word[..s]
                        ));
                        continue;
                    }
                },
            }
            let n = (len - pos).min(self.rle_count);
            for k in 0..n {
                self.data[(pos + k) as usize] = self.rle_value;
            }
            pos += n;
            self.rle_count -= n;
            if pos >= len {
                return self.data.clone();
            }
        }
        self.data[..pos as usize].to_vec()
    }

    // ---- shared by the v3.0 / binary / ascii styles ----

    fn get(&self, addr: i64) -> i64 {
        if addr > self.mem_end {
            0
        } else {
            self.dst.get(addr)
        }
    }

    fn big_integer(&self, addr: i64) -> u128 {
        self.get(addr) as u64 as u128
    }

    fn set(&mut self, addr: i64, val: i64) {
        self.decoded_word_count += 1;
        if addr > self.mem_max_addr {
            self.mem_max_addr = addr;
        }
        if addr <= self.mem_end {
            self.dst.set(addr, val);
        }
    }

    /// `deliver()`: the buffered bytes go into memory; `false` = stop decoding.
    fn deliver(&mut self) -> bool {
        let width = self.mem_width as u32;
        let frac = self.mem_addr_frac as u32;
        let bytes = std::mem::take(&mut self.bytes);
        if self.big_endian {
            let mut val: u128 = self
                .big_integer(self.mem_addr)
                .checked_shr(width - frac)
                .unwrap_or(0);
            let mut nbits = frac;
            for b in &bytes {
                val = (val << 8) | u128::from(*b);
                nbits += 8;
                while nbits >= width {
                    let a = self.mem_addr;
                    self.mem_addr += 1;
                    self.set(a, (val >> (nbits - width)) as u64 as i64);
                    nbits -= width;
                }
            }
            if nbits > 0 {
                let a = self.mem_addr;
                let cur = self.dst.get(a);
                self.set(a, cur | ((val << (width - nbits)) as u64 as i64));
                self.mem_addr_frac = i64::from(nbits);
                self.decoded_word_count -= 1;
            } else {
                self.mem_addr_frac = 0;
            }
        } else {
            let mut val: u128 = self.big_integer(self.mem_addr);
            let mut nbits = frac;
            for b in &bytes {
                val |= u128::from(*b) << nbits;
                nbits += 8;
                while nbits >= width {
                    let a = self.mem_addr;
                    self.mem_addr += 1;
                    self.set(a, val as u64 as i64);
                    nbits -= width;
                    val >>= width;
                }
            }
            if nbits > 0 {
                let a = self.mem_addr;
                let cur = self.get(a);
                self.set(a, cur | (val as u64 as i64));
                self.mem_addr_frac = i64::from(nbits);
                self.decoded_word_count -= 1;
            } else {
                self.mem_addr_frac = 0;
            }
        }
        if self.mem_addr > self.mem_end + 100 {
            self.warn("Halting decoding early, since plenty of words have been decoded.".into());
            return false;
        }
        true
    }

    fn decode(&mut self) {
        self.reset();
        if self.opts.tagged_or_unset("radix", "binary") {
            self.decode_binary();
        } else if self.opts.tagged("radix", "ascii") {
            self.decode_escaped_ascii();
        } else if self.opts.tagged("radix", "raw") {
            self.decode_raw();
        } else if self.opts.tagged("style", "plain") {
            self.decode_hex_plain();
        } else if self.opts.tagged("style", "addressed") {
            self.decode_hex_addressed();
        } else {
            self.decode_hex_auto();
        }
    }

    fn decode_hex_auto(&mut self) {
        self.find_nonempty_line(true);
        match &self.cur_line {
            None => {}
            Some(l) if l.contains(':') => {
                self.reset();
                self.decode_hex_addressed();
            }
            Some(_) => {
                self.reset();
                self.decode_hex_plain();
            }
        }
    }

    fn decode_hex_plain(&mut self) {
        if self.opts.tagged("size", "words") {
            self.decode_hex_plain_words();
        } else {
            self.decode_hex_plain_bytes();
        }
    }

    fn decode_hex_plain_bytes(&mut self) {
        self.bytes.clear();
        self.find_nonempty_line(true);
        let mut left = true;
        while let Some(word) = self.next_word() {
            let chars: Vec<char> = word.chars().collect();
            let n = chars.len();
            let mut i = 0;
            if n >= 2 && chars[0] == '0' && (chars[1] == 'x' || chars[1] == 'X') {
                i += 2;
            }
            while i < n {
                let c = chars[i];
                i += 1;
                let Some(d) = hex2int(c) else {
                    self.warn(format!(
                        "Character '{}' is not a hex digit.",
                        escape_char(c)
                    ));
                    continue;
                };
                if left {
                    self.bytes.push((d << 4) as u8);
                } else {
                    let l = self.bytes.len() - 1;
                    self.bytes[l] |= d as u8;
                }
                left = !left;
                if left && self.bytes.len() >= 4096 && !self.deliver() {
                    return;
                }
            }
        }
        if !left {
            self.warn("Odd number of hex digits found in file.".into());
        }
        if !self.bytes.is_empty() {
            self.deliver();
        }
    }

    fn decode_hex_plain_words(&mut self) {
        let mut offs: i64 = 0;
        self.find_nonempty_line(true);
        while let Some(word) = self.next_word() {
            let chars: Vec<char> = word.chars().collect();
            let n = chars.len();
            let mut i = 0;
            if n >= 2 && chars[0] == '0' && (chars[1] == 'x' || chars[1] == 'X') {
                i += 2;
            }
            let mut v: i64 = 0;
            while i < n {
                let c = chars[i];
                i += 1;
                let Some(d) = hex2int(c) else {
                    self.warn(format!(
                        "Character '{}' is not a hex digit.",
                        escape_char(c)
                    ));
                    continue;
                };
                v = (v << 4) | d;
            }
            self.set(offs, v);
            offs += 1;
        }
    }

    fn decode_hex_addressed(&mut self) {
        if self.opts.tagged("size", "words") {
            self.decode_hex_addressed_words();
        } else {
            self.decode_hex_addressed_bytes();
        }
    }

    fn split_addr(w0: &str) -> (String, bool) {
        let mut addr = w0.to_string();
        let found_colon = addr.ends_with(':');
        let strip_ox = addr.starts_with("0x") || addr.starts_with("0X");
        if found_colon {
            let start = if strip_ox { 2 } else { 0 };
            addr = addr[start..addr.len() - 1].to_string();
        } else if strip_ox {
            addr = addr[2..].to_string();
        }
        (addr, found_colon)
    }

    fn decode_hex_addressed_bytes(&mut self) {
        // byte addressed style: 0000: 00 00 00 00  [ascii] # comments
        self.skip_double_spaces = true;
        self.find_nonempty_line(true);
        while let Some(words) = self.cur_words.clone() {
            let (addr, found_colon) = Self::split_addr(&words[0]);
            self.bytes.clear();
            match hex2ulong(&addr) {
                Some(boffs) => {
                    if !self.deliver() {
                        return;
                    }
                    self.mem_addr = (boffs.wrapping_mul(8)) / i64::from(self.mem_width);
                    self.mem_addr_frac = (boffs.wrapping_mul(8)) % i64::from(self.mem_width);
                }
                None => {
                    self.warn(format!("\"{addr}\" is not a valid hex address."));
                }
            }
            let mut i = 1;
            let n = words.len();
            if !found_colon && n >= 2 && words[1] == ":" {
                i += 1;
            }
            while i < n {
                let chars: Vec<char> = words[i].chars().collect();
                let mut left = true;
                let mut j = 0;
                let m = chars.len();
                if words[i].starts_with("0x") || words[i].starts_with("0X") {
                    j = 2;
                }
                while j < m {
                    let c = chars[j];
                    j += 1;
                    let Some(d) = hex2int(c) else {
                        // QUIRK (kept): the warning reports `word.charAt(i)` (the word index)
                        let w: Vec<char> = words[i].chars().collect();
                        let shown = w.get(i).copied().unwrap_or(c);
                        self.warn(format!(
                            "Character '{}' is not a hex digit.",
                            escape_char(shown)
                        ));
                        continue;
                    };
                    if left {
                        self.bytes.push((d << 4) as u8);
                    } else {
                        let l = self.bytes.len() - 1;
                        self.bytes[l] |= d as u8;
                    }
                    left = !left;
                    if left && self.bytes.len() >= 4096 && !self.deliver() {
                        return;
                    }
                }
                if !left {
                    self.warn("Odd number of hex digits found in line.".into());
                }
                i += 1;
            }
            if !self.bytes.is_empty() && !self.deliver() {
                return;
            }
            self.find_nonempty_line(false);
        }
    }

    fn decode_hex_addressed_words(&mut self) {
        // word addressed style: 0000: 0000 0000 0000 0000  [ascii] # comments
        self.find_nonempty_line(true);
        self.skip_double_spaces = true;
        let mut offs: i64 = 0;
        while let Some(words) = self.cur_words.clone() {
            let (addr, found_colon) = Self::split_addr(&words[0]);
            match hex2ulong(&addr) {
                Some(o) => offs = o,
                None => self.warn(format!("\"{}\" is not a valid hex address.", words[0])),
            }
            let mut i = 1;
            let n = words.len();
            if !found_colon && n >= 2 && words[1] == ":" {
                i += 1;
            }
            while i < n {
                let mut word = words[i].clone();
                if word.starts_with("0x") || word.starts_with("0X") {
                    word = word[2..].to_string();
                }
                i += 1;
                match hex2ulong(&word) {
                    Some(val) => {
                        self.set(offs, val);
                        offs += 1;
                    }
                    None => self.warn(format!(
                        "Data word \"{}\" contains non-hex characters.",
                        escape_str(&word)
                    )),
                }
            }
            self.find_nonempty_line(false);
        }
    }

    fn read_bytes(&mut self, max: usize) -> Vec<u8> {
        let end = (self.byte_pos + max).min(self.raw.len());
        let v = self.raw[self.byte_pos..end].to_vec();
        self.byte_pos = end;
        v
    }

    fn decode_binary(&mut self) {
        self.bytes.clear();
        loop {
            let want = 4096 - self.bytes.len();
            let chunk = self.read_bytes(want);
            if chunk.is_empty() {
                break;
            }
            self.bytes.extend(chunk);
            if !self.deliver() {
                return;
            }
        }
    }

    fn decode_escaped_ascii(&mut self) {
        self.bytes.clear();
        self.cur_line_no = 1;
        let mut esc = 0;
        let mut ehex: i64 = 0;
        loop {
            let buf = self.read_bytes(4096 - self.bytes.len());
            if buf.is_empty() {
                break;
            }
            for &c in &buf {
                if c == b'\n' {
                    self.cur_line_no += 1;
                }
                if !(0x20..=0x7E).contains(&c) {
                    continue;
                }
                if esc == 3 {
                    match hex2int(c as char) {
                        Some(d) => self.bytes.push((16 * ehex + d) as u8),
                        None => self.warn("Invalid hex escape sequence.".into()),
                    }
                    esc = 0;
                } else if esc == 2 {
                    match hex2int(c as char) {
                        Some(d) => {
                            ehex = d;
                            esc += 1;
                        }
                        None => {
                            self.warn("Invalid hex escape sequence.".into());
                            esc = 0;
                        }
                    }
                } else if esc == 1 && c == b'x' {
                    esc += 1;
                } else if esc == 1 {
                    esc = 0;
                    let b = match c {
                        b'n' => Some(0x0a),
                        b'r' => Some(0x0d),
                        b't' => Some(0x09),
                        b'0' => Some(0x00),
                        b'\\' => Some(0x5c),
                        b'\'' => Some(0x27),
                        b'"' => Some(0x22),
                        b'a' => Some(0x07),
                        b'b' => Some(0x08),
                        b'v' => Some(0x0b),
                        b'f' => Some(0x0c),
                        b'?' => Some(0x3f),
                        _ => None,
                    };
                    match b {
                        Some(b) => self.bytes.push(b),
                        None => self.warn("Invalid ascii escape sequence.".into()),
                    }
                } else if c == b'\\' {
                    esc = 1;
                } else {
                    self.bytes.push(c);
                }
            }
            if !self.deliver() {
                return;
            }
        }
        if esc != 0 {
            self.warn("Truncated escape sequence at end of file.".into());
        }
    }

    fn finish(mut self) -> Decoded {
        // `decodeOrWarn`
        let format = self.opts.header_to_string();
        if self.opts.tagged("size", "bytes")
            && (self.mem_max_addr - self.mem_end) * i64::from(self.mem_width) >= 8
        {
            let extra = (self.mem_max_addr - self.mem_end) as f64 * f64::from(self.mem_width) / 8.0;
            self.warn(format!("File contained {extra:.6} extra bytes."));
        } else if !self.opts.tagged("size", "bytes") && self.mem_max_addr - self.mem_end > 0 {
            let extra = self.mem_max_addr - self.mem_end;
            self.warn(format!("File contained {extra} extra words."));
        }
        Decoded {
            mem: self.dst,
            warnings: self.warnings,
            num_warnings: self.num_warnings,
            format,
            num_words: self.mem_max_addr + 1,
        }
    }
}

/// `HexFile.open(dst, file, desc)`: decodes the image `raw` for a memory of `addr_bits` address
/// bits and `width`-bit words. `desc` is a format description (`None` = detect it from the
/// header line). Errors are the messages Java passes to `warnAndAsk`.
pub fn decode(
    raw: &[u8],
    addr_bits: i32,
    width: i32,
    desc: Option<&str>,
) -> Result<Decoded, String> {
    let mut r = Reader::new(raw, addr_bits, width);
    match desc {
        Some(d) if d != AUTO_FORMAT => {
            r.opts.parse_format(d)?;
        }
        _ => {
            if raw.is_empty() {
                return Err("File contains no data.".into());
            }
            let mut hdr = r.read_line();
            while let Some(h) = &hdr {
                if java::trim(h).is_empty() {
                    hdr = r.read_line();
                } else {
                    break;
                }
            }
            let Some(h) = hdr else {
                return Err(
                    "File does not contain any header, and appears to contain only whitespace."
                        .into(),
                );
            };
            if let Some(err) = r.opts.parse_header(java::trim(&h)) {
                return Err(err);
            }
            if !r.opts.tags.contains_key("radix") {
                return Err("Incomplete file header.".into());
            }
            if r.opts.tagged("radix", "hex") && !r.opts.tags.contains_key("size") {
                return Err("File header should specify either 'bytes' or 'words'.".into());
            }
        }
    }
    r.decode();
    Ok(r.finish())
}

/// `HexFile.parseFromClipboard`: "v3.0 hex plain words" (an unrecognised format in Java: the
/// decoder falls through to the auto-detecting hex reader).
pub fn parse_clipboard(src: &str, addr_bits: i32, width: i32) -> Result<Decoded, String> {
    decode(
        src.as_bytes(),
        addr_bits,
        width,
        Some("v3.0 hex plain words"),
    )
}

// ---- HexWriter ----

struct Writer<'a> {
    opts: FormatOptions,
    src: &'a MemContents,
    bytes: Vec<u8>,
    mem_width: i32,
    mem_addr: i64,
    mem_end: i64,
    m_addr_frac: i64,
    big_endian: bool,
}

impl<'a> Writer<'a> {
    fn new(src: &'a MemContents, desc: &str) -> Result<Writer<'a>, String> {
        let opts = FormatOptions::from_desc(desc)?;
        let big_endian = opts.big_endian();
        Ok(Writer {
            opts,
            src,
            bytes: Vec::new(),
            mem_width: src.width(),
            mem_addr: 0,
            mem_end: src.last_offset(),
            m_addr_frac: 0,
            big_endian,
        })
    }

    fn get(&self, addr: i64) -> i64 {
        if addr > self.mem_end {
            0
        } else {
            self.src.get(addr)
        }
    }

    fn big_integer(&self, addr: i64) -> u128 {
        self.get(addr) as u64 as u128
    }

    /// `buffer()`: fills `bytes` with up to 4096 bytes.
    fn buffer(&mut self) {
        self.bytes.clear();
        let width = self.mem_width as i64;
        if self.big_endian {
            let mut val: u128 = 0;
            let mut nbits: i64 = -self.m_addr_frac;
            while self.mem_addr <= self.mem_end {
                while nbits < 8 {
                    val = (val << width) | self.big_integer(self.mem_addr);
                    self.mem_addr += 1;
                    nbits += width;
                }
                while nbits >= 8 {
                    self.bytes.push(((val >> (nbits - 8)) & 0xff) as u8);
                    nbits -= 8;
                    if self.bytes.len() >= 4096 {
                        self.mem_addr -= (nbits + width - 1) / width;
                        self.m_addr_frac = width - ((nbits + width - 1) % width) - 1;
                        return;
                    }
                }
                val = if nbits == 0 {
                    0
                } else {
                    val & ((1u128 << nbits) - 1)
                };
            }
            if self.mem_addr <= self.mem_end && nbits > 0 {
                self.bytes
                    .push((((val as u64) << (8 - nbits)) & 0xff) as u8);
            }
        } else {
            let mut val: u128 = 0;
            let mut nbits: i64 = -self.m_addr_frac;
            while self.mem_addr <= self.mem_end {
                while nbits < 8 {
                    if nbits < 0 {
                        // can only happen on first loop
                        val = self.big_integer(self.mem_addr) >> (-nbits);
                    } else {
                        val |= self.big_integer(self.mem_addr) << nbits;
                    }
                    self.mem_addr += 1;
                    nbits += width;
                }
                while nbits >= 8 {
                    self.bytes.push((val & 0xff) as u8);
                    val >>= 8;
                    nbits -= 8;
                    if self.bytes.len() >= 4096 {
                        self.mem_addr -= (nbits + width - 1) / width;
                        self.m_addr_frac = width - ((nbits + width - 1) % width) - 1;
                        return;
                    }
                }
            }
            if self.mem_addr <= self.mem_end && nbits > 0 {
                self.bytes.push((val as u64 & ((1u64 << nbits) - 1)) as u8);
            }
        }
    }

    /// `save()` into bytes (text formats are plain ASCII).
    fn save(&mut self) -> Vec<u8> {
        if self.opts.tagged_or_unset("radix", "binary") {
            self.save_binary()
        } else if self.opts.tagged("radix", "ascii") {
            self.save_escaped_ascii()
        } else if self.opts.tagged("radix", "raw") {
            self.save_raw().into_bytes()
        } else if self.opts.tagged("style", "plain") {
            if self.opts.tagged("size", "words") {
                self.save_hex_words(false).into_bytes()
            } else {
                self.save_hex_bytes(false).into_bytes()
            }
        } else if self.opts.tagged("size", "words") {
            self.save_hex_words(true).into_bytes()
        } else {
            self.save_hex_bytes(true).into_bytes()
        }
    }

    fn save_raw(&mut self) -> String {
        let mut out = String::new();
        while self.mem_end > 0 && self.src.get(self.mem_end) == 0 {
            self.mem_end -= 1;
        }
        let mut tokens = 0;
        let mut offs: i64 = 0;
        while offs <= self.mem_end {
            let val = self.src.get(offs);
            let start = offs;
            offs += 1;
            while offs <= self.mem_end && self.src.get(offs) == val {
                offs += 1;
            }
            let len = offs - start;
            if len < 4 {
                offs = start + 1;
            }
            if tokens > 0 {
                out.push(if tokens % 8 == 0 { '\n' } else { ' ' });
            }
            if offs != start + 1 {
                out.push_str(&format!("{}*", offs - start));
            }
            out.push_str(&format!("{:x}", val as u64));
            tokens += 1;
        }
        if tokens > 0 {
            out.push('\n');
        }
        out
    }

    fn save_binary(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        self.buffer();
        while !self.bytes.is_empty() {
            out.extend_from_slice(&self.bytes);
            self.buffer();
        }
        out
    }

    fn save_escaped_ascii(&mut self) -> Vec<u8> {
        let mut esc = Escaper::new(false, 70);
        self.buffer();
        while !self.bytes.is_empty() {
            for b in self.bytes.clone() {
                esc.write(b);
            }
            self.buffer();
        }
        esc.finish().into_bytes()
    }

    fn addrfmt(max_addr: i64) -> usize {
        format!("{max_addr:x}").len()
    }

    fn save_hex_bytes(&mut self, addressed: bool) -> String {
        let mut out = String::new();
        let w = Self::addrfmt(self.mem_end);
        let mut col = 0;
        self.buffer();
        let mut offs: i64 = 0;
        while !self.bytes.is_empty() {
            #[allow(clippy::needless_range_loop)]
            for i in 0..self.bytes.len() {
                if col == 0 && addressed {
                    out.push_str(&format!("{offs:0w$x}: "));
                }
                offs += 1;
                out.push_str(&format!("{:02x}", self.bytes[i]));
                col += 2;
                if col >= 64 {
                    out.push('\n');
                    col = 0;
                }
            }
            self.buffer();
        }
        if col != 0 {
            out.push('\n');
        }
        out
    }

    fn save_hex_words(&mut self, addressed: bool) -> String {
        let mut out = String::new();
        let aw = Self::addrfmt(self.mem_end);
        let mut col = 0;
        let w = ((self.mem_width + 3) / 4) as usize;
        let ncol = if w == 1 {
            32
        } else if w <= 4 {
            16
        } else {
            8
        };
        let mut offs: i64 = 0;
        while offs <= self.mem_end {
            if col == 0 && addressed {
                out.push_str(&format!("{offs:0aw$x}: "));
            } else if col != 0 {
                out.push(' ');
            }
            out.push_str(&format!("{:0w$x}", self.src.get(offs) as u64));
            col += 1;
            if col >= ncol {
                out.push('\n');
                col = 0;
            }
            offs += 1;
        }
        if col != 0 {
            out.push('\n');
        }
        out
    }
}

/// `HexFile.save(file, src, desc)`: the header line (if the format has one) and the image.
pub fn encode(src: &MemContents, desc: &str) -> Result<Vec<u8>, String> {
    let mut out = header_for_format(desc).into_bytes();
    let mut w = Writer::new(src, desc)?;
    out.extend(w.save());
    Ok(out)
}

/// `HexFile.saveToPreviewString`-style text of the first `limit` words (no header).
pub fn encode_preview(src: &MemContents, desc: &str, limit: i64) -> Result<String, String> {
    let mut w = Writer::new(src, desc)?;
    if limit > 0 && limit - 1 < w.mem_end {
        w.mem_end = limit - 1;
    }
    let bytes = w.save();
    Ok(if desc.starts_with("Binary") {
        // OutputStreamBinarySanitizer: non-printable bytes show as a placeholder
        bytes
            .iter()
            .map(|b| {
                if (0x20..0x7f).contains(b) || *b == b'\n' || *b == b'\t' {
                    *b as char
                } else {
                    '\u{fffd}'
                }
            })
            .collect()
    } else {
        let mut e = Escaper::new(true, 0);
        for b in bytes {
            e.write(b);
        }
        e.finish()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mem(addr: i32, width: i32) -> MemContents {
        let mut m = MemContents::create(addr, width);
        m.clear();
        m
    }

    #[test]
    fn hex_bytes_plain_big_and_little_endian() {
        let d = decode(b"v3.0 hex bytes plain big-endian\n0102 0304\n", 4, 16, None).unwrap();
        assert_eq!((d.mem.get(0), d.mem.get(1)), (0x0102, 0x0304));
        let d = decode(
            b"v3.0 hex bytes plain little-endian\n0102 0304\n",
            4,
            16,
            None,
        )
        .unwrap();
        assert_eq!((d.mem.get(0), d.mem.get(1)), (0x0201, 0x0403));
        // 12-bit words from a byte stream
        let d = decode(b"v3.0 hex bytes plain\n123456\n", 4, 12, None).unwrap();
        assert_eq!((d.mem.get(0), d.mem.get(1)), (0x123, 0x456));
    }

    #[test]
    fn hex_bytes_addressed_and_words_addressed() {
        let d = decode(
            b"v3.0 hex bytes addressed\n0000: 01 02 03 04\n0008: ff  ignored\n",
            4,
            8,
            None,
        )
        .unwrap();
        assert_eq!(
            (d.mem.get(0), d.mem.get(3), d.mem.get(4), d.mem.get(8)),
            (1, 4, 0, 0xff)
        );
        let d = decode(b"v3.0 hex words addressed\n2: 10 20 30\n", 4, 8, None).unwrap();
        assert_eq!((d.mem.get(2), d.mem.get(4)), (0x10, 0x30));
        assert_eq!(d.num_warnings, 0);
    }

    #[test]
    fn binary_and_ascii() {
        let d = decode(&[1, 2, 3, 4], 4, 16, Some("Binary data big-endian")).unwrap();
        assert_eq!((d.mem.get(0), d.mem.get(1)), (0x0102, 0x0304));
        let d = decode(&[1, 2, 3, 4], 4, 16, Some("Binary data little-endian")).unwrap();
        assert_eq!((d.mem.get(0), d.mem.get(1)), (0x0201, 0x0403));
        let d = decode(
            b"Hi\\n\\x41\\0",
            4,
            8,
            Some("ASCII bytes, with escapes, big-endian"),
        )
        .unwrap();
        assert_eq!(
            (
                d.mem.get(0),
                d.mem.get(1),
                d.mem.get(2),
                d.mem.get(3),
                d.mem.get(4)
            ),
            (b'H' as i64, b'i' as i64, 10, 0x41, 0)
        );
    }

    #[test]
    fn header_errors() {
        assert!(decode(b"v4.0 hex\n", 4, 8, None).is_err());
        assert!(decode(b"v3.0 hex\n1\n", 4, 8, None).is_err());
        assert!(decode(b"v3.0 hex words bytes\n1\n", 4, 8, None).is_err());
    }

    #[test]
    fn every_format_round_trips() {
        let mut m = mem(6, 12);
        for a in 0..64 {
            m.set(a, (a * 37 + 5) & 0xfff);
        }
        for desc in FORMAT_DESCRIPTIONS {
            let bytes = encode(&m, desc).unwrap();
            let d = decode(
                &bytes,
                6,
                12,
                None.or(Some(desc))
                    .filter(|_| desc.starts_with("Binary") || desc.starts_with("ASCII")),
            )
            .unwrap_or_else(|e| panic!("{desc}: {e}"));
            for a in 0..64 {
                assert_eq!(d.mem.get(a), m.get(a), "{desc} @{a}");
            }
        }
    }
}
