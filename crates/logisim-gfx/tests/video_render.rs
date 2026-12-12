//! RGB Video drawing through the cached Cairo surface (`CairoGraphics::draw_pixels`): the
//! picture on the canvas follows the simulated image, and (ignored bench) the redraw cost at
//! 1024x768.
//!
//! `cargo test --release -p logisim-gfx --test video_render -- --ignored --nocapture`

use logisim_core::circuit::Kind;
use logisim_core::file;
use logisim_core::sim::Simulation;
use logisim_gfx::cairo_graphics::CairoGraphics;
use std::time::Instant;

fn samples(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../samples")
        .join(name)
}

/// Paints the circuit into a white surface at canvas offset (`x`, `y`); returns the surface.
fn paint(
    c: &logisim_core::circuit::Circuit,
    sim: &Simulation,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
) -> cairo::ImageSurface {
    let surface = cairo::ImageSurface::create(cairo::Format::Rgb24, w, h).unwrap();
    {
        let cr = cairo::Context::new(&surface).unwrap();
        cr.set_source_rgb(1.0, 1.0, 1.0);
        cr.paint().unwrap();
        cr.translate(f64::from(-x), f64::from(-y));
        let mut g = CairoGraphics::new(&cr);
        c.paint(&mut g, true, sim);
    }
    surface
}

fn pixel(s: &mut cairo::ImageSurface, x: i32, y: i32) -> u32 {
    let stride = s.stride();
    let d = s.data().unwrap();
    let o = (y * stride + x * 4) as usize;
    u32::from_ne_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]) & 0xFF_FFFF
}

/// The demo after one frame: every screen pixel (scale 4) shows the simulated colour, also after
/// further frames (the cached surface follows the image).
#[test]
fn canvas_follows_the_simulated_picture() {
    let project = file::read_file(&samples("video_demo.circ")).unwrap();
    let lib = project.all_circuits();
    let root = lib[0];
    let k = root
        .components
        .iter()
        .find(|k| matches!(k.kind, Kind::Video(_)))
        .unwrap();
    let mut sim = Simulation::new();
    sim.propagate_lib(root, &lib);
    // the screen: (loc.x - 30 + 6 + 1, loc.y - bh + 6 + 1), scale 4
    let (sx, sy) = (k.loc.x() - 30 + 7, k.loc.y() - (4 * 32 + 14) + 7);
    for frame in 0..3 {
        for _ in 0..2 * 1024 {
            sim.toggle_clocks_lib(root, &lib);
            sim.propagate_lib(root, &lib);
        }
        let mut s = paint(root, &sim, sx, sy, 128, 128);
        let st = sim.video_state(k.id).unwrap();
        for py in 0..32 {
            for px in 0..32 {
                if (px, py) == (st.last_x, st.last_y) {
                    continue; // the blinking cursor (wall clock)
                }
                let want = st.img.get(px, py) & 0xFF_FFFF;
                for (dx, dy) in [(0, 0), (3, 3), (1, 2)] {
                    assert_eq!(
                        pixel(&mut s, px * 4 + dx, py * 4 + dy),
                        want,
                        "frame {frame} pixel ({px},{py})"
                    );
                }
            }
        }
        if let Ok(dir) = std::env::var("VIDEO_PNG_DIR") {
            let b = k.bounds();
            for (name, file) in [
                ("video_demo.circ", "video_demo"),
                ("buffered_video_demo.circ", "buffered_video_demo"),
            ] {
                let p = file::read_file(&samples(name)).unwrap();
                let l = p.all_circuits();
                let mut s2 = Simulation::new();
                s2.propagate_lib(l[0], &l);
                for _ in 0..2 * 1024 * (frame + 1) + 2 * 300 {
                    s2.toggle_clocks_lib(l[0], &l);
                    s2.propagate_lib(l[0], &l);
                }
                let out = paint(l[0], &s2, 60, 160, 680, 460);
                let mut f = std::fs::File::create(format!("{dir}/{file}_{frame}.png")).unwrap();
                out.write_to_png(&mut f).unwrap();
            }
            let _ = b;
        }
    }
}

