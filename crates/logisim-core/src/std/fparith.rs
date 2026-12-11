//! Port of `std.arith.floating` (the "Floating Point Arithmetic" library, `#FPArithmetic`):
//! all 18 components. The VHDL generators are not ported.

use crate::circuit::PortType;
use crate::data::{BitWidth, Bounds, Direction, Location, Value};
use crate::gfx::{Color, Font, Graphics, H_CENTER, V_CENTER, V_CENTER_OVERALL};
use crate::std::gates::PaintInfo;
use crate::std::memory::{draw_port, draw_port_label};

pub const LIB: &str = "#FPArithmetic";
const PER_DELAY: i32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FpKind {
    Constant,
    Adder,
    Subtractor,
    Multiplier,
    Divider,
    Negator,
    Exponentiator,
    Logarithm,
    SquareRoot,
    Absolute,
    Comparator,
    MinMax,
    Round,
    Trigonometry,
    Classificator,
    ToFp,
    ToInt,
    IntToFp,
}

/// An option attribute: name, label key, (stored value, label key) per choice.
pub type ModeAttr = (
    &'static str,
    &'static str,
    &'static [(&'static str, &'static str)],
);

const ROUNDING: &[(&str, &str)] = &[
    ("ceil", "ceilOption"),
    ("floor", "floorOption"),
    ("round", "roundOption"),
    ("rint", "rintOption"),
    ("truncate", "truncateOption"),
];

impl FpKind {
    /// In `FPArithmeticLibrary.DESCRIPTIONS` order.
    pub const ALL: [FpKind; 18] = [
        FpKind::Constant,
        FpKind::Adder,
        FpKind::Subtractor,
        FpKind::Multiplier,
        FpKind::Divider,
        FpKind::Negator,
        FpKind::Exponentiator,
        FpKind::Logarithm,
        FpKind::SquareRoot,
        FpKind::Absolute,
        FpKind::Comparator,
        FpKind::MinMax,
        FpKind::Round,
        FpKind::Trigonometry,
        FpKind::Classificator,
        FpKind::ToFp,
        FpKind::ToInt,
        FpKind::IntToFp,
    ];

