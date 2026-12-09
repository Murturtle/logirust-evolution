use crate::java::JavaException;

/// Port of `Direction`. Ids: east 0, north 1, west 2, south 3 (counter-clockwise).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Direction {
    East,
    North,
    West,
    South,
}

impl Direction {
    pub const CARDINALS: [Direction; 4] = [Self::East, Self::North, Self::West, Self::South];

    pub fn id(self) -> i32 {
        match self {
            Self::East => 0,
            Self::North => 1,
            Self::West => 2,
            Self::South => 3,
        }
    }

    /// Internal name, also the string used in `.circ` files.
    pub fn name(self) -> &'static str {
        match self {
            Self::East => "east",
            Self::North => "north",
            Self::West => "west",
            Self::South => "south",
        }
    }

    pub fn parse(s: &str) -> Result<Direction, JavaException> {
        Self::CARDINALS
            .into_iter()
            .find(|d| d.name() == s)
            .ok_or_else(|| JavaException::NumberFormat("Value not among choices".into()))
    }

    pub fn left(self) -> Direction {
        Self::CARDINALS[((self.id() + 1) % 4) as usize]
    }

    pub fn right(self) -> Direction {
        Self::CARDINALS[((self.id() + 3) % 4) as usize]
    }

    pub fn reverse(self) -> Direction {
        Self::CARDINALS[((self.id() + 2) % 4) as usize]
    }

    pub fn to_degrees(self) -> i32 {
        self.id() * 90
    }

    pub fn to_radians(self) -> f64 {
        f64::from(self.id()) * std::f64::consts::PI / 2.0
    }

    /// Java `hashCode()`.
    pub fn java_hash_code(self) -> i32 {
        self.id()
    }

    /// i18n keys (strings/data/data.properties) for the two display variants.
    pub fn display_key(self) -> &'static str {
        match self {
            Self::East => "directionEastOption",
            Self::North => "directionNorthOption",
            Self::West => "directionWestOption",
            Self::South => "directionSouthOption",
        }
    }

    pub fn vertical_display_key(self) -> &'static str {
        match self {
            Self::East => "directionEastVertical",
            Self::North => "directionNorthVertical",
            Self::West => "directionWestVertical",
            Self::South => "directionSouthVertical",
        }
    }
}

impl std::fmt::Display for Direction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}