/// Redraw cost of a 1024x768 RGB Video (scale 1) through the cached surface: cold (first
/// paint, every band uploaded), warm with nothing changed, one pixel changed (one 16-row band
/// re-uploaded), every band changed; and the cost of a simulation snapshot holding it.
#[test]
#[ignore]
fn bench_video_redraw_1024x768() {
    let xml = r##"<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<project source="5.1.0dev" version="1.0">
  <lib desc="#Wiring" name="0"/>
  <lib desc="#I/O" name="4"/>
  <main name="main"/>
  <circuit name="main">
    <comp lib="4" loc="(100,1000)" name="RGB Video">
      <a name="cursor" val="No Cursor"/>
      <a name="height" val="768"/>
      <a name="scale" val="1"/>
      <a name="width" val="1024"/>
    </comp>
  </circuit>
</project>
"##;
    let project = file::read(xml).unwrap();
    let lib = project.all_circuits();
    let root = lib[0];
    let id = root.components[0].id;
    let mut sim = Simulation::new();
    sim.propagate_lib(root, &lib);
    // fill the picture through the video state (as the simulation would)
    let set_all = |sim: &mut Simulation, salt: u32| {
        let st = sim.video_state_mut(id).unwrap();
        for y in 0..768 {
            for x in 0..1024 {
                st.img.set(
                    x,
                    y,
                    0xFF00_0000 | ((x as u32 * 7 + y as u32 * 13 + salt) & 0xFF_FFFF),
                );
            }
        }
    };
    set_all(&mut sim, 0);
    let b = root.components[0].bounds();
    let (w, h) = (b.width() + 2, b.height() + 2);
    let surface = cairo::ImageSurface::create(cairo::Format::Rgb24, w, h).unwrap();
    let cr = cairo::Context::new(&surface).unwrap();
    cr.translate(f64::from(-b.x() + 1), f64::from(-b.y() + 1));
    let frame = |sim: &Simulation| {
        let t = Instant::now();
        let mut g = CairoGraphics::new(&cr);
        root.paint(&mut g, true, sim);
        drop(g);
        surface.flush();
        t.elapsed()
    };
    let cold = frame(&sim);
    let n = 50;
    let mut warm = std::time::Duration::ZERO;
    for _ in 0..n {
        warm += frame(&sim);
    }
    let mut one = std::time::Duration::ZERO;
    for i in 0..n {
        sim.video_state_mut(id)
            .unwrap()
            .img
            .set(i, i * 13 % 768, 0xFF12_3456 + i as u32);
        one += frame(&sim);
    }
    let mut full = std::time::Duration::ZERO;
    let mut fill_cost = std::time::Duration::ZERO;
    for i in 0..10 {
        let t = Instant::now();
        set_all(&mut sim, i + 1);
        fill_cost += t.elapsed();
        full += frame(&sim);
    }
    let t = Instant::now();
    let mut keep = Vec::new();
    for _ in 0..n {
        keep.push(sim.snapshot());
    }
    let snap = t.elapsed() / n as u32;
    // a snapshot shares the bands: a write after it copies one band only
    let t = Instant::now();
    sim.video_state_mut(id).unwrap().img.set(5, 5, 0xFFFF_FFFF);
    let cow = t.elapsed();
    println!(
        "1024x768 RGB Video redraw: cold {:?}, warm {:?}, one pixel changed {:?}, all changed {:?} \
         (writing all 786432 pixels {:?}); snapshot {:?}, first write after a snapshot {:?}",
        cold,
        warm / n as u32,
        one / n as u32,
        full / 10,
        fill_cost / 10,
        snap,
        cow
    );
    drop(keep);
}
