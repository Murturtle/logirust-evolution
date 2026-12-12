use super::bit_width::BitWidth;
use super::mini_float;
use crate::java::{self, JavaException};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

/// The characters used to render values (`AppPreferences.*_CHAR`, first character only).
/// Defaults match the Java preferences: '1', '0', 'U', 'E', '-'. Mutable at runtime because
/// the preferences dialog can change them.
pub struct ValueChars;

static TRUE_CHAR: AtomicU32 = AtomicU32::new('1' as u32);
static FALSE_CHAR: AtomicU32 = AtomicU32::new('0' as u32);
static UNKNOWN_CHAR: AtomicU32 = AtomicU32::new('U' as u32);
static ERROR_CHAR: AtomicU32 = AtomicU32::new('E' as u32);
static DONTCARE_CHAR: AtomicU32 = AtomicU32::new('-' as u32);

fn load(a: &AtomicU32) -> char {
    char::from_u32(a.load(Relaxed)).unwrap_or('?')
}

impl ValueChars {
    pub fn true_char() -> char {
        load(&TRUE_CHAR)
    }
    pub fn false_char() -> char {
        load(&FALSE_CHAR)
    }
    pub fn unknown_char() -> char {
        load(&UNKNOWN_CHAR)
    }
    pub fn error_char() -> char {
        load(&ERROR_CHAR)
    }
    pub fn dont_care_char() -> char {
        load(&DONTCARE_CHAR)
    }
    pub fn set_true_char(c: char) {
        TRUE_CHAR.store(c as u32, Relaxed)
    }
    pub fn set_false_char(c: char) {
        FALSE_CHAR.store(c as u32, Relaxed)
    }
    pub fn set_unknown_char(c: char) {
        UNKNOWN_CHAR.store(c as u32, Relaxed)
    }
    pub fn set_error_char(c: char) {
        ERROR_CHAR.store(c as u32, Relaxed)
    }
    pub fn set_dont_care_char(c: char) {
        DONTCARE_CHAR.store(c as u32, Relaxed)
    }
}

/// Port of `Value`: up to 64 bits, each bit one of 0, 1, unknown (U) or error (E).
///
/// Stored as three bit-planes exactly like Java. Equality is structural (Java `equals`);
/// the Java identity checks against the 1-bit singletons are equivalent because `create`
/// always returns the singletons for 1-bit values (only `createUnsafe` can break that).
/// Colours are not part of this type; the UI layer maps values to theme colours.
///
/// `repr(C)`: the native simulation engine (`native.rs`) reads and writes values in place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Value {
    width: i32,
    error: i64,
    unknown: i64,
    value: i64,
}

/// `-1L << n` with Java's shift-count masking.
#[inline]
fn shl(v: i64, n: i32) -> i64 {
    v.wrapping_shl(n as u32)
}

/// `(width == 64 ? -1L : ~(-1L << width))`.
#[inline]
fn width_mask(width: i32) -> i64 {
    if width == 64 {
        -1
    } else {
        !shl(-1, width)
    }
}

/// QUIRK (kept): in `Value.combine` (different-width branch) Java writes
/// `(width == 64 ? -1 : ~(-1 << width))` with `int` literals, so the shift is a 32-bit shift
/// (count masked to 5 bits) and the mask is at most 31 bits wide: width 32 gives 0, width 33
/// gives 1, width 63 gives 0x7fff_ffff, etc. Widened to `long` afterwards.
#[inline]
fn int_width_mask(width: i32) -> i64 {
    if width == 64 {
        -1
    } else {
        i64::from(!(-1i32).wrapping_shl(width as u32))
    }
}

impl Value {
    pub const FALSE: Value = Value {
        width: 1,
        error: 0,
        unknown: 0,
        value: 0,
    };
    pub const TRUE: Value = Value {
        width: 1,
        error: 0,
        unknown: 0,
        value: 1,
    };
    pub const UNKNOWN: Value = Value {
        width: 1,
        error: 0,
        unknown: 1,
        value: 0,
    };
    pub const ERROR: Value = Value {
        width: 1,
        error: 1,
        unknown: 0,
        value: 0,
    };
    pub const NIL: Value = Value {
        width: 0,
        error: 0,
        unknown: 0,
        value: 0,
    };
    pub const MAX_WIDTH: i32 = 64;