    /// `_ID`
    pub fn name(self) -> &'static str {
        match self {
            FpKind::Constant => "FPConstant",
            FpKind::Adder => "FPAdder",
            FpKind::Subtractor => "FPSubtractor",
            FpKind::Multiplier => "FPMultiplier",
            FpKind::Divider => "FPDivider",
            FpKind::Negator => "FPNegator",
            FpKind::Exponentiator => "FPExponentiator",
            FpKind::Logarithm => "FPLogarithm",
            FpKind::SquareRoot => "FPSquareRoot",
            FpKind::Absolute => "FPAbsolute",
            FpKind::Comparator => "FPComparator",
            FpKind::MinMax => "FPMinMax",
            FpKind::Round => "FPRound",
            FpKind::Trigonometry => "FPTrigonometry",
            FpKind::Classificator => "FPClassificator",
            FpKind::ToFp => "FPToFP",
            FpKind::ToInt => "FPToInt",
            FpKind::IntToFp => "IntToFP",
        }
    }

    pub fn display_key(self) -> &'static str {
        match self {
            FpKind::Constant => "fpConstantComponent",
            FpKind::Adder => "fpAdderComponent",
            FpKind::Subtractor => "fpSubtractorComponent",
            FpKind::Multiplier => "fpMultiplierComponent",
            FpKind::Divider => "fpDividerComponent",
            FpKind::Negator => "fpNegatorComponent",
            FpKind::Exponentiator => "fpExponentiatorComponent",
            FpKind::Logarithm => "fpLogarithmComponent",
            FpKind::SquareRoot => "fpSquareRootComponent",
            FpKind::Absolute => "fpAbsoluteComponent",
            FpKind::Comparator => "fpComparatorComponent",
            FpKind::MinMax => "fpMinMaxComponent",
            FpKind::Round => "fpRoundComponent",
            FpKind::Trigonometry => "fpTrigonometryComponent",
            FpKind::Classificator => "fpClassificatorComponent",
            FpKind::ToFp => "fpToFpComponent",
            FpKind::ToInt => "fpToIntComponent",
            FpKind::IntToFp => "intToFPComponent",
        }
    }

    /// The component's option attribute.
    pub fn mode_attr(self) -> Option<ModeAttr> {
        Some(match self {
            FpKind::Multiplier => (
                "multiplyMode",
                "fpMultiplierMode",
                &[
                    ("multiply", "fpMultiplierModeMultiply"),
                    ("fusedMultiplyAdd", "fpMultiplierModeFusedMultiplyAdd"),
                ],
            ),
            FpKind::Exponentiator => (
                "mode",
                "fpExponentiatorMode",
                &[
                    ("arb", "fpExponentiatorModeArbitrary"),
                    ("exp", "fpExponentiatorModeExponent"),
                    ("expm1", "fpExponentiatorModeExponentMinusOne"),
                ],
            ),
            FpKind::Logarithm => (
                "mode",
                "fpLogarithmMode",
                &[
                    ("logxy", "fpLogarithmModeArbitraryBase"),
                    ("log", "fpLogarithmModeNaturalLog"),
                    ("log10", "fpLogarithmModeLog10"),
                    ("log1p", "fpLogarithmModeNaturalLogPlusOne"),
                ],
            ),
            FpKind::Trigonometry => (
                "type",
                "fpTrigonometryType",
                &[
                    ("trig", "fpTrigonometryTypeTrigonometry"),
                    ("arc", "fpTrigonometryTypeInverseTrigonometry"),
                    ("hyp", "fpTrigonometryTypeHyperbolicTrigonometry"),
                ],
            ),
            FpKind::Round | FpKind::ToInt => ("mode", "fpToIntType", ROUNDING),
            FpKind::IntToFp => (
                "mode",
                "comparatorType",
                &[
                    ("twosComplement", "twosComplementOption"),
                    ("unsigned", "unsignedOption"),
                ],
            ),
            _ => return None,
        })
    }

    fn default_mode(self) -> usize {
        // `FpToInt.ROUND_OPTION` is the third choice
        if matches!(self, FpKind::Round | FpKind::ToInt) {
            2
        } else {
            0
        }
    }

    /// `fpwidth` attribute (all but `FPToFP`).
    pub fn has_fp_width(self) -> bool {
        self != FpKind::ToFp
    }

    /// `width` attribute (the integer side of the conversions).
    pub fn has_int_width(self) -> bool {
        matches!(self, FpKind::ToInt | FpKind::IntToFp)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FpAttributes {
    /// `fpwidth`
    pub fp_width: BitWidth,
    /// `width`
    pub int_width: BitWidth,
    /// `fpwidthin` / `fpwidthout`
    pub width_in: BitWidth,
    pub width_out: BitWidth,
    /// Index into `FpKind::mode_attr`.
    pub mode: usize,
    /// `FPConstant`'s `value`.
    pub value: f64,
}

impl FpAttributes {
    pub fn new(kind: FpKind) -> FpAttributes {
        FpAttributes {
            fp_width: BitWidth::create(32),
            int_width: BitWidth::create(8),
            width_in: BitWidth::create(32),
            width_out: BitWidth::create(32),
            mode: kind.default_mode(),
            value: 0.0,
        }
    }

    pub fn mode_name(&self, kind: FpKind) -> &'static str {
        kind.mode_attr().map_or("", |m| m.2[self.mode].0)
    }

    /// `FpConstant.getDisplayValue`
    pub fn constant_text(&self) -> String {
        Value::create_known_float_bits(self.fp_width, self.value).to_string_from_float_value()
    }
}

