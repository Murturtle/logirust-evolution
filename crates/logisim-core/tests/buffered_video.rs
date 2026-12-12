//! Buffered RGB Video (PORT EXTENSION, not in Logisim Evolution): swap semantics, resets,
//! geometry, file round trip and per-instance state. There is no Java reference for it; the
//! shared Video behaviour is covered by the Java goldens (`golden_video.rs`, `golden_sim.rs`).

use logisim_core::circuit::{Kind, PortType};
use logisim_core::data::Value;
use logisim_core::file;
use logisim_core::sim::Simulation;
use logisim_core::std::video::{self, ColorModel, VideoAttributes, VideoState};

const WHITE: u32 = 0xFFFF_FFFF;
const BLACK: u32 = 0xFF00_0000;
const RED: u32 = 0xFFFF_0000;

/// Inputs of one propagate call, in end order RST, CLK, WE, X, Y, DATA, SWAP.
#[derive(Clone, Copy)]
struct In {
    rst: i64,
    clk: i64,
    we: i64,
    x: i64,
    y: i64,
    data: i64,
    swap: i64,
}

const IDLE: In = In {
    rst: 0,
    clk: 0,
    we: 0,
    x: 0,
    y: 0,
    data: 0,
    swap: 0,
};

fn attrs(sync: bool) -> VideoAttributes {
    let mut a = VideoAttributes::new(true);
    a.set_width(4);
    a.set_height(4);
    a.color = ColorModel::ALL
        .into_iter()
        .find(|c| c.name() == "888 RGB (24 bit)")
        .unwrap();
    a.reset_sync = sync;
    a
}

fn step(a: &VideoAttributes, st: &mut VideoState, i: In) {
    let rd = |p: usize| match p {
        video::P_RST => Value::create_known_width(1, i.rst),
        video::P_CLK => Value::create_known_width(1, i.clk),
        video::P_WE => Value::create_known_width(1, i.we),
        video::P_X => Value::create_known_width(2, i.x),
        video::P_Y => Value::create_known_width(2, i.y),
        video::P_DATA => Value::create_known_width(24, i.data),
        video::P_SWAP => Value::create_known_width(1, i.swap),
        _ => unreachable!(),
    };
    video::propagate(a, st, &rd);
}

/// A full clock cycle (low, then the rising edge) with these inputs.
fn cycle(a: &VideoAttributes, st: &mut VideoState, i: In) {
    step(a, st, In { clk: 0, ..i });
    step(a, st, In { clk: 1, ..i });
}

fn front(st: &VideoState, x: i32, y: i32) -> u32 {
    st.img.get(x, y)
}

fn back(st: &VideoState, x: i32, y: i32) -> u32 {
    st.back.as_ref().unwrap().get(x, y)
}

fn settled(a: &VideoAttributes) -> VideoState {
    let mut st = VideoState::for_attrs(a);
    step(a, &mut st, IDLE); // consumes the `lastClock == null` edge (WE = 0: no write)
    st
}

#[test]
fn writes_go_to_the_back_buffer_until_a_swap() {
    let a = attrs(false);
    let mut st = settled(&a);
    let w = In {
        we: 1,
        x: 1,
        y: 2,
        data: 0xFFFFFF,
        ..IDLE
    };
    cycle(&a, &mut st, w);
    assert_eq!(back(&st, 1, 2), WHITE);
    assert_eq!(front(&st, 1, 2), BLACK, "the screen shows the front buffer");
    // no edge: SWAP alone does nothing
    step(
        &a,
        &mut st,
        In {
            clk: 1,
            swap: 1,
            ..IDLE
        },
    );
    assert_eq!(front(&st, 1, 2), BLACK);
    // rising edge with SWAP = 1 exchanges the buffers
    cycle(&a, &mut st, In { swap: 1, ..IDLE });
    assert_eq!(front(&st, 1, 2), WHITE);
    assert_eq!(
        back(&st, 1, 2),
        BLACK,
        "the old front buffer is the new back buffer"
    );
    // swapping again brings the old picture back
    cycle(&a, &mut st, In { swap: 1, ..IDLE });
    assert_eq!(front(&st, 1, 2), BLACK);
    assert_eq!(back(&st, 1, 2), WHITE);
}

#[test]
fn the_write_happens_before_the_swap_on_the_same_edge() {
    let a = attrs(false);
    let mut st = settled(&a);
    cycle(
        &a,
        &mut st,
        In {
            we: 1,
            x: 3,
            y: 3,
            data: 0xFF0000,
            swap: 1,
            ..IDLE
        },
    );
    assert_eq!(
        front(&st, 3, 3),
        RED,
        "written to the back buffer, then shown"
    );
    assert_eq!(back(&st, 3, 3), BLACK);
    // a falling edge or a held-high clock never swaps
    step(
        &a,
        &mut st,
        In {
            clk: 1,
            swap: 1,
            ..IDLE
        },
    );
    step(
        &a,
        &mut st,
        In {
            clk: 0,
            swap: 1,
            ..IDLE
        },
    );
    assert_eq!(front(&st, 3, 3), RED);
}

