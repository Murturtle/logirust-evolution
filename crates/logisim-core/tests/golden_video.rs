//! RGB Video (`std.io.Video`) against goldens from the ORIGINAL classes
//! (`tools/golden/GoldenVideo.java`): colour models, geometry, attribute list, tool tips and
//! file load/save. The simulation goldens run in `golden_sim.rs` (`golden_video`).

use logisim_core::circuit::{Component, Kind};
use logisim_core::file;
use logisim_core::std::video::{self, ColorModel};

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/video");

fn read(name: &str) -> String {
    std::fs::read_to_string(format!("{DIR}/{name}")).unwrap()
}

fn fnv(h: &mut u64, v: u32) {
    for b in v.to_le_bytes() {
        *h = (*h ^ u64::from(b)).wrapping_mul(0x100000001b3);
    }
}

/// `ColorModel.getPixelSize` and `getRGB` for every pixel value (hashed) and for samples
/// (negative and out-of-range values included).
#[test]
fn color_models_match_java() {
    let mut n = 0;
    for line in read("cm.txt").lines() {
        let p: Vec<&str> = line.split('|').collect();
        let m = ColorModel::parse(p[1]).unwrap_or_else(|| panic!("model {}", p[1]));
        match p[0] {
            "cm" => {
                let bpp: i32 = p[2].parse().unwrap();
                assert_eq!(m.pixel_size(), bpp, "{}", p[1]);
                let mut h = 0xcbf29ce484222325u64;
                for px in 0..(1i32 << bpp) {
                    fnv(&mut h, m.rgb(px));
                }
                assert_eq!(format!("{h:x}"), p[3], "getRGB hash of {}", p[1]);
            }
            "px" => {
                let px: i32 = p[2].parse().unwrap();
                let want = u32::from_str_radix(p[3], 16).unwrap();
                assert_eq!(m.rgb(px), want, "{} getRGB({px})", p[1]);
            }
            _ => unreachable!(),
        }
        n += 1;
    }
    assert!(n > 500);
}

fn videos(text: &str) -> Vec<Component> {
    let p = file::read(text).unwrap();
    assert!(p.skipped.is_empty());
    let mut v: Vec<Component> = p.circuits[0]
        .components
        .iter()
        .filter(|c| matches!(c.kind, Kind::Video(_)))
        .cloned()
        .collect();
    v.sort_by_key(|c| (c.loc.y(), c.loc.x()));
    v
}

fn geometry(c: &Component) -> String {
    let b = c.bounds();
    let ends: String = c
        .ports()
        .iter()
        .zip(c.port_widths())
        .map(|(p, w)| format!("({},{}):{} ", p.loc.x(), p.loc.y(), w.width()))
        .collect();
    let attrs: String = c
        .attr_specs()
        .iter()
        .map(|s| format!("{}={};", s.name, s.value))
        .collect();
    format!(
        "geom|({},{})|{},{},{},{}|{}|{}",
        c.loc.x(),
        c.loc.y(),
        b.x(),
        b.y(),
        b.width(),
        b.height(),
        ends,
        attrs
    )
}

/// Bounds, ends (location, width), the visible attributes after loading (the `resolution`
/// attribute in a file, missing width/height reset to the defaults, ...) and `getToolTip`
/// around the ends.
#[test]
fn geometry_attributes_and_tool_tips_match_java() {
    let comps = videos(&read("video_geom_in.circ.txt"));
    let want = read("geom.txt");
    let mut got = String::new();
    for c in &comps {
        got.push_str(&geometry(c));
        got.push('\n');
        let Kind::Video(a) = &c.kind else {
            unreachable!()
        };
        for dx in (-8..=70).step_by(3) {
            for dy in [-6, 0, 4, 11] {
                let t = video::tool_tip(a, c.loc, c.loc.x() + dx, c.loc.y() + dy)
                    .unwrap_or_else(|| "null".to_string());
                got.push_str(&format!(
                    "tip|({},{})|{dx},{dy}|{t}\n",
                    c.loc.x(),
                    c.loc.y()
                ));
            }
        }
    }
    for (i, (g, w)) in got.lines().zip(want.lines()).enumerate() {
        assert_eq!(g, w, "line {}", i + 1);
    }
    assert_eq!(got.lines().count(), want.lines().count());
}