    fn create(width: i32, error: i64, unknown: i64, value: i64) -> Value {
        if width == 0 {
            Value::NIL
        } else if width == 1 {
            if error & 1 != 0 {
                Value::ERROR
            } else if unknown & 1 != 0 {
                Value::UNKNOWN
            } else if value & 1 != 0 {
                Value::TRUE
            } else {
                Value::FALSE
            }
        } else {
            let mask = width_mask(width);
            let error = error & mask;
            let unknown = unknown & mask & !error;
            let value = value & mask & !unknown & !error;
            Value {
                width,
                error,
                unknown,
                value,
            }
        }
    }

    /// `create_unsafe` usable in constants.
    pub const fn create_unsafe_const(width: i32, error: i64, unknown: i64, value: i64) -> Value {
        Value {
            width,
            error,
            unknown,
            value,
        }
    }

    /// `Value.createUnsafe`: no masking or normalisation.
    pub fn create_unsafe(width: i32, error: i64, unknown: i64, value: i64) -> Value {
        Value {
            width,
            error,
            unknown,
            value,
        }
    }

    /// `Value.create(Value[])`; panics where Java throws RuntimeException.
    pub fn from_bits(values: &[Value]) -> Value {
        if values.is_empty() {
            return Value::NIL;
        }
        if values.len() == 1 {
            return values[0];
        }
        if values.len() > Self::MAX_WIDTH as usize {
            panic!("Cannot have more than {} bits in a value", Self::MAX_WIDTH);
        }
        let (mut value, mut unknown, mut error) = (0i64, 0i64, 0i64);
        for (i, v) in values.iter().enumerate() {
            let mask = 1i64 << i;
            if *v == Value::TRUE {
                value |= mask;
            } else if *v == Value::FALSE {
                // nothing
            } else if *v == Value::UNKNOWN {
                unknown |= mask;
            } else if *v == Value::ERROR {
                error |= mask;
            } else {
                panic!("unrecognized value {v}");
            }
        }
        Value::create(values.len() as i32, error, unknown, value)
    }

    pub fn create_error(bits: BitWidth) -> Value {
        Value::create(bits.width(), -1, 0, 0)
    }

    pub fn create_unknown(bits: BitWidth) -> Value {
        Value::create(bits.width(), 0, -1, 0)
    }

    pub fn create_known(bits: BitWidth, value: i64) -> Value {
        Value::create(bits.width(), 0, 0, value)
    }

    pub fn create_known_width(bits: i32, value: i64) -> Value {
        Value::create(bits, 0, 0, value)
    }

    pub fn create_known_f32(value: f32) -> Value {
        // `floatToIntBits`: every NaN is the canonical one
        let bits = if value.is_nan() {
            0x7fc0_0000
        } else {
            value.to_bits()
        };
        Value::create(32, 0, 0, i64::from(bits as i32))
    }

    pub fn create_known_f64(value: f64) -> Value {
        // `doubleToLongBits`
        let bits = if value.is_nan() {
            0x7ff8_0000_0000_0000
        } else {
            value.to_bits()
        };
        Value::create(64, 0, 0, bits as i64)
    }

    pub fn create_known_float_bits(bits: BitWidth, value: f64) -> Value {
        Self::create_known_float(bits.width(), value)
    }

    /// `createKnown(int bits, double value)`: 8/16/32/64-bit float encodings, else ERROR.
    pub fn create_known_float(bits: i32, value: f64) -> Value {
        match bits {
            8 => Value::create_known_width(
                8,
                i64::from(mini_float::float_to_mini_float_143(value as f32)),
            ),
            16 => {
                Value::create_known_width(16, i64::from(mini_float::float_to_float16(value as f32)))
            }
            32 => Value::create_known_f32(value as f32),
            64 => Value::create_known_f64(value),
            _ => Value::ERROR,
        }
    }

