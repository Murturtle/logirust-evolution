use super::direction::Direction;
use crate::java::{self, JavaException};
use std::cmp::Ordering;

/// Port of `Location`: immutable grid point. Equality ignores `has_to_snap`, like Java.
#[derive(Clone, Copy, Debug)]
pub struct Location {
    pub x: i32,
    pub y: i32,
    has_to_snap: bool,
}

impl Location {
    /// `Location.create(x, y, hasToSnap)`.
    ///
    /// QUIRK: Java computes `Math.round(x / 5) * 5` where `x / 5` is *integer* division
    /// (truncation toward zero), so snapping truncates instead of rounding to nearest.
    pub fn create(x: i32, y: i32, has_to_snap: bool) -> Location {
        let snap = |v: i32| -> i32 {
            // Math.round(float) of an int-valued float; the int->float cast loses precision
            // above 2^24 exactly like Java's int->float widening.
            let q = (v / 5) as f32;
            (q as i32) * 5
        };
        let (x, y) = if has_to_snap {
            (snap(x), snap(y))
        } else {
            (x, y)
        };
        Location { x, y, has_to_snap }
    }

    /// `Location.parse` (always snaps).
    pub fn parse(value: &str) -> Result<Location, JavaException> {
        let base = value;
        let mut value = java::trim(value);
        let first = value.chars().next().ok_or_else(|| {
            JavaException::StringIndexOutOfBounds("Index 0 out of bounds for length 0".into())
        })?;
        if first == '(' {
            if !value.ends_with(')') || value.len() == 1 {
                return Err(JavaException::NumberFormat(format!(
                    "invalid point '{base}'"
                )));
            }
            value = &value[1..value.len() - 1];
        }
        let value = java::trim(value);
        let comma = value
            .find(',')
            .or_else(|| value.find(' '))
            .ok_or_else(|| JavaException::NumberFormat(format!("invalid point '{base}'")))?;
        let x = java::parse_int(java::trim(&value[..comma]))?;
        let y = java::parse_int(java::trim(&value[comma + 1..]))?;
        Ok(Location::create(x, y, true))
    }

    pub fn x(self) -> i32 {
        self.x
    }

    pub fn y(self) -> i32 {
        self.y
    }

    /// Java `hashCode()` (`31 * x + y` of the stored coordinates).
    pub fn java_hash_code(self) -> i32 {
        31 * self.x + self.y
    }

    pub fn manhattan_distance_to_xy(self, x: i32, y: i32) -> i32 {
        (x - self.x).abs() + (y - self.y).abs()
    }

    pub fn manhattan_distance_to(self, o: Location) -> i32 {
        (o.x - self.x).abs() + (o.y - self.y).abs()
    }

    /// Rotates around (xc, yc) assuming `self` faces `from` and the result should face `to`.
    pub fn rotate(self, from: Direction, to: Direction, xc: i32, yc: i32) -> Location {
        let mut degrees = to.to_degrees() - from.to_degrees();
        while degrees >= 360 {
            degrees -= 360;
        }
        while degrees < 0 {
            degrees += 360;
        }
        let dx = self.x - xc;
        let dy = self.y - yc;
        match degrees {
            90 => Location::create(xc + dy, yc - dx, self.has_to_snap),
            180 => Location::create(xc - dx, yc - dy, self.has_to_snap),
            270 => Location::create(xc - dy, yc + dx, self.has_to_snap),
            _ => self,
        }
    }

    pub fn translate_dir(self, dir: Direction, dist: i32) -> Location {
        self.translate_dir_right(dir, dist, 0)
    }

    pub fn translate_dir_right(self, dir: Direction, dist: i32, right: i32) -> Location {
        if dist == 0 && right == 0 {
            return self;
        }
        let s = self.has_to_snap;
        match dir {
            Direction::East => Location::create(self.x + dist, self.y + right, s),
            Direction::West => Location::create(self.x - dist, self.y - right, s),
            Direction::South => Location::create(self.x - right, self.y + dist, s),
            Direction::North => Location::create(self.x + right, self.y - dist, s),
        }
    }

    pub fn translate(self, dx: i32, dy: i32) -> Location {
        if dx == 0 && dy == 0 {
            return self;
        }
        Location::create(self.x + dx, self.y + dy, self.has_to_snap)
    }
}

impl PartialEq for Location {
    fn eq(&self, other: &Self) -> bool {
        self.x == other.x && self.y == other.y
    }
}
impl Eq for Location {}

impl std::hash::Hash for Location {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.x.hash(state);
        self.y.hash(state);
    }
}

impl PartialOrd for Location {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// `compareTo`: `this.x - other.x` (wrapping) then `this.y - other.y`, sign taken.
impl Ord for Location {
    fn cmp(&self, other: &Self) -> Ordering {
        let d = if self.x != other.x {
            self.x - other.x
        } else {
            self.y - other.y
        };
        d.cmp(&0)
    }
}

impl std::fmt::Display for Location {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "({},{})", self.x, self.y)
    }
}

/// `Location.At`: things that sit at a location, plus Java's hashCode for tie-breaking.
pub trait LocationAt {
    fn location(&self) -> Location;
    fn java_hash_code(&self) -> i32;
}

impl Location {
    /// `Location.CompareHorizontal`: left before right, top before bottom, then hashCode.
    pub fn compare_horizontal(a: &dyn LocationAt, b: &dyn LocationAt) -> Ordering {
        let (al, bl) = (a.location(), b.location());
        let d = if al.x != bl.x {
            al.x - bl.x
        } else if al.y != bl.y {
            al.y - bl.y
        } else {
            a.java_hash_code() - b.java_hash_code()
        };
        d.cmp(&0)
    }

    /// `Location.CompareVertical`: top before bottom, left before right, then hashCode.
    pub fn compare_vertical(a: &dyn LocationAt, b: &dyn LocationAt) -> Ordering {
        let (al, bl) = (a.location(), b.location());
        let d = if al.y != bl.y {
            al.y - bl.y
        } else if al.x != bl.x {
            al.x - bl.x
        } else {
            a.java_hash_code() - b.java_hash_code()
        };
        d.cmp(&0)
    }

    pub fn sort_horizontal<T: LocationAt>(list: &mut [T]) {
        list.sort_by(|a, b| Self::compare_horizontal(a, b));
    }

    pub fn sort_vertical<T: LocationAt>(list: &mut [T]) {
        list.sort_by(|a, b| Self::compare_vertical(a, b));
    }
}
