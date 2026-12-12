//! Port of `std.io.Video` ("RGB Video", a `ManagedComponent`) and its attribute classes
//! (`Video.VideoAttributes`, `Video.VideoAttributeOption`), plus the PORT EXTENSION
//! "Buffered RGB Video" (not in Logisim Evolution; see `PLAN-UI.md` section 8): the same
//! component with any number of buffers, a DRAW bus choosing the one written and a SHOW bus
//! choosing the one on screen.
//!
//! The screen is a [`PixelImage`] (`BufferedImage.TYPE_INT_ARGB`); every pixel written is opaque
//! (`new Color(cm.getRGB(color))`), so the image is drawn without blending.

use crate::circuit::PortType;
use crate::data::{BitWidth, Bounds, Direction, Location, Value};
use crate::gfx::{Color, Graphics, PixelImage};
use crate::std::gates::PaintInfo;

/// `Video._ID`
pub const NAME: &str = "RGB Video";
/// PORT EXTENSION: the double-buffered variant (files using it do not open in Java).
pub const BUFFERED_NAME: &str = "Buffered RGB Video";

pub const P_RST: usize = 0;
pub const P_CLK: usize = 1;
pub const P_WE: usize = 2;
pub const P_X: usize = 3;
pub const P_Y: usize = 4;
pub const P_DATA: usize = 5;
/// PORT EXTENSION (Buffered RGB Video only): the buffer that writes go to.
pub const P_DRAW: usize = 6;
/// PORT EXTENSION (Buffered RGB Video only): the buffer on screen (no clock needed).
pub const P_SHOW: usize = 7;
/// PORT EXTENSION: limits of the `buffers` attribute.
pub const MIN_BUFFERS: i32 = 2;
pub const MAX_BUFFERS: i32 = 256;

/// `Video.BLINK_YES` / `BLINK_NO`
pub const BLINK_YES: &str = "Blinking Dot";
pub const BLINK_NO: &str = "No Cursor";
/// `Video.RESET_ASYNC` / `RESET_SYNC`
pub const RESET_ASYNC: &str = "Asynchronous";
pub const RESET_SYNC: &str = "Synchronous";

const BLACK: u32 = 0xFF00_0000;

/// The colour models of `Video.COLOR_OPTIONS` (same order).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorModel {
    Rgb,
    Rgb555,
    Rgb565,
    Rgb444,
    Rgb111,
    Atari,
    Xterm16,
    Xterm256,
    Gray4,
    Vga256,
}

impl ColorModel {
    /// `Video.COLOR_OPTIONS`
    pub const ALL: [ColorModel; 10] = [
        ColorModel::Rgb,
        ColorModel::Rgb555,
        ColorModel::Rgb565,
        ColorModel::Rgb444,
        ColorModel::Rgb111,
        ColorModel::Atari,
        ColorModel::Xterm16,
        ColorModel::Xterm256,
        ColorModel::Gray4,
        ColorModel::Vga256,
    ];

    /// The option string (stored in files and shown in the attribute table).
    pub fn name(self) -> &'static str {
        match self {
            ColorModel::Rgb => "888 RGB (24 bit)",
            ColorModel::Rgb555 => "555 RGB (15 bit)",
            ColorModel::Rgb565 => "565 RGB (16 bit)",
            ColorModel::Rgb444 => "444 RGB (12 bit)",
            ColorModel::Rgb111 => "8-Color RGB (3 bit)",
            ColorModel::Atari => "Atari 2600 (7 bit)",
            ColorModel::Xterm16 => "XTerm16 (4 bit)",
            ColorModel::Xterm256 => "XTerm256 (8 bit)",
            ColorModel::Gray4 => "Grayscale (4 bit)",
            ColorModel::Vga256 => "VGA256 (8 bit)",
        }
    }

    /// `OptionAttribute.parse`
    pub fn parse(s: &str) -> Option<ColorModel> {
        ColorModel::ALL.into_iter().find(|m| m.name() == s)
    }

    /// `ColorModel.getPixelSize()` (the DATA width).
    pub fn pixel_size(self) -> i32 {
        match self {
            ColorModel::Rgb => 24,
            ColorModel::Rgb555 => 15,
            ColorModel::Rgb565 => 16,
            ColorModel::Rgb444 => 12,
            ColorModel::Rgb111 => 3,
            ColorModel::Atari => 7,
            ColorModel::Xterm16 | ColorModel::Gray4 => 4,
            ColorModel::Xterm256 | ColorModel::Vga256 => 8,
        }
    }

    /// `ColorModel.getRGB(pixel)` with the alpha dropped (`new Color(int)` ignores it).
    pub fn rgb(self, pixel: i32) -> u32 {
        match self {
            ColorModel::Rgb => direct(pixel, [0xFF0000, 0x00FF00, 0x0000FF]),
            ColorModel::Rgb555 => direct(pixel, [0x7C00, 0x03E0, 0x001F]),
            ColorModel::Rgb565 => direct(pixel, [0xF800, 0x07E0, 0x001F]),
            ColorModel::Rgb444 => direct(pixel, [0xF00, 0x0F0, 0x00F]),
            ColorModel::Rgb111 => direct(pixel, [0x4, 0x2, 0x1]),
            ColorModel::Atari => indexed(pixel, 7, &ATARI),
            ColorModel::Xterm16 => indexed(pixel, 4, &XTERM16),
            ColorModel::Xterm256 => indexed(pixel, 8, &XTERM256),
            ColorModel::Gray4 => indexed(pixel, 4, &GRAY4),
            ColorModel::Vga256 => indexed(pixel, 8, &VGA256),
        }
    }
}