    /// `Value.radixOfLogString`.
    pub fn radix_of_log_string(width: BitWidth, t: &[u16]) -> i32 {
        let starts = |p: &str| {
            let p: Vec<u16> = p.encode_utf16().collect();
            t.starts_with(&p)
        };
        if starts("0x") {
            16
        } else if starts("0o") {
            8
        } else if starts("0b") || t.len() as i32 == width.width() {
            2
        } else {
            10
        }
    }

    /// `Value.fromLogString` (code originally from Cornell's Logisim). Errors carry the exact
    /// Java message text. Works on UTF-16 code units like Java's `charAt`.
    pub fn from_log_string(width: BitWidth, t: &str) -> Result<Value, JavaException> {
        let err = |m: String| JavaException::Plain(m);
        let cleaned: Vec<u16> = t.encode_utf16().filter(|&c| c != '_' as u16).collect();
        let ch = |i: usize| cleaned[i];
        let starts = |p: &str| {
            let p: Vec<u16> = p.encode_utf16().collect();
            cleaned.starts_with(&p)
        };

        let radix = Self::radix_of_log_string(width, &cleaned);
        let offset: usize = if (radix == 16 && starts("0x"))
            || (radix == 8 && starts("0o"))
            || (radix == 2 && starts("0b"))
        {
            2
        } else if radix == 10 && !cleaned.is_empty() && ch(0) == '-' as u16 {
            1
        } else {
            0
        };

        let n = cleaned.len();
        if n <= offset {
            return Err(err("expected digits".into()));
        }

        let w = width.width();
        let mut value: i64 = 0;
        let mut unknown: i64 = 0;
        let unexpected = |c: u16| {
            err(format!(
                "Unexpected character '{}' in \"{}\"",
                String::from_utf16_lossy(&[c]),
                t
            ))
        };

        for i in offset..n {
            let c = ch(i);
            let d: i32 = if c == 'x' as u16 && radix != 10 {
                -1
            } else if (b'0' as u16..=b'9' as u16).contains(&c) {
                i32::from(c - b'0' as u16)
            } else if (b'a' as u16..=b'f' as u16).contains(&c) {
                0xa + i32::from(c - b'a' as u16)
            } else if (b'A' as u16..=b'F' as u16).contains(&c) {
                0xA + i32::from(c - b'A' as u16)
            } else {
                return Err(unexpected(c));
            };
            if d >= radix {
                return Err(unexpected(c));
            }
            value = value.wrapping_mul(i64::from(radix));
            unknown = unknown.wrapping_mul(i64::from(radix));
            if radix != 10 {
                if d == -1 {
                    unknown |= i64::from(radix - 1);
                } else {
                    value |= i64::from(d);
                }
            } else if d == -1 {
                unknown = unknown.wrapping_add(i64::from(radix - 1));
            } else {
                value = value.wrapping_add(i64::from(d));
            }
        }
        if radix == 10 && ch(0) == '-' as u16 {
            value = value.wrapping_neg();
        }

        let plural = if w != 1 { "s" } else { "" };
        let too_many = |actual: i64, reminder: &str| {
            let did_you_mean = if actual > 0 {
                format!(" did you mean [{actual}]?")
            } else {
                String::new()
            };
            err(format!(
                "Too many bits in \"{t}\" expected {w} bit{plural}{did_you_mean}{reminder}"
            ))
        };
        let nlz = |v: i64| i64::from((v as u64).leading_zeros());

        if w == 64 {
            if ((value & 0x7FFF_FFFF_FFFF_FFFF) >> (w - 1)) != 0 {
                let actual = 64 - nlz(value & 0x7FFF_FFFF_FFFF_FFFF);
                return Err(too_many(actual, ""));
            }
        } else if radix == 10 {
            let max_positive = shl(1, w - 1).wrapping_sub(1);
            let min_negative = shl(1, w - 1).wrapping_neg();
            if value > max_positive || value < min_negative {
                let abs = if value < 0 {
                    value.wrapping_neg()
                } else {
                    value
                };
                let actual = if abs == 0 { 1 } else { 64 - nlz(abs) + 1 };
                return Err(too_many(actual, ""));
            }
            let mask = shl(1, w).wrapping_sub(1);
            value &= mask;
        } else if value.wrapping_shr(w as u32) != 0 {
            let mut actual: i64 = if value == 0 { 1 } else { 64 - nlz(value) };
            let mut reminder = "";
            let owned;
            if radix == 16 && cleaned.len() > 2 {
                actual = (cleaned.len() as i64 - 2) * 4;
                reminder = " Remember that 0x means hex and each hex digit is 4 bits";
            } else if radix == 2 && !cleaned.is_empty() {
                actual = cleaned.len() as i64 - if starts("0b") { 2 } else { 0 };
                reminder = " Remember that 0b means binary and each binary digit is 1 bit";
            } else if radix == 8 && cleaned.len() > 2 {
                actual = (cleaned.len() as i64 - 2) * 3;
                owned = " Remember that 0o means octal and each octal digit is 3 bits";
                reminder = owned;
            }
            return Err(too_many(actual, reminder));
        }

        unknown &= shl(1, w).wrapping_sub(1);
        Ok(Value::create(w, 0, unknown, value))
    }

