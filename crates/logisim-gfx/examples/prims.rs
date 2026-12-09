//! Mirror of tools/golden/GoldenPrims.java: renders the primitive scene with CairoGraphics.
use logisim_core::gfx::{Color, GeneralPath, Graphics};
use logisim_gfx::CairoGraphics;

fn main() {
    let path = std::env::args().nth(1).expect("usage: prims out.png");
    let surface = cairo::ImageSurface::create(cairo::Format::Rgb24, 440, 270).unwrap();
    {
        let cr = cairo::Context::new(&surface).unwrap();
        cr.set_source_rgb(1.0, 1.0, 1.0);
        cr.paint().unwrap();
        let mut g = CairoGraphics::new(&cr);
        g.set_color(Color::BLACK);
        for w in 1..=4 {
            let y0 = 15 + (w - 1) * 62;
            g.set_stroke_width(f64::from(w));
            g.draw_line(10, y0, 40, y0);
            g.draw_line(50, y0, 50, y0 + 20);
            g.draw_line(60, y0, 90, y0 + 25);
            g.draw_rect(100, y0, 30, 20);
            g.draw_oval(140, y0, 30, 20);
            g.fill_oval(180, y0, 20, 20);
            g.draw_arc(210, y0, 30, 30, -90, 180);
            g.draw_polyline(&[250, 270, 290], &[y0, y0 + 20, y0]);
            g.draw_polygon(&[300, 320, 340], &[y0, y0 + 20, y0]);
            let mut p = GeneralPath::new();
            p.move_to(350.0, f64::from(y0));
            p.quad_to(370.0, f64::from(y0 + 30), 390.0, f64::from(y0));
            g.draw_path(&p);
            g.fill_rect(400, y0, 20, 20);
        }
    }
    let mut f = std::fs::File::create(path).unwrap();
    surface.write_to_png(&mut f).unwrap();
}
