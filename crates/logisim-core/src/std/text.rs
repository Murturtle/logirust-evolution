//! Port of `std.base.Text` and `std.base.TextAttributes`.
//!
//! NOTE: `FormulaText` (`$...$` formula labels) is not ported: such text is drawn as plain text.
//! The text colour is always the stored (light theme) colour (`ColorUtil.getThemeTextColor`).

use std::sync::Mutex;

use crate::data::Bounds;
use crate::gfx::{
    Color, Font, Graphics, H_CENTER, H_LEFT, H_RIGHT, V_BASELINE, V_BOTTOM, V_CENTER, V_TOP,
};
use crate::std::gates::PaintInfo;

pub const NAME: &str = "Text";

/// `TextAttributes.offsetBounds`: a cache that is not part of the attribute values.
#[derive(Debug, Default)]
pub struct BoundsCache(Mutex<Option<Bounds>>);

impl Clone for BoundsCache {
    fn clone(&self) -> Self {
        BoundsCache(Mutex::new(*self.0.lock().unwrap()))
    }
}

impl PartialEq for BoundsCache {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TextAttributes {
    pub text: String,
    /// `Font.toStandardString`, e.g. `SansSerif bold 12` (`StdAttr.DEFAULT_LABEL_FONT`).
    pub font: String,
    pub color: Color,
    pub halign: i32,
    pub valign: i32,
    pub offset_bounds: BoundsCache,
}

pub const DEFAULT_FONT: &str = "SansSerif bold 12";

impl Default for TextAttributes {
    fn default() -> Self {
        TextAttributes {
            text: String::new(),
            font: DEFAULT_FONT.to_string(),
            color: Color::BLACK,
            halign: H_CENTER,
            valign: V_BASELINE,
            offset_bounds: BoundsCache::default(),
        }
    }
}

impl TextAttributes {
    /// `TextAttributes.setValue` clears the cached bounds.
    pub fn clear_bounds(&self) {
        *self.offset_bounds.0.lock().unwrap() = None;
    }

    /// `Attributes.forFont` standard string -> the logical font used for drawing.
    pub fn gfx_font(&self) -> Font {
        let parts: Vec<&str> = self.font.split(' ').collect();
        let family = match parts.first().copied() {
            Some("monospaced") | Some("Monospaced") => "monospaced",
            Some("Dialog") => "Dialog",
            _ => "SansSerif",
        };
        let bold = parts.get(1).is_some_and(|s| s.contains("bold"));
        let size = parts.get(2).and_then(|s| s.parse().ok()).unwrap_or(12);
        Font { family, bold, size }
    }
}

pub fn halign_name(v: i32) -> &'static str {
    match v {
        H_LEFT => "left",
        H_RIGHT => "right",
        _ => "center",
    }
}

pub fn halign_parse(s: &str) -> Option<i32> {
    match s {
        "left" => Some(H_LEFT),
        "right" => Some(H_RIGHT),
        "center" => Some(H_CENTER),
        _ => None,
    }
}

pub fn valign_name(v: i32) -> &'static str {
    match v {
        V_TOP => "top",
        V_BOTTOM => "bottom",
        V_BASELINE => "base",
        _ => "center",
    }
}

pub fn valign_parse(s: &str) -> Option<i32> {
    match s {
        "top" => Some(V_TOP),
        "base" => Some(V_BASELINE),
        "bottom" => Some(V_BOTTOM),
        "center" => Some(V_CENTER),
        _ => None,
    }
}

/// `StringUtil.estimateBounds(text, font, halign, valign)`
pub fn estimate_bounds(text: &str, size: i32, halign: i32, valign: i32) -> Bounds {
    let chars: Vec<char> = if text.is_empty() {
        vec!['X']
    } else {
        text.chars().collect()
    };
    let (mut n, mut c, mut lines) = (0i32, 0i32, 0i32);
    for &ch in &chars {
        if ch == '\n' {
            n = c.max(n);
            c = 0;
            lines += 1;
        } else if ch == '\t' {
            c += 4;
        } else {
            c += 1;
        }
    }
    if *chars.last().unwrap() != '\n' {
        n = c.max(n);
        lines += 1;
    }
    let h = size * lines;
    let w = size * n * 2 / 3; // assume approx monospace 12x8 aspect ratio
    let x = if halign == H_LEFT {
        0
    } else if halign == H_RIGHT {
        -w
    } else {
        -w / 2
    };
    let y = if valign == V_TOP {
        0
    } else if valign == V_CENTER {
        -h / 2
    } else {
        -h
    };
    Bounds::create(x, y, w, h)
}

/// `Text.getOffsetBounds`
pub fn offset_bounds(a: &TextAttributes) -> Bounds {
    if a.text.is_empty() {
        return Bounds::EMPTY_BOUNDS;
    }
    let mut cache = a.offset_bounds.0.lock().unwrap();
    if let Some(b) = *cache {
        return b;
    }
    let b = estimate_bounds(&a.text, a.gfx_font().size, a.halign, a.valign);
    *cache = Some(b);
    b
}

/// `Text.paintGhost` (also what `paintInstance` draws): the text at the component location, then
/// the cached bounds are replaced by the measured ones.
pub fn paint(g: &mut dyn Graphics, info: &PaintInfo, a: &TextAttributes) {
    let text = &a.text;
    if text.is_empty() {
        return;
    }
    g.save();
    g.set_color(a.color);
    g.set_font(a.gfx_font());
    g.draw_text(text, info.loc.x(), info.loc.y(), a.halign, a.valign);
    let trim = text.strip_suffix(' ').unwrap_or(text);
    let new_bds = if trim.is_empty() {
        Bounds::EMPTY_BOUNDS
    } else {
        let (x, y, w, h) = g.text_bounds(trim, 0, 0, a.halign, a.valign);
        Bounds::create(x, y, w, h).expand(4)
    };
    g.restore();
    let mut cache = a.offset_bounds.0.lock().unwrap();
    if *cache != Some(new_bds) {
        *cache = Some(new_bds);
    }
}
