//! Helpers reproducing java.lang behaviour that the original code depends on.

use std::fmt;

/// The subset of Java exceptions the ported code can observe and catch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JavaException {
    NumberFormat(String),
    StringIndexOutOfBounds(String),
    IllegalArgument(String),
    /// java.lang.Exception thrown by the original code (message only).
    Plain(String),
}

impl JavaException {
    pub fn message(&self) -> &str {
        match self {
            Self::NumberFormat(m)
            | Self::StringIndexOutOfBounds(m)
            | Self::IllegalArgument(m)
            | Self::Plain(m) => m,
        }
    }
}

impl fmt::Display for JavaException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

impl std::error::Error for JavaException {}

/// String.trim(): removes every leading/trailing char <= U+0020.
pub fn trim(s: &str) -> &str {
    s.trim_matches(|c: char| c <= ' ')
}

fn nfe(s: &str) -> JavaException {
    JavaException::NumberFormat(format!("For input string: \"{s}\""))
}

/// Integer.parseInt(s) (ASCII digits only; Java also accepts other Unicode digits).
pub fn parse_int(s: &str) -> Result<i32, JavaException> {
    parse_long(s)
        .ok()
        .and_then(|v| i32::try_from(v).ok())
        .ok_or_else(|| nfe(s))
}

/// Long.parseLong(s) (ASCII digits only).
pub fn parse_long(s: &str) -> Result<i64, JavaException> {
    let bytes = s.as_bytes();
    let (neg, digits) = match bytes.first() {
        Some(b'-') => (true, &bytes[1..]),
        Some(b'+') => (false, &bytes[1..]),
        _ => (false, bytes),
    };
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return Err(nfe(s));
    }
    let mut acc: i128 = 0;
    for d in digits {
        acc = acc * 10 + i128::from(d - b'0');
        if acc > i128::from(i64::MAX) + 1 {
            return Err(nfe(s));
        }
    }
    let v = if neg { -acc } else { acc };
    i64::try_from(v).map_err(|_| nfe(s))
}

/// Character.forDigit(d, radix) for 0 <= d < radix <= 36.
pub fn for_digit(d: u32, radix: u32) -> char {
    if d >= radix || !(2..=36).contains(&radix) {
        '\0'
    } else {
        char::from_digit(d, radix).unwrap()
    }
}

/// Long.toString(v, radix). Radix outside 2..=36 falls back to 10, like Java.
pub fn long_to_string_radix(v: i64, radix: u32) -> String {
    let radix = if (2..=36).contains(&radix) { radix } else { 10 };
    if v == 0 {
        return "0".into();
    }
    let neg = v < 0;
    let mut mag = v.unsigned_abs();
    let mut out = Vec::new();
    while mag != 0 {
        out.push(for_digit((mag % u64::from(radix)) as u32, radix));
        mag /= u64::from(radix);
    }
    if neg {
        out.push('-');
    }
    out.iter().rev().collect()
}

/// Long.toUnsignedString(v).
pub fn long_to_unsigned_string(v: i64) -> String {
    (v as u64).to_string()
}

// ---- Float.toString / Double.toString (JDK 19+ shortest-repr algorithm) ----

fn java_layout(neg: bool, digits: &str, exp10: i32) -> String {
    // value = d1.d2d3... x 10^exp10
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    if (-3..7).contains(&exp10) {
        if exp10 >= 0 {
            let int_len = exp10 as usize + 1;
            let mut d = digits.to_string();
            while d.len() < int_len {
                d.push('0');
            }
            out.push_str(&d[..int_len]);
            out.push('.');
            if d.len() > int_len {
                out.push_str(&d[int_len..]);
            } else {
                out.push('0');
            }
        } else {
            out.push_str("0.");
            for _ in 0..(-exp10 - 1) {
                out.push('0');
            }
            out.push_str(digits);
        }
    } else {
        out.push_str(&digits[..1]);
        out.push('.');
        if digits.len() > 1 {
            out.push_str(&digits[1..]);
        } else {
            out.push('0');
        }
        out.push('E');
        out.push_str(&exp10.to_string());
    }
    out
}

fn split_sci(s: &str) -> (String, i32) {
    // s looks like "1.2345e-5" or "5e-324"
    let (mant, exp) = s.split_once('e').unwrap();
    (mant.replace('.', ""), exp.parse().unwrap())
}

macro_rules! java_fp_to_string {
    ($name:ident, $t:ty) => {
        pub fn $name(x: $t) -> String {
            if x.is_nan() {
                return "NaN".into();
            }
            if x.is_infinite() {
                return if x < 0.0 {
                    "-Infinity".into()
                } else {
                    "Infinity".into()
                };
            }
            let neg = x.is_sign_negative();
            if x == 0.0 {
                return if neg { "-0.0".into() } else { "0.0".into() };
            }
            let a = x.abs();
            let (mut digits, exp) = split_sci(&format!("{:e}", a));
            let mut exp = exp;
            if digits.len() > 1 {
                // Rust's shortest printer rounds exact ties up; Java picks the n-digit decimal
                // closest to the exact value, ties to even. `{:.*e}` rounds exactly (half-even),
                // so use it when it still round-trips.
                let n = digits.len();
                let cand = format!("{:.*e}", n - 1, a);
                if cand.parse::<$t>().ok() == Some(a) {
                    let (d2, e2) = split_sci(&cand);
                    digits = d2;
                    exp = e2;
                }
            }
            if digits.len() == 1 {
                // Java picks the closest 2-digit decimal when the shortest has 1 digit.
                let (d2, e2) = split_sci(&format!("{:.1e}", a));
                digits = d2;
                exp = e2;
            }
            // Strip trailing zeros beyond the first digit (Java never prints them).
            while digits.len() > 1 && digits.ends_with('0') {
                digits.pop();
            }
            java_layout(neg, &digits, exp)
        }
    };
}
java_fp_to_string!(float_to_string, f32);
java_fp_to_string!(double_to_string, f64);
