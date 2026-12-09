//! A small `java.awt.Graphics2D`-shaped drawing interface, plus `GeneralPath`.
//!
//! Component painters (ported from `paintInstance`) draw through [`Graphics`]; the Cairo
//! backend lives in `logisim-gfx`. Coordinates are Java user-space integers/doubles.

use crate::awt::Rectangle;

/// ARGB packed like `java.awt.Color.getRGB()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color(pub u32);

impl Color {
    pub const WHITE: Color = Color(0xFFFF_FFFF);
    pub const BLACK: Color = Color(0xFF00_0000);
    pub const BLUE: Color = Color(0xFF00_00FF);
    /// `new Color(int rgb)`: alpha forced to 255.
    pub const fn from_rgb(rgb: u32) -> Color {
        Color(0xFF00_0000 | (rgb & 0x00FF_FFFF))
    }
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
}

/// The logical Java fonts used by the ported painters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Font {
    /// "monospaced", "SansSerif" or "Dialog" (Java logical font names).
    pub family: &'static str,
    pub bold: bool,
    pub size: i32,
}

impl Font {
    /// `Graphics` default for a fresh `BufferedImage`/component: `Dialog` plain 12.
    pub const DEFAULT: Font = Font {
        family: "Dialog",
        bold: false,
        size: 12,
    };
    /// `StdAttr.DEFAULT_LABEL_FONT`
    pub const LABEL: Font = Font {
        family: "SansSerif",
        bold: true,
        size: 16,
    };
    /// `Pin.DEFAULT_FONT`
    pub const MONOSPACED_12: Font = Font {
        family: "monospaced",
        bold: false,
        size: 12,
    };
}

/// `GraphicsUtil` alignment constants.
pub const H_LEFT: i32 = -1;
pub const H_CENTER: i32 = 0;
pub const H_RIGHT: i32 = 1;
pub const V_TOP: i32 = -1;
pub const V_CENTER: i32 = 0;
pub const V_BASELINE: i32 = 1;
pub const V_BOTTOM: i32 = 2;
pub const V_CENTER_OVERALL: i32 = 3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seg {
    MoveTo(f64, f64),
    LineTo(f64, f64),
    QuadTo(f64, f64, f64, f64),
    CurveTo(f64, f64, f64, f64, f64, f64),
    Close,
}

/// `java.awt.geom.GeneralPath` (non-zero winding).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GeneralPath {
    pub segs: Vec<Seg>,
}

impl GeneralPath {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn move_to(&mut self, x: f64, y: f64) {
        self.segs.push(Seg::MoveTo(x, y));
    }
    pub fn line_to(&mut self, x: f64, y: f64) {
        self.segs.push(Seg::LineTo(x, y));
    }
    pub fn quad_to(&mut self, cx: f64, cy: f64, x: f64, y: f64) {
        self.segs.push(Seg::QuadTo(cx, cy, x, y));
    }
    pub fn curve_to(&mut self, c1x: f64, c1y: f64, c2x: f64, c2y: f64, x: f64, y: f64) {
        self.segs.push(Seg::CurveTo(c1x, c1y, c2x, c2y, x, y));
    }
    pub fn close_path(&mut self) {
        self.segs.push(Seg::Close);
    }

    /// `append(other, connect)`: with `connect`, the first moveTo of `other` becomes a lineTo.
    pub fn append(&mut self, other: &GeneralPath, connect: bool) {
        for (i, s) in other.segs.iter().enumerate() {
            match (*s, connect && i == 0) {
                (Seg::MoveTo(x, y), true) => self.segs.push(Seg::LineTo(x, y)),
                (s, _) => self.segs.push(s),
            }
        }
    }

    /// `Path2D.contains(x, y)`: even a non-closed subpath is implicitly closed for the test.
    pub fn contains(&self, px: f64, py: f64) -> bool {
        let mut winding = 0i32;
        let (mut sx, mut sy) = (0.0, 0.0);
        let (mut cx, mut cy) = (0.0, 0.0);
        let mut open = false;
        let edge = |x0: f64, y0: f64, x1: f64, y1: f64, w: &mut i32| {
            // ray towards +x
            if (y0 <= py) != (y1 <= py) {
                let t = (py - y0) / (y1 - y0);
                let x = x0 + t * (x1 - x0);
                if x > px {
                    *w += if y1 > y0 { 1 } else { -1 };
                }
            }
        };
        for s in &self.segs {
            match *s {
                Seg::MoveTo(x, y) => {
                    if open {
                        edge(cx, cy, sx, sy, &mut winding);
                    }
                    sx = x;
                    sy = y;
                    cx = x;
                    cy = y;
                    open = true;
                }
                Seg::LineTo(x, y) => {
                    edge(cx, cy, x, y, &mut winding);
                    cx = x;
                    cy = y;
                }
                Seg::QuadTo(qx, qy, x, y) => {
                    const N: usize = 64;
                    let (mut ax, mut ay) = (cx, cy);
                    for i in 1..=N {
                        let t = i as f64 / N as f64;
                        let u = 1.0 - t;
                        let bx = u * u * cx + 2.0 * u * t * qx + t * t * x;
                        let by = u * u * cy + 2.0 * u * t * qy + t * t * y;
                        edge(ax, ay, bx, by, &mut winding);
                        ax = bx;
                        ay = by;
                    }
                    cx = x;
                    cy = y;
                }
                Seg::CurveTo(ax1, ay1, bx1, by1, x, y) => {
                    const N: usize = 64;
                    let (mut ax, mut ay) = (cx, cy);
                    for i in 1..=N {
                        let t = i as f64 / N as f64;
                        let u = 1.0 - t;
                        let bx = u * u * u * cx
                            + 3.0 * u * u * t * ax1
                            + 3.0 * u * t * t * bx1
                            + t * t * t * x;
                        let by = u * u * u * cy
                            + 3.0 * u * u * t * ay1
                            + 3.0 * u * t * t * by1
                            + t * t * t * y;
                        edge(ax, ay, bx, by, &mut winding);
                        ax = bx;
                        ay = by;
                    }
                    cx = x;
                    cy = y;
                }
                Seg::Close => {
                    edge(cx, cy, sx, sy, &mut winding);
                    cx = sx;
                    cy = sy;
                }
            }
        }
        if open {
            edge(cx, cy, sx, sy, &mut winding);
        }
        winding != 0
    }
}