    /// `Value.repeat`: panics (IllegalArgumentException) if `base` is not 1 bit wide.
    pub fn repeat(base: Value, bits: i32) -> Value {
        if base.width != 1 {
            panic!("first parameter must be one bit");
        }
        if bits == 1 {
            base
        } else {
            // `from_bits(&vec![base; bits])` without the vector
            let n = bits.max(0);
            if n == 0 {
                return Value::NIL;
            }
            if n > Self::MAX_WIDTH {
                panic!("Cannot have more than {} bits in a value", Self::MAX_WIDTH);
            }
            let all = width_mask(n);
            if base == Value::TRUE {
                Value::create(n, 0, 0, all)
            } else if base == Value::FALSE {
                Value::create(n, 0, 0, 0)
            } else if base == Value::UNKNOWN {
                Value::create(n, 0, all, 0)
            } else if base == Value::ERROR {
                Value::create(n, all, 0, 0)
            } else {
                panic!("unrecognized value {base}");
            }
        }
    }

    pub fn repeat_width(base: Value, width: BitWidth) -> Value {
        Self::repeat(base, width.width())
    }

    /// Java `hashCode()`.
    pub fn java_hash_code(&self) -> i32 {
        let mut h = self.width;
        for part in [self.error, self.unknown, self.value] {
            h = h
                .wrapping_mul(31)
                .wrapping_add((part ^ ((part as u64) >> 32) as i64) as i32);
        }
        h
    }

    pub fn width(&self) -> i32 {
        self.width
    }

    pub fn bit_width(&self) -> BitWidth {
        BitWidth::create(self.width)
    }

    pub fn is_error_value(&self) -> bool {
        self.error != 0
    }

    pub fn is_fully_defined(&self) -> bool {
        self.width > 0 && self.error == 0 && self.unknown == 0
    }

    pub fn is_unknown(&self) -> bool {
        if self.width == 64 {
            self.error == 0 && self.unknown == -1
        } else {
            self.error == 0 && self.unknown == shl(1, self.width).wrapping_sub(1)
        }
    }

    /// `get(which)`: out-of-range bit indexes yield ERROR.
    pub fn get(&self, which: i32) -> Value {
        if which < 0 || which >= self.width {
            return Value::ERROR;
        }
        let mask = shl(1, which);
        if self.error & mask != 0 {
            Value::ERROR
        } else if self.unknown & mask != 0 {
            Value::UNKNOWN
        } else if self.value & mask != 0 {
            Value::TRUE
        } else {
            Value::FALSE
        }
    }

    pub fn get_all(&self) -> Vec<Value> {
        (0..self.width).map(|i| self.get(i)).collect()
    }

    /// `set(which, val)`; panics where Java throws RuntimeException.
    pub fn set(&self, which: i32, val: Value) -> Value {
        if val.width != 1 {
            panic!("Cannot set multiple values");
        } else if which < 0 || which >= self.width {
            panic!("Attempt to set outside value's width");
        } else if self.width == 1 {
            val
        } else {
            let mask = !shl(1, which);
            Value::create(
                self.width,
                (self.error & mask) | shl(val.error, which),
                (self.unknown & mask) | shl(val.unknown, which),
                (self.value & mask) | shl(val.value, which),
            )
        }
    }

