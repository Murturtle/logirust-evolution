//! Port of `std.memory.MemContents` + `MemContentsSub` (paged memory storage) and the
//! "v2.0 raw" paths of `gui.hex.HexFile` (`parseFromCircFile`, `saveToString`).
//!
//! NOTE: listeners (`HexModelListener`) are not ported: they only drive the hex editor window.
//! `AppPreferences.Memory_Startup_Unknown` defaults to false, so pages are never randomised
//! (`randomize` is therefore not modelled; `condFillRandom` is a no-op).

use crate::java;

const PAGE_SIZE_BITS: i32 = 12;
const PAGE_SIZE: i32 = 1 << PAGE_SIZE_BITS;
const PAGE_MASK: i64 = (PAGE_SIZE - 1) as i64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PageKind {
    Byte,
    Short,
    Int,
    Long,
}

impl PageKind {
    /// `MemContentsSub.createPage`: storage class by data width.
    fn for_bits(bits: i32) -> PageKind {
        if bits <= 8 {
            PageKind::Byte
        } else if bits <= 16 {
            PageKind::Short
        } else if bits <= 32 {
            PageKind::Int
        } else {
            PageKind::Long
        }
    }

    /// The Java `(byte)/(short)/(int)/(long)` store cast, widened back to a `long`.
    fn cast(self, v: i64) -> i64 {
        match self {
            PageKind::Byte => v as i8 as i64,
            PageKind::Short => v as i16 as i64,
            PageKind::Int => v as i32 as i64,
            PageKind::Long => v,
        }
    }
}

/// `MemContents.Page` (BytePage/ShortPage/IntPage/LongPage). Values are stored sign-extended
/// exactly like the narrow Java arrays return them.
#[derive(Clone, Debug, PartialEq)]
struct Page {
    kind: PageKind,
    data: Vec<i64>,
}

impl Page {
    fn new(size: i32, bits: i32) -> Page {
        Page {
            kind: PageKind::for_bits(bits),
            data: vec![0; size as usize],
        }
    }

    fn get(&self, addr: i64) -> i64 {
        if addr >= 0 && addr < self.data.len() as i64 {
            self.data[addr as usize]
        } else {
            0
        }
    }

    fn get_range(&self, start: i64, len: i32) -> Vec<i64> {
        (0..len as i64).map(|i| self.get(start + i)).collect()
    }

    fn set(&mut self, addr: i64, value: i64) {
        if addr >= 0 && addr < self.data.len() as i64 {
            let old = self.data[addr as usize];
            if value != old {
                self.data[addr as usize] = self.kind.cast(value);
            }
        }
    }

    fn set_range(&mut self, start: i64, vals: &[i64]) {
        for (i, v) in vals.iter().enumerate() {
            self.set(start + i as i64, *v);
        }
    }

    fn len(&self) -> i32 {
        self.data.len() as i32
    }

    fn is_clear(&self) -> bool {
        self.data.iter().all(|v| *v == 0)
    }

    fn load(&mut self, start: i64, values: &[i64], mask: i64) {
        let start_i = start as i32;
        let n = (values.len() as i32).min(self.len() - start_i);
        if self.kind == PageKind::Short {
            // QUIRK (kept): `ShortPage.load` starts its loop at `start` instead of 0 ("bugfix
            // by Roy77"), so for a non-zero start it skips values and writes them shifted.
            let mut i = start_i;
            while i < n {
                self.data[(start_i + i) as usize] = self.kind.cast(values[i as usize] & mask);
                i += 1;
            }
        } else {
            for i in 0..n {
                self.data[(start_i + i) as usize] = self.kind.cast(values[i as usize] & mask);
            }
        }
    }

    fn matches(&self, values: &[i64], start: i64, mask: i64) -> bool {
        for (i, v) in values.iter().enumerate() {
            if self.get(start + i as i64) != (*v & mask) {
                return false;
            }
        }
        true
    }
}

/// `MemContents`
#[derive(Clone, Debug, PartialEq)]
pub struct MemContents {
    width: i32,
    addr_bits: i32,
    mask: i64,
    pages: Vec<Option<Page>>,
}

