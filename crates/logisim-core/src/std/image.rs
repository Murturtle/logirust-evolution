//! Port of `std.base.Image`, `ImageAttributes`, `ImageSourceAttribute` and the parts of
//! `util.ImageUtil` that do not need pixels (data URIs, size formatting, dimensions).
//!
//! NOTE: pixel decoding/drawing lives in the graphics layer (`Graphics::draw_image`). The
//! context-menu entries of `Image.getInstanceFeature` (reset size, optimize, make white
//! transparent) are not ported.

use crate::data::Bounds;
use crate::gfx::{Color, Graphics};
use crate::std::gates::PaintInfo;

pub const NAME: &str = "Image";
pub const MAX_IMAGE_DIMENSION: i32 = 2048;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageScale {
    Fit,
    Stretch,
    Cover,
}

impl ImageScale {
    pub const ALL: [ImageScale; 3] = [ImageScale::Fit, ImageScale::Stretch, ImageScale::Cover];
    pub fn name(self) -> &'static str {
        match self {
            ImageScale::Fit => "fit",
            ImageScale::Stretch => "stretch",
            ImageScale::Cover => "cover",
        }
    }
    pub fn display_key(self) -> &'static str {
        match self {
            ImageScale::Fit => "imageScaleFitOpt",
            ImageScale::Stretch => "imageScaleStretchOpt",
            ImageScale::Cover => "imageScaleCoverOpt",
        }
    }
    pub fn parse(s: &str) -> Option<ImageScale> {
        Self::ALL.into_iter().find(|v| v.name() == s)
    }
}

/// `Image.ATTR_LICENSE` option values (stored strings; the display is the same text except for
/// the two options with resource keys).
pub const LICENSES: [&str; 9] = [
    "Unspecified",
    "Public Domain / CC0",
    "CC BY (Attribution)",
    "CC BY-SA (Attribution-ShareAlike)",
    "CC BY-NC (NonCommercial)",
    "CC BY-ND (NoDerivatives)",
    "Fair Use / Educational",
    "Proprietary / Copyrighted",
    "Other",
];

#[derive(Clone, Debug, PartialEq)]
pub struct ImageAttributes {
    pub source: String,
    pub width: i32,
    pub height: i32,
    pub scale: ImageScale,
    pub license: String,
    pub attribution: String,
    pub user_set_dimensions: bool,
    /// Dimensions of the decoded (and `enforceMaxDimensions`-limited) image, if it loads.
    pub image_dims: Option<(i32, i32)>,
}

impl Default for ImageAttributes {
    fn default() -> Self {
        ImageAttributes {
            source: String::new(),
            width: 64,
            height: 64,
            scale: ImageScale::Fit,
            license: LICENSES[0].to_string(),
            attribution: String::new(),
            user_set_dimensions: false,
            image_dims: None,
        }
    }
}

impl ImageAttributes {
    /// `ImageAttributes.setValue(ATTR_IMAGE, ...)`
    pub fn set_source(&mut self, src: &str) {
        self.source = src.to_string();
        self.image_dims = load_dimensions(src);
        if let Some((w, h)) = self.image_dims {
            if !self.user_set_dimensions {
                self.width = w;
                self.height = h;
            }
        }
    }

    /// `ImageAttributes.setValue(ATTR_WIDTH / ATTR_HEIGHT, ...)`
    pub fn set_width(&mut self, val: i32) {
        match self.image_dims {
            Some((w, h)) if val <= 0 => {
                self.width = w;
                self.height = h;
            }
            _ => self.width = val.max(1),
        }
        self.user_set_dimensions = true;
    }

    pub fn set_height(&mut self, val: i32) {
        match self.image_dims {
            Some((w, h)) if val <= 0 => {
                self.width = w;
                self.height = h;
            }
            _ => self.height = val.max(1),
        }
        self.user_set_dimensions = true;
    }

    pub fn offset_bounds(&self) -> Bounds {
        Bounds::create(0, 0, self.width, self.height)
    }

    /// `ImageSourceAttribute.toDisplayString`
    pub fn source_display(&self, none: &str) -> String {
        let v = &self.source;
        if v.trim().is_empty() {
            return none.to_string();
        }
        if let Some(rest) = v.strip_prefix("data:image/") {
            let semi = v.find(';').unwrap_or(0);
            let ty = if semi > 11 { &v[11..semi] } else { "image" };
            let _ = rest;
            return format!("[{} Data]", ty.to_uppercase());
        }
        std::path::Path::new(v)
            .file_name()
            .map_or(v.clone(), |n| n.to_string_lossy().into_owned())
    }

    /// `ImageUtil.formatDataSize(imageSource)`
    pub fn data_size_formatted(&self) -> String {
        format_bytes(if self.source.is_empty() {
            0
        } else {
            self.source.len() as i64
        })
    }
}

/// `ImageUtil.formatBytes`
pub fn format_bytes(bytes: i64) -> String {
    if bytes <= 0 {
        return "0 B".into();
    }
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut g = ((bytes as f64).log10() / 1024f64.log10()) as usize;
    g = g.min(UNITS.len() - 1);
    if g == 0 {
        return format!("{bytes} B");
    }
    format!("{:.1} {}", bytes as f64 / 1024f64.powi(g as i32), UNITS[g])
}