    pub fn and(&self, other: Value) -> Value {
        if self.width == 1 && other.width == 1 {
            if *self == Value::FALSE || other == Value::FALSE {
                return Value::FALSE;
            }
            if *self == Value::TRUE && other == Value::TRUE {
                return Value::TRUE;
            }
            Value::ERROR
        } else {
            let false0 = !self.value & !self.error & !self.unknown;
            let false1 = !other.value & !other.error & !other.unknown;
            let falses = false0 | false1;
            Value::create(
                self.width.max(other.width),
                (self.error | other.error | self.unknown | other.unknown) & !falses,
                0,
                self.value & other.value,
            )
        }
    }

    pub fn or(&self, other: Value) -> Value {
        if self.width == 1 && other.width == 1 {
            if *self == Value::TRUE || other == Value::TRUE {
                return Value::TRUE;
            }
            if *self == Value::FALSE && other == Value::FALSE {
                return Value::FALSE;
            }
            Value::ERROR
        } else {
            let true0 = self.value & !self.error & !self.unknown;
            let true1 = other.value & !other.error & !other.unknown;
            let trues = true0 | true1;
            Value::create(
                self.width.max(other.width),
                (self.error | other.error | self.unknown | other.unknown) & !trues,
                0,
                self.value | other.value,
            )
        }
    }

    pub fn xor(&self, other: Value) -> Value {
        if self.width <= 1 && other.width <= 1 {
            if *self == Value::ERROR || other == Value::ERROR {
                return Value::ERROR;
            }
            if *self == Value::UNKNOWN || other == Value::UNKNOWN {
                return Value::ERROR;
            }
            if *self == Value::NIL || other == Value::NIL {
                return Value::ERROR;
            }
            if (*self == Value::TRUE) == (other == Value::TRUE) {
                Value::FALSE
            } else {
                Value::TRUE
            }
        } else {
            Value::create(
                self.width.max(other.width),
                self.error | other.error | self.unknown | other.unknown,
                0,
                self.value ^ other.value,
            )
        }
    }

    pub fn not(&self) -> Value {
        if self.width <= 1 {
            if *self == Value::TRUE {
                return Value::FALSE;
            }
            if *self == Value::FALSE {
                return Value::TRUE;
            }
            Value::ERROR
        } else {
            Value::create(self.width, self.error | self.unknown, 0, !self.value)
        }
    }

    /// `and(null)` etc.: a missing operand leaves the receiver unchanged.
    pub fn and_opt(&self, other: Option<Value>) -> Value {
        other.map_or(*self, |o| self.and(o))
    }
    pub fn or_opt(&self, other: Option<Value>) -> Value {
        other.map_or(*self, |o| self.or(o))
    }
    pub fn xor_opt(&self, other: Option<Value>) -> Value {
        other.map_or(*self, |o| self.xor(o))
    }
    pub fn combine_opt(&self, other: Option<Value>) -> Value {
        other.map_or(*self, |o| self.combine(o))
    }

    /// Tri-state buffer: `self` is the enable, `other` the data.
    pub fn controls(&self, other: Value) -> Value {
        if self.width == 1 {
            if *self == Value::FALSE {
                return Value::create(other.width, 0, -1, 0);
            }
            if *self == Value::TRUE || *self == Value::UNKNOWN {
                return other;
            }
            Value::create(other.width, -1, 0, 0)
        } else if self.width != other.width {
            Value::create(other.width, -1, 0, 0)
        } else {
            let enabled = (self.value | self.unknown) & !self.error;
            let disabled = !self.value & !self.unknown & !self.error;
            Value::create(
                other.width,
                self.error | (other.error & !disabled),
                disabled | other.unknown,
                enabled & other.value,
            )
        }
    }

    /// `controls(null)` returns null.
    pub fn controls_opt(&self, other: Option<Value>) -> Option<Value> {
        other.map(|o| self.controls(o))
    }