impl MemContents {
    /// `MemContents.create(addrBits, width, randomize)`
    pub fn create(addr_bits: i32, width: i32) -> MemContents {
        let mut m = MemContents {
            width: 0,
            addr_bits: 0,
            mask: 0,
            pages: Vec::new(),
        };
        m.set_dimensions(addr_bits, width);
        m
    }

    pub fn width(&self) -> i32 {
        self.width
    }

    pub fn log_length(&self) -> i32 {
        self.addr_bits
    }

    pub fn last_offset(&self) -> i64 {
        (1i64).wrapping_shl(self.addr_bits as u32) - 1
    }

    pub fn clear(&mut self) {
        for i in 0..self.pages.len() {
            if self.pages[i].is_some() {
                self.clear_page(i);
            }
        }
    }

    /// `condClear` with `Memory_Startup_Unknown` = false.
    pub fn cond_clear(&mut self) {
        self.clear();
    }

    fn clear_page(&mut self, index: usize) {
        let mask = self.mask;
        let page = self.pages[index].as_ref().unwrap();
        let mut changed = false;
        for v in &page.data {
            if (*v & mask) != 0 {
                changed = true;
            }
        }
        if changed {
            self.pages[index] = None;
        }
    }

    fn ensure_page(&mut self, index: usize) {
        if self.pages[index].is_none() {
            self.pages[index] = Some(Page::new(PAGE_SIZE, self.width));
        }
    }

    pub fn is_clear(&self) -> bool {
        for page in self.pages.iter().flatten() {
            for j in (0..page.len()).rev() {
                if page.get(j as i64) != 0 {
                    return false;
                }
            }
        }
        true
    }

    /// `get(long addr)`
    pub fn get(&self, addr: i64) -> i64 {
        let page = ((addr as u64) >> PAGE_SIZE_BITS) as i32;
        let offs = addr & PAGE_MASK;
        if page < 0 || page as usize >= self.pages.len() {
            return 0;
        }
        match &self.pages[page as usize] {
            None => 0,
            Some(p) => p.get(offs) & self.mask,
        }
    }

    /// `set(long addr, long value)`
    pub fn set(&mut self, addr: i64, value: i64) {
        let page = ((addr as u64) >> PAGE_SIZE_BITS) as i32;
        let offs = addr & PAGE_MASK;
        if page < 0 || page as usize >= self.pages.len() {
            return;
        }
        let page = page as usize;
        let old = match &self.pages[page] {
            None => 0,
            Some(p) => p.get(offs) & self.mask,
        };
        let val = value & self.mask;
        if old != val {
            if self.pages[page].is_none() {
                self.pages[page] = Some(Page::new(PAGE_SIZE, self.width));
            }
            self.pages[page].as_mut().unwrap().set(offs, val);
        }
    }

    /// `fill(start, len, value)`
    pub fn fill(&mut self, start: i64, len: i64, value: i64) {
        if len == 0 {
            return;
        }
        let mut page_start = ((start as u64) >> PAGE_SIZE_BITS) as i32;
        let start_offs = (start & PAGE_MASK) as i32;
        let page_end = (((start + len - 1) as u64) >> PAGE_SIZE_BITS) as i32;
        let end_offs = ((start + len - 1) & PAGE_MASK) as i32;
        let value = value & self.mask;
        let mask = self.mask;

        if page_start == page_end {
            self.ensure_page(page_start as usize);
            let vals = vec![value; len as usize];
            let page = self.pages[page_start as usize].as_mut().unwrap();
            if !page.matches(&vals, i64::from(start_offs), mask) {
                page.load(i64::from(start_offs), &vals, mask);
                if value == 0 && page.is_clear() {
                    self.pages[page_start as usize] = None;
                }
            }
        } else {
            if start_offs == 0 {
                page_start -= 1;
            } else if value == 0 && self.pages[page_start as usize].is_none() {
                // nothing to do
            } else {
                self.ensure_page(page_start as usize);
                let vals = vec![value; (PAGE_SIZE - start_offs) as usize];
                let page = self.pages[page_start as usize].as_mut().unwrap();
                if !page.matches(&vals, i64::from(start_offs), mask) {
                    page.load(i64::from(start_offs), &vals, mask);
                    if value == 0 && page.is_clear() {
                        self.pages[page_start as usize] = None;
                    }
                }
            }
            if value == 0 {
                for i in (page_start + 1)..page_end {
                    if self.pages[i as usize].is_some() {
                        self.clear_page(i as usize);
                    }
                }
            } else {
                let vals = vec![value; PAGE_SIZE as usize];
                for i in (page_start + 1)..page_end {
                    self.ensure_page(i as usize);
                    let page = self.pages[i as usize].as_mut().unwrap();
                    if !page.matches(&vals, 0, mask) {
                        page.load(0, &vals, mask);
                    }
                }
            }
            // `endOffs >= 0` is always true
            let pe = page_end as usize;
            if value == 0 && self.pages[pe].is_none() {
                // nothing to do
            } else {
                self.ensure_page(pe);
                let vals = vec![value; (end_offs + 1) as usize];
                let page = self.pages[pe].as_mut().unwrap();
                if !page.matches(&vals, 0, mask) {
                    page.load(0, &vals, mask);
                    if value == 0 && page.is_clear() {
                        self.pages[pe] = None;
                    }
                }
            }
        }
    }

