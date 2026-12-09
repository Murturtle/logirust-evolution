//! Keyboard -> TTY through `samples/tty.circ`: typed characters travel on the clock.
use logisim_core::circuit::Kind;
use logisim_core::sim::{KeyboardKey, Simulation};

#[test]
fn typed_text_reaches_the_tty() {
    let xml = std::fs::read_to_string(format!(
        "{}/../../samples/tty.circ",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap();
    let p = logisim_core::file::read(&xml).unwrap();
    assert!(p.skipped.is_empty());
    let c = &p.circuits[0];
    let kb = c
        .components
        .iter()
        .find(|k| matches!(k.kind, Kind::Keyboard(_)))
        .unwrap()
        .id;
    let tty = c
        .components
        .iter()
        .find(|k| matches!(k.kind, Kind::Tty(_)))
        .unwrap()
        .id;
    let mut sim = Simulation::new();
    sim.propagate(c);
    for ch in "Hi!".encode_utf16() {
        assert!(sim.keyboard_type(c, kb, ch));
    }
    assert!(sim.keyboard_key(c, kb, KeyboardKey::Home));
    sim.propagate(c);
    for _ in 0..16 {
        sim.toggle_clocks(c);
        sim.propagate(c);
    }
    let t = sim.tty_state(tty).unwrap();
    assert_eq!(t.row_string(0), "Hi!");
}
