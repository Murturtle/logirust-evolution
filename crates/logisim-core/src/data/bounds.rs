use super::direction::Direction;
use super::location::Location;
use crate::awt::Rectangle;

/// Port of `Bounds`: immutable rectangle.
///
/// QUIRK (kept): Java's constructor tried to clamp negative width/height but only modified its
/// local parameters, so negative sizes are stored unchanged.
///
/// QUIRK (kept): `EMPTY_BOUNDS` is compared by *identity* in Java. `Bounds.create(0,0,0,0)` is a
/// different object that is *not* treated as empty. The `empty` flag models that identity and is
/// ignored by `==` (which mirrors `equals`).
#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    x: i32,
    y: i32,
    wid: i32,
    ht: i32,
    empty: bool,
}

impl Bounds {
    pub const EMPTY_BOUNDS: Bounds = Bounds {
        x: 0,
        y: 0,
        wid: 0,
        ht: 0,
        empty: true,
    };

    pub fn create(x: i32, y: i32, wid: i32, ht: i32) -> Bounds {
        Bounds {
            x,
            y,
            wid,
            ht,
            empty: false,
        }
    }

    pub fn create_from_rectangle(r: Rectangle) -> Bounds {
        Self::create(r.x, r.y, r.width, r.height)
    }

    pub fn create_from_location(pt: Location) -> Bounds {
        Self::create(pt.x(), pt.y(), 1, 1)
    }

    fn is_empty_singleton(&self) -> bool {
        self.empty
    }

    /// Java `this == Bounds.EMPTY_BOUNDS` (identity), exposed for tests and callers.
    pub fn is_empty_bounds(&self) -> bool {
        self.empty
    }

    pub fn add_bounds(self, bd: Bounds) -> Bounds {
        if self.is_empty_singleton() {
            return bd;
        }
        if bd.is_empty_singleton() {
            return self;
        }
        let ret_x = bd.x.min(self.x);
        let ret_y = bd.y.min(self.y);
        let ret_w = (bd.x + bd.wid).max(self.x + self.wid) - ret_x;
        let ret_h = (bd.y + bd.ht).max(self.y + self.ht) - ret_y;
        if ret_x == self.x && ret_y == self.y && ret_w == self.wid && ret_h == self.ht {
            self
        } else if ret_x == bd.x && ret_y == bd.y && ret_w == bd.wid && ret_h == bd.ht {
            bd
        } else {
            Self::create(ret_x, ret_y, ret_w, ret_h)
        }
    }

    pub fn add_point(self, x: i32, y: i32) -> Bounds {
        if self.is_empty_singleton() {
            return Self::create(x, y, 1, 1);
        }
        if self.contains_xy(x, y) {
            return self;
        }
        let mut new_x = self.x;
        let mut new_w = self.wid;
        let mut new_y = self.y;
        let mut new_h = self.ht;
        if x < self.x {
            new_x = x;
            new_w = (self.x + self.wid) - x;
        } else if x >= self.x + self.wid {
            new_x = self.x;
            new_w = x - self.x + 1;
        }
        if y < self.y {
            new_y = y;
            new_h = (self.y + self.ht) - y;
        } else if y >= self.y + self.ht {
            new_y = self.y;
            new_h = y - self.y + 1;
        }
        Self::create(new_x, new_y, new_w, new_h)
    }

    pub fn add_rect(self, x: i32, y: i32, wid: i32, ht: i32) -> Bounds {
        if self.is_empty_singleton() {
            return Self::create(x, y, wid, ht);
        }
        let ret_x = x.min(self.x);
        let ret_y = y.min(self.y);
        let ret_w = (x + wid).max(self.x + self.wid) - ret_x;
        let ret_h = (y + ht).max(self.y + self.ht) - ret_y;
        if ret_x == self.x && ret_y == self.y && ret_w == self.wid && ret_h == self.ht {
            self
        } else {
            Self::create(ret_x, ret_y, ret_w, ret_h)
        }
    }

    pub fn add_location(self, p: Location) -> Bounds {
        self.add_point(p.x(), p.y())
    }

    /// QUIRK (kept): the Java conditions `y - fudge >= py && py <= y1 + fudge` are inverted
    /// relative to what the author evidently meant; reproduced verbatim.
    pub fn border_contains_xy(&self, px: i32, py: i32, fudge: i32) -> bool {
        let x1 = self.x + self.wid - 1;
        let y1 = self.y + self.ht - 1;
        if (px - self.x).abs() <= fudge || (px - x1).abs() <= fudge {
            return self.y - fudge >= py && py <= y1 + fudge;
        }
        if (py - self.y).abs() <= fudge || (py - y1).abs() <= fudge {
            return self.x - fudge >= px && px <= x1 + fudge;
        }
        false
    }