    /// `set(long start, long[] values)`
    pub fn set_range(&mut self, start: i64, values: &[i64]) {
        if values.is_empty() {
            return;
        }
        let mask = self.mask;
        let mut page_start = ((start as u64) >> PAGE_SIZE_BITS) as i32;
        let start_offs = (start & PAGE_MASK) as i32;
        let page_end = (((start + values.len() as i64 - 1) as u64) >> PAGE_SIZE_BITS) as i32;
        let end_offs = ((start + values.len() as i64 - 1) & PAGE_MASK) as i32;

        if page_start == page_end {
            self.ensure_page(page_start as usize);
            let page = self.pages[page_start as usize].as_mut().unwrap();
            if !page.matches(values, i64::from(start_offs), mask) {
                page.load(i64::from(start_offs), values, mask);
                if page.is_clear() {
                    self.pages[page_start as usize] = None;
                }
            }
        } else {
            let next_offs: i32 = if start_offs == 0 {
                page_start -= 1;
                0
            } else {
                self.ensure_page(page_start as usize);
                let n = (PAGE_SIZE - start_offs) as usize;
                let vals: Vec<i64> = values[..n].to_vec();
                let page = self.pages[page_start as usize].as_mut().unwrap();
                if !page.matches(&vals, i64::from(start_offs), mask) {
                    page.load(i64::from(start_offs), &vals, mask);
                    if page.is_clear() {
                        self.pages[page_start as usize] = None;
                    }
                }
                n as i32
            };
            let mut offs = next_offs;
            let mut i = page_start + 1;
            while i < page_end {
                if self.pages[i as usize].is_none() {
                    let mut all_zeroes = true;
                    for j in 0..PAGE_SIZE {
                        if (values[(offs + j) as usize] & mask) != 0 {
                            all_zeroes = false;
                            break;
                        }
                    }
                    if !all_zeroes {
                        self.pages[i as usize] = Some(Page::new(PAGE_SIZE, self.width));
                    }
                }
                if let Some(page) = self.pages[i as usize].as_mut() {
                    let vals = &values[offs as usize..(offs + PAGE_SIZE) as usize];
                    // QUIRK (kept): `matches` is called with `startOffs`, not 0.
                    if !page.matches(vals, i64::from(start_offs), mask) {
                        page.load(0, vals, mask);
                        if page.is_clear() {
                            self.pages[i as usize] = None;
                        }
                    }
                }
                i += 1;
                offs += PAGE_SIZE;
            }
            let pe = page_end as usize;
            self.ensure_page(pe);
            let vals = &values[offs as usize..(offs + end_offs + 1) as usize];
            let page = self.pages[pe].as_mut().unwrap();
            // QUIRK (kept): `matches` is called with `startOffs`, not 0.
            if !page.matches(vals, i64::from(start_offs), mask) {
                page.load(0, vals, mask);
                if page.is_clear() {
                    self.pages[pe] = None;
                }
            }
        }
    }

