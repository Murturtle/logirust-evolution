//! Canvas tool tips against the original Java (`tools/golden/GoldenTips.java`): every ported
//! factory in several attribute variants, splitter bit maps, subcircuit pins, overlapping parts.

use logisim_core::circuit::Kind;
use logisim_core::data::Location;
use logisim_core::file;
use logisim_core::tooltip;

#[test]
fn canvas_tool_tips_match_java() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/tips");
    let p = file::read(&std::fs::read_to_string(format!("{dir}/tips.circ")).unwrap()).unwrap();
    let all = p.all_circuits();
    let (mut total, mut wrong) = (0, Vec::new());
    for line in std::fs::read_to_string(format!("{dir}/tips.txt"))
        .unwrap()
        .lines()
    {
        let mut it = line.splitn(3, '|');
        let (name, at, want) = (it.next().unwrap(), it.next().unwrap(), it.next().unwrap());
        let c = all
            .iter()
            .find(|c| c.name == name)
            .unwrap_or_else(|| panic!("circuit {name}"));
        for comp in &c.components {
            assert!(
                !matches!(comp.kind, Kind::Opaque(_)),
                "{name}: {} is not ported",
                comp.name()
            );
        }
        let (x, y) = at.split_once(',').unwrap();
        let loc = Location::create(x.parse().unwrap(), y.parse().unwrap(), false);
        let got = c
            .tool_tip(loc)
            .map(|t| t.replace('\\', "\\\\").replace('\n', "\\n"))
            .unwrap_or_else(|| "null".to_string());
        total += 1;
        if got != want {
            let kinds: Vec<String> = c
                .components
                .iter()
                .map(|k| format!("{:?} {:?}", k.bounds(), k.kind))
                .collect();
            wrong.push(format!("{line}  (got {got})  {}", kinds.join(" ; ")));
        }
    }
    assert!(total > 10_000, "{total} lines");
    for w in wrong.iter().take(4000) {
        println!("{w}");
    }
    assert!(
        wrong.is_empty(),
        "{} of {total} tool tips differ",
        wrong.len()
    );
}

#[test]
fn snap_to_grid_like_canvas() {
    assert_eq!(tooltip::snap_to_grid(4), 0);
    assert_eq!(tooltip::snap_to_grid(5), 10);
    assert_eq!(tooltip::snap_to_grid(-5), -10);
    assert_eq!(tooltip::snap_to_grid(-4), 0);
}

/// PORT EXTENSION: Buffered RGB Video reuses RGB Video's tips, with a WE that says where the
/// writes go and a SWAP tip (no Java strings exist for these).
#[test]
fn buffered_video_tool_tips() {
    use logisim_core::circuit::Circuit;
    use logisim_core::std::video::VideoAttributes;
    let mut c = Circuit::new("main");
    let at = Location::create(400, 400, false);
    c.add_component(at, Kind::Video(VideoAttributes::new(true)));
    let tip = |dx: i32| c.tool_tip(Location::create(400 + dx, 400, false));
    assert_eq!(tip(0).as_deref(), Some("Reset"));
    assert_eq!(tip(10).as_deref(), Some("Clock"));
    assert_eq!(
        tip(20).as_deref(),
        Some("Write Enable (writes go to the draw buffer)")
    );
    assert_eq!(
        tip(30).as_deref(),
        Some("Draw buffer: writes go to this buffer (0-1)")
    );
    assert_eq!(
        tip(70).as_deref(),
        Some("Show buffer: this buffer is on screen (0-1)")
    );
    assert_eq!(tip(40).as_deref(), Some("X Coordinate"));
    assert_eq!(tip(50).as_deref(), Some("Y Coordinate"));
    assert_eq!(tip(60).as_deref(), Some("Data in 888 RGB (24 bit) format"));
    // the plain RGB Video keeps the Java WE text and has no end at (30, 0)
    let mut c = Circuit::new("main");
    c.add_component(at, Kind::Video(VideoAttributes::new(false)));
    assert_eq!(
        c.tool_tip(Location::create(420, 400, false)).as_deref(),
        Some("Write Enable")
    );
    assert_eq!(c.tool_tip(Location::create(430, 400, false)), None);
}