/// `DirectColorModel.getRGB` for an sRGB model without alpha: each component is
/// `(pixel & mask) >>> offset`, scaled to 8 bits with `(int) (c * (255.0f / max) + 0.5f)`.
fn direct(pixel: i32, masks: [u32; 3]) -> u32 {
    let mut rgb = 0u32;
    for m in masks {
        let off = m.trailing_zeros();
        let bits = (m >> off).count_ones();
        let mut c = ((pixel as u32) & m) >> off;
        if bits != 8 {
            let scale = 255.0f32 / (((1u32 << bits) - 1) as f32);
            c = (c as f32 * scale + 0.5f32) as u32;
        }
        rgb = (rgb << 8) | c;
    }
    rgb
}

/// `IndexColorModel.getRGB`: `rgb[pixel & pixel_mask]`, where the mask widens 3 bits to 4 and
/// 5..7 bits to 8, and the colour array has at least 256 entries (zero past the map size).
fn indexed(pixel: i32, bits: u32, map: &[u32]) -> u32 {
    let mask_bits = match bits {
        3 => 4,
        5..=7 => 8,
        b => b,
    };
    let i = (pixel & ((1 << mask_bits) - 1)) as usize;
    map.get(i).copied().unwrap_or(0)
}

/// `Video.RESOLUTION_OPTIONS` as (width, height); (0, 0) is `RESOLUTION_CUSTOM` (last).
pub const RESOLUTIONS: [(i32, i32); 9] = [
    (128, 128),
    (256, 256),
    (320, 240),
    (640, 480),
    (960, 540),
    (1024, 768),
    (1280, 720),
    (1920, 1080),
    (0, 0),
];
pub const RESOLUTION_CUSTOM: usize = RESOLUTIONS.len() - 1;

/// `VideoAttributeOption.toString` (the stored option value).
pub fn resolution_name(i: usize) -> String {
    let (w, h) = RESOLUTIONS[i];
    if w == 0 {
        "Custom".to_string()
    } else {
        format!("{w}x{h}")
    }
}

/// `VideoAttributeOption.toDisplayString`.
pub fn resolution_display(i: usize) -> String {
    let (w, h) = RESOLUTIONS[i];
    let std = &crate::library::STD;
    if w == 0 {
        std.get("rgbVideoCustom")
    } else {
        std.fmt("rgbVideoResolutionOption", &[&w, &h])
    }
}

pub fn resolution_parse(s: &str) -> Option<usize> {
    (0..RESOLUTIONS.len()).find(|&i| resolution_name(i) == s)
}

/// `Video.VideoAttributes` (values only; `buffered` selects the port-extension component).
#[derive(Clone, Debug, PartialEq)]
pub struct VideoAttributes {
    /// `BLINK_OPTION == BLINK_YES`
    pub blink: bool,
    /// `RESET_OPTION == RESET_SYNC`
    pub reset_sync: bool,
    pub color: ColorModel,
    /// Index into [`RESOLUTIONS`] (`RESOLUTION_OPTION`, never saved).
    pub resolution: usize,
    pub width: i32,
    pub height: i32,
    pub scale: i32,
    /// PORT EXTENSION: Buffered RGB Video.
    pub buffered: bool,
    /// PORT EXTENSION: how many buffers Buffered RGB Video has.
    pub buffers: i32,
}

impl Default for VideoAttributes {
    fn default() -> Self {
        VideoAttributes {
            blink: true,
            reset_sync: false,
            color: ColorModel::Rgb,
            resolution: 0,
            width: 128,
            height: 128,
            scale: 2,
            buffered: false,
            buffers: MIN_BUFFERS,
        }
    }
}

