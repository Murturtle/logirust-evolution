//! External `.circ` libraries: loading, saving and relative descriptors.
use logisim_core::circuit::Kind;
use std::path::Path;

fn dir() -> String {
    format!("{}/tests/golden/lib", env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn loads_library_circuits_and_round_trips() {
    let p = logisim_core::file::read_file(Path::new(&format!("{}/m0.circ", dir()))).unwrap();
    assert!(p.skipped.is_empty(), "{:?}", p.skipped);
    assert_eq!(p.libraries.len(), 1);
    assert_eq!(p.libraries[0].desc, "file#lib0.circ");
    // the library's circuits (leaf, mid) are kept apart from the project's own "leaf"
    assert_eq!(p.lib_circuits.len(), 2);
    assert!(p.lib_circuits.iter().all(|c| c.lib_key.is_some()));
    let main = p.circuits.iter().find(|c| c.name == "main").unwrap();
    let from_lib = main
        .components
        .iter()
        .filter(|c| matches!(&c.kind, Kind::Subcircuit(a) if a.lib.is_some()))
        .count();
    assert_eq!(from_lib, 2);
    // writing keeps the library reference and the instances' `lib` attribute
    let text = logisim_core::file::write(&p);
    assert!(
        text.contains("<lib desc=\"file#lib0.circ\" name=\"6\"/>"),
        "{text}"
    );
    let tmp = Path::new(&dir()).join("roundtrip_tmp.circ");
    std::fs::write(&tmp, &text).unwrap();
    let back = logisim_core::file::read_file(&tmp).unwrap();
    std::fs::remove_file(&tmp).unwrap();
    assert!(back.skipped.is_empty());
    assert_eq!(back.libraries, p.libraries);
    assert_eq!(back.circuits.len(), p.circuits.len());
    for (a, b) in back.circuits.iter().zip(&p.circuits) {
        assert_eq!(a.components, b.components);
        assert_eq!(a.wires.len(), b.wires.len());
    }
}

#[test]
fn relative_descriptors() {
    let rel = logisim_core::file::to_relative(Path::new("/a/b/c"), Path::new("/a/b/lib/x.circ"));
    assert_eq!(rel, "../lib/x.circ");
    let rel = logisim_core::file::to_relative(Path::new("/a/b"), Path::new("/a/b/x.circ"));
    assert_eq!(rel, "x.circ");
}

#[test]
fn a_missing_library_is_reported_and_kept_as_placeholder() {
    let xml = r#"<project source="5.1.0dev" version="1.0"><lib desc="file#nope.circ" name="6"/>
      <circuit name="main"><comp lib="6" loc="(100,100)" name="alu"/></circuit></project>"#;
    let tmp = Path::new(&dir()).join("missing_tmp.circ");
    std::fs::write(&tmp, xml).unwrap();
    let p = logisim_core::file::read_file(&tmp).unwrap();
    std::fs::remove_file(&tmp).unwrap();
    assert!(p.skipped.iter().any(|s| s.contains("nope.circ")));
    assert!(matches!(p.circuits[0].components[0].kind, Kind::Opaque(_)));
}
