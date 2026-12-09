//! The circuit's `simulationFrequency` attribute (the auto-tick rate) survives load and save.
use logisim_core::file;

fn circ(freq: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<project source="3.8.0" version="1.0"><main name="main"/>
<circuit name="main"><a name="circuit" val="main"/><a name="simulationFrequency" val="{freq}"/></circuit></project>"#
    )
}

#[test]
fn frequency_roundtrip() {
    for (v, back) in [
        ("4096.0", "4096.0"),
        ("0.5", "0.5"),
        ("2048000.0", "2048000.0"),
    ] {
        let p = file::read(&circ(v)).unwrap();
        let out = file::write(&p);
        assert!(
            out.contains(&format!("name=\"simulationFrequency\" val=\"{back}\"")),
            "{out}"
        );
    }
    let p = file::read(&circ("1.0")).unwrap();
    assert_eq!(p.circuits[0].attrs.sim_freq, 1.0);
}

#[test]
fn snapshot_is_independent() {
    use logisim_core::sim::Simulation;
    let xml = r##"<?xml version="1.0"?><project source="3.8.0" version="1.0"><lib desc="#Wiring" name="0"/><lib desc="#Memory" name="1"/><main name="main"/>
<circuit name="main"><a name="circuit" val="main"/><comp lib="0" loc="(100,100)" name="Clock"/></circuit></project>"##;
    let p = file::read(xml).unwrap();
    let c = &p.circuits[0];
    let mut sim = Simulation::new();
    sim.propagate(c);
    let snap = sim.snapshot();
    let loc = logisim_core::data::Location::create(100, 100, false);
    let before = snap.value_at(loc);
    for _ in 0..3 {
        sim.toggle_clocks(c);
        sim.propagate(c);
    }
    // ticking the original does not touch the snapshot
    assert_eq!(snap.value_at(loc), before);
    assert_ne!(sim.value_at(loc), before);
}
