//! A Power-On Reset in fast and native mode agrees with the accurate engine, before and after
//! its wall-clock timer runs out.

use logisim_core::circuit::{Circuit, Kind};
use logisim_core::data::Location;
use logisim_core::fastsim::FastSim;
use logisim_core::sim::Simulation;
use logisim_core::std::gates::NotAttributes;
use logisim_core::std::por::PorAttributes;

#[test]
fn power_on_reset_fires_in_fast_and_native_mode() {
    let at = Location::create(100, 100, true);
    let mut c = Circuit::new("main");
    let a = PorAttributes {
        duration: 1,
        ..PorAttributes::default()
    };
    let p = |x| Location::create(x, 100, true);
    for x in [220, 190] {
        c.add_component(p(x), Kind::Not(NotAttributes::default()));
    }
    c.add_component(at, Kind::Por(a));
    c.add_wire(at, p(160));
    let end = p(220);
    let lib = [&c];
    let mut accurate = Simulation::new();
    accurate.propagate_lib(&c, &lib);
    let value = |s: &Simulation| s.value_at(end);
    let high = value(&accurate);

    let mut engines = vec![FastSim::new(&c, &lib, &accurate).unwrap()];
    let mut native = FastSim::new(&c, &lib, &accurate).unwrap();
    // without a C compiler there is only the fast engine to check
    if native.enable_native().is_ok() {
        engines.push(native);
    }
    let read = |f: &mut FastSim, base: &Simulation| {
        f.propagate();
        let mut s = base.snapshot();
        f.store(&mut s);
        s.value_at(end)
    };
    for f in &mut engines {
        assert_eq!(read(f, &accurate), high);
    }
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let base = accurate.snapshot();
    accurate.propagate_lib(&c, &lib);
    let low = value(&accurate);
    assert_ne!(low, high);
    for f in &mut engines {
        assert_eq!(read(f, &base), low);
    }
}
