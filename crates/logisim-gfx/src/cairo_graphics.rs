//! `java.awt.Graphics2D` semantics on Cairo.
//!
//! * `new BasicStroke(w)` = square caps + miter joins (limit 10), unlike Cairo's defaults.
//! * Colour and stroke width are Graphics state; transforms use Cairo's save/restore.
//! * The Logisim canvas never enables Java2D antialiasing for shapes. Java2D's non-AA shape
//!   pipeline normalizes every device-space path point to `floor(p + 0.25) + 0.25`
//!   (`STROKE_NORMALIZE`), and builds ellipses/arcs from cubic Beziers; both are reproduced
//!   so strokes and fills land on the same pixels (see tools/golden/GoldenPrims.java).

use cairo::{Context, FontSlant, FontWeight, LineCap, LineJoin};
use logisim_core::awt::Rectangle;
use logisim_core::gfx::{Color, Font, GeneralPath, Graphics, PixelImage, Seg};
use std::cell::Cell;

/// `Ellipse2D` control value: kappa = 0.5522847498307933.
const CTRL_VAL: f64 = 0.552_284_749_830_793_3;

pub struct CairoGraphics<'a> {
    cr: &'a Context,
    color: Color,
    width: f64,
    font: Font,
    stack: Vec<(Color, f64, Font)>,
    /// True while building a fill path: fills are shifted half a pixel, never normalized.
    filling: Cell<bool>,
    /// Antialiased, un-normalized drawing (icons, `UI_ANTIALIASING`).
    smooth: bool,
}

/// Java2D's `NormalizingPathIterator` rule for one device coordinate.
#[inline]
fn norm(v: f64) -> f64 {
    (v + 0.25).floor() + 0.25
}

impl<'a> CairoGraphics<'a> {
    pub fn new(cr: &'a Context) -> Self {
        cr.set_antialias(cairo::Antialias::None);
        if let Ok(mut fo) = cairo::FontOptions::new() {
            fo.set_antialias(cairo::Antialias::Gray);
            cr.set_font_options(&fo);
        }
        cr.set_line_cap(LineCap::Square);
        cr.set_line_join(LineJoin::Miter);
        cr.set_miter_limit(10.0);
        CairoGraphics {
            cr,
            color: Color::BLACK,
            width: 1.0,
            font: Font::DEFAULT,
            stack: Vec::new(),
            filling: Cell::new(false),
            smooth: false,
        }
    }

    /// Icon mode: antialiased shapes at exact coordinates (`RenderingHints.VALUE_STROKE_PURE`).
    pub fn new_smooth(cr: &'a Context) -> Self {
        let mut g = Self::new(cr);
        cr.set_antialias(cairo::Antialias::Default);
        g.smooth = true;
        g
    }

    fn apply_color(&self) {
        let c = self.color;
        self.cr.set_source_rgba(
            f64::from(c.r()) / 255.0,
            f64::from(c.g()) / 255.0,
            f64::from(c.b()) / 255.0,
            f64::from(c.a()) / 255.0,
        );
    }

    fn dev(&self, p: (f64, f64)) -> (f64, f64) {
        self.cr.user_to_device(p.0, p.1)
    }
    fn undev(&self, p: (f64, f64)) -> (f64, f64) {
        self.cr.device_to_user(p.0, p.1).unwrap_or(p)
    }

    /// Thin strokes (width <= 1) use Java2D's thin-line pipeline: pixel-centre offset only.
    fn thin(&self) -> bool {
        self.filling.get() || self.width <= 1.0
    }

    /// The device-space image of an endpoint after Java2D normalization.
    fn norm_dev(&self, d: (f64, f64)) -> (f64, f64) {
        if self.smooth {
            return d;
        }
        if self.thin() {
            (d.0 + 0.5, d.1 + 0.5)
        } else {
            (norm(d.0), norm(d.1))
        }
    }

    /// Normalizes a user-space point in device space and returns it in user space.
    fn pt(&self, x: f64, y: f64) -> (f64, f64) {
        self.undev(self.norm_dev(self.dev((x, y))))
    }

