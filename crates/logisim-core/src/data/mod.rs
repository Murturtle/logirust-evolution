//! Port of com.cburch.logisim.data (value model, geometry primitives).

mod bit_width;
mod bounds;
mod direction;
mod location;
pub mod mini_float;
mod value;

pub use bit_width::BitWidth;
pub use bounds::Bounds;
pub use direction::Direction;
pub use location::{Location, LocationAt};
pub use value::{Value, ValueChars};