pub fn offset_bounds(kind: FpKind, a: &FpAttributes) -> Bounds {
    match kind {
        FpKind::Constant => {
            let chars = a.constant_text().len() as i32;
            let width = 30.max(8 + 7 * chars);
            Bounds::create(-width, -10, width, 20)
        }
        FpKind::Classificator => Bounds::create(-40, -40, 40, 80),
        _ => Bounds::create(-40, -20, 40, 40),
    }
}

/// Ports in the Java array order (the indices matter for painting and propagation).
pub fn ports(kind: FpKind, a: &FpAttributes) -> Vec<(Location, PortType, BitWidth)> {
    let w = a.fp_width;
    let one = BitWidth::ONE;
    let i = |x, y, w| (Location::create(x, y, true), PortType::Input, w);
    let o = |x, y, w| (Location::create(x, y, true), PortType::Output, w);
    let err = || o(-20, 20, one);
    match kind {
        FpKind::Constant => vec![o(0, 0, w)],
        FpKind::Adder | FpKind::Subtractor => {
            vec![i(-40, -10, w), i(-40, 10, w), o(0, 0, w), err()]
        }
        FpKind::Multiplier => {
            let mut p = vec![i(-40, -10, w), i(-40, 10, w), o(0, 0, w), err()];
            if a.mode == 1 {
                p.push(i(-20, -20, w));
            }
            p
        }
        FpKind::Divider => vec![
            i(-40, -10, w),
            i(-40, 10, w),
            o(0, 0, w),
            o(-10, 20, w),
            err(),
        ],
        FpKind::Negator | FpKind::Absolute | FpKind::SquareRoot | FpKind::Round => {
            vec![i(-40, 0, w), o(0, 0, w), err()]
        }
        FpKind::Exponentiator => {
            if a.mode != 0 {
                vec![i(-40, 0, w), o(0, 0, w), err()]
            } else {
                vec![i(-40, 10, w), o(0, 0, w), err(), i(-40, -10, w)]
            }
        }
        FpKind::Logarithm => {
            if a.mode != 0 {
                vec![i(-40, 0, w), o(0, 0, w), err()]
            } else {
                vec![i(-40, -10, w), o(0, 0, w), err(), i(-40, 10, w)]
            }
        }
        FpKind::Comparator => vec![
            i(-40, -10, w),
            i(-40, 10, w),
            o(0, -10, one),
            o(0, 0, one),
            o(0, 10, one),
            err(),
        ],
        // MIN, MAX
        FpKind::MinMax => vec![
            i(-40, -10, w),
            i(-40, 10, w),
            o(0, -10, w),
            o(0, 10, w),
            err(),
        ],
        // SIN, TAN, COS
        FpKind::Trigonometry => vec![i(-40, 0, w), o(0, -10, w), o(0, 0, w), o(0, 10, w), err()],
        FpKind::Classificator => vec![
            i(-40, 0, w),
            o(0, -30, one),
            o(0, -20, one),
            o(0, -10, one),
            o(0, 0, one),
            o(0, 10, one),
            o(0, 30, one),
        ],
        FpKind::ToFp => vec![i(-40, 0, a.width_in), o(0, 0, a.width_out), err()],
        FpKind::ToInt => vec![i(-40, 0, w), o(0, 0, a.int_width), err()],
        FpKind::IntToFp => vec![i(-40, 0, a.int_width), o(0, 0, w), err()],
    }
}

/// `Math.round(double)`: floor(x + 1/2) in exact arithmetic, saturating, NaN to 0.
fn java_round(x: f64) -> i64 {
    let f = x.floor();
    // the subtraction is exact
    (if x - f >= 0.5 { f + 1.0 } else { f }) as i64
}

/// `Math.min`: NaN wins, -0.0 is smaller than 0.0.
fn java_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || (a <= b && !(a == 0.0 && b == 0.0 && b.is_sign_negative())) {
        a
    } else {
        b
    }
}

/// `Math.max`
fn java_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || (a >= b && !(a == 0.0 && b == 0.0 && a.is_sign_negative())) {
        a
    } else {
        b
    }
}