/// The subset of `Graphics`/`Graphics2D` the painters use. Angles in `rotate` are radians;
/// `draw_arc` follows `Graphics.drawArc` (degrees, counter-clockwise from 3 o'clock).
pub trait Graphics {
    fn color(&self) -> Color;
    fn set_color(&mut self, c: Color);
    /// `GraphicsUtil.switchToWidth` / `setStroke(new BasicStroke(w))`.
    fn set_stroke_width(&mut self, w: f64);
    fn translate(&mut self, dx: f64, dy: f64);
    fn rotate(&mut self, theta: f64);
    fn scale(&mut self, sx: f64, sy: f64);
    /// `getTransform` / `setTransform` / `create()` / `dispose()` as a stack.
    fn save(&mut self);
    fn restore(&mut self);
    fn draw_line(&mut self, x1: i32, y1: i32, x2: i32, y2: i32);
    fn draw_polyline(&mut self, xs: &[i32], ys: &[i32]);
    fn draw_polygon(&mut self, xs: &[i32], ys: &[i32]);
    fn fill_polygon(&mut self, xs: &[i32], ys: &[i32]);
    fn draw_rect(&mut self, x: i32, y: i32, w: i32, h: i32);
    fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32);
    fn draw_oval(&mut self, x: i32, y: i32, w: i32, h: i32);
    /// `Graphics.drawRoundRect` (`RoundRectangle2D` with the given arc width/height).
    fn draw_round_rect(&mut self, x: i32, y: i32, w: i32, h: i32, arc_w: i32, arc_h: i32);
    fn fill_round_rect(&mut self, x: i32, y: i32, w: i32, h: i32, arc_w: i32, arc_h: i32);
    fn fill_oval(&mut self, x: i32, y: i32, w: i32, h: i32);
    fn draw_arc(&mut self, x: i32, y: i32, w: i32, h: i32, start: i32, extent: i32);
    fn draw_path(&mut self, path: &GeneralPath);
    fn fill_path(&mut self, path: &GeneralPath);
    /// Draws text with the baseline-left origin at (x, y) (`drawString`).
    fn draw_string(&mut self, text: &str, x: i32, y: i32);
    fn clip_bounds(&self) -> Option<Rectangle>;
    /// `Graphics.drawImage(img, x, y, w, h, null)` for the image behind `source` (a data URI or
    /// a file path, see `std::image`). No-op where images are not supported.
    fn draw_image(&mut self, _source: &str, _x: i32, _y: i32, _w: i32, _h: i32) {}
    /// `Graphics.clipRect` (intersects the clip; undone by `restore`).
    fn clip_rect(&mut self, _x: i32, _y: i32, _w: i32, _h: i32) {}
    fn set_font(&mut self, font: Font);
    /// `getFont()`
    fn font(&self) -> Font;
    /// `getFontMetrics(getFont()).stringWidth(text)`
    fn string_width(&self, text: &str) -> i32;
    /// `getFontMetrics(getFont()).getHeight()`
    fn font_height(&self) -> i32;
    /// `getFontMetrics(getFont()).getAscent()`
    fn font_ascent(&self) -> i32;
    /// `GraphicsUtil.drawText(g, text, x, y, halign, valign)` (`H_*`/`V_*` constants below).
    fn draw_text(&mut self, text: &str, x: i32, y: i32, halign: i32, valign: i32);
    /// `GraphicsUtil.getTextBounds(g, text, x, y, halign, valign)`: (x, y, width, height).
    fn text_bounds(
        &self,
        text: &str,
        x: i32,
        y: i32,
        halign: i32,
        valign: i32,
    ) -> (i32, i32, i32, i32);
    /// `GraphicsUtil.drawCenteredText(g, text, x, y)`.
    fn draw_centered_text(&mut self, text: &str, x: i32, y: i32) {
        self.draw_text(text, x, y, H_CENTER, V_CENTER);
    }
}
