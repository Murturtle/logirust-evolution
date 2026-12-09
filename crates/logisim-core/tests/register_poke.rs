//! `RegisterPoker`: setting the stored value of a Register shows on its output.
use logisim_core::circuit::Kind;
use logisim_core::data::Value;
use logisim_core::{file, sim::Simulation};

#[test]
fn poke_sets_output() {
    let xml = r##"<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<project source="3.8.0" version="1.0"><lib desc="#Memory" name="0"/><main name="main"/>
<circuit name="main"><a name="circuit" val="main"/>
<comp lib="0" loc="(200,200)" name="Register"/></circuit></project>"##;
    let p = file::read(xml).unwrap();
    let c = &p.circuits[0];
    let id = c
        .components
        .iter()
        .find(|k| matches!(k.kind, Kind::Register(_)))
        .unwrap()
        .id;
    let Kind::Register(a) = &c.component(id).unwrap().kind else {
        unreachable!()
    };
    let width = a.width;
    let mut sim = Simulation::new();
    sim.propagate(c);
    sim.poke_register(c, id, Value::create_known(width, 0xA5));
    sim.propagate(c);
    assert_eq!(
        sim.register_value(id),
        Some(Value::create_known(width, 0xA5))
    );
    let out = c.component(id).unwrap().ports()[logisim_core::std::register::OUT].loc;
    assert_eq!(sim.value_at(out), Value::create_known(width, 0xA5));
}
