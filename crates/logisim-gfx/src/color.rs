//! `java.awt.Color` equivalents and the default theme colours from `AppPreferences`.

/// ARGB packed like Java's `Color.getRGB()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color(pub u32);

impl Color {
    pub const WHITE: Color = Color(0xFFFF_FFFF);
    pub const BLACK: Color = Color(0xFF00_0000);

    /// `new Color(int rgb)`: alpha is forced to 255 (the high byte is ignored).
    pub const fn from_rgb(rgb: u32) -> Color {
        Color(0xFF00_0000 | (rgb & 0x00FF_FFFF))
    }

    /// `new Color(int argb, true)`.
    pub const fn from_argb(argb: u32) -> Color {
        Color(argb)
    }

    pub fn r(self) -> u8 {
        (self.0 >> 16) as u8
    }
    pub fn g(self) -> u8 {
        (self.0 >> 8) as u8
    }
    pub fn b(self) -> u8 {
        self.0 as u8
    }
    pub fn a(self) -> u8 {
        (self.0 >> 24) as u8
    }

    /// (r, g, b, a) as 0..=1 floats for Cairo.
    pub fn to_cairo(self) -> (f64, f64, f64, f64) {
        (
            f64::from(self.r()) / 255.0,
            f64::from(self.g()) / 255.0,
            f64::from(self.b()) / 255.0,
            f64::from(self.a()) / 255.0,
        )
    }
}

/// Theme colours (light = FlatLaf IntelliJ default, dark = FlatLaf Darcula-like).
/// Values copied from `AppPreferences` DEFAULT_* / DARK_* constants.
#[derive(Clone, Copy, Debug)]
pub struct Theme {
    pub canvas_bg: Color,
    pub grid_bg: Color,
    pub grid_dot: Color,
    pub grid_zoomed_dot: Color,
}

impl Theme {
    pub const LIGHT: Theme = Theme {
        canvas_bg: Color(0xFFFF_FFFF),
        grid_bg: Color(0xFFFF_FFFF),
        grid_dot: Color(0xFF77_7777),
        grid_zoomed_dot: Color(0xFFCC_CCCC),
    };
    pub const DARK: Theme = Theme {
        canvas_bg: Color(0xFF2B_2B2B),
        grid_bg: Color(0xFF2B_2B2B),
        grid_dot: Color(0xFFAA_AAAA),
        grid_zoomed_dot: Color(0xFF66_6666),
    };
}
