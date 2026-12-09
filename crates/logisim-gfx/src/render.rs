//! Headless rendering of a circuit to PNG, mirroring `gui.main.ExportImage` (scale 1,
//! 5px border, canvas background, state shown).

use crate::CairoGraphics;
use logisim_core::circuit::Circuit;
use logisim_core::sim::Simulation;

/// `ExportImage.BORDER_SIZE`
const BORDER_SIZE: i32 = 5;

/// Returns the image bounds `(x, y, width, height)` used for the export.
pub fn export_bounds(circuit: &Circuit) -> (i32, i32, i32, i32) {
    let b = circuit.bounds().expand(BORDER_SIZE);
    (b.x(), b.y(), b.width(), b.height())
}

pub fn render_circuit_png(circuit: &Circuit, sim: &Simulation, path: &str) -> Result<(), String> {
    let (x, y, w, h) = export_bounds(circuit);
    let surface = cairo::ImageSurface::create(cairo::Format::Rgb24, w.max(1), h.max(1))
        .map_err(|e| e.to_string())?;
    {
        let cr = cairo::Context::new(&surface).map_err(|e| e.to_string())?;
        cr.set_source_rgb(1.0, 1.0, 1.0); // AppPreferences.CANVAS_BG_COLOR (light)
        cr.paint().map_err(|e| e.to_string())?;
        cr.translate(f64::from(-x), f64::from(-y));
        let mut g = CairoGraphics::new(&cr);
        circuit.paint(&mut g, true, sim);
    }
    let mut file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    surface.write_to_png(&mut file).map_err(|e| e.to_string())
}

/// Renders a toolbar/explorer icon (16x16, transparent background) as premultiplied ARGB32
/// bytes (native endian), or `None` when the tool has no icon yet.
pub fn render_icon(tool: &str, output_pin: bool) -> Option<(i32, Vec<u8>)> {
    render_icon_scaled(tool, output_pin, 1)
}

/// The icon drawn `scale` times larger (vector scaling), for big toolbar buttons.
pub fn render_icon_scaled(tool: &str, output_pin: bool, scale: i32) -> Option<(i32, Vec<u8>)> {
    let size = logisim_core::icons::ICON_SIZE * scale;
    let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, size, size).ok()?;
    let painted = {
        let cr = cairo::Context::new(&surface).ok()?;
        cr.scale(f64::from(scale), f64::from(scale));
        let mut g = CairoGraphics::new_smooth(&cr);
        logisim_core::icons::paint_icon(&mut g, tool, output_pin)
    };
    if !painted {
        return None;
    }
    surface.flush();
    let data = surface.data().ok()?.to_vec();
    Some((size, data))
}