unsafe extern "C" {
    /// C's `remainder` is `Math.IEEEremainder`.
    safe fn remainder(x: f64, y: f64) -> f64;
}

/// `Math.pow`: unlike C's `pow`, 1 or -1 to a NaN or infinite power is NaN.
fn java_pow(base: f64, exp: f64) -> f64 {
    if base.is_nan() && exp != 0.0 {
        base // the intrinsic hands a NaN operand through, the base first
    } else if exp.is_nan() {
        exp
    } else if base.abs() == 1.0 && exp.is_infinite() {
        f64::NAN
    } else {
        base.powf(exp)
    }
}

/// `propagate`: (port index, value, delay) for every output. `rd(i)` reads port `i`.
pub fn propagate(
    kind: FpKind,
    a: &FpAttributes,
    rd: &dyn Fn(usize) -> Value,
) -> Vec<(usize, Value, i32)> {
    let f = |i: usize| rd(i).to_double_value_from_any_float();
    let width = a.fp_width;
    let delay = (width.width() + 2) * PER_DELAY;
    let num = |v: f64| Value::create_known_float_bits(width, v);
    let bit = |b: bool| if b { Value::TRUE } else { Value::FALSE };
    // one result on port `out` and its NaN flag on the next port
    let one = |out: usize, v: f64| vec![(out, num(v), delay), (out + 1, bit(v.is_nan()), delay)];
    match kind {
        FpKind::Constant => vec![(0, num(a.value), PER_DELAY)],
        FpKind::Adder => one(2, f(0) + f(1)),
        FpKind::Subtractor => one(2, f(0) - f(1)),
        FpKind::Multiplier => one(
            2,
            if a.mode == 0 {
                f(0) * f(1)
            } else {
                f(0).mul_add(f(1), f(4))
            },
        ),
        FpKind::Divider => {
            let (x, y) = (f(0), f(1));
            let q = x / y;
            // two NaNs: the divisor's payload comes out
            let mut r = if y.is_nan() { y } else { remainder(x, y) };
            if r.is_nan() && !x.is_nan() && !y.is_nan() {
                r = f64::from_bits(0xfff8_0000_0000_0000); // invalid operation
            }
            vec![
                (2, num(q), delay),
                (3, num(r), delay),
                (4, bit(q.is_nan() || r.is_nan()), delay),
            ]
        }
        // a multiplication, not a sign flip: a NaN keeps its sign
        FpKind::Negator => one(1, f(0) * std::hint::black_box(-1.0)),
        FpKind::Absolute => one(1, f(0).abs()),
        FpKind::SquareRoot => one(1, f(0).sqrt()),
        FpKind::Round => {
            let x = f(0);
            let v = match a.mode_name(kind) {
                "ceil" => x.ceil(),
                "floor" => x.floor(),
                // 0x1p52: larger values are already integers
                "round" if x.abs() < 4503599627370496.0 => (java_round(x) as f64).copysign(x),
                "round" => x,
                // `Math.rint` multiplies a sign back onto `abs(x)`: a NaN comes out positive
                "rint" if x.is_nan() => x.abs(),
                "rint" => x.round_ties_even(),
                _ => x.trunc(),
            };
            vec![(1, num(v), delay), (2, bit(x.is_nan()), delay)]
        }
        FpKind::Exponentiator => {
            let x = f(0);
            let v = match a.mode {
                0 => java_pow(f(3), x),
                1 => x.exp(),
                _ => libm::expm1(x),
            };
            one(1, v)
        }
        FpKind::Logarithm => {
            let x = f(0);
            let v = match a.mode {
                0 => jmath::log(x) / jmath::log(f(3)),
                1 => jmath::log(x),
                2 => jmath::log10(x),
                _ => jmath::log1p(x),
            };
            one(1, v)
        }
        FpKind::Comparator => {
            let (x, y) = (f(0), f(1));
            vec![
                (2, bit(x > y), delay),
                (3, bit(x == y), delay),
                (4, bit(x < y), delay),
                (5, bit(x.is_nan() || y.is_nan()), delay),
            ]
        }
        FpKind::MinMax => {
            let (x, y) = (f(0), f(1));
            vec![
                (2, num(java_min(x, y)), delay),
                (3, num(java_max(x, y)), delay),
                (4, bit(x.is_nan() || y.is_nan()), delay),
            ]
        }
        FpKind::Trigonometry => {
            let x = f(0);
            let (s, t, c) = match a.mode {
                0 => (x.sin(), x.tan(), x.cos()),
                1 => (jmath::asin(x), libm::atan(x), jmath::acos(x)),
                _ => (jmath::sinh(x), jmath::tanh(x), jmath::cosh(x)),
            };
            let bad = x.is_nan() || s.is_nan() || t.is_nan() || c.is_nan();
            vec![
                (1, num(s), delay),
                (2, num(t), delay),
                (3, num(c), delay),
                (4, bit(bad), delay),
            ]
        }
        FpKind::Classificator => {
            let v = rd(0);
            let bits = v.to_long_value();
            let w = width.width();
            let negative = bits & 1i64.wrapping_shl((w - 1) as u32) != 0;
            // NaN when the value's own width differs from the attribute
            let x = match w {
                8 => f64::from(v.to_float_value_from_fp8()),
                16 => f64::from(v.to_float_value_from_fp16()),
                32 => f64::from(v.to_float_value()),
                _ => v.to_double_value(),
            };
            let (exp_bits, frac_bits) = match w {
                8 => (4, 3),
                16 => (5, 10),
                32 => (8, 23),
                _ => (11, 52),
            };
            let max = (1i64 << exp_bits) - 1;
            let exponent = ((bits as u64) >> frac_bits) as i64 & max;
            let fraction = bits & ((1i64 << frac_bits) - 1);
            vec![
                (1, bit(negative), delay),
                (2, bit(x == 0.0), delay),
                (3, bit(exponent == 0 && fraction != 0), delay),
                (4, bit(exponent > 0 && exponent < max), delay),
                (5, bit(x.is_infinite()), delay),
                (6, bit(x.is_nan()), delay),
            ]
        }
        FpKind::ToFp => {
            let x = f(0);
            let d = (a.width_out.width() + 2) * PER_DELAY;
            vec![
                (1, Value::create_known_float_bits(a.width_out, x), d),
                (2, bit(x.is_nan()), d),
            ]
        }
        FpKind::ToInt => {
            let x = f(0);
            // `(long)` casts saturate and map NaN to 0, like Rust's `as`
            let v = match a.mode_name(kind) {
                "ceil" => x.ceil() as i64,
                "floor" => x.floor() as i64,
                "round" => java_round(x),
                "rint" => x.round_ties_even() as i64,
                _ => x as i64,
            };
            let d = (a.int_width.width() + 2) * PER_DELAY;
            vec![
                (1, Value::create_known(a.int_width, v), d),
                (2, bit(x.is_nan()), d),
            ]
        }
        FpKind::IntToFp => {
            let v = rd(0);
            // `Value.toBigInteger(unsigned).doubleValue()`
            let x = if !v.is_fully_defined() {
                f64::NAN
            } else if a.mode == 1 {
                let n = v.width();
                let mask: i64 = if n == 64 { -1 } else { !(-1i64 << n) };
                (v.to_long_value() & mask) as u64 as f64
            } else {
                v.to_sign_extended_long_value() as f64
            };
            let d = (a.int_width.width() + 2) * PER_DELAY;
            vec![(1, num(x), d), (2, bit(x.is_nan()), d)]
        }
    }
}