    fn move_to(&self, x: f64, y: f64) {
        let (x, y) = self.pt(x, y);
        self.cr.move_to(x, y);
    }
    fn line_to(&self, x: f64, y: f64) {
        let (x, y) = self.pt(x, y);
        self.cr.line_to(x, y);
    }

    /// Cubic from `p0` (already the current point) to `p3`: `ShapeSpanIterator` moves each
    /// control point by the adjustment of its adjacent endpoint.
    fn cubic(&self, p0: (f64, f64), c1: (f64, f64), c2: (f64, f64), p3: (f64, f64)) {
        let (d0, d3) = (self.dev(p0), self.dev(p3));
        let (n0, n3) = (self.norm_dev(d0), self.norm_dev(d3));
        let (a0, a3) = ((n0.0 - d0.0, n0.1 - d0.1), (n3.0 - d3.0, n3.1 - d3.1));
        let (d1, d2) = (self.dev(c1), self.dev(c2));
        let e1 = self.undev((d1.0 + a0.0, d1.1 + a0.1));
        let e2 = self.undev((d2.0 + a3.0, d2.1 + a3.1));
        let e3 = self.undev(n3);
        self.cr.curve_to(e1.0, e1.1, e2.0, e2.1, e3.0, e3.1);
    }

    fn stroke(&self) {
        self.apply_color();
        self.cr.set_line_width(self.width);
        self.cr.set_line_cap(LineCap::Square);
        self.cr.set_line_join(LineJoin::Miter);
        let _ = self.cr.stroke();
    }

    fn fill(&self) {
        self.apply_color();
        let _ = self.cr.fill();
    }

    fn polyline_path(&self, xs: &[i32], ys: &[i32], close: bool) {
        for (i, (x, y)) in xs.iter().zip(ys).enumerate() {
            if i == 0 {
                self.move_to(f64::from(*x), f64::from(*y));
            } else {
                self.line_to(f64::from(*x), f64::from(*y));
            }
        }
        if close {
            self.cr.close_path();
        }
    }

    /// `Ellipse2D` as four cubic Beziers starting at the east point (clockwise on screen).
    fn ellipse_path(&self, x: i32, y: i32, w: i32, h: i32) {
        let (x, y, w, h) = (f64::from(x), f64::from(y), f64::from(w), f64::from(h));
        let pcv = 0.5 + CTRL_VAL * 0.5;
        let ncv = 0.5 - CTRL_VAL * 0.5;
        let p = |fx: f64, fy: f64| (x + w * fx, y + h * fy);
        let mut cur = (x + w, y + h * 0.5);
        self.move_to(cur.0, cur.1);
        let segs = [
            [(1.0, pcv), (pcv, 1.0), (0.5, 1.0)],
            [(ncv, 1.0), (0.0, pcv), (0.0, 0.5)],
            [(0.0, ncv), (ncv, 0.0), (0.5, 0.0)],
            [(pcv, 0.0), (1.0, ncv), (1.0, 0.5)],
        ];
        for s in segs {
            let end = p(s[2].0, s[2].1);
            self.cubic(cur, p(s[0].0, s[0].1), p(s[1].0, s[1].1), end);
            cur = end;
        }
        self.cr.close_path();
    }

    /// `Arc2D.OPEN` as cubic segments of at most 90 degrees (`ArcIterator`).
    fn arc_path(&self, x: i32, y: i32, w: i32, h: i32, start: i32, extent: i32) {
        let (rx, ry) = (f64::from(w) / 2.0, f64::from(h) / 2.0);
        let (cx, cy) = (f64::from(x) + rx, f64::from(y) + ry);
        // Java angles run counter-clockwise on screen; our parameter phi runs clockwise (y down).
        let a0 = -f64::from(start).to_radians();
        let total = -f64::from(extent).to_radians();
        let n = ((f64::from(extent.abs()) / 90.0).ceil() as i32).max(1);
        let d = total / f64::from(n);
        let k = 4.0 / 3.0 * (d / 4.0).tan();
        let pt = |a: f64| (cx + rx * a.cos(), cy + ry * a.sin());
        let dir = |a: f64| (-rx * a.sin(), ry * a.cos());
        let s = pt(a0);
        self.move_to(s.0, s.1);
        let mut a = a0;
        for _ in 0..n {
            let (p1, p2) = (pt(a), pt(a + d));
            let (d1, d2) = (dir(a), dir(a + d));
            self.cubic(
                p1,
                (p1.0 + k * d1.0, p1.1 + k * d1.1),
                (p2.0 - k * d2.0, p2.1 - k * d2.1),
                p2,
            );
            a += d;
        }
    }

