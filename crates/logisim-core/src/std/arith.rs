//! Port of `std.arith`: Adder, Subtractor, Multiplier, Divider, Negator, Comparator, Shifter.
//!
//! Also: Absolute, MinMax, SquareRoot, Exponentiator (here as `ArithKind`s) and BitAdder / BitFinder
//! (`bit_adder_*`, `bit_finder_*`).
//! `BigInteger` arithmetic is done with wrapping 128-bit integers: the results are only ever
//! read through `longValue()` (the low 64 bits), which wrapping arithmetic reproduces.

use crate::circuit::PortType;
use crate::data::{BitWidth, Bounds, Direction, Location, Value};
use crate::gfx::{Color, Graphics};
use crate::std::gates::PaintInfo;
use crate::std::memory::{draw_port, draw_port_label};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArithKind {
    Adder,
    Subtractor,
    Multiplier,
    Divider,
    Negator,
    Comparator,
    Shifter,
    Absolute,
    MinMax,
    SquareRoot,
    Exponentiator,
}

impl ArithKind {
    pub const ALL: [ArithKind; 11] = [
        ArithKind::Adder,
        ArithKind::Subtractor,
        ArithKind::Multiplier,
        ArithKind::Divider,
        ArithKind::Negator,
        ArithKind::Comparator,
        ArithKind::Shifter,
        ArithKind::Absolute,
        ArithKind::MinMax,
        ArithKind::SquareRoot,
        ArithKind::Exponentiator,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ArithKind::Adder => "Adder",
            ArithKind::Subtractor => "Subtractor",
            ArithKind::Multiplier => "Multiplier",
            ArithKind::Divider => "Divider",
            ArithKind::Negator => "Negator",
            ArithKind::Comparator => "Comparator",
            ArithKind::Shifter => "Shifter",
            ArithKind::Absolute => "Absolute",
            ArithKind::MinMax => "MinMax",
            ArithKind::SquareRoot => "SquareRoot",
            ArithKind::Exponentiator => "Exponentiator",
        }
    }

    pub fn display_key(self) -> &'static str {
        match self {
            ArithKind::Adder => "adderComponent",
            ArithKind::Subtractor => "subtractorComponent",
            ArithKind::Multiplier => "multiplierComponent",
            ArithKind::Divider => "dividerComponent",
            ArithKind::Negator => "negatorComponent",
            ArithKind::Comparator => "comparatorComponent",
            ArithKind::Shifter => "shifterComponent",
            ArithKind::Absolute => "absoluteComponent",
            ArithKind::MinMax => "minMaxComponent",
            ArithKind::SquareRoot => "squareRootComponent",
            ArithKind::Exponentiator => "exponentiatorComponent",
        }
    }

    /// Whether the component has a `mode` attribute.
    pub fn has_mode(self) -> bool {
        matches!(
            self,
            ArithKind::Multiplier
                | ArithKind::Divider
                | ArithKind::Comparator
                | ArithKind::MinMax
                | ArithKind::Exponentiator
        )
    }
}

/// `mode` attribute: two's complement, unsigned, or (multiplier only) signed x unsigned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Signed,
    SignedUnsigned,
    Unsigned,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::Signed => "twosComplement",
            Mode::SignedUnsigned => "signedUnsigned",
            Mode::Unsigned => "unsigned",
        }
    }
    pub fn parse(s: &str) -> Option<Mode> {
        Some(match s {
            "twosComplement" => Mode::Signed,
            "signedUnsigned" => Mode::SignedUnsigned,
            "unsigned" => Mode::Unsigned,
            _ => return None,
        })
    }
}

/// `Shifter.ATTR_SHIFT`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shift {
    LogicalLeft,
    LogicalRight,
    ArithmeticRight,
    RollLeft,
    RollRight,
}