/// `paintInstance`
pub fn paint(g: &mut dyn Graphics, info: &PaintInfo, kind: FpKind, a: &FpAttributes) {
    let ps = ports(kind, a);
    let loc = info.loc;
    let bds = offset_bounds(kind, a).translate(loc.x(), loc.y());
    let (x, y) = (loc.x(), loc.y());
    g.set_color(info.component_color);
    g.set_stroke_width(2.0);
    g.draw_rect(bds.x(), bds.y(), bds.width(), bds.height());
    g.set_stroke_width(1.0);
    let secondary = Color::from_rgb(0x999999); // COMPONENT_SECONDARY_COLOR
    macro_rules! port {
        ($i:expr) => {
            draw_port(g, info, ps[$i].0, $i)
        };
        ($i:expr, $label:expr) => {
            draw_port_label(g, info, ps[$i].0, $i, $label, Direction::West)
        };
    }
    // the "FP" mark of most components
    let badge = |g: &mut dyn Graphics, top: i32| {
        g.set_stroke_width(2.0);
        g.draw_line(x - 35, top, x - 35, top + 20);
        g.draw_line(x - 35, top, x - 25, top);
        g.draw_line(x - 35, top + 10, x - 25, top + 10);
    };
    match kind {
        FpKind::Constant => {
            g.set_font(Font::MONOSPACED_12);
            g.draw_text(
                &a.constant_text(),
                bds.x() + bds.width() / 2,
                bds.y() + bds.height() / 2 - 2,
                H_CENTER,
                V_CENTER,
            );
            if !info.ghost {
                port!(0);
            }
        }
        FpKind::Adder | FpKind::Subtractor | FpKind::Multiplier | FpKind::Divider => {
            g.set_color(secondary);
            for (i, _) in ps.iter().enumerate() {
                port!(i);
            }
            g.set_stroke_width(2.0);
            g.set_color(info.component_color);
            match kind {
                FpKind::Adder => {
                    g.draw_line(x - 15, y, x - 5, y);
                    g.draw_line(x - 10, y - 5, x - 10, y + 5);
                }
                FpKind::Subtractor => g.draw_line(x - 15, y, x - 5, y),
                FpKind::Multiplier => {
                    g.draw_line(x - 15, y - 5, x - 5, y + 5);
                    g.draw_line(x - 15, y + 5, x - 5, y - 5);
                }
                _ => {
                    g.fill_oval(x - 12, y - 7, 4, 4);
                    g.draw_line(x - 15, y, x - 5, y);
                    g.fill_oval(x - 12, y + 3, 4, 4);
                }
            }
            badge(g, y - 15);
        }
        FpKind::Negator => {
            port!(0);
            port!(1, "-x");
            port!(2);
            badge(g, y - 15);
        }
        FpKind::Absolute => {
            g.set_color(secondary);
            port!(0);
            port!(2);
            g.set_color(info.component_color);
            port!(1, "Abs");
            badge(g, y - 15);
        }
        FpKind::SquareRoot => {
            g.set_color(secondary);
            for (i, _) in ps.iter().enumerate().take(3) {
                port!(i);
            }
            g.set_stroke_width(2.0);
            g.set_color(info.component_color);
            g.draw_polyline(&[x - 15, x - 12, x - 9, x - 5], &[y, y + 5, y - 5, y - 5]);
            badge(g, y - 15);
        }
        FpKind::Exponentiator => {
            port!(1, ["yˣ", "eˣ", "eˣ-1"][a.mode]);
            g.set_color(secondary);
            if a.mode == 0 {
                port!(3);
            }
            port!(0);
            port!(2);
            g.set_color(info.component_color);
            badge(g, y - 15);
        }
        FpKind::Logarithm => {
            port!(1, ["logᵧx", "log", "log₁₀", "log+1"][a.mode]);
            g.set_color(secondary);
            port!(0);
            if a.mode == 0 {
                port!(3);
            }
            port!(2);
            g.set_color(info.component_color);
            badge(g, y - 15);
        }
        FpKind::Comparator => {
            port!(0);
            port!(1);
            port!(2, ">");
            port!(3, "=");
            port!(4, "<");
            port!(5);
            badge(g, y - 15);
        }
        FpKind::MinMax => {
            port!(0);
            port!(1);
            port!(2, "Min");
            port!(3, "Max");
            port!(4);
            badge(g, y - 15);
        }
        FpKind::Round => {
            port!(0);
            port!(1, ["⌈x⌉", "⌊x⌋", "⟦x⟧", "⟦x⟧*", "Trunc"][a.mode]);
            badge(g, y - 15);
            g.set_stroke_width(1.0);
            port!(2);
        }
        FpKind::Trigonometry => {
            port!(0);
            port!(4);
            let names = [
                ["sin", "tan", "cos"],
                ["asin", "atan", "acos"],
                ["sinh", "tanh", "cosh"],
            ][a.mode];
            port!(1, names[0]);
            port!(2, names[1]);
            port!(3, names[2]);
            g.set_color(info.component_color);
            badge(g, y - 15);
        }
        FpKind::Classificator => {
            port!(0);
            for (i, label) in ["-", "0", "sn", "n", "∞", "NaN"].iter().enumerate() {
                port!(i + 1, label);
            }
            badge(g, y - 35);
        }
        FpKind::ToFp => {
            g.set_stroke_width(2.0);
            g.set_font(Font {
                size: 20,
                ..Font::MONOSPACED_12
            });
            g.draw_text("→", x - 20, y, H_CENTER, V_CENTER_OVERALL);
            g.set_stroke_width(1.0);
            g.set_font(Font::MONOSPACED_12);
            let ch = |w: BitWidth| match w.width() {
                8 => "M",
                16 => "H",
                32 => "F",
                64 => "D",
                _ => "E",
            };
            draw_port_label(g, info, ps[0].0, 0, ch(a.width_in), Direction::East);
            port!(1, ch(a.width_out));
            port!(2);
        }
        FpKind::ToInt | FpKind::IntToFp => {
            port!(0);
            port!(
                1,
                if kind == FpKind::ToInt {
                    "F→I"
                } else {
                    "I→F"
                }
            );
            port!(2);
        }
    }
    g.set_stroke_width(1.0);
}