#[test]
fn undefined_swap_or_out_of_range_writes_do_nothing() {
    let a = attrs(false);
    let mut st = settled(&a);
    // out of range X (the X end has 2 bits, but a wider value reads as 5): clipped, like Video
    let rd_wide = |p: usize| match p {
        video::P_CLK => Value::TRUE,
        video::P_WE => Value::TRUE,
        video::P_X => Value::create_known_width(3, 5),
        video::P_Y => Value::create_known_width(2, 0),
        video::P_DATA => Value::create_known_width(24, 0xFFFFFF),
        video::P_SWAP => Value::UNKNOWN,
        _ => Value::FALSE,
    };
    step(&a, &mut st, IDLE);
    video::propagate(&a, &mut st, &rd_wide);
    for y in 0..4 {
        for x in 0..4 {
            assert_eq!(front(&st, x, y), BLACK);
            assert_eq!(back(&st, x, y), BLACK);
        }
    }
}

#[test]
fn async_reset_clears_both_buffers_at_once() {
    let a = attrs(false);
    let mut st = settled(&a);
    let w = In {
        we: 1,
        data: 0xFFFFFF,
        ..IDLE
    };
    cycle(&a, &mut st, w);
    cycle(&a, &mut st, In { swap: 1, ..IDLE });
    cycle(&a, &mut st, In { x: 1, ..w });
    assert_eq!(front(&st, 0, 0), WHITE);
    assert_eq!(back(&st, 1, 0), WHITE);
    // no clock edge needed
    step(
        &a,
        &mut st,
        In {
            clk: 1,
            rst: 1,
            ..IDLE
        },
    );
    assert_eq!(front(&st, 0, 0), BLACK);
    assert_eq!(back(&st, 1, 0), BLACK);
    // held reset wins over a write on the same edge
    cycle(&a, &mut st, In { rst: 1, ..w });
    assert_eq!(back(&st, 0, 0), BLACK);
}

#[test]
fn sync_reset_clears_both_buffers_only_on_a_write_edge() {
    let a = attrs(true);
    let mut st = settled(&a);
    let w = In {
        we: 1,
        data: 0xFFFFFF,
        ..IDLE
    };
    cycle(&a, &mut st, w);
    cycle(&a, &mut st, In { swap: 1, ..IDLE });
    cycle(&a, &mut st, In { x: 1, ..w });
    // RST without WE: nothing (same QUIRK as Video)
    cycle(&a, &mut st, In { rst: 1, ..IDLE });
    assert_eq!(front(&st, 0, 0), WHITE);
    assert_eq!(back(&st, 1, 0), WHITE);
    // RST with WE on a rising edge: write, then clear both, then (SWAP) swap two black buffers
    cycle(
        &a,
        &mut st,
        In {
            rst: 1,
            x: 2,
            swap: 1,
            ..w
        },
    );
    for x in 0..4 {
        assert_eq!(front(&st, x, 0), BLACK);
        assert_eq!(back(&st, x, 0), BLACK);
    }
}

#[test]
fn resize_keeps_both_pictures() {
    let mut a = attrs(false);
    let mut st = settled(&a);
    cycle(
        &a,
        &mut st,
        In {
            we: 1,
            x: 1,
            y: 1,
            data: 0xFFFFFF,
            swap: 1,
            ..IDLE
        },
    );
    cycle(
        &a,
        &mut st,
        In {
            we: 1,
            x: 2,
            y: 2,
            data: 0xFF0000,
            ..IDLE
        },
    );
    a.set_width(8);
    step(&a, &mut st, IDLE);
    assert_eq!((st.img.width(), st.img.height()), (8, 4));
    assert_eq!(front(&st, 1, 1), WHITE);
    assert_eq!(back(&st, 2, 2), RED);
}

const FILE: &str = r##"<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<project source="5.1.0dev" version="1.0">
  <lib desc="#Wiring" name="0"/>
  <lib desc="#I/O" name="4"/>
  <main name="main"/>
  <circuit name="main">
    <comp lib="4" loc="(400,300)" name="Buffered RGB Video">
      <a name="color" val="XTerm16 (4 bit)"/>
      <a name="cursor" val="No Cursor"/>
      <a name="height" val="64"/>
      <a name="reset" val="Synchronous"/>
      <a name="scale" val="3"/>
      <a name="width" val="96"/>
    </comp>
    <comp lib="4" loc="(400,800)" name="Buffered RGB Video"/>
    <comp lib="4" loc="(400,1300)" name="RGB Video"/>
  </circuit>