    /// Wire resolution of two drivers.
    pub fn combine(&self, other: Value) -> Value {
        if *self == Value::NIL {
            return other;
        }
        if other == Value::NIL {
            return *self;
        }
        if self.width == 1 && other.width == 1 {
            if *self == other {
                return *self;
            }
            if *self == Value::UNKNOWN {
                return other;
            }
            if other == Value::UNKNOWN {
                return *self;
            }
            Value::ERROR
        } else if self.width == other.width {
            let disagree = (self.value ^ other.value) & !(self.unknown | other.unknown);
            Value::create(
                self.width,
                self.error | other.error | disagree,
                self.unknown & other.unknown,
                self.value | other.value,
            )
        } else {
            let this_known = !self.unknown & int_width_mask(self.width);
            let other_known = !other.unknown & int_width_mask(other.width);
            let disagree = (self.value ^ other.value) & this_known & other_known;
            Value::create(
                self.width.max(other.width),
                self.error | other.error | disagree,
                !this_known & !other_known,
                self.value | other.value,
            )
        }
    }

    /// `Value.combineLikeWidths`: `drivers` are the `drivenValue`s of the bus connections
    /// (`None` = null). Panics on a width mismatch (Java IllegalArgumentException).
    pub fn combine_like_widths(width: i32, drivers: &[Option<Value>]) -> Value {
        let n = drivers.len();
        for i in 0..n {
            let v = drivers[i];
            if let Some(v) = v.filter(|v| *v != Value::NIL) {
                let (mut error, mut unknown, mut value) = (v.error, v.unknown, v.value);
                for d in &drivers[i + 1..] {
                    let Some(v) = d.filter(|v| *v != Value::NIL) else {
                        continue;
                    };
                    if v.width != width {
                        // Java throws IllegalArgumentException("INTERNAL ERROR: mismatched widths
                        // in Value.combineLikeWidths") here; the port skips that driver instead
                        // of aborting the whole simulation.
                        continue;
                    }
                    let disagree = (value ^ v.value) & !(unknown | v.unknown);
                    error |= v.error | disagree;
                    unknown &= v.unknown;
                    value |= v.value;
                }
                return Value::create(width, error, unknown, value);
            }
        }
        Value::create_unknown(BitWidth::create(width))
    }

    pub fn compatible(&self, other: &Value) -> bool {
        self.width == other.width
            && self.error == other.error
            && self.value == (other.value & !self.unknown)
            && self.unknown == (other.unknown | self.unknown)
    }

    pub fn extend_width(&self, new_width: i32, others: Value) -> Value {
        if self.width == new_width {
            return *self;
        }
        let mask_inverse = if self.width == 64 {
            0
        } else {
            shl(-1, self.width)
        };
        if others == Value::ERROR {
            Value::create(
                new_width,
                self.error | mask_inverse,
                self.unknown,
                self.value,
            )
        } else if others == Value::FALSE {
            Value::create(new_width, self.error, self.unknown, self.value)
        } else if others == Value::TRUE {
            Value::create(
                new_width,
                self.error,
                self.unknown,
                self.value | mask_inverse,
            )
        } else {
            Value::create(
                new_width,
                self.error,
                self.unknown | mask_inverse,
                self.value,
            )
        }
    }

    /// `Value.equal(a, b)`: null and NIL are interchangeable.
    pub fn equal(a: Option<Value>, b: Option<Value>) -> bool {
        let nil = |v: Option<Value>| v.is_none() || v == Some(Value::NIL);
        if nil(a) && nil(b) {
            return true;
        }
        matches!((a, b), (Some(a), Some(b)) if a == b)
    }

    /// Wherever `self` is unknown, take the corresponding bit of `other`.
    pub fn pull_towards_bits(&self, other: Value) -> Value {
        if self.width <= 0 || self.unknown == 0 || other.width <= 0 {
            return *self;
        }
        let e = self.error | (self.unknown & other.error);
        let v = self.value | (self.unknown & other.value);
        let u = self.unknown
            & (other.unknown
                | if other.width == 64 {
                    0
                } else {
                    shl(-1, other.width)
                });
        Value::create(self.width, e, u, v)
    }