impl Shift {
    pub fn name(self) -> &'static str {
        match self {
            Shift::LogicalLeft => "ll",
            Shift::LogicalRight => "lr",
            Shift::ArithmeticRight => "ar",
            Shift::RollLeft => "rl",
            Shift::RollRight => "rr",
        }
    }
    pub fn parse(s: &str) -> Option<Shift> {
        Some(match s {
            "ll" => Shift::LogicalLeft,
            "lr" => Shift::LogicalRight,
            "ar" => Shift::ArithmeticRight,
            "rl" => Shift::RollLeft,
            "rr" => Shift::RollRight,
            _ => return None,
        })
    }
    pub fn display_key(self) -> &'static str {
        match self {
            Shift::LogicalLeft => "shiftLogicalLeft",
            Shift::LogicalRight => "shiftLogicalRight",
            Shift::ArithmeticRight => "shiftArithmeticRight",
            Shift::RollLeft => "shiftRollLeft",
            Shift::RollRight => "shiftRollRight",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ArithAttributes {
    pub width: BitWidth,
    pub mode: Mode,
    pub shift: Shift,
}

impl ArithAttributes {
    /// Factory defaults per component.
    pub fn new(kind: ArithKind) -> ArithAttributes {
        ArithAttributes {
            width: BitWidth::create(if kind == ArithKind::Exponentiator {
                32
            } else {
                8
            }),
            mode: match kind {
                ArithKind::Comparator => Mode::Signed,
                _ => Mode::Unsigned,
            },
            shift: Shift::LogicalLeft,
        }
    }

    /// `Shifter.SHIFT_BITS_ATTR`: bits needed for the shift distance.
    pub fn shift_bits(&self) -> i32 {
        let data = self.width.width();
        let mut shift = 1;
        while (1i64 << shift) < i64::from(data) {
            shift += 1;
        }
        shift
    }
}

pub const IN0: usize = 0;
pub const IN1: usize = 1;
pub const OUT: usize = 2;
pub const C_IN: usize = 3;
pub const C_OUT: usize = 4;
/// Comparator outputs.
pub const GT: usize = 2;
pub const EQ: usize = 3;
pub const LT: usize = 4;
/// Divider: upper input / remainder output.
pub const UPPER: usize = 3;
pub const REM: usize = 4;
/// Negator.
pub const NEG_IN: usize = 0;
pub const NEG_OUT: usize = 1;
const PER_DELAY: i32 = 1;

pub fn offset_bounds(_kind: ArithKind) -> Bounds {
    Bounds::create(-40, -20, 40, 40)
}

pub fn ports(kind: ArithKind, a: &ArithAttributes) -> Vec<(Location, PortType, BitWidth)> {
    let l = |x, y| Location::create(x, y, true);
    let w = a.width;
    let one = BitWidth::ONE;
    match kind {
        ArithKind::Adder | ArithKind::Subtractor => vec![
            (l(-40, -10), PortType::Input, w),
            (l(-40, 10), PortType::Input, w),
            (l(0, 0), PortType::Output, w),
            (l(-20, -20), PortType::Input, one),
            (l(-20, 20), PortType::Output, one),
        ],
        ArithKind::Multiplier | ArithKind::Divider => vec![
            (l(-40, -10), PortType::Input, w),
            (l(-40, 10), PortType::Input, w),
            (l(0, 0), PortType::Output, w),
            (l(-20, -20), PortType::Input, w),
            (l(-20, 20), PortType::Output, w),
        ],
        ArithKind::Negator => vec![
            (l(-40, 0), PortType::Input, w),
            (l(0, 0), PortType::Output, w),
        ],
        ArithKind::Comparator => vec![
            (l(-40, -10), PortType::Input, w),
            (l(-40, 10), PortType::Input, w),
            (l(0, -10), PortType::Output, one),
            (l(0, 0), PortType::Output, one),
            (l(0, 10), PortType::Output, one),
        ],
        ArithKind::Shifter => vec![
            (l(-40, -10), PortType::Input, w),
            (
                l(-40, 10),
                PortType::Input,
                BitWidth::create(a.shift_bits()),
            ),
            (l(0, 0), PortType::Output, w),
        ],
        ArithKind::Absolute => vec![
            (l(-40, 0), PortType::Input, w),
            (l(0, 0), PortType::Output, w),
            (l(-20, 20), PortType::Output, one),
        ],
        ArithKind::MinMax => vec![
            (l(-40, -10), PortType::Input, w),
            (l(-40, 10), PortType::Input, w),
            (l(0, -10), PortType::Output, w),
            (l(0, 10), PortType::Output, w),
        ],
        ArithKind::SquareRoot => vec![
            (l(-40, 0), PortType::Input, w),
            (l(0, 0), PortType::Output, w),
            (l(-20, -20), PortType::Input, w),
            (l(-20, 20), PortType::Output, w),
        ],
        ArithKind::Exponentiator => vec![
            (l(-40, -10), PortType::Input, w),
            (l(-40, 10), PortType::Input, w),
            (l(0, 0), PortType::Output, w),
            (l(-20, 20), PortType::Output, w),
        ],
    }
}

/// `Absolute.propagate`: (|in|, overflow)
#[allow(unused_assignments)]
fn absolute(input: Value) -> (Value, Value) {
    if input.is_fully_defined() {
        let val = input.to_sign_extended_long_value();
        let result = if val < 0 { val.wrapping_neg() } else { val };
        let out = Value::create_known(input.bit_width(), result);
        let overflow = if out.to_sign_extended_long_value() < 0 {
            Value::TRUE
        } else {
            Value::FALSE
        };
        (out, overflow)
    } else {
        let mut bits = input.get_all();
        let mut fill = Value::FALSE;
        let mut pos = 0;
        while pos < bits.len() {
            if bits[pos] == Value::FALSE {
                bits[pos] = fill;
            } else if bits[pos] == Value::TRUE {
                if fill != Value::FALSE {
                    bits[pos] = fill;
                }
                pos += 1;
                break;
            } else if bits[pos] == Value::ERROR {
                fill = Value::ERROR;
            } else if fill == Value::FALSE {
                fill = bits[pos];
            } else {
                bits[pos] = fill;
            }
            pos += 1;
        }
        (Value::from_bits(&bits), Value::ERROR)
    }
}

/// `MinMax.propagate`: (min, max)
fn min_max(width: BitWidth, a: Value, b: Value, unsigned: bool) -> (Value, Value) {
    if a.is_fully_defined() && b.is_fully_defined() {
        let (min_val, max_val);
        if unsigned {
            let (av, bv) = (a.to_long_value() as u64, b.to_long_value() as u64);
            min_val = if av < bv { av } else { bv } as i64;
            max_val = if av > bv { av } else { bv } as i64;
        } else {
            let (av, bv) = (
                a.to_sign_extended_long_value(),
                b.to_sign_extended_long_value(),
            );
            min_val = av.min(bv);
            max_val = av.max(bv);
        }
        (
            Value::create_known_width(width.width(), min_val),
            Value::create_known_width(width.width(), max_val),
        )
    } else {
        (Value::create_error(width), Value::create_error(width))
    }
}

/// floor(sqrt(n)) of a 128-bit number.
fn isqrt(n: u128) -> u128 {
    if n < 2 {
        return n;
    }
    let mut x = (n as f64).sqrt() as u128;
    // fix the double rounding error
    while x.checked_mul(x).is_none_or(|v| v > n) {
        x -= 1;
    }
    while (x + 1).checked_mul(x + 1).is_some_and(|v| v <= n) {
        x += 1;
    }
    x
}

/// `SquareRoot.computeResult`: (root, remainder)
pub fn square_root(width: BitWidth, a: Value, upper: Value) -> (Value, Value) {
    let w = width.width();
    let upper = if upper == Value::NIL || upper.is_unknown() {
        Value::create_known(width, 0)
    } else {
        upper
    };
    if a.is_fully_defined() && upper.is_fully_defined() {
        if w <= 26 {
            let num = (upper.to_long_value() << w) | a.to_long_value();
            let root = (num as f64).sqrt() as i64;
            let rem = num - root * root;
            return (
                Value::create_known(width, root),
                Value::create_known(width, rem),
            );
        }
        let uu = u128::from(upper.to_long_value() as u64);
        let aa = u128::from(a.to_long_value() as u64);
        let num = (uu << w) | aa;
        let root = isqrt(num);
        let rem = num - root * root;
        (
            Value::create_known(width, root as u64 as i64),
            Value::create_known(width, rem as u64 as i64),
        )
    } else if a.is_error_value() || upper.is_error_value() {
        (Value::create_error(width), Value::create_error(width))
    } else {
        (Value::create_unknown(width), Value::create_unknown(width))
    }
}

/// `Exponentiator.pow`
fn pow(base: i64, exponent: i64) -> i64 {
    if exponent < 0 {
        return 0;
    }
    let (mut result, mut b, mut e) = (1i64, base, exponent as u64);
    while e != 0 {
        if e & 1 != 0 {
            result = result.wrapping_mul(b);
        }
        e >>= 1;
        if e != 0 {
            b = b.wrapping_mul(b);
        }
    }
    result
}

/// `Exponentiator.computePower`: (low, high)
pub fn compute_power(width: BitWidth, a: Value, b: Value, unsigned: bool) -> (Value, Value) {
    let w = width.width();
    if a.is_fully_defined() && b.is_fully_defined() {
        if a.to_long_value() == 1 {
            return (Value::create_known(width, 1), Value::create_known(width, 0));
        }
        if w <= 32 && !unsigned {
            let aa = a.to_sign_extended_long_value();
            let bb = b.to_sign_extended_long_value();
            let rr = pow(aa, bb);
            let lo = rr & ((1i64 << w) - 1);
            let hi = rr >> w;
            return (
                Value::create_known(width, lo),
                Value::create_known(width, hi),
            );
        }
        let aa = to_big(&a, unsigned);
        let bb = to_big(&b, unsigned);
        if bb < 0 {
            return (Value::create_known(width, 0), Value::create_known(width, 0));
        }
        // modPow(bb, 2^(2w)) with wrapping 128-bit arithmetic
        let mask: u128 = if 2 * w >= 128 {
            u128::MAX
        } else {
            (1u128 << (2 * w)) - 1
        };
        let mut base = (aa as u128) & mask;
        let (mut result, mut e) = (1u128 & mask, bb as u128);
        while e != 0 {
            if e & 1 != 0 {
                result = result.wrapping_mul(base) & mask;
            }
            e >>= 1;
            if e != 0 {
                base = base.wrapping_mul(base) & mask;
            }
        }
        let lo = result as u64 as i64;
        let hi = (result >> w) as u64 as i64;
        (
            Value::create_known(width, lo),
            Value::create_known(width, hi),
        )
    } else if a.is_error_value() || b.is_error_value() {
        (Value::create_error(width), Value::create_error(width))
    } else {
        (Value::create_unknown(width), Value::create_unknown(width))
    }
}

/// `Adder.computeSum`
pub fn compute_sum(width: BitWidth, a: Value, b: Value, c_in: Value) -> (Value, Value) {
    let w = width.width();
    let c_in = if c_in == Value::UNKNOWN || c_in == Value::NIL {
        Value::FALSE
    } else {
        c_in
    };
    if a.is_fully_defined() && b.is_fully_defined() && c_in.is_fully_defined() {
        if w == 64 {
            let ax = a.to_long_value();
            let bx = b.to_long_value();
            let cx = c_in.to_long_value();
            let mask = !(1i64 << 63);
            let a_last = ax < 0;
            let b_last = bx < 0;
            let c_in_last = (ax & mask).wrapping_add(bx & mask).wrapping_add(cx) < 0;
            let c_out = (a_last && b_last) || (a_last && c_in_last) || (b_last && c_in_last);
            let sum = a
                .to_long_value()
                .wrapping_add(b.to_long_value())
                .wrapping_add(c_in.to_long_value());
            (
                Value::create_known(width, sum),
                if c_out { Value::TRUE } else { Value::FALSE },
            )
        } else {
            let sum = a
                .to_long_value()
                .wrapping_add(b.to_long_value())
                .wrapping_add(c_in.to_long_value());
            (
                Value::create_known(width, sum),
                if (sum >> w) & 1 == 0 {
                    Value::FALSE
                } else {
                    Value::TRUE
                },
            )
        }
    } else {
        let mut bits = Vec::with_capacity(w as usize);
        let mut carry = c_in;
        for i in 0..w {
            if carry == Value::ERROR {
                bits.push(Value::ERROR);
            } else if carry == Value::UNKNOWN {
                bits.push(Value::UNKNOWN);
            } else {
                let ab = a.get(i);
                let bb = b.get(i);
                if ab == Value::ERROR || bb == Value::ERROR {
                    bits.push(Value::ERROR);
                    carry = Value::ERROR;
                } else if ab == Value::UNKNOWN || bb == Value::UNKNOWN {
                    bits.push(Value::UNKNOWN);
                    carry = Value::UNKNOWN;
                } else {
                    let sum = i32::from(ab == Value::TRUE)
                        + i32::from(bb == Value::TRUE)
                        + i32::from(carry == Value::TRUE);
                    bits.push(if sum & 1 == 1 {
                        Value::TRUE
                    } else {
                        Value::FALSE
                    });
                    carry = if sum >= 2 { Value::TRUE } else { Value::FALSE };
                }
            }
        }
        (Value::from_bits(&bits), carry)
    }
}

/// `Value.toBigInteger(unsigned)` as a wrapping 128-bit integer.
fn to_big(v: &Value, unsigned: bool) -> i128 {
    // the raw `value` field (unknown/error bits hold 0), masked to the width
    let raw = v.raw_value();
    let width = v.width();
    let mask: i64 = if width == 64 { -1 } else { !(-1i64 << width) };
    let value = raw & mask;
    if unsigned {
        i128::from(value as u64)
    } else {
        // `BigInteger(byte[])` of the two's complement bytes: sign-extend from bit 63 of the
        // *masked* value (not from the width), as the Java code does
        i128::from(value)
    }
}

fn find_error(vals: &[Value]) -> usize {
    vals.iter()
        .position(|v| v.is_error_value())
        .unwrap_or(vals.len())
}

fn find_unknown(vals: &[Value]) -> usize {
    vals.iter()
        .position(|v| !v.is_fully_defined())
        .unwrap_or(vals.len())
}

/// `Multiplier.computeProduct`
pub fn compute_product(
    width: BitWidth,
    a: Value,
    b: Value,
    c_in: Value,
    unsigned_a: bool,
    unsigned_b: bool,
) -> (Value, Value) {
    let w = width.width();
    let c_in = if c_in == Value::NIL || c_in.is_unknown() {
        Value::create_known(width, 0)
    } else {
        c_in
    };
    if a.is_fully_defined() && b.is_fully_defined() && c_in.is_fully_defined() {
        if w <= 32 {
            let aa = if unsigned_a {
                a.to_long_value()
            } else {
                a.to_sign_extended_long_value()
            };
            let bb = if unsigned_b {
                b.to_long_value()
            } else {
                b.to_sign_extended_long_value()
            };
            let cc = if unsigned_a && unsigned_b {
                c_in.to_long_value()
            } else {
                c_in.to_sign_extended_long_value()
            };
            let rr = aa.wrapping_mul(bb).wrapping_add(cc);
            return (
                Value::create_known(width, rr),
                Value::create_known(width, rr >> w),
            );
        }
        let aa = to_big(&a, unsigned_a);
        let bb = to_big(&b, unsigned_b);
        let cc = to_big(&c_in, unsigned_a && unsigned_b);
        let rr = aa.wrapping_mul(bb).wrapping_add(cc);
        let lo = rr as i64;
        let hi = (rr >> w) as i64;
        (
            Value::create_known(width, lo),
            Value::create_known(width, hi),
        )
    } else {
        let avals = a.get_all();
        let bvals = b.get_all();
        let cvals = c_in.get_all();
        let known = find_unknown(&avals)
            .min(find_unknown(&bvals))
            .min(find_unknown(&cvals));
        let error = find_error(&avals)
            .min(find_error(&bvals))
            .min(find_error(&cvals));
        let aa = to_big(&a, unsigned_a);
        let bb = to_big(&b, unsigned_b);
        let cc = to_big(&c_in, unsigned_a && unsigned_b);
        let rr = aa.wrapping_mul(bb).wrapping_add(cc);
        let ret = rr as i64;
        let mut bits = Vec::with_capacity(w as usize);
        for i in 0..w {
            let i = i as usize;
            if i < known {
                // QUIRK (kept): `1 << i` is an int shift (the count wraps modulo 32)
                let m = i64::from(1i32.wrapping_shl(i as u32));
                bits.push(if ret & m != 0 {
                    Value::TRUE
                } else {
                    Value::FALSE
                });
            } else if i < error {
                bits.push(Value::UNKNOWN);
            } else {
                bits.push(Value::ERROR);
            }
        }
        (
            Value::from_bits(&bits),
            if (error as i32) < w {
                Value::create_error(width)
            } else {
                Value::create_unknown(width)
            },
        )
    }
}

/// `Divider.computeResult`
pub fn compute_result(
    width: BitWidth,
    a: Value,
    b: Value,
    upper: Value,
    unsigned: bool,
) -> (Value, Value) {
    let w = width.width();
    let has_upper = !(upper == Value::NIL || upper.is_unknown());
    let upper = if has_upper {
        upper
    } else {
        Value::create_known(width, 0)
    };
    if a.is_fully_defined() && b.is_fully_defined() && upper.is_fully_defined() {
        if w <= 32 {
            if unsigned {
                let bb = b.to_long_value();
                let den = if bb == 0 { 1 } else { bb };
                let num = if has_upper {
                    (upper.to_long_value().wrapping_shl(w as u32)) | a.to_long_value()
                } else {
                    a.to_long_value()
                };
                let res = (num as u64) / (den as u64);
                let rem = (num as u64) % (den as u64);
                return (
                    Value::create_known(width, res as i64),
                    Value::create_known(width, rem as i64),
                );
            } else {
                let bb = b.to_sign_extended_long_value();
                let den = if bb == 0 { 1 } else { bb };
                let num = if has_upper {
                    (upper.to_sign_extended_long_value().wrapping_shl(w as u32)) | a.to_long_value()
                } else {
                    a.to_sign_extended_long_value()
                };
                let res = num.wrapping_div(den);
                let rem = num.wrapping_rem(den);
                return (
                    Value::create_known(width, res),
                    Value::create_known(width, rem),
                );
            }
        }
        // BigInteger path
        if unsigned {
            let bb = to_big(&b, true) as u128;
            let den = if bb == 0 { 1 } else { bb };
            let num = if has_upper {
                ((to_big(&upper, true) as u128).wrapping_shl(w as u32)) | (to_big(&a, true) as u128)
            } else {
                to_big(&a, true) as u128
            };
            (
                Value::create_known(width, (num / den) as i64),
                Value::create_known(width, (num % den) as i64),
            )
        } else {
            let bb = to_big(&b, false);
            let den = if bb == 0 { 1 } else { bb };
            let num = if has_upper {
                (to_big(&upper, false).wrapping_shl(w as u32)) | to_big(&a, true)
            } else {
                to_big(&a, false)
            };
            (
                Value::create_known(width, num.wrapping_div(den) as i64),
                Value::create_known(width, num.wrapping_rem(den) as i64),
            )
        }
    } else if a.is_error_value() || b.is_error_value() || upper.is_error_value() {
        (Value::create_error(width), Value::create_error(width))
    } else {
        (Value::create_unknown(width), Value::create_unknown(width))
    }
}

/// `Negator.propagate`
fn negate(input: Value) -> Value {
    if input.is_fully_defined() {
        Value::create_known(
            BitWidth::create(input.width()),
            input.to_long_value().wrapping_neg(),
        )
    } else {
        let mut bits = input.get_all();
        let mut fill = Value::FALSE;
        let mut pos = 0;
        while pos < bits.len() {
            if bits[pos] == Value::FALSE {
                bits[pos] = fill;
            } else if bits[pos] == Value::TRUE {
                if fill != Value::FALSE {
                    bits[pos] = fill;
                }
                pos += 1;
                break;
            } else if bits[pos] == Value::ERROR {
                fill = Value::ERROR;
            } else if fill == Value::FALSE {
                fill = bits[pos];
            } else {
                bits[pos] = fill;
            }
            pos += 1;
        }
        while pos < bits.len() {
            if bits[pos] == Value::TRUE {
                bits[pos] = Value::FALSE;
            } else if bits[pos] == Value::FALSE {
                bits[pos] = Value::TRUE;
            }
            pos += 1;
        }
        Value::from_bits(&bits)
    }
}

/// `Comparator.propagate`: (gt, eq, lt)
fn compare(a: &Value, b: &Value, signed: bool) -> (Value, Value, Value) {
    let (mut gt, mut eq, mut lt) = (Value::FALSE, Value::TRUE, Value::FALSE);
    let ax = a.get_all();
    let bx = b.get_all();
    let maxlen = ax.len().max(bx.len());
    for pos in (0..maxlen).rev() {
        let mut ab = if pos < ax.len() {
            ax[pos]
        } else {
            Value::ERROR
        };
        let mut bb = if pos < bx.len() {
            bx[pos]
        } else {
            Value::ERROR
        };
        if pos + 1 == ax.len() && ab != bb && signed {
            std::mem::swap(&mut ab, &mut bb);
        }
        if ab == Value::ERROR || bb == Value::ERROR {
            gt = Value::ERROR;
            eq = Value::ERROR;
            lt = Value::ERROR;
            break;
        } else if ab == Value::UNKNOWN || bb == Value::UNKNOWN {
            gt = Value::UNKNOWN;
            eq = Value::UNKNOWN;
            lt = Value::UNKNOWN;
            break;
        } else if ab != bb {
            eq = Value::FALSE;
            if ab == Value::TRUE {
                gt = Value::TRUE;
            } else {
                lt = Value::TRUE;
            }
            break;
        }
    }
    (gt, eq, lt)
}

/// `Shifter.propagate`
fn shift(a: &ArithAttributes, vx: Value, vd: Value) -> Value {
    let width = a.width;
    let bits = width.width();
    if vd.is_fully_defined() && vx.width() == bits {
        let mut d = vd.to_long_value() as i32;
        if d == 0 {
            vx
        } else if vx.is_fully_defined() {
            let x = vx.to_long_value();
            let y: i64 = match a.shift {
                Shift::LogicalRight => ((x as u64).wrapping_shr(d as u32)) as i64,
                Shift::ArithmeticRight => {
                    if d >= bits {
                        d = bits - 1;
                    }
                    (x.wrapping_shr(d as u32))
                        | ((x.wrapping_shl((64 - bits) as u32))
                            .wrapping_shr((64 - bits + d) as u32))
                }
                Shift::RollRight => {
                    if d >= bits {
                        d -= bits;
                    }
                    ((x as u64).wrapping_shr(d as u32)) as i64 | x.wrapping_shl((bits - d) as u32)
                }
                Shift::RollLeft => {
                    if d >= bits {
                        d -= bits;
                    }
                    x.wrapping_shl(d as u32) | ((x as u64).wrapping_shr((bits - d) as u32)) as i64
                }
                Shift::LogicalLeft => x.wrapping_shl(d as u32),
            };
            Value::create_known(width, y)
        } else {
            let x = vx.get_all();
            let n = bits as usize;
            let mut y = vec![Value::FALSE; n];
            let mut d = d.max(0) as usize;
            match a.shift {
                Shift::LogicalRight => {
                    if d >= n {
                        d = n;
                    }
                    y[..(n - d)].copy_from_slice(&x[d..n]);
                    for v in &mut y[(n - d)..] {
                        *v = Value::FALSE;
                    }
                }
                Shift::ArithmeticRight => {
                    if d >= n {
                        d = n;
                    }
                    y[..(x.len() - d)].copy_from_slice(&x[d..]);
                    for v in &mut y[(n - d)..] {
                        *v = x[n - 1];
                    }
                }
                Shift::RollRight => {
                    if d >= n {
                        d -= n;
                    }
                    y[..(n - d)].copy_from_slice(&x[d..n]);
                    y[(n - d)..].copy_from_slice(&x[..d]);
                }
                Shift::RollLeft => {
                    if d >= n {
                        d -= n;
                    }
                    y[..d].copy_from_slice(&x[(x.len() - d)..]);
                    y[d..].copy_from_slice(&x[..(n - d)]);
                }
                Shift::LogicalLeft => {
                    if d >= n {
                        d = n;
                    }
                    for v in &mut y[..d] {
                        *v = Value::FALSE;
                    }
                    y[d..].copy_from_slice(&x[..(n - d)]);
                }
            }
            Value::from_bits(&y)
        }
    } else {
        Value::create_error(width)
    }
}

/// `propagate`: outputs as (port index, value, delay).
pub fn propagate(
    kind: ArithKind,
    a: &ArithAttributes,
    rd: &dyn Fn(usize) -> Value,
) -> Vec<(usize, Value, i32)> {
    let mut out = Vec::new();
    propagate_into(kind, a, rd, &mut out);
    out
}

/// [`propagate`] appending to `res` (no allocation per call; fast mode).
pub fn propagate_into(
    kind: ArithKind,
    a: &ArithAttributes,
    rd: &dyn Fn(usize) -> Value,
    res: &mut Vec<(usize, Value, i32)>,
) {
    let w = a.width.width();
    match kind {
        ArithKind::Adder => {
            let (sum, cout) = compute_sum(a.width, rd(IN0), rd(IN1), rd(C_IN));
            let delay = (w + 2) * PER_DELAY;
            res.extend([(OUT, sum, delay), (C_OUT, cout, delay)])
        }
        ArithKind::Subtractor => {
            let mut b_in = rd(C_IN);
            if b_in == Value::UNKNOWN || b_in == Value::NIL {
                b_in = Value::FALSE;
            }
            let (out, bout) = compute_sum(a.width, rd(IN0), rd(IN1).not(), b_in.not());
            let delay = (w + 4) * PER_DELAY;
            res.extend([(OUT, out, delay), (C_OUT, bout.not(), delay)])
        }
        ArithKind::Multiplier => {
            let unsigned_a = a.mode == Mode::Unsigned;
            let unsigned_b = a.mode != Mode::Signed;
            let (lo, hi) =
                compute_product(a.width, rd(IN0), rd(IN1), rd(C_IN), unsigned_a, unsigned_b);
            let delay = w * (w + 2) * PER_DELAY;
            res.extend([(OUT, lo, delay), (C_OUT, hi, delay)])
        }
        ArithKind::Divider => {
            let unsigned = a.mode == Mode::Unsigned;
            let (q, r) = compute_result(a.width, rd(IN0), rd(IN1), rd(UPPER), unsigned);
            let delay = w * (w + 2) * PER_DELAY;
            res.extend([(OUT, q, delay), (REM, r, delay)])
        }
        ArithKind::Negator => {
            let out = negate(rd(NEG_IN));
            res.extend([(NEG_OUT, out, (w + 2) * PER_DELAY)])
        }
        ArithKind::Comparator => {
            let (gt, eq, lt) = compare(&rd(IN0), &rd(IN1), a.mode != Mode::Unsigned);
            let delay = (w + 2) * PER_DELAY;
            res.extend([(GT, gt, delay), (EQ, eq, delay), (LT, lt, delay)])
        }
        ArithKind::Shifter => {
            let out = shift(a, rd(IN0), rd(IN1));
            res.extend([(OUT, out, w * (3 * PER_DELAY))])
        }
        ArithKind::Absolute => {
            let (out, overflow) = absolute(rd(0));
            let delay = (w + 2) * PER_DELAY;
            res.extend([(1, out, delay), (2, overflow, delay)])
        }
        ArithKind::MinMax => {
            let (min, max) = min_max(a.width, rd(0), rd(1), a.mode == Mode::Unsigned);
            let delay = (w + 2) * PER_DELAY;
            res.extend([(2, min, delay), (3, max, delay)])
        }
        ArithKind::SquareRoot => {
            let (root, rem) = square_root(a.width, rd(0), rd(2));
            let delay = w * (w + 2) * PER_DELAY;
            res.extend([(1, root, delay), (3, rem, delay)])
        }
        ArithKind::Exponentiator => {
            let (lo, hi) = compute_power(a.width, rd(0), rd(1), a.mode == Mode::Unsigned);
            let delay = (w + 2) * PER_DELAY;
            res.extend([
                (2, Value::create_known(a.width, lo.to_long_value()), delay),
                (3, Value::create_known(a.width, hi.to_long_value()), delay),
            ])
        }
    }
}

// ---- painting ----

pub fn paint(g: &mut dyn Graphics, info: &PaintInfo, kind: ArithKind, a: &ArithAttributes) {
    let ps = ports(kind, a);
    let loc = info.loc;
    let bds = offset_bounds(kind).translate(loc.x(), loc.y());
    g.set_color(info.component_color);
    g.set_stroke_width(2.0);
    g.draw_rect(bds.x(), bds.y(), bds.width(), bds.height());
    g.set_stroke_width(1.0);
    let secondary = Color::from_rgb(0x999999); // COMPONENT_SECONDARY_COLOR
    let (x, y) = (loc.x(), loc.y());
    match kind {
        ArithKind::Adder | ArithKind::Subtractor | ArithKind::Multiplier | ArithKind::Divider => {
            g.set_color(secondary);
            draw_port(g, info, ps[IN0].0, IN0);
            draw_port(g, info, ps[IN1].0, IN1);
            draw_port(g, info, ps[OUT].0, OUT);
            let (cin, cout) = match kind {
                ArithKind::Adder | ArithKind::Multiplier => ("c in", "c out"),
                ArithKind::Subtractor => ("b in", "b out"),
                _ => ("", ""),
            };
            let (cin, cout) = if kind == ArithKind::Divider {
                (
                    crate::library::STD.get("dividerUpperInput"),
                    crate::library::STD.get("dividerRemainderOutput"),
                )
            } else {
                (cin.to_string(), cout.to_string())
            };
            draw_port_label(g, info, ps[C_IN].0, C_IN, &cin, Direction::North);
            draw_port_label(g, info, ps[C_OUT].0, C_OUT, &cout, Direction::South);
            g.set_stroke_width(2.0);
            g.set_color(info.component_color);
            match kind {
                ArithKind::Adder => {
                    g.draw_line(x - 15, y, x - 5, y);
                    g.draw_line(x - 10, y - 5, x - 10, y + 5);
                }
                ArithKind::Subtractor => g.draw_line(x - 15, y, x - 5, y),
                ArithKind::Multiplier => {
                    g.draw_line(x - 15, y - 5, x - 5, y + 5);
                    g.draw_line(x - 15, y + 5, x - 5, y - 5);
                }
                _ => {
                    g.fill_oval(x - 12, y - 7, 4, 4);
                    g.draw_line(x - 15, y, x - 5, y);
                    g.fill_oval(x - 12, y + 3, 4, 4);
                }
            }
            g.set_stroke_width(1.0);
        }
        ArithKind::Negator => {
            draw_port(g, info, ps[NEG_IN].0, NEG_IN);
            draw_port_label(g, info, ps[NEG_OUT].0, NEG_OUT, "-x", Direction::West);
        }
        ArithKind::Comparator => {
            draw_port(g, info, ps[IN0].0, IN0);
            draw_port(g, info, ps[IN1].0, IN1);
            draw_port_label(g, info, ps[GT].0, GT, ">", Direction::West);
            draw_port_label(g, info, ps[EQ].0, EQ, "=", Direction::West);
            draw_port_label(g, info, ps[LT].0, LT, "<", Direction::West);
        }
        ArithKind::Absolute => {
            draw_port_label(g, info, ps[1].0, 1, "Abs", Direction::West);
            g.set_color(secondary);
            draw_port(g, info, ps[0].0, 0);
            draw_port(g, info, ps[2].0, 2);
        }
        ArithKind::MinMax => {
            draw_port(g, info, ps[0].0, 0);
            draw_port(g, info, ps[1].0, 1);
            draw_port_label(g, info, ps[2].0, 2, "Min", Direction::West);
            draw_port_label(g, info, ps[3].0, 3, "Max", Direction::West);
        }
        ArithKind::SquareRoot => {
            g.set_color(secondary);
            draw_port(g, info, ps[0].0, 0);
            draw_port(g, info, ps[1].0, 1);
            draw_port_label(
                g,
                info,
                ps[2].0,
                2,
                &crate::library::STD.get("dividerUpperInput"),
                Direction::North,
            );
            draw_port_label(
                g,
                info,
                ps[3].0,
                3,
                &crate::library::STD.get("dividerRemainderOutput"),
                Direction::South,
            );
            g.set_stroke_width(2.0);
            g.set_color(info.component_color);
            g.draw_polyline(&[x - 15, x - 12, x - 9, x - 5], &[y, y + 5, y - 5, y - 5]);
            g.set_stroke_width(1.0);
        }
        ArithKind::Exponentiator => {
            draw_port_label(g, info, ps[2].0, 2, "y\u{02e3}", Direction::West);
            g.set_color(secondary);
            draw_port_label(
                g,
                info,
                ps[3].0,
                3,
                &crate::library::STD.get("dividerUpperInput"),
                Direction::South,
            );
            draw_port(g, info, ps[0].0, 0);
            draw_port(g, info, ps[1].0, 1);
        }
        ArithKind::Shifter => {
            for (i, p) in ps.iter().enumerate() {
                draw_port(g, info, p.0, i);
            }
            let sx = x - 15;
            let arrow = |g: &mut dyn Graphics, ax: i32, d: i32| {
                g.set_color(info.component_color);
                g.fill_polygon(&[ax + d, ax, ax + d], &[y + d, y, y - d]);
            };
            g.set_color(info.component_color);
            match a.shift {
                Shift::LogicalRight => {
                    g.fill_rect(sx, y - 1, 8, 3);
                    arrow(g, sx + 10, -4);
                }
                Shift::ArithmeticRight => {
                    g.fill_rect(sx, y - 1, 2, 3);
                    g.fill_rect(sx + 3, y - 1, 5, 3);
                    arrow(g, sx + 10, -4);
                }
                Shift::RollRight => {
                    g.fill_rect(sx, y - 1, 5, 3);
                    g.fill_rect(sx + 8, y - 7, 2, 8);
                    g.fill_rect(sx, y - 7, 2, 8);
                    g.fill_rect(sx, y - 7, 10, 2);
                    arrow(g, sx + 8, -4);
                }
                Shift::RollLeft => {
                    g.fill_rect(sx + 6, y - 1, 4, 3);
                    g.fill_rect(sx + 8, y - 7, 2, 8);
                    g.fill_rect(sx, y - 7, 2, 8);
                    g.fill_rect(sx, y - 7, 10, 2);
                    arrow(g, sx + 3, 4);
                }
                Shift::LogicalLeft => {
                    g.fill_rect(sx + 2, y - 1, 8, 3);
                    arrow(g, sx, 4);
                }
            }
        }
    }
}

// ---- BitAdder ----

#[derive(Clone, Debug, PartialEq)]
pub struct BitAdderAttributes {
    pub width: BitWidth,
    pub inputs: i32,
}

impl Default for BitAdderAttributes {
    fn default() -> Self {
        BitAdderAttributes {
            width: BitWidth::create(8),
            inputs: 1,
        }
    }
}

pub const BIT_ADDER_NAME: &str = "BitAdder";

fn bit_adder_output_bits(width: i32, inputs: i32) -> i32 {
    let max_bits = width * inputs;
    let mut out_width = 1;
    while (1i32 << out_width) <= max_bits {
        out_width += 1;
    }
    out_width
}

pub fn bit_adder_offset_bounds(a: &BitAdderAttributes) -> Bounds {
    let inputs = a.inputs;
    let h = 40.max(10 * inputs);
    let y = if inputs < 4 {
        20
    } else {
        ((inputs - 1) / 2) * 10 + 5
    };
    Bounds::create(-40, -y, 40, h)
}

pub fn bit_adder_ports(a: &BitAdderAttributes) -> Vec<(Location, PortType, BitWidth)> {
    let l = |x, y| Location::create(x, y, true);
    let inputs = a.inputs;
    let out_width = bit_adder_output_bits(a.width.width(), inputs);
    let mut dy = 10;
    let y = match inputs {
        1 => 0,
        2 => {
            dy = 20;
            -10
        }
        3 => -10,
        _ => ((inputs - 1) / 2) * -10,
    };
    let mut ps = vec![(l(0, 0), PortType::Output, BitWidth::create(out_width))];
    for i in 0..inputs {
        ps.push((l(-40, y + i * dy), PortType::Input, a.width));
    }
    ps
}

/// `BitAdder.propagate`
pub fn bit_adder_propagate(a: &BitAdderAttributes, rd: &dyn Fn(usize) -> Value) -> (Value, i32) {
    let width = a.width.width();
    let inputs = a.inputs;
    let (mut min_count, mut max_count) = (0i32, 0i32);
    for i in 1..=inputs {
        for b in rd(i as usize).get_all() {
            if b == Value::TRUE {
                min_count += 1;
            }
            if b != Value::FALSE {
                max_count += 1;
            }
        }
    }
    let mut unknown_mask = 0i32;
    for i in (min_count + 1)..=max_count {
        unknown_mask |= min_count ^ i;
    }
    let n = bit_adder_output_bits(width, inputs);
    let out: Vec<Value> = (0..n)
        .map(|i| {
            if (unknown_mask >> i) & 1 != 0 {
                Value::ERROR
            } else if (min_count >> i) & 1 != 0 {
                Value::TRUE
            } else {
                Value::FALSE
            }
        })
        .collect();
    (Value::from_bits(&out), n * PER_DELAY)
}

pub fn paint_bit_adder(g: &mut dyn Graphics, info: &PaintInfo, a: &BitAdderAttributes) {
    let bds = bit_adder_offset_bounds(a).translate(info.loc.x(), info.loc.y());
    g.set_color(info.component_color);
    g.set_stroke_width(2.0);
    g.draw_rect(bds.x(), bds.y(), bds.width(), bds.height());
    g.set_stroke_width(1.0);
    let offs: Vec<Location> = bit_adder_ports(a).into_iter().map(|p| p.0).collect();
    crate::std::gates::draw_ports(g, info, &offs);
    g.set_stroke_width(2.0);
    let x = info.loc.x() - 10;
    let y = info.loc.y();
    g.draw_line(x - 2, y - 5, x - 2, y + 5);
    g.draw_line(x + 2, y - 5, x + 2, y + 5);
    g.draw_line(x - 5, y - 2, x + 5, y - 2);
    g.draw_line(x - 5, y + 2, x + 5, y + 2);
}

// ---- BitFinder ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FinderType {
    LowOne,
    HighOne,
    LowZero,
    HighZero,
}