impl VideoAttributes {
    pub fn new(buffered: bool) -> Self {
        VideoAttributes {
            buffered,
            ..VideoAttributes::default()
        }
    }

    /// `setValue(RESOLUTION_OPTION, ...)`: then `adjustWidthHeight` (Custom keeps the size).
    pub fn set_resolution(&mut self, i: usize) {
        if self.resolution == i {
            return;
        }
        self.resolution = i;
        if i != RESOLUTION_CUSTOM {
            (self.width, self.height) = RESOLUTIONS[i];
        }
    }

    /// `setValue(WIDTH_OPTION, ...)`: then `adjustResolution`.
    pub fn set_width(&mut self, w: i32) {
        if w == self.width {
            return;
        }
        self.width = w;
        self.adjust_resolution();
    }

    /// `setValue(HEIGHT_OPTION, ...)`: then `adjustResolution`.
    pub fn set_height(&mut self, h: i32) {
        if h == self.height {
            return;
        }
        self.height = h;
        self.adjust_resolution();
    }

    /// `adjustResolution`: the last preset that matches, else Custom.
    fn adjust_resolution(&mut self) {
        let mut found = RESOLUTION_CUSTOM;
        for (i, &(w, h)) in RESOLUTIONS.iter().enumerate() {
            if w == self.width && h == self.height {
                found = i;
            }
        }
        self.resolution = found;
    }

    /// `getAttributes()` hides width and height unless the resolution is Custom.
    pub fn size_visible(&self) -> bool {
        self.resolution == RESOLUTION_CUSTOM
    }
}

/// `Factory.getOffsetBounds`
pub fn offset_bounds(a: &VideoAttributes) -> Bounds {
    let (s, w, h) = (a.scale, a.width, a.height);
    let bw = (s * w + 14).max(100);
    let bh = (s * h + 14).max(20);
    Bounds::create(-30, -bh, bw, bh)
}

/// `32 - Integer.numberOfLeadingZeros(v - 1)`
fn addr_bits(v: i32) -> i32 {
    32 - (v.wrapping_sub(1) as u32).leading_zeros() as i32
}

/// The ends set by the constructor and `configureComponent` (all inputs): RST, CLK, WE, X, Y,
/// DATA, and for the buffered variant DRAW at (30, 0) and SHOW at (70, 0).
pub fn ports(a: &VideoAttributes) -> Vec<(Location, PortType, BitWidth)> {
    let l = |x| Location::create(x, 0, true);
    let mut v = vec![
        (l(0), PortType::Input, BitWidth::ONE),
        (l(10), PortType::Input, BitWidth::ONE),
        (l(20), PortType::Input, BitWidth::ONE),
        (l(40), PortType::Input, BitWidth::create(addr_bits(a.width))),
        (
            l(50),
            PortType::Input,
            BitWidth::create(addr_bits(a.height)),
        ),
        (
            l(60),
            PortType::Input,
            BitWidth::create(a.color.pixel_size()),
        ),
    ];
    if a.buffered {
        let w = BitWidth::create(addr_bits(a.buffers));
        v.push((l(30), PortType::Input, w));
        v.push((l(70), PortType::Input, w));
    }
    v
}

/// `Video.State` (plus the buffers of the buffered variant).
#[derive(Clone, Debug)]
pub struct VideoState {
    /// `lastClock` (`null` = never ticked: the next tick counts as a rising edge).
    pub last_clock: Option<Value>,
    /// `img` (stays black for Buffered RGB Video: see [`VideoState::screen`]).
    pub img: PixelImage,
    /// PORT EXTENSION: the buffers (empty for RGB Video). Untouched ones share their pixels.
    pub buffers: Vec<PixelImage>,
    /// PORT EXTENSION: the SHOW value, -1 when it names no buffer.
    pub show: i32,
    pub last_x: i32,
    pub last_y: i32,
    pub color: i32,
}

impl VideoState {
    /// `new State(width, height, oldImage)`: black, with the old image drawn at (0, 0).
    /// `buffers` is 0 for RGB Video.
    pub fn new(width: i32, height: i32, old: Option<&VideoState>, buffers: i32) -> VideoState {
        let black = PixelImage::new(width, height, BLACK);
        let make = |o: Option<&PixelImage>| {
            let mut img = black.clone();
            if let Some(o) = o {
                img.draw_image(o);
            }
            img
        };
        VideoState {
            last_clock: None,
            img: make(old.filter(|_| buffers == 0).map(|s| &s.img)),
            buffers: (0..buffers as usize)
                .map(|i| make(old.and_then(|s| s.buffers.get(i))))
                .collect(),
            show: 0,
            last_x: 0,
            last_y: 0,
            color: 0,
        }
    }