    /// Wherever `self` is unknown, use `bit`. Panics (IllegalArgumentException) on a bad bit.
    pub fn pull_each_bit_towards(&self, bit: Value) -> Value {
        if self.width <= 0 || self.unknown == 0 || bit.width <= 0 {
            return *self;
        }
        if bit == Value::ERROR {
            Value::create(self.width, self.error | self.unknown, 0, self.value)
        } else if bit == Value::TRUE {
            Value::create(self.width, self.error, 0, self.value | self.unknown)
        } else if bit == Value::FALSE {
            Value::create(self.width, self.error, 0, self.value)
        } else if bit == Value::UNKNOWN {
            *self
        } else {
            panic!("pull value must be 1, 0, X, or E");
        }
    }

    /// `getColor()` with the light-theme defaults of `AppPreferences` (theme switching later).
    pub fn color(&self) -> crate::gfx::Color {
        use crate::gfx::Color;
        if self.error != 0 {
            Color::from_rgb(0xC00000)
        } else if self.width == 0 {
            Color::from_rgb(0x808080)
        } else if self.width == 1 {
            if *self == Value::UNKNOWN {
                Color::from_rgb(0x2828FF)
            } else if *self == Value::TRUE {
                Color::from_rgb(0x00D200)
            } else {
                Color::from_rgb(0x006400)
            }
        } else {
            Color::from_rgb(0x000000)
        }
    }

    // ---- conversions ----

    /// The raw `value` field (unknown and error bits hold 0), used by `toBigInteger`.
    /// (error, unknown, value) masks (used by the fast simulation mode to find changed bits).
    pub(crate) fn masks(&self) -> (i64, i64, i64) {
        (self.error, self.unknown, self.value)
    }

    pub fn raw_value(&self) -> i64 {
        self.value
    }

    pub fn to_long_value(&self) -> i64 {
        if self.error != 0 || self.unknown != 0 {
            -1
        } else {
            self.value
        }
    }

    pub fn to_sign_extended_long_value(&self) -> i64 {
        if self.error != 0 || self.unknown != 0 {
            return -1;
        }
        let shift = (64 - self.width) as u32;
        self.value.wrapping_shl(shift).wrapping_shr(shift)
    }

    /// `toBigInteger(unsigned)`; the result always fits in an `i128`.
    pub fn to_big_integer(&self, unsigned: bool) -> i128 {
        let mask = width_mask(self.width);
        let mut value = self.value & mask;
        if unsigned {
            return i128::from(value as u64);
        }
        if value.wrapping_shr((self.width - 1) as u32) != 0 {
            value |= !mask;
        }
        i128::from(value)
    }

    pub fn to_float_value(&self) -> f32 {
        if self.error != 0 || self.unknown != 0 || self.width != 32 {
            return f32::NAN;
        }
        f32::from_bits(self.value as i32 as u32)
    }

    pub fn to_double_value(&self) -> f64 {
        if self.error != 0 || self.unknown != 0 || self.width != 64 {
            return f64::NAN;
        }
        f64::from_bits(self.value as u64)
    }

    pub fn to_float_value_from_fp16(&self) -> f32 {
        if self.error != 0 || self.unknown != 0 || self.width != 16 {
            return f32::NAN;
        }
        mini_float::float16_to_float(self.value as i16)
    }

    pub fn to_float_value_from_fp8(&self) -> f32 {
        if self.error != 0 || self.unknown != 0 || self.width != 8 {
            return f32::NAN;
        }
        mini_float::mini_float_143_to_float(self.value as i8)
    }

    pub fn to_double_value_from_any_float(&self) -> f64 {
        match self.width {
            8 => f64::from(self.to_float_value_from_fp8()),
            16 => f64::from(self.to_float_value_from_fp16()),
            32 => f64::from(self.to_float_value()),
            64 => self.to_double_value(),
            _ => f64::NAN,
        }
    }