impl FinderType {
    pub const ALL: [FinderType; 4] = [
        FinderType::LowOne,
        FinderType::HighOne,
        FinderType::LowZero,
        FinderType::HighZero,
    ];
    pub fn name(self) -> &'static str {
        match self {
            FinderType::LowOne => "low1",
            FinderType::HighOne => "high1",
            FinderType::LowZero => "low0",
            FinderType::HighZero => "high0",
        }
    }
    pub fn parse(s: &str) -> Option<FinderType> {
        Self::ALL.into_iter().find(|t| t.name() == s)
    }
    /// (`bitFinderLowOption` / `bitFinderHighOption`, "0" or "1")
    pub fn display(self) -> (&'static str, &'static str) {
        match self {
            FinderType::LowOne => ("bitFinderLowOption", "1"),
            FinderType::HighOne => ("bitFinderHighOption", "1"),
            FinderType::LowZero => ("bitFinderLowOption", "0"),
            FinderType::HighZero => ("bitFinderHighOption", "0"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BitFinderAttributes {
    pub width: BitWidth,
    pub ty: FinderType,
}

impl Default for BitFinderAttributes {
    fn default() -> Self {
        BitFinderAttributes {
            width: BitWidth::create(8),
            ty: FinderType::LowOne,
        }
    }
}

pub const BIT_FINDER_NAME: &str = "BitFinder";

fn finder_output_bits(input_width: i32) -> i32 {
    let mut out_width = 1;
    while (1i64 << out_width) < i64::from(input_width) {
        out_width += 1;
    }
    out_width
}

pub fn bit_finder_ports(a: &BitFinderAttributes) -> Vec<(Location, PortType, BitWidth)> {
    let l = |x, y| Location::create(x, y, true);
    vec![
        (l(-20, 20), PortType::Output, BitWidth::ONE),
        (
            l(0, 0),
            PortType::Output,
            BitWidth::create(finder_output_bits(a.width.width())),
        ),
        (l(-40, 0), PortType::Input, a.width),
    ]
}

pub fn bit_finder_offset_bounds() -> Bounds {
    Bounds::create(-40, -20, 40, 40)
}

/// `BitFinder.propagate`: (present, index, delay)
pub fn bit_finder_propagate(a: &BitFinderAttributes, input: Value) -> (Value, Value, i32) {
    let out_width = finder_output_bits(a.width.width());
    let bits = input.get_all();
    let n = bits.len() as i64;
    let (want, mut i): (Value, i64);
    match a.ty {
        FinderType::HighZero => {
            want = Value::FALSE;
            i = n - 1;
            while i >= 0 && bits[i as usize] == Value::TRUE {
                i -= 1;
            }
        }
        FinderType::LowZero => {
            want = Value::FALSE;
            i = 0;
            while i < n && bits[i as usize] == Value::TRUE {
                i += 1;
            }
        }
        FinderType::HighOne => {
            want = Value::TRUE;
            i = n - 1;
            while i >= 0 && bits[i as usize] == Value::FALSE {
                i -= 1;
            }
        }
        FinderType::LowOne => {
            want = Value::TRUE;
            i = 0;
            while i < n && bits[i as usize] == Value::FALSE {
                i += 1;
            }
        }
    }
    let ow = BitWidth::create(out_width);
    let (present, index) = if i < 0 || i >= n {
        (Value::FALSE, Value::create_known(ow, 0))
    } else if bits[i as usize] == want {
        (Value::TRUE, Value::create_known(ow, i))
    } else {
        (Value::ERROR, Value::create_error(ow))
    };
    (present, index, out_width * PER_DELAY)
}

pub fn paint_bit_finder(g: &mut dyn Graphics, info: &PaintInfo, a: &BitFinderAttributes) {
    let bds = bit_finder_offset_bounds().translate(info.loc.x(), info.loc.y());
    g.set_color(info.component_color);
    g.set_stroke_width(2.0);
    g.draw_rect(bds.x(), bds.y(), bds.width(), bds.height());
    g.set_stroke_width(1.0);
    let offs: Vec<Location> = bit_finder_ports(a).into_iter().map(|p| p.0).collect();
    crate::std::gates::draw_ports(g, info, &offs);
    let std = &crate::library::STD;
    let top = std.get("bitFinderFindLabel");
    let (mid, bot) = match a.ty {
        FinderType::HighZero => (std.get("bitFinderHighLabel"), "0"),
        FinderType::LowZero => (std.get("bitFinderLowLabel"), "0"),
        FinderType::HighOne => (std.get("bitFinderHighLabel"), "1"),
        FinderType::LowOne => (std.get("bitFinderLowLabel"), "1"),
    };
    let x = bds.x() + bds.width() / 2;
    let y0 = bds.y();
    g.draw_centered_text(&top, x, y0 + 8);
    g.draw_centered_text(&mid, x, y0 + 20);
    g.draw_centered_text(bot, x, y0 + 32);
}