    /// A fresh state for these attributes.
    pub fn for_attrs(a: &VideoAttributes) -> VideoState {
        VideoState::new(a.width, a.height, None, buffer_count(a))
    }

    /// The picture on screen.
    pub fn screen(&self) -> &PixelImage {
        usize::try_from(self.show)
            .ok()
            .and_then(|i| self.buffers.get(i))
            .unwrap_or(&self.img)
    }

    /// `State.tick`
    fn tick(&mut self, clk: Value) -> bool {
        let rising = match self.last_clock {
            None => true,
            Some(l) => l == Value::FALSE && clk == Value::TRUE,
        };
        self.last_clock = Some(clk);
        rising
    }

    /// Whether this state belongs to a component with these attributes as they are now.
    fn fits(&self, a: &VideoAttributes) -> bool {
        self.img.width() == a.width
            && self.img.height() == a.height
            && self.buffers.len() == buffer_count(a) as usize
    }
}

fn buffer_count(a: &VideoAttributes) -> i32 {
    if a.buffered {
        a.buffers
    } else {
        0
    }
}

/// `Video.getState`: a new state (keeping the old picture) when the size changed.
pub fn sync_state(a: &VideoAttributes, st: &mut VideoState) {
    if !st.fits(a) {
        *st = VideoState::new(a.width, a.height, Some(st), buffer_count(a));
    }
}

fn clear(st: &mut VideoState) {
    st.img.fill(BLACK);
    for b in &mut st.buffers {
        b.fill(BLACK);
    }
}

/// `Video.propagate` (no outputs). `rd(i)` is the value at end `i`.
///
/// Buffered RGB Video (PORT EXTENSION): the write goes to buffer DRAW; SHOW picks the buffer on
/// screen at once. An undefined or unconnected DRAW or SHOW means buffer 0; a number past the
/// last buffer writes nowhere or shows black. Resets clear every buffer, under the same
/// conditions as Video.
pub fn propagate(a: &VideoAttributes, st: &mut VideoState, rd: &dyn Fn(usize) -> Value) {
    sync_state(a, st);
    // `addr`: (int) val.toLongValue() (-1 when not fully defined)
    let x = rd(P_X).to_long_value() as i32;
    let y = rd(P_Y).to_long_value() as i32;
    let color = rd(P_DATA).to_long_value() as i32;
    st.last_x = x;
    st.last_y = y;
    st.color = color;
    let cm = a.color;
    // PORT EXTENSION: buffer numbers
    let select = |p: usize| match rd(p).to_long_value() {
        -1 => 0,
        v => i32::try_from(v).unwrap_or(-1),
    };
    if a.buffered {
        let show = select(P_SHOW);
        st.show = if show < a.buffers { show } else { -1 };
    }
    let rising = st.tick(rd(P_CLK));
    if rising && rd(P_WE) == Value::TRUE {
        let px = 0xFF00_0000 | cm.rgb(color);
        if !a.buffered {
            st.img.set(x, y, px);
        } else if let Some(b) = usize::try_from(select(P_DRAW))
            .ok()
            .and_then(|i| st.buffers.get_mut(i))
        {
            b.set(x, y, px);
        }
        // QUIRK (kept): the synchronous reset only happens on a rising edge with WE = 1
        // (it sits inside the write branch), after the pixel was written.
        if a.reset_sync && rd(P_RST) == Value::TRUE {
            clear(st);
        }
    }
    if !a.reset_sync && rd(P_RST) == Value::TRUE {
        clear(st);
    }
}

/// `Video.blink()`: on during even seconds of the wall clock.
pub fn blink_now() -> bool {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    ms / 1000 % 2 == 0
}

/// `ComponentDrawContext.drawPin(comp, i)`: value colour, or the component colour when the
/// state is not shown.
fn draw_pin(g: &mut dyn Graphics, info: &PaintInfo, p: Location, i: usize) {
    let cur = g.color();
    let c = if info.show_state {
        info.port_values[i].color()
    } else {
        info.component_color
    };
    g.set_color(c);
    let (x, y) = (info.loc.x() + p.x(), info.loc.y() + p.y());
    g.fill_oval(x - 2, y - 2, 4, 4); // drawPinMarker, PIN_APPEAR_DOT_SMALL
    g.set_color(cur);
}