</project>
"##;

#[test]
fn geometry_has_swap_at_30_0() {
    let p = file::read(FILE).unwrap();
    let c = &p.circuits[0];
    let k = &c.components[1];
    assert_eq!(k.name(), "Buffered RGB Video");
    let Kind::Video(a) = &k.kind else { panic!() };
    assert!(a.buffered);
    // the Java defaults: 128x128, scale 2
    assert_eq!((a.width, a.height, a.scale), (128, 128, 2));
    let b = k.offset_bounds();
    assert_eq!((b.x(), b.y(), b.width(), b.height()), (-30, -270, 270, 270));
    let ends: Vec<(i32, i32, i32)> = k
        .ports()
        .iter()
        .zip(k.port_widths())
        .map(|(p, w)| {
            assert_eq!(p.ty, PortType::Input);
            (p.loc.x() - 400, p.loc.y() - 800, w.width())
        })
        .collect();
    assert_eq!(
        ends,
        [
            (0, 0, 1),
            (10, 0, 1),
            (20, 0, 1),
            (40, 0, 7),
            (50, 0, 7),
            (60, 0, 24),
            (30, 0, 1)
        ]
    );
    assert_eq!(ends[video::P_SWAP].0, 30);
    // the plain Video has no SWAP end
    assert_eq!(c.components[2].ports().len(), 6);
    let Kind::Video(v) = &c.components[2].kind else {
        panic!()
    };
    assert_eq!(
        video::tool_tip(a, k.loc, 430, 800).as_deref(),
        Some("Swap: shows the hidden buffer on a rising clock edge")
    );
    assert_ne!(
        video::tool_tip(v, c.components[2].loc, 430, 1300).as_deref(),
        Some("Swap: shows the hidden buffer on a rising clock edge")
    );
}