    pub fn to_string_from_float_value(&self) -> String {
        match self.width {
            8 => java::float_to_string(self.to_float_value_from_fp8()),
            16 => java::float_to_string(self.to_float_value_from_fp16()),
            32 => java::float_to_string(self.to_float_value()),
            64 => java::double_to_string(self.to_double_value()),
            _ => "NaN".into(),
        }
    }

    // ---- text ----

    fn one_bit_char(&self) -> char {
        if self.error != 0 {
            ValueChars::error_char()
        } else if self.unknown != 0 {
            ValueChars::unknown_char()
        } else if self.value != 0 {
            ValueChars::true_char()
        } else {
            ValueChars::false_char()
        }
    }

    /// `toString()` (also `toDisplayString()`): bits MSB first, a space every 4 bits.
    fn grouped_string(&self) -> String {
        match self.width {
            0 => ValueChars::dont_care_char().to_string(),
            1 => self.one_bit_char().to_string(),
            _ => {
                let mut ret = String::new();
                for i in (0..self.width).rev() {
                    ret.push_str(&self.get(i).to_string());
                    if i % 4 == 0 && i != 0 {
                        ret.push(' ');
                    }
                }
                ret
            }
        }
    }

    pub fn to_display_string(&self) -> String {
        self.grouped_string()
    }

    /// `toBinaryString()`: like `toString()` but without grouping spaces.
    pub fn to_binary_string(&self) -> String {
        match self.width {
            0 => ValueChars::dont_care_char().to_string(),
            1 => self.one_bit_char().to_string(),
            _ => (0..self.width)
                .rev()
                .map(|i| self.get(i).to_string())
                .collect(),
        }
    }

    pub fn to_decimal_string(&self, signed: bool) -> String {
        if self.width == 0 {
            return ValueChars::dont_care_char().to_string();
        }
        if self.is_error_value() {
            return ValueChars::error_char().to_string();
        }
        if !self.is_fully_defined() {
            return ValueChars::unknown_char().to_string();
        }
        let mask = ((-1i64) as u64 >> (64 - self.width) as u32) as i64;
        let mut val = self.to_long_value() & mask;
        if signed {
            if val.wrapping_shr((self.width - 1) as u32) != 0 {
                val |= !mask;
            }
            val.to_string()
        } else {
            java::long_to_unsigned_string(val)
        }
    }

    pub fn to_display_string_radix(&self, radix: i32) -> String {
        match radix {
            2 => self.to_display_string(),
            8 => self.to_octal_string(),
            16 => self.to_hex_string(),
            _ => {
                if self.width == 0 {
                    return ValueChars::dont_care_char().to_string();
                }
                if self.is_error_value() {
                    return ValueChars::error_char().to_string();
                }
                if !self.is_fully_defined() {
                    return ValueChars::unknown_char().to_string();
                }
                java::long_to_string_radix(self.to_long_value(), radix as u32)
            }
        }
    }

    fn digit_string(&self, bits_per_digit: i32, radix: u32) -> String {
        if self.width <= 1 {
            return self.to_string();
        }
        let vals = self.get_all();
        let len = vals.len() as i32;
        let count = (len + bits_per_digit - 1) / bits_per_digit;
        let mut out = String::new();
        for i in 0..count {
            let k = count - 1 - i;
            let first = bits_per_digit * k;
            let last = len.min(bits_per_digit * (k + 1));
            let mut v: u32 = 0;
            let mut c = ' ';
            for j in (first..last).rev() {
                let b = vals[j as usize];
                if b == Value::ERROR {
                    c = ValueChars::error_char();
                    break;
                }
                if b == Value::UNKNOWN {
                    c = ValueChars::unknown_char();
                    break;
                }
                v *= 2;
                if b == Value::TRUE {
                    v += 1;
                }
            }
            if c == ' ' {
                c = java::for_digit(v, radix);
            }
            out.push(c);
        }
        out
    }

    pub fn to_hex_string(&self) -> String {
        self.digit_string(4, 16)
    }

    pub fn to_octal_string(&self) -> String {
        self.digit_string(3, 8)
    }
}

/// `toString()`.
impl std::fmt::Display for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.grouped_string())
    }
}