    fn path_from(&self, p: &GeneralPath) {
        let (mut cx, mut cy) = (0.0, 0.0);
        for s in &p.segs {
            match *s {
                Seg::MoveTo(x, y) => {
                    self.move_to(x, y);
                    cx = x;
                    cy = y;
                }
                Seg::LineTo(x, y) => {
                    self.line_to(x, y);
                    cx = x;
                    cy = y;
                }
                Seg::QuadTo(qx, qy, x, y) => {
                    let c1 = (cx + 2.0 / 3.0 * (qx - cx), cy + 2.0 / 3.0 * (qy - cy));
                    let c2 = (x + 2.0 / 3.0 * (qx - x), y + 2.0 / 3.0 * (qy - y));
                    self.cubic((cx, cy), c1, c2, (x, y));
                    cx = x;
                    cy = y;
                }
                Seg::CurveTo(x1, y1, x2, y2, x, y) => {
                    self.cubic((cx, cy), (x1, y1), (x2, y2), (x, y));
                    cx = x;
                    cy = y;
                }
                Seg::Close => self.cr.close_path(),
            }
        }
    }

    fn select_font(&self) {
        // Java logical fonts -> fontconfig families; Java sizes are 72-dpi pixels.
        let family = match self.font.family {
            "monospaced" => "monospace",
            _ => "sans-serif",
        };
        let weight = if self.font.bold {
            FontWeight::Bold
        } else {
            FontWeight::Normal
        };
        self.cr.select_font_face(family, FontSlant::Normal, weight);
        self.cr.set_font_size(f64::from(self.font.size));
        if let Ok(mut fo) = cairo::FontOptions::new() {
            let aa = if std::env::var("LOGI_TEXT_AA").is_ok_and(|v| v == "0") {
                cairo::Antialias::None
            } else {
                cairo::Antialias::Gray
            };
            fo.set_antialias(aa);
            fo.set_hint_style(cairo::HintStyle::Full);
            fo.set_hint_metrics(cairo::HintMetrics::On);
            self.cr.set_font_options(&fo);
        }
    }

    /// `FontMetrics` as Java reports them: integer string width (sum of rounded glyph
    /// advances), integer ascent (rounded up) and height.
    fn metrics(&self, text: &str) -> (i32, i32, i32) {
        self.select_font();
        let width: f64 = text
            .chars()
            .map(|c| {
                self.cr
                    .text_extents(&c.to_string())
                    .map_or(0.0, |e| e.x_advance().round())
            })
            .sum();
        let fe = self.cr.font_extents().ok();
        let ascent = fe.map_or(10, |f| f.ascent().ceil() as i32);
        let height = fe.map_or(14, |f| {
            (f.ascent() + f.descent() + f.height() - f.ascent() - f.descent()).ceil() as i32
        });
        (width as i32, ascent, height)
    }
}

struct TextLayoutInfo<'t> {
    lines: Vec<&'t str>,
    widths: Vec<i32>,
    width: i32,
    ascent: i32,
    line_height: i32,
    height: i32,
}

/// `GraphicsUtil.textLeft`
fn text_left(x: i32, width: i32, halign: i32) -> i32 {
    match halign {
        logisim_core::gfx::H_CENTER => x - width / 2,
        logisim_core::gfx::H_RIGHT => x - width,
        _ => x,
    }
}

