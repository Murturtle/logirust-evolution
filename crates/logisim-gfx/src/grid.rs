//! Port of `gui.generic.GridPainter`: builds a small ARGB tile with grid dots and tiles it.

use crate::color::Theme;

/// Java `Math.round(double)`: floor(x + 0.5).
fn round(x: f64) -> i64 {
    (x + 0.5).floor() as i64
}

pub struct GridPainter {
    grid_size: i32,
    pub show_grid: bool,
    zoom: f64,
    theme: Theme,
    /// ARGB32 pixels (row-major, `tile_w` x `tile_w`).
    tile: Vec<u32>,
    tile_w: i32,
}

impl GridPainter {
    pub fn new(theme: Theme) -> Self {
        let mut g = GridPainter {
            grid_size: 10,
            show_grid: true,
            zoom: 1.0,
            theme,
            tile: Vec::new(),
            tile_w: 0,
        };
        g.create_grid_image();
        g
    }

    pub fn zoom_factor(&self) -> f64 {
        self.zoom
    }

    pub fn set_zoom_factor(&mut self, value: f64) {
        if self.zoom != value {
            self.zoom = value;
            self.create_grid_image();
        }
    }

    pub fn set_theme(&mut self, theme: Theme) {
        self.theme = theme;
        self.create_grid_image();
    }

    pub fn tile_width(&self) -> i32 {
        self.tile_w
    }

    pub fn tile_pixels(&self) -> &[u32] {
        &self.tile
    }

    /// `createGridImage(gridSize, zoomFactor)`, ported verbatim.
    fn create_grid_image(&mut self) {
        let size = self.grid_size;
        let f = self.zoom;
        let mut ww = f * f64::from(size) * 5.0;
        while 2.0 * ww < 150.0 {
            ww *= 2.0;
        }
        let w = round(ww) as i32;
        let wu = w as usize;
        let mut pix = vec![self.theme.grid_bg.0; wu * wu];
        let dot = self.theme.grid_dot.0;

        if f == 1.0 {
            let line_step = (size * w) as usize;
            let mut j = 0;
            while j < pix.len() {
                let mut i = 0;
                while i < w {
                    pix[i as usize + j] = dot;
                    i += size;
                }
                j += line_step;
            }
        } else {
            let mut off0 = 0i64;
            let mut off1 = 1i64;
            if f >= 2.0 {
                let num = (f + 0.001) as i64;
                off0 = -(num / 2);
                off1 = off0 + num;
            }
            let dot_color = if f <= 0.5 {
                self.theme.grid_zoomed_dot.0
            } else {
                dot
            };
            let wi = i64::from(w);
            let mut j = 0i64;
            loop {
                let y = round(f * j as f64);
                if y + off0 >= wi {
                    break;
                }
                for yo in (y + off0)..(y + off1) {
                    if yo >= 0 && yo < wi {
                        let base = yo * wi;
                        let mut i = 0i64;
                        loop {
                            let x = round(f * i as f64);
                            if x + off0 >= wi {
                                break;
                            }
                            for xo in (x + off0)..(x + off1) {
                                if xo >= 0 && xo < wi {
                                    pix[(base + xo) as usize] = dot_color;
                                }
                            }
                            i += i64::from(size);
                        }
                    }
                }
                j += i64::from(size);
            }
            if f <= 0.5 {
                // repaint over every 5th pixel so it is darker
                let size5 = i64::from(size) * 5;
                let mut j = 0i64;
                loop {
                    let mut y = round(f * j as f64);
                    if y >= wi {
                        break;
                    }
                    y *= wi;
                    let mut i = 0i64;
                    loop {
                        let x = round(f * i as f64);
                        if x >= wi {
                            break;
                        }
                        pix[(y + x) as usize] = dot;
                        i += size5;
                    }
                    j += size5;
                }
            }
        }
        self.tile = pix;
        self.tile_w = w;
    }

    /// `paintGrid(g)`: tiles the image over the clip rectangle (x, y, width, height).
    /// Calls `draw(x, y)` once per tile origin; the caller blits `tile_pixels()` there.
    pub fn for_each_tile(&self, clip: (i32, i32, i32, i32), mut draw: impl FnMut(i32, i32)) {
        if !self.show_grid {
            return;
        }
        let (cx, cy, cw, ch) = clip;
        let w = self.tile_w;
        let x0 = (cx / w) * w; // round down to multiple of w (Java int division)
        let y0 = (cy / w) * w;
        let mut x = 0;
        while x < cw + w {
            let mut y = 0;
            while y < ch + w {
                draw(x0 + x, y0 + y);
                y += w;
            }
            x += w;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_zoom_tile_is_150() {
        // f = 1: ww = 50 -> doubled until 2*ww >= 150 => 100 (2*100=200); w = 100
        let g = GridPainter::new(Theme::LIGHT);
        assert_eq!(g.tile_width(), 100);
        let t = g.tile_pixels();
        assert_eq!(t[0], Theme::LIGHT.grid_dot.0);
        assert_eq!(t[10], Theme::LIGHT.grid_dot.0);
        assert_eq!(t[1], Theme::LIGHT.grid_bg.0);
        assert_eq!(t[10 * 100], Theme::LIGHT.grid_dot.0);
    }
}