/// The `java.lang.Math` functions as OpenJDK computes them on x86-64. `asin acos atan expm1 sinh
/// cosh tanh` are fdlibm and match bit for bit. `sin cos tan exp log log10 log1p pow` are
/// HotSpot intrinsics or differ slightly: the closest library is used and may differ in the last
/// bit (rarely).
#[allow(clippy::excessive_precision, clippy::approx_constant)]
mod jmath {
    use std::hint::black_box;

    /// The NaN of an invalid SSE operation (sign bit set), as the intrinsics produce it.
    fn invalid() -> f64 {
        f64::from_bits(0xfff8_0000_0000_0000)
    }

    pub fn asin(x: f64) -> f64 {
        if x.abs() > 1.0 {
            invalid()
        } else {
            libm::asin(x)
        }
    }

    pub fn acos(x: f64) -> f64 {
        if x.abs() > 1.0 {
            invalid()
        } else {
            libm::acos(x)
        }
    }

    pub fn log(x: f64) -> f64 {
        if x < 0.0 {
            invalid()
        } else {
            black_box(x).ln()
        }
    }

    pub fn log10(x: f64) -> f64 {
        if x < 0.0 {
            invalid()
        } else {
            libm::log10(x)
        }
    }

    pub fn log1p(x: f64) -> f64 {
        if x.is_nan() && x.is_sign_positive() {
            x
        } else if x < -1.0 || x.is_nan() {
            f64::NAN
        } else {
            black_box(x).ln_1p()
        }
    }