/// `GraphicsUtil.textTop`
fn text_top(y: i32, ascent: i32, height: i32, line_count: usize, valign: i32) -> i32 {
    match valign {
        logisim_core::gfx::V_CENTER => {
            y - if line_count == 1 {
                ascent / 2
            } else {
                height / 2
            }
        }
        logisim_core::gfx::V_CENTER_OVERALL => y - height / 2,
        logisim_core::gfx::V_BASELINE => y - ascent,
        logisim_core::gfx::V_BOTTOM => y - height,
        _ => y,
    }
}

impl CairoGraphics<'_> {
    /// `GraphicsUtil.textLayout`
    fn text_layout<'t>(&self, text: &'t str) -> TextLayoutInfo<'t> {
        let lines: Vec<&str> = text.split('\n').collect();
        let mut widths = Vec::with_capacity(lines.len());
        let mut width = 0;
        for l in &lines {
            let w = self.metrics(l).0;
            widths.push(w);
            width = width.max(w);
        }
        let (_, ascent, height) = self.metrics(lines[0]);
        TextLayoutInfo {
            height: height * lines.len() as i32,
            lines,
            widths,
            width,
            ascent,
            line_height: height,
        }
    }

    fn round_rect_path(&mut self, x: i32, y: i32, w: i32, h: i32, arc_w: i32, arc_h: i32) {
        // RoundRectangle2D: straight edges joined by cubic corners (control offset r*(1-kappa)).
        let (x, y, w, h) = (f64::from(x), f64::from(y), f64::from(w), f64::from(h));
        let rx = (f64::from(arc_w) / 2.0).min(w / 2.0);
        let ry = (f64::from(arc_h) / 2.0).min(h / 2.0);
        let k = CTRL_VAL;
        self.move_to(x, y + ry);
        self.line_to(x, y + h - ry);
        self.cubic(
            (x, y + h - ry),
            (x, y + h - ry + ry * k),
            (x + rx - rx * k, y + h),
            (x + rx, y + h),
        );
        self.line_to(x + w - rx, y + h);
        self.cubic(
            (x + w - rx, y + h),
            (x + w - rx + rx * k, y + h),
            (x + w, y + h - ry + ry * k),
            (x + w, y + h - ry),
        );
        self.line_to(x + w, y + ry);
        self.cubic(
            (x + w, y + ry),
            (x + w, y + ry - ry * k),
            (x + w - rx + rx * k, y),
            (x + w - rx, y),
        );
        self.line_to(x + rx, y);
        self.cubic(
            (x + rx, y),
            (x + rx - rx * k, y),
            (x, y + ry - ry * k),
            (x, y + ry),
        );
        self.cr.close_path();
    }
}