    /// `copyFrom(start, src, offs, count)`
    pub fn copy_from(&mut self, start: i64, src: &MemContents, offs: i64, count: i32) {
        let count = i64::from(count).min(self.last_offset() - start + 1) as i32;
        let mut count = count;
        if count <= 0 {
            return;
        }
        if src.addr_bits != self.addr_bits {
            panic!(
                "memory width mismatch: src is {} bits wide, dest is {} bits wide",
                src.addr_bits, self.addr_bits
            );
        }
        if offs + i64::from(count) - 1 > src.last_offset() {
            panic!(
                "memory offset out of range: offset 0x{:x} count 0x{:x} exceeds last valid offset 0x{:x}",
                offs,
                count,
                src.last_offset()
            );
        }
        let mut dp = ((start as u64) >> PAGE_SIZE_BITS) as i32;
        let mut di = (start & PAGE_MASK) as i32;
        let mut sp = ((offs as u64) >> PAGE_SIZE_BITS) as i32;
        let mut si = (offs & PAGE_MASK) as i32;
        loop {
            let n = count.min((PAGE_SIZE - si).min(PAGE_SIZE - di));
            let src_page = &src.pages[sp as usize];
            let dst_none = self.pages[dp as usize].is_none();
            if dst_none && src_page.is_none() {
                // both already all zeros
            } else if src_page.is_none() {
                self.fill(
                    i64::from(dp) * i64::from(PAGE_SIZE) + i64::from(di),
                    i64::from(n),
                    0,
                );
            } else {
                if dst_none {
                    self.pages[dp as usize] = Some(Page::new(PAGE_SIZE, self.width));
                }
                let vals = src_page.as_ref().unwrap().get_range(i64::from(si), n);
                self.pages[dp as usize]
                    .as_mut()
                    .unwrap()
                    .set_range(i64::from(di), &vals);
            }
            count -= n;
            di += n;
            si += n;
            if di >= PAGE_SIZE {
                di = 0;
                dp += 1;
            }
            if si >= PAGE_SIZE {
                si = 0;
                sp += 1;
            }
            if count <= 0 {
                break;
            }
        }
    }

    /// `setDimensions(addrBits, width)`
    pub fn set_dimensions(&mut self, addr_bits: i32, width: i32) {
        if addr_bits == self.addr_bits && width == self.width {
            return;
        }
        self.addr_bits = addr_bits;
        self.width = width;
        self.mask = if width == 64 { -1 } else { (1i64 << width) - 1 };
        let old_pages = std::mem::take(&mut self.pages);
        let (page_count, page_length) = if addr_bits < PAGE_SIZE_BITS {
            (1usize, 1i32 << addr_bits)
        } else {
            (1usize << (addr_bits - PAGE_SIZE_BITS), PAGE_SIZE)
        };
        self.pages = vec![None; page_count];
        let n = old_pages.len().min(self.pages.len());
        for i in 0..n {
            if let Some(op) = &old_pages[i] {
                let mut np = Page::new(page_length, width);
                let m = op.len().min(page_length);
                for j in 0..m {
                    np.set(i64::from(j), op.get(i64::from(j)));
                }
                self.pages[i] = Some(np);
            }
        }
        // `if (pageCount == 0 && pages[0] == null)` can never hold: pageCount >= 1.
    }
}

// ---- HexFile "v2.0 raw" ----

/// `Long.parseUnsignedLong(s, radix)`
fn parse_unsigned_long(s: &str, radix: u32) -> Option<i64> {
    let b = s.as_bytes();
    if b.is_empty() {
        return None;
    }
    let mut i = 0;
    if b[0] == b'-' {
        return None;
    }
    if b[0] == b'+' {
        if b.len() == 1 {
            return None;
        }
        i = 1;
    }
    let mut acc: u128 = 0;
    while i < b.len() {
        let d = (b[i] as char).to_digit(radix)?;
        acc = acc * u128::from(radix) + u128::from(d);
        if acc > u128::from(u64::MAX) {
            return None;
        }
        i += 1;
    }
    Some(acc as u64 as i64)
}