/// `Base64.getDecoder().decode` (strict alphabet, optional padding).
pub fn base64_decode(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

pub fn base64_encode(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for ch in b.chunks(3) {
        let n = (u32::from(ch[0]) << 16)
            | (u32::from(*ch.get(1).unwrap_or(&0)) << 8)
            | u32::from(*ch.get(2).unwrap_or(&0));
        s.push(T[(n >> 18) as usize & 63] as char);
        s.push(T[(n >> 12) as usize & 63] as char);
        s.push(if ch.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        s.push(if ch.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    s
}

/// `ImageUtil.fileToBase64`: a `data:image/...;base64,...` URI (or "" for a missing file).
pub fn file_to_data_uri(path: &std::path::Path) -> std::io::Result<String> {
    if !path.exists() {
        return Ok(String::new());
    }
    let bytes = std::fs::read(path)?;
    let name = path
        .file_name()
        .map_or(String::new(), |n| n.to_string_lossy().to_lowercase());
    let mime = if name.ends_with(".jpg") || name.ends_with(".jpeg") {
        "image/jpeg"
    } else if name.ends_with(".gif") {
        "image/gif"
    } else {
        "image/png"
    };
    Ok(format!("data:{mime};base64,{}", base64_encode(&bytes)))
}

/// The bytes behind an image source (data URI or file path).
pub fn source_bytes(source: &str) -> Option<Vec<u8>> {
    if source.trim().is_empty() {
        return None;
    }
    if source.starts_with("data:image/") {
        let comma = source.find(',')?;
        let data: String = source[comma + 1..]
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        base64_decode(&data)
    } else {
        let p = std::path::Path::new(source);
        if p.is_file() {
            std::fs::read(p).ok()
        } else {
            None
        }
    }
}

/// Pixel dimensions from the PNG / GIF / JPEG header.
pub fn header_dimensions(b: &[u8]) -> Option<(i32, i32)> {
    if b.len() > 24 && b.starts_with(&[0x89, b'P', b'N', b'G']) {
        let w = u32::from_be_bytes(b[16..20].try_into().ok()?);
        let h = u32::from_be_bytes(b[20..24].try_into().ok()?);
        return Some((w as i32, h as i32));
    }
    if b.len() > 10 && (b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a")) {
        let w = u16::from_le_bytes([b[6], b[7]]);
        let h = u16::from_le_bytes([b[8], b[9]]);
        return Some((i32::from(w), i32::from(h)));
    }
    if b.len() > 4 && b[0] == 0xFF && b[1] == 0xD8 {
        let mut i = 2;
        while i + 9 < b.len() {
            if b[i] != 0xFF {
                i += 1;
                continue;
            }
            let m = b[i + 1];
            if m == 0xFF {
                i += 1;
                continue;
            }
            if (0xC0..=0xCF).contains(&m) && m != 0xC4 && m != 0xC8 && m != 0xCC {
                let h = u16::from_be_bytes([b[i + 5], b[i + 6]]);
                let w = u16::from_be_bytes([b[i + 7], b[i + 8]]);
                return Some((i32::from(w), i32::from(h)));
            }
            if m == 0xD8 || m == 0x01 || (0xD0..=0xD7).contains(&m) {
                i += 2;
                continue;
            }
            let len = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
            i += 2 + len;
        }
    }
    None
}

/// `ImageUtil.loadBufferedImage` + `enforceMaxDimensions`: the dimensions of the loaded image.
pub fn load_dimensions(source: &str) -> Option<(i32, i32)> {
    let (w, h) = header_dimensions(&source_bytes(source)?)?;
    if w <= 0 || h <= 0 {
        return None;
    }
    if w <= MAX_IMAGE_DIMENSION && h <= MAX_IMAGE_DIMENSION {
        return Some((w, h));
    }
    let s = f64::min(
        f64::from(MAX_IMAGE_DIMENSION) / f64::from(w),
        f64::from(MAX_IMAGE_DIMENSION) / f64::from(h),
    );
    Some((
        ((f64::from(w) * s) as i32).max(1),
        ((f64::from(h) * s) as i32).max(1),
    ))
}

/// `Image.paintGhost` / `paintInstance` (the graphics is translated to the component).
pub fn paint(g: &mut dyn Graphics, info: &PaintInfo, a: &ImageAttributes) {
    let _ = info.ghost;
    g.save();
    g.translate(f64::from(info.loc.x()), f64::from(info.loc.y()));
    let (w, h) = (a.width, a.height);
    if let Some((iw, ih)) = a.image_dims {
        match a.scale {
            ImageScale::Stretch => g.draw_image(&a.source, 0, 0, w, h),
            ImageScale::Cover => {
                let s = f64::max(f64::from(w) / f64::from(iw), f64::from(h) / f64::from(ih));
                let tw = ((f64::from(iw) * s) as i32).max(1);
                let th = ((f64::from(ih) * s) as i32).max(1);
                g.save();
                g.clip_rect(0, 0, w, h);
                g.draw_image(&a.source, (w - tw) / 2, (h - th) / 2, tw, th);
                g.restore();
            }
            ImageScale::Fit => {
                let s = f64::min(f64::from(w) / f64::from(iw), f64::from(h) / f64::from(ih));
                let tw = ((f64::from(iw) * s) as i32).max(1);
                let th = ((f64::from(ih) * s) as i32).max(1);
                g.draw_image(&a.source, (w - tw) / 2, (h - th) / 2, tw, th);
            }
        }
    } else {
        g.set_color(Color::from_rgb(0xC0C0C0));
        g.fill_rect(0, 0, w, h);
        g.set_color(Color::from_rgb(0x808080));
        g.draw_rect(0, 0, w - 1, h - 1);
        g.draw_line(0, 0, w - 1, h - 1);
        g.draw_line(0, h - 1, w - 1, 0);
    }
    g.restore();
}