/// The `<comp>` elements of the RGB Videos in a saved file, sorted.
fn comp_blocks(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur: Option<String> = None;
    for line in text.lines() {
        let t = line.trim();
        if let Some(c) = cur.as_mut() {
            c.push_str(t);
            c.push('\n');
            if t == "</comp>" {
                out.push(cur.take().unwrap());
            }
        } else if t.starts_with("<comp ") && t.contains("RGB Video") {
            if t.ends_with("/>") {
                out.push(format!("{t}\n"));
            } else {
                cur = Some(format!("{t}\n"));
            }
        }
    }
    out.sort();
    out
}

/// Loading the file the Java writer produced and saving it again gives the same `<comp>`
/// elements (only non-default attributes, sorted by name, no `resolution`), and the input file
/// saves to the same elements as Java wrote for it.
#[test]
fn save_matches_java_writer() {
    let java = read("video_saved.circ.txt");
    let want = comp_blocks(&java);
    assert_eq!(want.len(), 48);
    let again = file::write(&file::read(&java).unwrap());
    assert_eq!(comp_blocks(&again), want);
    let from_input = file::write(&file::read(&read("video_geom_in.circ.txt")).unwrap());
    assert_eq!(comp_blocks(&from_input), want);
    // geometry survives the round trip
    let a: Vec<String> = videos(&java).iter().map(geometry).collect();
    let b: Vec<String> = videos(&again).iter().map(geometry).collect();
    assert_eq!(a, b);
}

/// `samples/video_demo.circ` and `samples/buffered_video_demo.circ` load and simulate: counters
/// sweep X/Y and DATA; the buffered one swaps at the end of each frame (X and Y carry).
#[test]
fn samples_simulate() {
    use logisim_core::sim::Simulation;
    for (name, buffered) in [
        ("video_demo.circ", false),
        ("buffered_video_demo.circ", true),
    ] {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../samples")
            .join(name);
        let project = file::read_file(&path).unwrap();
        assert!(project.skipped.is_empty(), "{name}");
        let lib = project.all_circuits();
        let root = lib[0];
        let vid = root
            .components
            .iter()
            .find(|k| matches!(k.kind, Kind::Video(_)))
            .unwrap()
            .id;
        let mut sim = Simulation::new();
        sim.propagate_lib(root, &lib);
        let lit = |sim: &Simulation, back: bool| {
            let st = sim.video_state(vid).unwrap();
            let img = if back {
                st.back.as_ref().unwrap()
            } else {
                &st.img
            };
            let mut n = 0;
            for y in 0..img.height() {
                for x in 0..img.width() {
                    n += usize::from(img.get(x, y) != 0xFF00_0000);
                }
            }
            n
        };
        // one frame minus one pixel (32 x 32 pixels, a pixel per clock cycle)
        for _ in 0..2 * 1023 {
            sim.toggle_clocks_lib(root, &lib);
            sim.propagate_lib(root, &lib);
            assert!(!sim.is_oscillating());
        }
        let st = sim.video_state(vid).unwrap();
        assert_eq!((st.last_x, st.last_y), (31, 31), "{name}");
        if buffered {
            assert_eq!(lit(&sim, false), 0, "nothing shown before the first swap");
            assert!(lit(&sim, true) > 1000);
        } else {
            assert!(lit(&sim, false) > 1000, "{name}: {}", lit(&sim, false));
        }
        // the last pixel's edge (and the swap)
        sim.toggle_clocks_lib(root, &lib);
        sim.propagate_lib(root, &lib);
        if buffered {
            assert!(lit(&sim, false) > 1000, "the finished frame is shown");
        }
    }
}