/// `Video.draw` -> `drawVideo`, and `AbstractComponentFactory.drawGhost` for a ghost.
/// `state` is the component's state (`None` = not created yet: a black screen); `blink` is
/// `Video.blink()`.
pub fn paint(
    g: &mut dyn Graphics,
    info: &PaintInfo,
    a: &VideoAttributes,
    state: Option<&VideoState>,
    blink: bool,
) {
    let (s, w, h) = (a.scale, a.width, a.height);
    let bw = (s * w + 14).max(100);
    let bh = (s * h + 14).max(20);
    let x = info.loc.x() - 30;
    let y = info.loc.y() - bh;
    if info.ghost {
        g.set_color(info.component_color);
        g.set_stroke_width(2.0);
        g.draw_rect(x, y, bw, bh);
        return;
    }
    g.set_color(info.component_color);
    g.draw_round_rect(x, y, bw, bh, 6, 6);
    let ps = ports(a);
    for (i, p) in ps.iter().enumerate() {
        if i != P_CLK {
            draw_pin(g, info, p.0, i);
        }
    }
    crate::std::memory::draw_clock(g, info, ps[P_CLK].0, Direction::North);
    g.draw_rect(x + 6, y + 6, s * w + 2, s * h + 2);
    // `getState` replaces a state of the wrong size (lastX/lastY/color back to 0) before drawing.
    let (last_x, last_y, color) = match state {
        Some(st) if st.fits(a) => {
            g.draw_pixels(st.screen(), x + 7, y + 7, s * w, s * h);
            (st.last_x, st.last_y, st.color)
        }
        Some(st) => {
            g.save();
            let c = g.color();
            g.set_color(Color::BLACK);
            g.fill_rect(x + 7, y + 7, s * w, s * h);
            g.clip_rect(x + 7, y + 7, s * w, s * h);
            let (ow, oh) = (st.img.width(), st.img.height());
            g.draw_pixels(st.screen(), x + 7, y + 7, s * ow, s * oh);
            g.set_color(c);
            g.restore();
            (0, 0, 0)
        }
        None => {
            let c = g.color();
            g.set_color(Color::BLACK);
            g.fill_rect(x + 7, y + 7, s * w, s * h);
            g.set_color(c);
            (0, 0, 0)
        }
    };
    // draw a little cursor for sanity
    if a.blink && blink && last_x >= 0 && last_x < w && last_y >= 0 && last_y < h {
        g.set_color(Color::from_rgb(a.color.rgb(color)));
        g.fill_rect(x + 7 + last_x * s, y + 7 + last_y * s, s, s);
    }
}

/// `Video.getToolTip` (the last end within Manhattan distance 10 of the pointer).
pub fn tool_tip(a: &VideoAttributes, loc: Location, x: i32, y: i32) -> Option<String> {
    let ps = ports(a);
    let end = (0..ps.len()).rev().find(|&i| {
        let p = loc.translate(ps[i].0.x(), ps[i].0.y());
        p.manhattan_distance_to_xy(x, y) < 10
    })?;
    let std = &crate::library::STD;
    Some(match end {
        P_CLK => std.get("rgbVideoCLK"),
        // PORT EXTENSION (no Java string): on the buffered variant writes go to the hidden buffer
        P_WE if a.buffered => format!("{} (writes go to the draw buffer)", std.get("rgbVideoWE")),
        P_WE => std.get("rgbVideoWE"),
        P_X => std.get("rgbVideoX"),
        P_Y => std.get("rgbVideoY"),
        P_DATA => std.fmt("rgbVideoData", &[&a.color.name()]),
        P_RST => std.get("rgbVideoRST"),
        // PORT EXTENSION (no Java strings)
        P_DRAW => format!("Draw buffer: writes go to this buffer (0-{})", a.buffers - 1),
        P_SHOW => format!("Show buffer: this buffer is on screen (0-{})", a.buffers - 1),
        _ => return None,
    })
}

/// `Video.drawVideoIcon` (16x16 icon frame; `AppPreferences.getScaled` at scale 1).
pub fn paint_icon(g: &mut dyn Graphics) {
    g.set_color(Color::WHITE);
    g.fill_round_rect(2, 2, 16 - 1, 16 - 1, 3, 3);
    g.set_color(Color::BLACK);
    g.draw_round_rect(2, 2, 16 - 1, 16 - 1, 3, 3);
    let (five, ten) = (5, 10);
    g.set_color(Color::from_rgb(0xFF0000));
    g.fill_rect(five, five, five, five);
    g.set_color(Color::from_rgb(0x0000FF));
    g.fill_rect(ten, five, five, five);
    g.set_color(Color::from_rgb(0x00FF00));
    g.fill_rect(five, ten, five, five);
    g.set_color(Color::from_rgb(0xFF00FF));
    g.fill_rect(ten, ten, five, five);
}