    pub fn border_contains(&self, p: Location, fudge: i32) -> bool {
        self.border_contains_xy(p.x(), p.y(), fudge)
    }

    pub fn contains_bounds(&self, bd: &Bounds) -> bool {
        self.contains_rect(bd.x, bd.y, bd.wid, bd.ht)
    }

    pub fn contains_xy(&self, px: i32, py: i32) -> bool {
        self.contains_xy_err(px, py, 0)
    }

    pub fn contains_xy_err(&self, px: i32, py: i32, allowed_error: i32) -> bool {
        px >= self.x - allowed_error
            && px < self.x + self.wid + allowed_error
            && py >= self.y - allowed_error
            && py < self.y + self.ht + allowed_error
    }

    pub fn contains_rect(&self, x: i32, y: i32, wid: i32, ht: i32) -> bool {
        let oth_x = if wid <= 0 { x } else { x + wid - 1 };
        let oth_y = if ht <= 0 { y } else { y + ht - 1 };
        self.contains_xy(x, y) && self.contains_xy(oth_x, oth_y)
    }

    pub fn contains(&self, p: Location) -> bool {
        self.contains_xy_err(p.x(), p.y(), 0)
    }

    pub fn contains_err(&self, p: Location, allowed_error: i32) -> bool {
        self.contains_xy_err(p.x(), p.y(), allowed_error)
    }

    /// Grows by `d` in each direction.
    pub fn expand(self, d: i32) -> Bounds {
        if self.is_empty_singleton() || d == 0 {
            return self;
        }
        Self::create(self.x - d, self.y - d, self.wid + 2 * d, self.ht + 2 * d)
    }

    pub fn center_x(&self) -> i32 {
        self.x + self.wid / 2
    }

    pub fn center_y(&self) -> i32 {
        self.y + self.ht / 2
    }

    pub fn height(&self) -> i32 {
        self.ht
    }

    pub fn width(&self) -> i32 {
        self.wid
    }

    pub fn x(&self) -> i32 {
        self.x
    }

    pub fn y(&self) -> i32 {
        self.y
    }

    /// Java `hashCode()`.
    pub fn java_hash_code(&self) -> i32 {
        let mut ret = 31 * self.x + self.y;
        ret = 31 * ret + self.wid;
        ret = 31 * ret + self.ht;
        ret
    }

    pub fn intersect(&self, other: &Bounds) -> Bounds {
        let mut x0 = self.x;
        let mut y0 = self.y;
        let mut x1 = x0 + self.wid;
        let mut y1 = y0 + self.ht;
        let x2 = other.x;
        let y2 = other.y;
        let x3 = x2 + other.wid;
        let y3 = y2 + other.ht;
        if x2 > x0 {
            x0 = x2;
        }
        if y2 > y0 {
            y0 = y2;
        }
        if x3 < x1 {
            x1 = x3;
        }
        if y3 < y1 {
            y1 = y3;
        }
        if x1 < x0 || y1 < y0 {
            Self::EMPTY_BOUNDS
        } else {
            Self::create(x0, y0, x1 - x0, y1 - y0)
        }
    }

    pub fn rotate(self, from: Direction, to: Direction, xc: i32, yc: i32) -> Bounds {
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
            90 => Self::create(xc + dy, yc - dx - self.wid, self.ht, self.wid),
            180 => Self::create(xc - dx - self.wid, yc - dy - self.ht, self.wid, self.ht),
            270 => Self::create(xc - dy - self.ht, yc + dx, self.ht, self.wid),
            _ => self,
        }
    }

    pub fn to_rectangle(&self) -> Rectangle {
        Rectangle {
            x: self.x,
            y: self.y,
            width: self.wid,
            height: self.ht,
        }
    }

    pub fn translate(self, dx: i32, dy: i32) -> Bounds {
        if self.is_empty_singleton() || (dx == 0 && dy == 0) {
            return self;
        }
        Self::create(self.x + dx, self.y + dy, self.wid, self.ht)
    }
}

impl PartialEq for Bounds {
    fn eq(&self, other: &Self) -> bool {
        self.x == other.x && self.y == other.y && self.wid == other.wid && self.ht == other.ht
    }
}
impl Eq for Bounds {}

impl std::fmt::Display for Bounds {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "({},{}): {}x{}", self.x, self.y, self.wid, self.ht)
    }
}