impl Graphics for CairoGraphics<'_> {
    fn color(&self) -> Color {
        self.color
    }
    fn set_color(&mut self, c: Color) {
        self.color = c;
    }
    fn set_stroke_width(&mut self, w: f64) {
        self.width = w;
    }
    fn translate(&mut self, dx: f64, dy: f64) {
        self.cr.translate(dx, dy);
    }
    fn rotate(&mut self, theta: f64) {
        self.cr.rotate(theta);
    }
    fn scale(&mut self, sx: f64, sy: f64) {
        self.cr.scale(sx, sy);
    }
    fn save(&mut self) {
        self.stack.push((self.color, self.width, self.font));
        self.cr.save().ok();
    }
    fn restore(&mut self) {
        if let Some((c, w, f)) = self.stack.pop() {
            self.color = c;
            self.width = w;
            self.font = f;
        }
        self.cr.restore().ok();
    }
    fn draw_line(&mut self, x1: i32, y1: i32, x2: i32, y2: i32) {
        self.move_to(f64::from(x1), f64::from(y1));
        self.line_to(f64::from(x2), f64::from(y2));
        self.stroke();
    }
    fn draw_polyline(&mut self, xs: &[i32], ys: &[i32]) {
        self.polyline_path(xs, ys, false);
        self.stroke();
    }
    fn draw_polygon(&mut self, xs: &[i32], ys: &[i32]) {
        self.polyline_path(xs, ys, true);
        self.stroke();
    }
    fn fill_polygon(&mut self, xs: &[i32], ys: &[i32]) {
        self.filling.set(true);
        self.polyline_path(xs, ys, true);
        self.filling.set(false);
        self.fill();
    }
    fn draw_rect(&mut self, x: i32, y: i32, w: i32, h: i32) {
        let (x0, y0, x1, y1) = (
            f64::from(x),
            f64::from(y),
            f64::from(x + w),
            f64::from(y + h),
        );
        self.move_to(x0, y0);
        self.line_to(x1, y0);
        self.line_to(x1, y1);
        self.line_to(x0, y1);
        self.cr.close_path();
        self.stroke();
    }
    fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32) {
        // `LoopPipe.fillRect` is exact (no normalization).
        self.cr
            .rectangle(f64::from(x), f64::from(y), f64::from(w), f64::from(h));
        self.fill();
    }
    fn draw_oval(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.ellipse_path(x, y, w, h);
        self.stroke();
    }
    fn draw_round_rect(&mut self, x: i32, y: i32, w: i32, h: i32, arc_w: i32, arc_h: i32) {
        self.round_rect_path(x, y, w, h, arc_w, arc_h);
        self.stroke();
    }
    fn fill_round_rect(&mut self, x: i32, y: i32, w: i32, h: i32, arc_w: i32, arc_h: i32) {
        self.filling.set(true);
        self.round_rect_path(x, y, w, h, arc_w, arc_h);
        self.filling.set(false);
        self.fill();
    }
    fn fill_oval(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.filling.set(true);
        self.ellipse_path(x, y, w, h);
        self.filling.set(false);
        self.fill();
    }
    fn draw_arc(&mut self, x: i32, y: i32, w: i32, h: i32, start: i32, extent: i32) {
        self.arc_path(x, y, w, h, start, extent);
        self.stroke();
    }
    fn draw_path(&mut self, path: &GeneralPath) {
        self.path_from(path);
        self.stroke();
    }
    fn fill_path(&mut self, path: &GeneralPath) {
        self.filling.set(true);
        self.path_from(path);
        self.filling.set(false);
        self.fill();
    }
    fn font(&self) -> Font {
        self.font
    }

    fn string_width(&self, text: &str) -> i32 {
        self.metrics(text).0
    }

    fn font_ascent(&self) -> i32 {
        self.metrics("").1
    }

    fn font_height(&self) -> i32 {
        // Java `FontMetrics.getHeight()` = ceil(ascent) + ceil(descent) + ceil(leading)
        self.select_font();
        self.cr
            .font_extents()
            .map_or(15, |f| f.ascent().ceil() as i32 + f.descent().ceil() as i32)
    }

    fn set_font(&mut self, font: Font) {
        self.font = font;
    }
    fn draw_string(&mut self, text: &str, x: i32, y: i32) {
        self.select_font();
        self.apply_color();
        self.cr.move_to(f64::from(x), f64::from(y));
        let _ = self.cr.show_text(text);
    }
    fn draw_image(&mut self, source: &str, x: i32, y: i32, w: i32, h: i32) {
        let Some(surface) = cached_image(source) else {
            return;
        };
        let (iw, ih) = (f64::from(surface.width()), f64::from(surface.height()));
        if iw <= 0.0 || ih <= 0.0 || w <= 0 || h <= 0 {
            return;
        }
        let _ = self.cr.save();
        self.cr.translate(f64::from(x), f64::from(y));
        self.cr.scale(f64::from(w) / iw, f64::from(h) / ih);
        if self.cr.set_source_surface(&surface, 0.0, 0.0).is_ok() {
            self.cr.source().set_filter(cairo::Filter::Bilinear);
            self.cr.rectangle(0.0, 0.0, iw, ih);
            self.cr.clip();
            let _ = self.cr.paint();
        }
        let _ = self.cr.restore();
    }
    fn draw_pixels(&mut self, img: &PixelImage, x: i32, y: i32, w: i32, h: i32) {
        let (iw, ih) = (img.width(), img.height());
        if iw <= 0 || ih <= 0 || w <= 0 || h <= 0 {
            return;
        }
        let Some(surface) = cached_pixels(img) else {
            return;
        };
        let _ = self.cr.save();
        self.cr
            .rectangle(f64::from(x), f64::from(y), f64::from(w), f64::from(h));
        self.cr.clip();
        self.cr.translate(f64::from(x), f64::from(y));
        self.cr
            .scale(f64::from(w) / f64::from(iw), f64::from(h) / f64::from(ih));
        if self.cr.set_source_surface(&surface, 0.0, 0.0).is_ok() {
            // `drawImage` without interpolation hints: nearest neighbour
            self.cr.source().set_filter(cairo::Filter::Nearest);
            self.cr.source().set_extend(cairo::Extend::Pad);
            let _ = self.cr.paint();
        }
        let _ = self.cr.restore();
    }
    fn clip_rect(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.cr
            .rectangle(f64::from(x), f64::from(y), f64::from(w), f64::from(h));
        self.cr.clip();
    }
    fn clip_bounds(&self) -> Option<Rectangle> {
        self.cr
            .clip_extents()
            .ok()
            .map(|(x1, y1, x2, y2)| Rectangle {
                x: x1.floor() as i32,
                y: y1.floor() as i32,
                width: (x2 - x1).ceil() as i32,
                height: (y2 - y1).ceil() as i32,
            })
    }
    /// `GraphicsUtil.drawText`: `left` from the horizontal alignment, `top` from the vertical
    /// one (`textTop`), baseline = top + ascent, all in integer font metrics.
    fn draw_text(&mut self, text: &str, x: i32, y: i32, halign: i32, valign: i32) {
        if text.is_empty() {
            return;
        }
        let lay = self.text_layout(text);
        let top = text_top(y, lay.ascent, lay.height, lay.lines.len(), valign);
        self.apply_color();
        for (i, line) in lay.lines.iter().enumerate() {
            let left = text_left(x, lay.widths[i], halign);
            self.cr.move_to(
                f64::from(left),
                f64::from(top + lay.ascent + i as i32 * lay.line_height),
            );
            let _ = self.cr.show_text(line);
        }
    }

    /// `GraphicsUtil.getTextBounds`: (x, y, width, height)
    fn text_bounds(
        &self,
        text: &str,
        x: i32,
        y: i32,
        halign: i32,
        valign: i32,
    ) -> (i32, i32, i32, i32) {
        let lay = self.text_layout(text);
        (
            text_left(x, lay.width, halign),
            text_top(y, lay.ascent, lay.height, lay.lines.len(), valign),
            lay.width,
            lay.height,
        )
    }
}