/// `Video.gray4` (4 bits, 16 entries)
const GRAY4: [u32; 16] = [
    0x000000, 0x111111, 0x222222, 0x333333, 0x444444, 0x555555, 0x666666, 0x777777, 0x888888,
    0x999999, 0xaaaaaa, 0xbbbbbb, 0xcccccc, 0xdddddd, 0xeeeeee, 0xffffff,
];
/// `Video.atari` (7 bits, 128 entries)
const ATARI: [u32; 128] = [
    0x000000, 0x0a0a0a, 0x373737, 0x5f5f5f, 0x7a7a7a, 0xa1a1a1, 0xc5c5c5, 0xededed, 0x000000,
    0x352100, 0x5a4500, 0x816c00, 0x9c8700, 0xc3af01, 0xe8d326, 0xfffa4d, 0x310000, 0x590700,
    0x7d2b00, 0xa45200, 0xbf6d04, 0xe7952b, 0xffb950, 0xffe077, 0x470000, 0x6e0000, 0x931302,
    0xba3b2a, 0xd55545, 0xfc7d6c, 0xffa190, 0xffc9b8, 0x4b0002, 0x720029, 0x96034e, 0xbe2a75,
    0xd94590, 0xff6cb7, 0xff91dc, 0xffb8ff, 0x3c0049, 0x640070, 0x880094, 0xaf24bc, 0xca3fd7,
    0xf266fe, 0xff8aff, 0xffb2ff, 0x1e007d, 0x4500a5, 0x6902c9, 0x9129f1, 0xac44ff, 0xd36bff,
    0xf790ff, 0xffb7ff, 0x000096, 0x1d00bd, 0x4111e1, 0x6939ff, 0x8453ff, 0xab7bff, 0xcf9fff,
    0xf7c7ff, 0x00008d, 0x0004b4, 0x1728d9, 0x3f50ff, 0x5a6bff, 0x8192ff, 0xa5b6ff, 0xcddeff,
    0x000065, 0x001e8c, 0x0042b0, 0x1b6ad8, 0x3685f3, 0x5dacff, 0x82d0ff, 0xa9f8ff, 0x000f25,
    0x00364c, 0x005a70, 0x048298, 0x1f9db3, 0x47c4da, 0x6be8fe, 0x92ffff, 0x002000, 0x004701,
    0x006b25, 0x00934d, 0x1aae68, 0x42d58f, 0x66f9b4, 0x8dffdb, 0x002700, 0x004e00, 0x007200,
    0x0d9a06, 0x28b520, 0x4fdc48, 0x74ff6c, 0x9bff94, 0x002200, 0x004a00, 0x036e00, 0x2b9500,
    0x45b000, 0x6dd812, 0x91fc36, 0xb9ff5d, 0x000a00, 0x073a00, 0x2b5f00, 0x528600, 0x6da100,
    0x95c800, 0xb9ed1c, 0xe0ff43, 0x000000, 0x352100, 0x5a4500, 0x816c00, 0x9c8700, 0xc3af01,
    0xe8d326, 0xfffa4d,
];
/// `Video.xterm16` (4 bits, 16 entries)
const XTERM16: [u32; 16] = [
    0x000000, 0x800000, 0x008000, 0x808000, 0x000080, 0x800080, 0x008080, 0xc0c0c0, 0x808080,
    0xff0000, 0x00ff00, 0xffff00, 0x0000ff, 0xff00ff, 0x00ffff, 0xffffff,
];
/// `Video.xterm256` (8 bits, 256 entries)
const XTERM256: [u32; 256] = [
    0x000000, 0x800000, 0x008000, 0x808000, 0x000080, 0x800080, 0x008080, 0xc0c0c0, 0x808080,
    0xff0000, 0x00ff00, 0xffff00, 0x0000ff, 0xff00ff, 0x00ffff, 0xffffff, 0x000000, 0x00005f,
    0x000087, 0x0000af, 0x0000d7, 0x0000ff, 0x005f00, 0x005f5f, 0x005f87, 0x005faf, 0x005fd7,
    0x005fff, 0x008700, 0x00875f, 0x008787, 0x0087af, 0x0087d7, 0x0087ff, 0x00af00, 0x00af5f,
    0x00af87, 0x00afaf, 0x00afd7, 0x00afff, 0x00d700, 0x00d75f, 0x00d787, 0x00d7af, 0x00d7d7,
    0x00d7ff, 0x00ff00, 0x00ff5f, 0x00ff87, 0x00ffaf, 0x00ffd7, 0x00ffff, 0x5f0000, 0x5f005f,
    0x5f0087, 0x5f00af, 0x5f00d7, 0x5f00ff, 0x5f5f00, 0x5f5f5f, 0x5f5f87, 0x5f5faf, 0x5f5fd7,
    0x5f5fff, 0x5f8700, 0x5f875f, 0x5f8787, 0x5f87af, 0x5f87d7, 0x5f87ff, 0x5faf00, 0x5faf5f,
    0x5faf87, 0x5fafaf, 0x5fafd7, 0x5fafff, 0x5fd700, 0x5fd75f, 0x5fd787, 0x5fd7af, 0x5fd7d7,
    0x5fd7ff, 0x5fff00, 0x5fff5f, 0x5fff87, 0x5fffaf, 0x5fffd7, 0x5fffff, 0x870000, 0x87005f,
    0x870087, 0x8700af, 0x8700d7, 0x8700ff, 0x875f00, 0x875f5f, 0x875f87, 0x875faf, 0x875fd7,
    0x875fff, 0x878700, 0x87875f, 0x878787, 0x8787af, 0x8787d7, 0x8787ff, 0x87af00, 0x87af5f,
    0x87af87, 0x87afaf, 0x87afd7, 0x87afff, 0x87d700, 0x87d75f, 0x87d787, 0x87d7af, 0x87d7d7,
    0x87d7ff, 0x87ff00, 0x87ff5f, 0x87ff87, 0x87ffaf, 0x87ffd7, 0x87ffff, 0xaf0000, 0xaf005f,
    0xaf0087, 0xaf00af, 0xaf00d7, 0xaf00ff, 0xaf5f00, 0xaf5f5f, 0xaf5f87, 0xaf5faf, 0xaf5fd7,
    0xaf5fff, 0xaf8700, 0xaf875f, 0xaf8787, 0xaf87af, 0xaf87d7, 0xaf87ff, 0xafaf00, 0xafaf5f,
    0xafaf87, 0xafafaf, 0xafafd7, 0xafafff, 0xafd700, 0xafd75f, 0xafd787, 0xafd7af, 0xafd7d7,
    0xafd7ff, 0xafff00, 0xafff5f, 0xafff87, 0xafffaf, 0xafffd7, 0xafffff, 0xd70000, 0xd7005f,
    0xd70087, 0xd700af, 0xd700d7, 0xd700ff, 0xd75f00, 0xd75f5f, 0xd75f87, 0xd75faf, 0xd75fd7,
    0xd75fff, 0xd78700, 0xd7875f, 0xd78787, 0xd787af, 0xd787d7, 0xd787ff, 0xdfaf00, 0xdfaf5f,
    0xdfaf87, 0xdfafaf, 0xdfafdf, 0xdfafff, 0xdfdf00, 0xdfdf5f, 0xdfdf87, 0xdfdfaf, 0xdfdfdf,
    0xdfdfff, 0xdfff00, 0xdfff5f, 0xdfff87, 0xdfffaf, 0xdfffdf, 0xdfffff, 0xff0000, 0xff005f,
    0xff0087, 0xff00af, 0xff00df, 0xff00ff, 0xff5f00, 0xff5f5f, 0xff5f87, 0xff5faf, 0xff5fdf,
    0xff5fff, 0xff8700, 0xff875f, 0xff8787, 0xff87af, 0xff87df, 0xff87ff, 0xffaf00, 0xffaf5f,
    0xffaf87, 0xffafaf, 0xffafdf, 0xffafff, 0xffdf00, 0xffdf5f, 0xffdf87, 0xffdfaf, 0xffdfdf,
    0xffdfff, 0xffff00, 0xffff5f, 0xffff87, 0xffffaf, 0xffffdf, 0xffffff, 0x080808, 0x121212,
    0x1c1c1c, 0x262626, 0x303030, 0x3a3a3a, 0x444444, 0x4e4e4e, 0x585858, 0x626262, 0x6c6c6c,
    0x767676, 0x808080, 0x8a8a8a, 0x949494, 0x9e9e9e, 0xa8a8a8, 0xb2b2b2, 0xbcbcbc, 0xc6c6c6,
    0xd0d0d0, 0xdadada, 0xe4e4e4, 0xeeeeee,
];
/// `Video.vga256` (8 bits, 256 entries)
const VGA256: [u32; 256] = [
    0x000000, 0x0000aa, 0x00aa00, 0x00aaaa, 0xaa0000, 0xaa00aa, 0xaa5500, 0xaaaaaa, 0x555555,
    0x5555ff, 0x55ff55, 0x55ffff, 0xff5555, 0xff55ff, 0xffff55, 0xffffff, 0x000000, 0x141414,
    0x202020, 0x2c2c2c, 0x383838, 0x454545, 0x515151, 0x616161, 0x717171, 0x828282, 0x929292,
    0xa2a2a2, 0xb6b6b6, 0xcbcbcb, 0xe3e3e3, 0xffffff, 0x0000ff, 0x4100ff, 0x7d00ff, 0xbe00ff,
    0xff00ff, 0xff00be, 0xff007d, 0xff0041, 0xff0000, 0xff4100, 0xff7d00, 0xffbe00, 0xffff00,
    0xbeff00, 0x7dff00, 0x41ff00, 0x00ff00, 0x00ff41, 0x00ff7d, 0x00ffbe, 0x00ffff, 0x00beff,
    0x007dff, 0x0041ff, 0x7d7dff, 0x9e7dff, 0xbe7dff, 0xdf7dff, 0xff7dff, 0xff7ddf, 0xff7dbe,
    0xff7d9e, 0xff7d7d, 0xff9e7d, 0xffbe7d, 0xffdf7d, 0xffff7d, 0xdfff7d, 0xbeff7d, 0x9eff7d,
    0x7dff7d, 0x7dff9e, 0x7dffbe, 0x7dffdf, 0x7dffff, 0x7ddfff, 0x7dbeff, 0x7d9eff, 0xb6b6ff,
    0xc7b6ff, 0xdbb6ff, 0xebb6ff, 0xffb6ff, 0xffb6eb, 0xffb6db, 0xffb6c7, 0xffb6b6, 0xffc7b6,
    0xffdbb6, 0xffebb6, 0xffffb6, 0xebffb6, 0xdbffb6, 0xc7ffb6, 0xb6ffb6, 0xb6ffc7, 0xb6ffdb,
    0xb6ffeb, 0xb6ffff, 0xb6ebff, 0xb6dbff, 0xb6c7ff, 0x000071, 0x1c0071, 0x380071, 0x550071,
    0x710071, 0x710055, 0x710038, 0x71001c, 0x710000, 0x711c00, 0x713800, 0x715500, 0x717100,
    0x557100, 0x387100, 0x1c7100, 0x007100, 0x00711c, 0x007138, 0x007155, 0x007171, 0x005571,
    0x003871, 0x001c71, 0x383871, 0x453871, 0x553871, 0x613871, 0x713871, 0x713861, 0x713855,
    0x713845, 0x713838, 0x714538, 0x715538, 0x716138, 0x717138, 0x617138, 0x557138, 0x457138,
    0x387138, 0x387145, 0x387155, 0x387161, 0x387171, 0x386171, 0x385571, 0x384571, 0x515171,
    0x595171, 0x615171, 0x695171, 0x715171, 0x715169, 0x715161, 0x715159, 0x715151, 0x715951,
    0x716151, 0x716951, 0x717151, 0x697151, 0x617151, 0x597151, 0x517151, 0x517159, 0x517161,
    0x517169, 0x517171, 0x516971, 0x516171, 0x515971, 0x000041, 0x100041, 0x200041, 0x300041,
    0x410041, 0x410030, 0x410020, 0x410010, 0x410000, 0x411000, 0x412000, 0x413000, 0x414100,
    0x304100, 0x204100, 0x104100, 0x004100, 0x004110, 0x004120, 0x004130, 0x004141, 0x003041,
    0x002041, 0x001041, 0x202041, 0x282041, 0x302041, 0x382041, 0x412041, 0x412038, 0x412030,
    0x412028, 0x412020, 0x412820, 0x413020, 0x413820, 0x414120, 0x384120, 0x304120, 0x284120,
    0x204120, 0x204128, 0x204130, 0x204138, 0x204141, 0x203841, 0x203041, 0x202841, 0x2c2c41,
    0x302c41, 0x342c41, 0x3c2c41, 0x412c41, 0x412c3c, 0x412c34, 0x412c30, 0x412c2c, 0x41302c,
    0x41342c, 0x413c2c, 0x41412c, 0x3c412c, 0x34412c, 0x30412c, 0x2c412c, 0x2c4130, 0x2c4134,
    0x2c413c, 0x2c4141, 0x2c3c41, 0x2c3441, 0x2c3041, 0x000000, 0x000000, 0x000000, 0x000000,
    0x000000, 0x000000, 0x000000, 0x000000,
];