#[test]
fn save_load_round_trip() {
    let p = file::read(FILE).unwrap();
    let out = file::write(&p);
    assert!(out.contains(r#"name="Buffered RGB Video""#));
    let q = file::read(&out).unwrap();
    let kinds = |p: &file::Project| -> Vec<String> {
        p.circuits[0]
            .components
            .iter()
            .map(|k| format!("{} {} {:?}", k.name(), k.loc, k.kind))
            .collect()
    };
    assert_eq!(kinds(&p), kinds(&q));
    assert_eq!(file::write(&q), out);
    let Kind::Video(a) = &q.circuits[0].components[0].kind else {
        panic!()
    };
    assert!(a.buffered && a.reset_sync && !a.blink);
    assert_eq!((a.width, a.height, a.scale), (96, 64, 3));
}

/// Two instances of one subcircuit holding a Buffered RGB Video keep separate pictures, and the
/// fast engine keeps them the same way.
#[test]
fn instances_in_subcircuits_keep_separate_state() {
    // sub: DATA and SWAP from pins, CLK from a pin, WE = 1, X = Y = 0
    let sub = r#"  <circuit name="scr">
    <comp lib="4" loc="(400,300)" name="Buffered RGB Video">
      <a name="width" val="4"/>
      <a name="height" val="4"/>
      <a name="color" val="8-Color RGB (3 bit)"/>
    </comp>
    <comp lib="0" loc="(410,300)" name="Pin"><a name="label" val="clk"/><a name="facing" val="north"/></comp>
    <comp lib="0" loc="(420,300)" name="Constant"><a name="facing" val="north"/></comp>
    <comp lib="0" loc="(430,300)" name="Pin"><a name="label" val="swap"/><a name="facing" val="north"/></comp>
    <comp lib="0" loc="(440,300)" name="Constant"><a name="facing" val="north"/><a name="width" val="2"/><a name="value" val="0x0"/></comp>
    <comp lib="0" loc="(450,300)" name="Constant"><a name="facing" val="north"/><a name="width" val="2"/><a name="value" val="0x0"/></comp>
    <comp lib="0" loc="(460,300)" name="Pin"><a name="label" val="data"/><a name="facing" val="north"/><a name="width" val="3"/></comp>
  </circuit>
"#;
    let head = r##"<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<project source="5.1.0dev" version="1.0">
  <lib desc="#Wiring" name="0"/>
  <lib desc="#I/O" name="4"/>
  <main name="main"/>
"##;
    let insts = r#"    <comp loc="(200,200)" name="scr"/>
    <comp loc="(200,400)" name="scr"/>
"#;
    // first pass: where the instance ends are
    let probe = format!("{head}  <circuit name=\"main\">\n{insts}  </circuit>\n{sub}</project>\n");
    let p = file::read(&probe).unwrap();
    let main = &p.circuits[0];
    let mut pins = String::new();
    for k in &main.components {
        for (pi, w) in main.comp_ports(k).iter().zip(k.port_widths()) {
            pins += &format!(
                "    <comp lib=\"0\" loc=\"({},{})\" name=\"Pin\"><a name=\"facing\" val=\"east\"/><a name=\"width\" val=\"{}\"/></comp>\n",
                pi.loc.x(),
                pi.loc.y(),
                w.width()
            );
        }
    }
    let xml =
        format!("{head}  <circuit name=\"main\">\n{insts}{pins}  </circuit>\n{sub}</project>\n");
    let project = file::read(&xml).unwrap();
    let lib = project.all_circuits();
    let root = *lib.iter().find(|c| c.name == "main").unwrap();
    let scr = *lib.iter().find(|c| c.name == "scr").unwrap();
    let mut sim = Simulation::new();
    sim.propagate_lib(root, &lib);
    // the instance ends in order; map them to the sub pins by width/label through the order
    // of the subcircuit's ports (the pin at each instance end)
    let inst_ids: Vec<u32> = root
        .components
        .iter()
        .filter(|k| matches!(k.kind, Kind::Subcircuit(_)))
        .map(|k| k.id)
        .collect();
    let pin_at = |loc| {
        root.components
            .iter()
            .find(|k| matches!(k.kind, Kind::Pin(_)) && k.loc == loc)
            .unwrap()
            .id
    };
    let ends = |id: u32| -> Vec<(u32, i32)> {
        let k = root.component(id).unwrap();
        root.comp_ports(k)
            .iter()
            .zip(k.port_widths())
            .map(|(p, w)| (pin_at(p.loc), w.width()))
            .collect()
    };
    // the sub ports: the 3-bit one is DATA; of the 1-bit ones, the subcircuit orders pins by
    // location (clk at x=410 before swap at x=430, both facing north = on the south side)
    let (e0, e1) = (ends(inst_ids[0]), ends(inst_ids[1]));
    let pick = |e: &[(u32, i32)]| {
        let data = e.iter().find(|x| x.1 == 3).unwrap().0;
        let ones: Vec<u32> = e.iter().filter(|x| x.1 == 1).map(|x| x.0).collect();
        (ones[0], ones[1], data)
    };
    let (clk0, swap0, data0) = pick(&e0);
    let (clk1, swap1, data1) = pick(&e1);
    let poke = |sim: &mut Simulation, id: u32, w: i32, v: i64| {
        sim.poke_pin(root, id, Value::create_known_width(w, v));
        sim.propagate_lib(root, &lib);
    };
    for id in [clk0, swap0, clk1, swap1] {
        poke(&mut sim, id, 1, 0);
    }
    // instance 0 writes colour 4 (red) and swaps; instance 1 writes colour 1 (blue), no swap
    poke(&mut sim, data0, 3, 4);
    poke(&mut sim, swap0, 1, 1);
    poke(&mut sim, data1, 3, 1);
    let mut f = logisim_core::fastsim::FastSim::new(root, &lib, &sim).unwrap();
    poke(&mut sim, clk0, 1, 1);
    poke(&mut sim, clk1, 1, 1);
    f.poke_pin(clk0, Value::TRUE);
    f.poke_pin(clk1, Value::TRUE);
    f.propagate();
    let vid = scr
        .components
        .iter()
        .find(|k| matches!(k.kind, Kind::Video(_)))
        .unwrap()
        .id;
    let st = |sim: &Simulation, inst: u32| sim.child(inst).unwrap().video_state(vid).cloned();
    let s0 = st(&sim, inst_ids[0]).unwrap();
    let s1 = st(&sim, inst_ids[1]).unwrap();
    let red = 0xFF00_0000 | ColorModel::ALL[4].rgb(4);
    let blue = 0xFF00_0000 | ColorModel::ALL[4].rgb(1);
    assert_eq!(ColorModel::ALL[4].name(), "8-Color RGB (3 bit)");
    assert_eq!(
        (s0.img.get(0, 0), s0.back.as_ref().unwrap().get(0, 0)),
        (red, BLACK)
    );
    assert_eq!(
        (s1.img.get(0, 0), s1.back.as_ref().unwrap().get(0, 0)),
        (BLACK, blue)
    );
    // the fast engine agrees
    let mut b = sim.snapshot();
    f.store(&mut b);
    for (inst, want) in [(inst_ids[0], &s0), (inst_ids[1], &s1)] {
        let got = st(&b, inst).unwrap();
        for y in 0..4 {
            for x in 0..4 {
                assert_eq!(got.img.get(x, y), want.img.get(x, y));
                assert_eq!(
                    got.back.as_ref().unwrap().get(x, y),
                    want.back.as_ref().unwrap().get(x, y)
                );
            }
        }
    }
}