/// `Long.parseLong(s, radix)`
fn parse_signed_long(s: &str, radix: u32) -> Option<i64> {
    let b = s.as_bytes();
    if b.is_empty() {
        return None;
    }
    let (neg, mut i) = match b[0] {
        b'-' => (true, 1),
        b'+' => (false, 1),
        _ => (false, 0),
    };
    if i == b.len() {
        return None;
    }
    let mut acc: i128 = 0;
    while i < b.len() {
        let d = (b[i] as char).to_digit(radix)?;
        acc = acc * i128::from(radix) + i128::from(d);
        if acc > i128::from(i64::MAX) + 1 {
            return None;
        }
        i += 1;
    }
    let v = if neg { -acc } else { acc };
    if v < i128::from(i64::MIN) || v > i128::from(i64::MAX) {
        return None;
    }
    Some(v as i64)
}

/// `String.split("\\s+")` on an already trimmed, non-empty line.
fn split_ws(line: &str) -> Vec<&str> {
    line.split([' ', '\t', '\n', '\x0B', '\x0C', '\r'])
        .filter(|s| !s.is_empty())
        .collect()
}

/// `BufferedLineReader.readLine` over a string: lines end at `\n`, `\r` or `\r\n`.
fn read_lines(src: &str) -> Vec<String> {
    let chars: Vec<char> = src.chars().collect();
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

struct RawReader {
    lines: Vec<String>,
    next_line: usize,
    data: Vec<i64>,
    cur_line_no: i32,
    cur_words: Option<Vec<String>>,
    cur_word_idx: usize,
    rle_count: i64,
    rle_value: i64,
    mem_max_addr: i64,
    mem_end: i64,
    skip_double_spaces: bool,
}

impl RawReader {
    fn find_nonempty_line(&mut self, skip_header: bool) {
        let mut skip_header = skip_header;
        self.cur_words = None;
        self.cur_word_idx = 0;
        while self.next_line < self.lines.len() {
            let mut line = self.lines[self.next_line].clone();
            self.next_line += 1;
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
            let t = split_ws(&line);
            if !t.is_empty() {
                self.cur_words = Some(t.into_iter().map(String::from).collect());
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

    fn rle_has_next_vals(&mut self) -> bool {
        self.rle_count > 0 || self.has_next_word()
    }

    /// `rleNextVals`: returns the decoded chunk (at most 4096 values).
    fn rle_next_vals(&mut self) -> Vec<i64> {
        let len = self.data.len() as i64;
        let mut pos: i64 = 0;
        if self.rle_count > 0 {
            let n = (len - pos).min(self.rle_count);
            if n == 1 {
                // QUIRK (kept): the single leftover value is truncated to an `int`.
                self.data[pos as usize] = i64::from(self.rle_value as i32);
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
                continue; // warn: missing count
            } else if star == Some(word.len() - 1) {
                continue; // warn: missing hex data
            }
            let hex_word = match star {
                None => word.as_str(),
                Some(s) => &word[s + 1..],
            };
            match parse_unsigned_long(hex_word, 16).or_else(|| parse_signed_long(hex_word, 16)) {
                Some(v) => self.rle_value = v,
                None => continue, // warn: not valid hex data
            }
            match star {
                None => self.rle_count = 1,
                Some(s) => match parse_unsigned_long(&word[..s], 10) {
                    Some(v) => self.rle_count = v,
                    None => continue, // warn: not a valid count
                },
            }
            let n = (len - pos).min(self.rle_count);
            if n < 0 {
                // Java: Arrays.fill throws IllegalArgumentException (uncaught)
                panic!("fromIndex({}) > toIndex({})", pos, pos + n);
            }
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
}

/// Decodes a memory image file for a `addr_bits` x `word_size` memory (`HexFile.open`).
/// Only the `v2.0 raw` format is supported so far (what `parseFromCircFile` and Logisim's own
/// default image files use); the other formats of `HexFile` are not ported yet.
pub fn parse_image(src: &str, addr_bits: i32, word_size: i32) -> Result<MemContents, String> {
    let mut lines = read_lines(src).into_iter();
    let header = loop {
        match lines.next() {
            None => {
                return Err(
                    "File does not contain any header, and appears to contain only whitespace."
                        .into(),
                )
            }
            Some(l) => {
                let t = java::trim(&l).to_string();
                if !t.is_empty() {
                    break t;
                }
            }
        }
    };
    let tags: Vec<String> = header
        .split_whitespace()
        .map(|t| t.to_lowercase())
        .collect();
    if !tags.first().is_some_and(|v| v == "v2.0" || v == "v3.0") {
        return Err("Hex file header not recognized".into());
    }
    let has = |t: &str| tags.iter().any(|x| x == t);
    if has("raw") {
        return Ok(parse_from_circ_file(src, addr_bits, word_size));
    }
    if has("hex") && has("words") {
        return Ok(parse_hex_words(
            src,
            addr_bits,
            word_size,
            has("plain"),
            has("addressed"),
        ));
    }
    if has("hex") && !has("words") && !has("bytes") {
        return Err("File header should specify either 'bytes' or 'words'.".into());
    }
    Err(format!(
        "Memory image format '{header}' is not supported yet (supported: \"v2.0 raw\", \"v3.0 hex words [plain|addressed]\")."
    ))
}

/// `HexReader.hex2ulong` of a word without its `0x` prefix.
fn hex2ulong(s: &str) -> Option<i64> {
    let mut val: i64 = 0;
    for c in s.chars() {
        let d = c.to_digit(16)?;
        val = (val << 4).wrapping_add(i64::from(d));
    }
    Some(val)
}

/// `decodeHexAuto` / `decodeHexPlainWords` / `decodeHexAddressedWords` ("v3.0 hex words").
fn parse_hex_words(
    src: &str,
    addr_size: i32,
    word_size: i32,
    plain: bool,
    addressed: bool,
) -> MemContents {
    let mut dst = MemContents::create(addr_size, word_size);
    dst.clear();
    let mem_end = dst.last_offset();
    let mut r = RawReader {
        lines: read_lines(src),
        next_line: 0,
        data: Vec::new(),
        cur_line_no: 0,
        cur_words: None,
        cur_word_idx: 0,
        rle_count: 0,
        rle_value: 0,
        mem_max_addr: 0,
        mem_end,
        skip_double_spaces: false,
    };
    // auto-detection: a ':' on the first data line means "addressed"
    r.find_nonempty_line(true);
    let is_addressed = if addressed {
        true
    } else if plain {
        false
    } else {
        r.cur_words
            .as_ref()
            .is_some_and(|w| w.join(" ").contains(':'))
    };
    let set = |dst: &mut MemContents, addr: i64, val: i64| {
        if addr <= mem_end {
            dst.set(addr, val);
        }
    };
    if !is_addressed {
        // decodeHexPlainWords: restart from the first data line
        r.next_line = 0;
        r.cur_line_no = 0;
        r.cur_words = None;
        r.cur_word_idx = 0;
        r.find_nonempty_line(true);
        let mut offs: i64 = 0;
        while let Some(word) = r.next_word() {
            let w = word
                .strip_prefix("0x")
                .or_else(|| word.strip_prefix("0X"))
                .unwrap_or(&word);
            let mut v: i64 = 0;
            for c in w.chars() {
                if let Some(d) = c.to_digit(16) {
                    v = (v << 4) | i64::from(d); // non-hex characters are skipped (warned)
                }
            }
            set(&mut dst, offs, v);
            offs += 1;
        }
    } else {
        // decodeHexAddressedWords
        r.next_line = 0;
        r.cur_line_no = 0;
        r.cur_words = None;
        r.cur_word_idx = 0;
        r.skip_double_spaces = true;
        r.find_nonempty_line(true);
        let mut offs: i64 = 0;
        while let Some(words) = r.cur_words.clone() {
            let mut addr = words[0].clone();
            let found_colon = addr.ends_with(':');
            let strip_ox = addr.starts_with("0x") || addr.starts_with("0X");
            if found_colon {
                addr = addr[if strip_ox { 2 } else { 0 }..addr.len() - 1].to_string();
            } else if strip_ox {
                addr = addr[2..].to_string();
            }
            if let Some(a) = hex2ulong(&addr) {
                offs = a;
            }
            let mut i = 1;
            if !found_colon && words.len() >= 2 && words[1] == ":" {
                i += 1;
            }
            while i < words.len() {
                let w = words[i]
                    .strip_prefix("0x")
                    .or_else(|| words[i].strip_prefix("0X"))
                    .unwrap_or(&words[i])
                    .to_string();
                if let Some(v) = hex2ulong(&w) {
                    set(&mut dst, offs, v);
                    offs += 1;
                }
                i += 1;
            }
            r.find_nonempty_line(false);
        }
    }
    dst
}

/// `HexFile.parseFromCircFile(src, addrSize, wordSize)` (always "v2.0 raw").
pub fn parse_from_circ_file(src: &str, addr_size: i32, word_size: i32) -> MemContents {
    let mut dst = MemContents::create(addr_size, word_size);
    dst.clear();
    let mem_end = dst.last_offset();
    let mut r = RawReader {
        lines: read_lines(src),
        next_line: 0,
        data: vec![0; 4096],
        cur_line_no: 0,
        cur_words: None,
        cur_word_idx: 0,
        rle_count: 0,
        rle_value: 0,
        mem_max_addr: 0,
        mem_end,
        skip_double_spaces: false,
    };
    let mut offs: i64 = 0;
    r.find_nonempty_line(true);
    while r.rle_has_next_vals() {
        let v = r.rle_next_vals();
        let end = offs + v.len() as i64 - 1;
        if end > r.mem_max_addr {
            r.mem_max_addr = end;
        }
        if end > r.mem_end {
            if offs <= r.mem_end {
                let n = (r.mem_end - offs + 1) as usize;
                let sub: Vec<i64> = if n >= r.data.len() {
                    r.data.clone()
                } else {
                    r.data[..n].to_vec()
                };
                dst.set_range(offs, &sub);
            }
        } else {
            dst.set_range(offs, &v);
        }
        offs += v.len() as i64;
    }
    dst
}

/// `HexFile.saveToString(src)` ("v2.0 raw", no header).
pub fn save_to_string(src: &MemContents) -> String {
    let mut mem_end = src.last_offset();
    while mem_end > 0 && src.get(mem_end) == 0 {
        mem_end -= 1;
    }
    let mut out = String::new();
    let mut tokens = 0;
    let mut offs: i64 = 0;
    while offs <= mem_end {
        let val = src.get(offs);
        let start = offs;
        offs += 1;
        while offs <= mem_end && src.get(offs) == val {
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
        out.push_str(&format!("{val:x}"));
        tokens += 1;
    }
    if tokens > 0 {
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_image_raw_with_header() {
        let m = parse_image("v2.0 raw\n# comment\n1 2 3 4*ff\n", 4, 8).unwrap();
        assert_eq!((m.get(0), m.get(1), m.get(2)), (1, 2, 3));
        assert_eq!((m.get(3), m.get(6), m.get(7)), (0xff, 0xff, 0));
        let w = parse_image("v3.0 hex words plain\n1 2 0xff\n", 4, 8).unwrap();
        assert_eq!((w.get(0), w.get(1), w.get(2)), (1, 2, 0xff));
        let ad = parse_image("v3.0 hex words addressed\n0: 10 20\n4: 30  junk\n", 4, 8).unwrap();
        assert_eq!((ad.get(0), ad.get(1), ad.get(4)), (0x10, 0x20, 0x30));
        assert!(parse_image("v3.0 hex bytes plain\n01\n", 4, 8).is_err());
        assert!(parse_image("   \n", 4, 8).is_err());
    }

    #[test]
    fn raw_round_trip() {
        let mut m = MemContents::create(8, 8);
        m.set(0, 1);
        m.set(1, 2);
        for a in 10..30 {
            m.set(a, 0xAB);
        }
        let s = save_to_string(&m);
        let back = parse_from_circ_file(&s, 8, 8);
        assert_eq!(back.get(1), 2);
        assert_eq!(back.get(15), 0xAB);
        assert_eq!(back.get(31), 0);
    }
}