thread_local! {
    static IMAGES: std::cell::RefCell<std::collections::HashMap<String, Option<cairo::ImageSurface>>> =
        std::cell::RefCell::new(std::collections::HashMap::new());
}

/// A Cairo copy of a [`PixelImage`] and the band versions it holds.
struct PixelCache {
    surface: cairo::ImageSurface,
    versions: Vec<u64>,
    used: u64,
}

thread_local! {
    static PIXELS: std::cell::RefCell<(u64, std::collections::HashMap<u64, PixelCache>)> =
        std::cell::RefCell::new((0, std::collections::HashMap::new()));
}

/// Most cached video surfaces kept (least recently drawn ones are dropped).
const PIXEL_CACHE_MAX: usize = 16;

/// The cached surface of `img`, with only the bands whose version changed copied in
/// (a 1920x1080 screen is not re-uploaded every frame).
fn cached_pixels(img: &PixelImage) -> Option<cairo::ImageSurface> {
    PIXELS.with(|cell| {
        let (clock, map) = &mut *cell.borrow_mut();
        *clock += 1;
        let (w, h) = (img.width(), img.height());
        let fresh = map
            .get(&img.id())
            .is_none_or(|c| c.surface.width() != w || c.surface.height() != h);
        if fresh {
            if map.len() >= PIXEL_CACHE_MAX {
                if let Some(old) = map.iter().min_by_key(|(_, c)| c.used).map(|(k, _)| *k) {
                    map.remove(&old);
                }
            }
            let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, w, h).ok()?;
            map.insert(
                img.id(),
                PixelCache {
                    surface,
                    versions: vec![0; img.band_count()],
                    used: 0,
                },
            );
        }
        let c = map.get_mut(&img.id())?;
        c.used = *clock;
        let stale: Vec<usize> = (0..img.band_count())
            .filter(|&i| c.versions[i] != img.band(i).0)
            .collect();
        if !stale.is_empty() {
            c.surface.flush();
            if !copy_bands(&mut c.surface, img, &stale) {
                // still referenced elsewhere (e.g. a printing surface): use a new one
                let mut s = cairo::ImageSurface::create(cairo::Format::ARgb32, w, h).ok()?;
                let all: Vec<usize> = (0..img.band_count()).collect();
                if !copy_bands(&mut s, img, &all) {
                    return None;
                }
                c.surface = s;
                c.versions = (0..img.band_count()).map(|i| img.band(i).0).collect();
            }
            c.surface.mark_dirty();
            for &i in &stale {
                c.versions[i] = img.band(i).0;
            }
        }
        Some(c.surface.clone())
    })
}

