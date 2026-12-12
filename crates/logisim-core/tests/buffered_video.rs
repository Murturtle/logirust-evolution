//! Buffered RGB Video (PORT EXTENSION, not in Logisim Evolution): swap semantics, resets,
//! geometry, file round trip and per-instance state. There is no Java reference for it; the
//! shared Video behaviour is covered by the Java goldens (`golden_video.rs`, `golden_sim.rs`).

use logisim_core::circuit::{Kind, PortType};
use logisim_core::data::Value;
use logisim_core::file;
use logisim_core::std::video::{self, ColorModel, VideoAttributes, VideoState};

const WHITE: u32 = 0xFFFF_FFFF;
const BLACK: u32 = 0xFF00_0000;

/// Inputs of one propagate call, in end order RST, CLK, WE, X, Y, DATA, DRAW, SHOW.
#[derive(Clone, Copy)]
struct In {
    rst: i64,
    clk: i64,
    we: i64,
    x: i64,
    y: i64,
    data: i64,
    draw: i64,
    show: i64,
}

const IDLE: In = In {
    rst: 0,
    clk: 0,
    we: 0,
    x: 0,
    y: 0,
    data: 0,
    draw: 0,
    show: 0,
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
        video::P_DRAW => Value::create_known_width(2, i.draw),
        video::P_SHOW => Value::create_known_width(2, i.show),
        _ => unreachable!(),
    };
    video::propagate(a, st, &rd);
}

/// A full clock cycle (low, then the rising edge) with these inputs.
fn cycle(a: &VideoAttributes, st: &mut VideoState, i: In) {
    step(a, st, In { clk: 0, ..i });
    step(a, st, In { clk: 1, ..i });
}

fn screen(st: &VideoState, x: i32, y: i32) -> u32 {
    st.screen().get(x, y)
}

fn buf(st: &VideoState, n: usize, x: i32, y: i32) -> u32 {
    st.buffers[n].get(x, y)
}

fn settled(a: &VideoAttributes) -> VideoState {
    let mut st = VideoState::for_attrs(a);
    step(a, &mut st, IDLE); // consumes the `lastClock == null` edge (WE = 0: no write)
    st
}

#[test]
fn draw_chooses_the_written_buffer_and_show_the_screen() {
    let mut a = attrs(false);
    a.buffers = 3;
    let mut st = settled(&a);
    let w = In {
        we: 1,
        x: 1,
        y: 2,
        data: 0xFFFFFF,
        draw: 2,
        ..IDLE
    };
    cycle(&a, &mut st, w);
    assert_eq!(buf(&st, 2, 1, 2), WHITE);
    assert_eq!(buf(&st, 0, 1, 2), BLACK);
    assert_eq!(screen(&st, 1, 2), BLACK);
    // SHOW needs no clock edge
    let held = In { clk: 1, ..IDLE };
    step(&a, &mut st, In { show: 2, ..held });
    assert_eq!(screen(&st, 1, 2), WHITE);
    step(&a, &mut st, In { show: 1, ..held });
    assert_eq!(screen(&st, 1, 2), BLACK);
    // a number past the last buffer: black, and writes go nowhere
    step(&a, &mut st, In { show: 3, ..held });
    assert_eq!(screen(&st, 1, 2), BLACK);
    cycle(&a, &mut st, In { draw: 3, x: 3, ..w });
    assert!((0..3).all(|n| buf(&st, n, 3, 2) == BLACK));
}

#[test]
fn unconnected_selects_mean_buffer_0() {
    let a = attrs(false);
    let mut st = settled(&a);
    let rd = |p: usize| match p {
        video::P_CLK | video::P_WE => Value::TRUE,
        video::P_DATA => Value::create_known_width(24, 0xFFFFFF),
        video::P_X | video::P_Y => Value::create_known_width(2, 0),
        video::P_DRAW | video::P_SHOW => Value::UNKNOWN,
        _ => Value::FALSE,
    };
    step(&a, &mut st, IDLE);
    video::propagate(&a, &mut st, &rd);
    assert_eq!(screen(&st, 0, 0), WHITE);
    assert_eq!(buf(&st, 1, 0, 0), BLACK);
}

#[test]
fn reset_clears_every_buffer() {
    for sync in [false, true] {
        let a = attrs(sync);
        let mut st = settled(&a);
        let w = In {
            we: 1,
            data: 0xFFFFFF,
            ..IDLE
        };
        cycle(&a, &mut st, w);
        cycle(&a, &mut st, In { draw: 1, ..w });
        // QUIRK (kept): a synchronous reset needs a rising edge with WE = 1
        cycle(&a, &mut st, In { rst: 1, ..IDLE });
        assert_eq!(buf(&st, 1, 0, 0) == WHITE, sync);
        cycle(&a, &mut st, In { rst: 1, ..w });
        assert!((0..2).all(|n| buf(&st, n, 0, 0) == BLACK));
    }
}

#[test]
fn resize_and_more_buffers_keep_the_pictures() {
    let mut a = attrs(false);
    let mut st = settled(&a);
    let w = In {
        we: 1,
        x: 1,
        y: 1,
        data: 0xFFFFFF,
        draw: 1,
        ..IDLE
    };
    cycle(&a, &mut st, w);
    a.set_width(8);
    a.buffers = 4;
    step(&a, &mut st, IDLE);
    assert_eq!(st.buffers.len(), 4);
    assert_eq!((st.screen().width(), st.screen().height()), (8, 4));
    assert_eq!(buf(&st, 1, 1, 1), WHITE);
}

const FILE: &str = r##"<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<project source="5.1.0dev" version="1.0">
  <lib desc="#Wiring" name="0"/>
  <lib desc="#I/O" name="4"/>
  <main name="main"/>
  <circuit name="main">
    <comp lib="4" loc="(400,300)" name="Buffered RGB Video">
      <a name="buffers" val="5"/>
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
fn geometry_has_draw_at_30_and_show_at_70() {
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
            (30, 0, 1),
            (70, 0, 1)
        ]
    );
    assert_eq!((ends[video::P_DRAW].0, ends[video::P_SHOW].0), (30, 70));
    // the plain Video has no buffer ends
    assert_eq!(c.components[2].ports().len(), 6);
    let Kind::Video(v) = &c.components[2].kind else {
        panic!()
    };
    assert_eq!(
        video::tool_tip(a, k.loc, 430, 800).as_deref(),
        Some("Draw buffer: writes go to this buffer (0-1)")
    );
    assert_ne!(
        video::tool_tip(v, c.components[2].loc, 430, 1300).as_deref(),
        Some("Draw buffer: writes go to this buffer (0-1)")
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
    assert_eq!(a.buffers, 5);
    assert_eq!((a.width, a.height, a.scale), (96, 64, 3));
}

