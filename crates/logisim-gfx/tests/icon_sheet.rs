//! Dumps every ported icon (scaled 8x) into a contact sheet for eyeballing (ignored by default).
use logisim_core::library::DEFAULT_LIBRARIES;

#[test]
#[ignore]
fn icon_sheet() {
    let mut names: Vec<&str> = vec![];
    for l in DEFAULT_LIBRARIES {
        for t in l.tools {
            names.push(t.name);
        }
    }
    let cell = 16 * 6;
    let cols = 8;
    let rows = names.len().div_ceil(cols);
    let surf = cairo::ImageSurface::create(
        cairo::Format::ARgb32,
        (cell * cols) as i32,
        (cell * rows) as i32,
    )
    .unwrap();
    let cr = cairo::Context::new(&surf).unwrap();
    cr.set_source_rgb(1.0, 1.0, 1.0);
    cr.paint().unwrap();
    for (i, n) in names.iter().enumerate() {
        if let Some((size, data)) = logisim_gfx::render::render_icon(n, false) {
            let mut d = data;
            let s = cairo::ImageSurface::create_for_data(
                d.clone(),
                cairo::Format::ARgb32,
                size,
                size,
                size * 4,
            )
            .unwrap();
            cr.save().unwrap();
            cr.translate(((i % cols) * cell) as f64, ((i / cols) * cell) as f64);
            cr.scale(6.0, 6.0);
            cr.set_source_surface(&s, 0.0, 0.0).unwrap();
            cr.paint().unwrap();
            cr.restore().unwrap();
            d.clear();
        } else {
            println!("no icon: {n}");
        }
    }
    let mut f = std::fs::File::create("/tmp/claude-1000/icons.png").unwrap();
    surf.write_to_png(&mut f).unwrap();
}