    fn high(x: f64) -> i32 {
        (x.to_bits() >> 32) as i32
    }

    /// fdlibm `__ieee754_exp` (`StrictMath.exp`), for the arguments the hyperbolics pass.
    fn exp(x: f64) -> f64 {
        const LN2_HI: f64 = 6.93147180369123816490e-01;
        const LN2_LO: f64 = 1.90821492927058770002e-10;
        const INV_LN2: f64 = 1.44269504088896338700;
        const P: [f64; 5] = [
            1.66666666666666019037e-01,
            -2.77777777770154933936e-03,
            6.61375632143793436117e-05,
            -1.65339022054652515390e-06,
            4.13813679705723846039e-08,
        ];
        let hx = high(x) & 0x7fff_ffff;
        let (mut hi, mut lo, mut k, mut r) = (0.0, 0.0, 0i32, x);
        if hx > 0x3fd6_2e42 {
            let neg = x.is_sign_negative();
            if hx < 0x3ff0_a2b2 {
                k = if neg { -1 } else { 1 };
                hi = if neg { x + LN2_HI } else { x - LN2_HI };
                lo = if neg { -LN2_LO } else { LN2_LO };
            } else {
                k = (INV_LN2 * x + if neg { -0.5 } else { 0.5 }) as i32;
                let t = f64::from(k);
                hi = x - t * LN2_HI;
                lo = t * LN2_LO;
            }
            r = hi - lo;
        } else if hx < 0x3e30_0000 {
            return 1.0 + x;
        }
        let t = r * r;
        let c = r - t * (P[0] + t * (P[1] + t * (P[2] + t * (P[3] + t * P[4]))));
        if k == 0 {
            return 1.0 - ((r * c) / (c - 2.0) - r);
        }
        let y = 1.0 - ((lo - (r * c) / (2.0 - c)) - hi);
        // multiply by 2^k through the exponent bits (k stays well inside the normal range)
        f64::from_bits(y.to_bits().wrapping_add((i64::from(k) << 52) as u64))
    }