/// Copies bands `which` of `img` into `surface` (false when the surface data is not exclusive).
fn copy_bands(surface: &mut cairo::ImageSurface, img: &PixelImage, which: &[usize]) -> bool {
    let w = img.width() as usize;
    let stride = surface.stride() as usize;
    let Ok(mut data) = surface.data() else {
        return false;
    };
    let rows = logisim_core::gfx::PIXEL_BAND_ROWS as usize;
    for &i in which {
        let (_, px) = img.band(i);
        for (r, row) in px.chunks(w).enumerate() {
            let off = (i * rows + r) * stride;
            let dst = &mut data[off..off + 4 * w];
            for (d, p) in dst.as_chunks_mut::<4>().0.iter_mut().zip(row) {
                // opaque ARGB: premultiplied ARGB32 holds the same value
                d.copy_from_slice(&p.to_ne_bytes());
            }
        }
    }
    true
}

/// Decodes (PNG, JPEG, GIF) and caches the image behind `source` (`ImageUtil.loadBufferedImage`).
fn cached_image(source: &str) -> Option<cairo::ImageSurface> {
    IMAGES.with(|m| {
        m.borrow_mut()
            .entry(source.to_string())
            .or_insert_with(|| decode_image(source))
            .clone()
    })
}

fn decode_image(source: &str) -> Option<cairo::ImageSurface> {
    let bytes = logisim_core::std::image::source_bytes(source)?;
    use gdk_pixbuf::prelude::*;
    let loader = gdk_pixbuf::PixbufLoader::new();
    loader.write(&bytes).ok()?;
    loader.close().ok()?;
    let pb = loader.pixbuf()?;
    let (w, h) = (pb.width(), pb.height());
    let channels = pb.n_channels() as usize;
    let stride = pb.rowstride() as usize;
    let px = pb.read_pixel_bytes();
    let mut surf = cairo::ImageSurface::create(cairo::Format::ARgb32, w, h).ok()?;
    {
        let dst_stride = surf.stride() as usize;
        let mut data = surf.data().ok()?;
        for yy in 0..h as usize {
            for xx in 0..w as usize {
                let s = yy * stride + xx * channels;
                let (r, g, b) = (u32::from(px[s]), u32::from(px[s + 1]), u32::from(px[s + 2]));
                let a = if channels == 4 {
                    u32::from(px[s + 3])
                } else {
                    255
                };
                // premultiplied BGRA (little endian ARGB32)
                let d = yy * dst_stride + xx * 4;
                data[d] = (b * a / 255) as u8;
                data[d + 1] = (g * a / 255) as u8;
                data[d + 2] = (r * a / 255) as u8;
                data[d + 3] = a as u8;
            }
        }
    }
    Some(surf)
}
