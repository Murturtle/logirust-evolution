use crate::java::{self, JavaException};
use std::cmp::Ordering;

use super::value::Value;

/// Port of `BitWidth` (0..=64; width 0 is `UNKNOWN`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BitWidth {
    width: i32,
}

impl BitWidth {
    pub const UNKNOWN: BitWidth = BitWidth { width: 0 };
    pub const ONE: BitWidth = BitWidth { width: 1 };
    pub const MAXWIDTH: i32 = Value::MAX_WIDTH;
    pub const MINWIDTH: i32 = 1;

    /// `BitWidth.create`; panics where Java throws IllegalArgumentException.
    pub fn create(width: i32) -> BitWidth {
        Self::try_create(width).unwrap_or_else(|e| panic!("{e}"))
    }

    pub fn try_create(width: i32) -> Result<BitWidth, JavaException> {
        if width < 0 {
            Err(JavaException::IllegalArgument(format!(
                "width {width} must be positive"
            )))
        } else if width > Self::MAXWIDTH {
            Err(JavaException::IllegalArgument(format!(
                "width {width} must be at most {}",
                Self::MAXWIDTH
            )))
        } else {
            Ok(BitWidth { width })
        }
    }

    /// `BitWidth.parse`: optional leading '/', then Integer.parseInt.
    pub fn parse(s: &str) -> Result<BitWidth, JavaException> {
        if s.is_empty() {
            return Err(JavaException::NumberFormat(
                "Width string cannot be null".into(),
            ));
        }
        let s = s.strip_prefix('/').unwrap_or(s);
        Self::try_create(java::parse_int(s)?)
    }

    /// Validation done by the attribute editor (`BitWidth.Attribute.parse`), English messages.
    pub fn parse_attribute(s: &str, min: i32, max: i32) -> Result<BitWidth, JavaException> {
        let v = java::parse_long(s).map_err(|_| {
            JavaException::NumberFormat(format!("Expected integer value, got \"{s}\""))
        })?;
        if v < i64::from(min) {
            return Err(JavaException::NumberFormat(format!(
                "Bit width must be at least {min}"
            )));
        }
        if v > i64::from(max) {
            return Err(JavaException::NumberFormat(format!(
                "Bit width must be at most {max}"
            )));
        }
        Ok(Self::create(v as i32))
    }

    pub fn mask(self) -> i64 {
        if self.width == 0 {
            0
        } else if self.width == Self::MAXWIDTH {
            -1
        } else {
            (1i64 << self.width) - 1
        }
    }

    pub fn width(self) -> i32 {
        self.width
    }

    pub fn java_hash_code(self) -> i32 {
        self.width
    }
}

impl PartialOrd for BitWidth {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for BitWidth {
    fn cmp(&self, other: &Self) -> Ordering {
        self.width.cmp(&other.width)
    }
}

impl std::fmt::Display for BitWidth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.width)
    }
}