    /// `half * exp(|x|)` without overflowing early.
    fn half_exp_big(x: f64, half: f64) -> f64 {
        let w = exp(0.5 * x.abs());
        let t = half * w;
        t * w
    }

    pub fn sinh(x: f64) -> f64 {
        if !x.is_finite() {
            return x + x;
        }
        let h = 0.5f64.copysign(x);
        let ix = high(x) & 0x7fff_ffff;
        if ix < 0x4036_0000 {
            if ix < 0x3e30_0000 {
                return x;
            }
            let t = libm::expm1(x.abs());
            if ix < 0x3ff0_0000 {
                return h * (2.0 * t - t * t / (t + 1.0));
            }
            return h * (t + t / (t + 1.0));
        }
        if ix < 0x4086_2E42 {
            return h * exp(x.abs());
        }
        if x.abs() <= 710.475_860_073_944 {
            return half_exp_big(x, h);
        }
        x * f64::MAX
    }

    pub fn cosh(x: f64) -> f64 {
        let ix = high(x) & 0x7fff_ffff;
        if ix >= 0x7ff0_0000 {
            return x * x;
        }
        if ix < 0x3fd6_2e43 {
            let t = libm::expm1(x.abs());
            let w = 1.0 + t;
            if ix < 0x3c80_0000 {
                return w;
            }
            return 1.0 + (t * t) / (w + w);
        }
        if ix < 0x4036_0000 {
            let t = exp(x.abs());
            return 0.5 * t + 0.5 / t;
        }
        if ix < 0x4086_2E42 {
            return 0.5 * exp(x.abs());
        }
        if x.abs() <= 710.475_860_073_944 {
            return half_exp_big(x, 0.5);
        }
        f64::INFINITY
    }

    pub fn tanh(x: f64) -> f64 {
        if x.is_nan() {
            return x + x;
        }
        let ix = high(x) & 0x7fff_ffff;
        if ix < 0x3e30_0000 {
            return x;
        }
        let z = if ix >= 0x4036_0000 {
            1.0
        } else if ix >= 0x3ff0_0000 {
            let t = libm::expm1(2.0 * x.abs());
            1.0 - 2.0 / (t + 2.0)
        } else {
            let t = libm::expm1(-2.0 * x.abs());
            -t / (t + 2.0)
        };
        if x.is_sign_negative() {
            -z
        } else {
            z
        }
    }
}
