//! Minimal stand-ins for java.awt value types used by the model.

/// java.awt.Rectangle (mutable fields, int coordinates).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rectangle {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}
