//! Component-by-component comparison of fast mode (`fastsim.rs`) with the accurate engine
//! (`sim.rs`). Each case is one small circuit (one component, one configuration). Every port is
//! wired to a root pin, a tunnel (`Net`) or a clock, so no wires are needed: ports sit on pins or
//! tunnels at their own locations. Both engines get the same deterministic input sequence, and
//! every settled value (ports, wires, register/flip-flop/counter/RAM/shift-register/random state)
//! is compared after every half tick.
//!
//! `cargo test --release -p logisim-core --test fastsim_components -- --nocapture`
//!
//! The test only reports; it does not fail on differences. Verdicts per case:
//! agree, DIFFERS (first half tick and values), UNSUPPORTED (reason from `FastSim::new`), PANIC.
//! A case that agrees but never changes an output is flagged INERT.

use logisim_core::circuit::{Circuit, Kind, PortType};
use logisim_core::data::{BitWidth, Value};
use logisim_core::fastsim::FastSim;
use logisim_core::file;
use logisim_core::sim::Simulation;
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};

const HEADER: &str = "<?xml version=\"1.0\"?>\n\
<project source=\"5.1.0dev\" version=\"1.0\">\n\
<lib desc=\"#Wiring\" name=\"0\"/>\n\
<lib desc=\"#Gates\" name=\"1\"/>\n\
<lib desc=\"#Memory\" name=\"2\"/>\n\
<lib desc=\"#Plexers\" name=\"3\"/>\n\
<lib desc=\"#I/O\" name=\"4\"/>\n\
<lib desc=\"#Arithmetic\" name=\"5\"/>\n\
<main name=\"main\"/>\n\
<circuit name=\"main\">\n";

/// How a component port is wired.
#[derive(Clone, Copy, Debug)]
enum Conn {
    /// Input (or in/out) port: input pin. Output port: output pin.
    Auto,
    /// Tunnel with this label (all tunnels of one label form one net).
    Net(&'static str),
    /// Output pin (reads the port's net).
    Out,
}

#[derive(Clone, Debug)]
struct Inst {
    lib: &'static str,
    name: &'static str,
    attrs: Vec<(&'static str, String)>,
    text: Option<String>,
    /// Port index overrides.
    conns: Vec<(usize, Conn)>,
    /// Every output port goes to this tunnel label.
    outs_net: Option<&'static str>,
    /// Every port goes to this tunnel label.
    all_net: Option<&'static str>,
    /// Port index of the clock input (`-1` = resolve from the RAM attributes).
    clk: Option<i32>,
}

impl Inst {
    fn new(lib: &'static str, name: &'static str) -> Inst {
        Inst {
            lib,
            name,
            attrs: Vec::new(),
            text: None,
            conns: Vec::new(),
            outs_net: None,
            all_net: None,
            clk: None,
        }
    }
    fn attr(mut self, k: &'static str, v: impl ToString) -> Inst {
        self.attrs.push((k, v.to_string()));
        self
    }
    fn conn(mut self, port: usize, c: Conn) -> Inst {
        self.conns.push((port, c));
        self
    }
    fn outs(mut self, net: &'static str) -> Inst {
        self.outs_net = Some(net);
        self
    }
    fn all(mut self, net: &'static str) -> Inst {
        self.all_net = Some(net);
        self
    }
    fn text(mut self, t: &str) -> Inst {
        self.text = Some(t.to_string());
        self
    }
    /// Clock input at port `idx` (`-1` = the RAM's clock port).
    fn clocked(mut self, idx: i32) -> Inst {
        self.clk = Some(idx);
        self
    }
}

struct Case {
    comp: &'static str,
    config: String,
    insts: Vec<Inst>,
}

fn comp_xml(i: &Inst, x: i32, y: i32) -> String {
    let mut s = format!(
        "<comp lib=\"{}\" loc=\"({x},{y})\" name=\"{}\">",
        i.lib, i.name
    );
    for (k, v) in &i.attrs {
        s += &format!("<a name=\"{k}\" val=\"{v}\"/>");
    }
    if let Some(t) = &i.text {
        s += &format!("<a name=\"contents\">{t}</a>");
    }
    s += "</comp>\n";
    s
}

fn pin_xml(x: i32, y: i32, output: bool, w: i32) -> String {
    let out = if output {
        "<a name=\"output\" val=\"true\"/>"
    } else {
        ""
    };
    format!(
        "<comp lib=\"0\" loc=\"({x},{y})\" name=\"Pin\"><a name=\"facing\" val=\"west\"/>{out}<a name=\"width\" val=\"{w}\"/></comp>\n"
    )
}

fn tunnel_xml(x: i32, y: i32, label: &str, w: i32) -> String {
    format!(
        "<comp lib=\"0\" loc=\"({x},{y})\" name=\"Tunnel\"><a name=\"label\" val=\"{label}\"/><a name=\"width\" val=\"{w}\"/></comp>\n"
    )
}

/// Port layout of one component, measured by parsing it alone at (1000,1000).
struct Probe {
    /// (dx, dy, is_output, width) per port, in the component's port order.
    ports: Vec<(i32, i32, bool, i32)>,
    /// RAM/ROM: clock port index (-1 = none).
    ram_clk: i32,
}

fn probe(i: &Inst) -> Probe {
    let xml = format!("{HEADER}{}</circuit></project>\n", comp_xml(i, 1000, 1000));
    let p = file::read(&xml).unwrap_or_else(|e| panic!("probe {}: {e}", i.name));
    let c = &p.circuits[0];
    let k = &c.components[0];
    let ports = c.comp_ports(k).to_vec();
    let widths = k.port_widths();
    let ram_clk = match &k.kind {
        Kind::Ram(a) => a.clk_index(0),
        _ => -1,
    };
    Probe {
        ports: ports
            .iter()
            .zip(widths.iter())
            .map(|(p, w)| {
                (
                    p.loc.x() - 1000,
                    p.loc.y() - 1000,
                    matches!(p.ty, PortType::Output),
                    w.width(),
                )
            })
            .collect(),
        ram_clk,
    }
}

/// Builds one circuit: each instance at its own place, every port on a pin or a tunnel.
fn build(insts: &[Inst]) -> String {
    let mut body = String::new();
    for (i, inst) in insts.iter().enumerate() {
        let pr = probe(inst);
        let (bx, by) = (300 + 500 * i as i32, 300);
        let ck = match inst.clk {
            Some(-1) => pr.ram_clk,
            Some(x) => x,
            None => -1,
        };
        body += &comp_xml(inst, bx, by);
        for (j, &(dx, dy, out, w)) in pr.ports.iter().enumerate() {
            let (x, y) = (bx + dx, by + dy);
            let explicit = inst.conns.iter().find(|(k, _)| *k == j).map(|(_, c)| *c);
            let conn = explicit.unwrap_or_else(|| {
                if ck >= 0 && j as i32 == ck {
                    Conn::Net("clk")
                } else if let Some(n) = inst.all_net {
                    Conn::Net(n)
                } else if out {
                    inst.outs_net.map_or(Conn::Auto, Conn::Net)
                } else {
                    Conn::Auto
                }
            });
            body += &match conn {
                Conn::Auto => pin_xml(x, y, out, w),
                Conn::Out => pin_xml(x, y, true, w),
                Conn::Net(n) => tunnel_xml(x, y, n, w),
            };
        }
    }
    format!("{HEADER}{body}</circuit></project>\n")
}

/// Every observable value of a state tree, as (description, value) lines.
/// (Copied from `fastsim_compare.rs`.)
fn observe(sim: &Simulation, c: &Circuit, lib: &[&Circuit], path: &str, out: &mut Vec<String>) {
    macro_rules! push {
        ($w:expr, $v:expr $(,)?) => {
            out.push(format!("{path}/{}={}", $w, $v))
        };
    }
    for k in &c.components {
        for (i, p) in c.comp_ports(k).iter().enumerate() {
            push!(
                format!("{}@{}#{}", k.name(), k.loc, i),
                sim.value_at(p.loc).to_string(),
            );
        }
        match &k.kind {
            Kind::Register(_) | Kind::Counter(_) | Kind::FlipFlop(..) => push!(
                format!("state {}@{}", k.name(), k.loc),
                format!("{:?}", sim.ff_value(k.id)),
            ),
            Kind::Ram(_) => {
                let digest = sim.ram_contents(k.id).map(|m| {
                    let mut h = 0xcbf29ce484222325u64;
                    for a in 0..=m.last_offset() {
                        let v = m.get(a);
                        if v != 0 {
                            h = (h ^ a as u64).wrapping_mul(0x100000001b3);
                            h = (h ^ v as u64).wrapping_mul(0x100000001b3);
                        }
                    }
                    h
                });
                push!(format!("ram {}", k.loc), format!("{digest:?}"));
            }
            Kind::Video(_) => {
                // image digest (screen and, for Buffered RGB Video, every buffer) and cursor state
                let d = sim.video_state(k.id).map(|v| {
                    let mut h = 0xcbf29ce484222325u64;
                    for img in std::iter::once(&v.img).chain(&v.buffers) {
                        for y in 0..img.height() {
                            for x in 0..img.width() {
                                h = (h ^ u64::from(img.get(x, y))).wrapping_mul(0x100000001b3);
                            }
                        }
                    }
                    format!(
                        "{}x{} {h:x} {:?} {},{},{}",
                        v.img.width(),
                        v.img.height(),
                        v.last_clock,
                        v.last_x,
                        v.last_y,
                        v.color
                    )
                });
                push!(format!("state video {}", k.loc), format!("{d:?}"));
            }
            Kind::Tty(_) => {
                let text = sim.tty_state(k.id).map(|t| {
                    let rows: Vec<String> = (0..t.nr_rows()).map(|r| t.row_string(r)).collect();
                    format!("{rows:?} cursor {},{}", t.cursor_row(), t.cursor_column())
                });
                push!(format!("tty {}", k.loc), format!("{text:?}"));
            }
            Kind::Pin(_) => push!(
                format!("pin {}", k.loc),
                format!("{:?}", sim.pin_state(k.id).map(|p| (p.found, p.intended))),
            ),
            Kind::Subcircuit(a) => {
                if let (Some(cc), Some(ch)) =
                    (lib.iter().find(|x| x.is_target_of(a)), sim.child(k.id))
                {
                    observe(ch, cc, lib, &format!("{path}/{}@{}", a.name, k.loc), out);
                }
            }
            _ => {}
        }
    }
    for w in &c.wires {
        push!(format!("wire {}", w.e0), sim.value_at(w.e0).to_string());
    }
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
}

/// Input value for one poke. Modes: 0 all zero, 1 all one, 2 random, 3 random with about 1/8
/// unknown, 4 alternating all-zero/all-one per step.
fn gen(mode: u32, step: usize, w: i32, rng: &mut Lcg) -> Value {
    let mask: i64 = if w >= 64 { -1 } else { (1i64 << w) - 1 };
    let random = (rng.next() as i64) ^ ((rng.next() as i64) << 31);
    match mode {
        0 => Value::create_known_width(w, 0),
        1 => Value::create_known_width(w, mask),
        2 => Value::create_known_width(w, random),
        3 if random & 7 == 0 => Value::create_unknown(BitWidth::create(w)),
        3 => Value::create_known_width(w, random),
        _ => Value::create_known_width(w, if step.is_multiple_of(2) { 0 } else { mask }),
    }
}

#[derive(Default)]
struct Res {
    steps: usize,
    /// Steps where the settled accurate observation changed from the previous half tick.
    moved: usize,
    /// Steps where the stored state (`state ...` lines: registers, counters, flip-flops,
    /// shift registers, random) changed. Sanity check that the clock reaches the state.
    state_moved: usize,
    osc_acc: usize,
    osc_fast: usize,
    /// (half tick, first differing lines)
    mismatch: Option<(usize, Vec<String>)>,
    unsupported: Option<String>,
}

/// One input mode: both engines run side by side for `steps` half ticks.
fn run(xml: &str, mode: u32, seed: u64, steps: usize, native: bool) -> Res {
    let project = file::read(xml).unwrap();
    let lib = project.all_circuits();
    let root = *lib
        .iter()
        .find(|c| c.name == project.main)
        .unwrap_or(&lib[0]);
    let mut out = Res::default();
    let mut a = Simulation::new();
    a.set_options(project.options);
    a.propagate_lib(root, &lib);
    if a.is_oscillating() {
        out.osc_acc = 1;
        return out;
    }
    let mut b = a.snapshot();
    let mut f = match FastSim::new(root, &lib, &b) {
        Ok(f) => f,
        Err(e) => {
            out.unsupported = Some(e.0);
            return out;
        }
    };
    if native {
        f.enable_native().unwrap_or_else(|e| panic!("{}", e.0));
    }
    let inputs: Vec<(u32, i32)> = root
        .components
        .iter()
        .filter_map(|k| match &k.kind {
            Kind::Pin(p) if !p.output => Some((k.id, p.width.width())),
            _ => None,
        })
        .collect();
    let mut rng = Lcg(seed);
    let mut prev: Option<Vec<String>> = None;
    let mut prev_state: Option<Vec<String>> = None;
    for step in 0..steps {
        // mode 5: no pokes at all, so every input pin keeps its floating default
        if mode != 5 {
            // Only the first poke of a half tick takes the UI path (store, poke the `Simulation`,
            // load). A second UI poke before the next propagate loses the first one; see
            // `ui_double_poke_probe` below.
            let mut first = true;
            for &(id, w) in &inputs {
                if step != 0 && rng.next().is_multiple_of(2) {
                    continue;
                }
                let v = gen(mode, step, w, &mut rng);
                a.poke_pin(root, id, v);
                if first && step % 3 == 0 {
                    // the UI path: write the state back, poke the `Simulation`, re-import
                    f.store(&mut b);
                    b.poke_pin(root, id, v);
                    f.load(&b);
                } else {
                    f.poke_pin(id, v);
                }
                first = false;
            }
        }
        a.toggle_clocks_lib(root, &lib);
        a.propagate_lib(root, &lib);
        f.toggle_clocks();
        f.propagate();
        out.steps = step + 1;
        if a.is_oscillating() {
            out.osc_acc += 1;
        }
        if f.is_oscillating() {
            out.osc_fast += 1;
        }
        if a.is_oscillating() || f.is_oscillating() {
            // the two engines stop a loop at different points: resynchronize
            f.store(&mut b);
            b = a.snapshot();
            if a.is_oscillating() {
                return out;
            }
            f = FastSim::new(root, &lib, &b).unwrap();
            if native {
                f.enable_native().unwrap_or_else(|e| panic!("{}", e.0));
            }
            continue;
        }
        f.store(&mut b);
        let (mut va, mut vb) = (Vec::new(), Vec::new());
        observe(&a, root, &lib, "", &mut va);
        observe(&b, root, &lib, "", &mut vb);
        if va != vb {
            let diff: Vec<String> = va
                .iter()
                .zip(&vb)
                .filter(|(x, y)| x != y)
                .take(6)
                .map(|(x, y)| format!("accurate {x} | fast {y}"))
                .collect();
            out.mismatch = Some((step + 1, diff));
            return out;
        }
        let state: Vec<String> = va
            .iter()
            .filter(|l| l.contains("/state "))
            .cloned()
            .collect();
        if let Some(p) = &prev_state {
            if *p != state {
                out.state_moved += 1;
            }
        }
        prev_state = Some(state);
        if let Some(p) = &prev {
            if *p != va {
                out.moved += 1;
            }
        }
        prev = Some(va);
    }
    out
}

fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    })
}

/// The component cases. Each is one circuit; widths 1, 8 and 64 where the component has a width.
fn cases() -> Vec<Case> {
    let mut v: Vec<Case> = Vec::new();
    let mut add = |comp: &'static str, config: String, insts: Vec<Inst>| {
        v.push(Case {
            comp,
            config,
            insts,
        })
    };

    // Gates: multi-input AND/OR/XOR/NAND/NOR/XNOR, NOT, buffers, controlled buffers and inverter.
    for name in [
        "AND Gate",
        "OR Gate",
        "XOR Gate",
        "NAND Gate",
        "NOR Gate",
        "XNOR Gate",
    ] {
        for n in [2, 3, 5] {
            for w in [1, 8, 64] {
                add(
                    name,
                    format!("inputs={n} width={w}"),
                    vec![Inst::new("1", name).attr("inputs", n).attr("width", w)],
                );
            }
        }
    }
    for w in [1, 8, 64] {
        add(
            "NOT Gate",
            format!("width={w}"),
            vec![Inst::new("1", "NOT Gate").attr("width", w)],
        );
        add(
            "Buffer",
            format!("width={w}"),
            vec![Inst::new("1", "Buffer").attr("width", w)],
        );
    }
    for out in ["0Z", "Z1"] {
        add(
            "Buffer",
            format!("width=8 out={out}"),
            vec![Inst::new("1", "Buffer").attr("width", 8).attr("out", out)],
        );
    }
    for w in [1, 8] {
        add(
            "Controlled Buffer",
            format!("width={w}"),
            vec![Inst::new("1", "Controlled Buffer").attr("width", w)],
        );
        add(
            "Controlled Inverter",
            format!("width={w}"),
            vec![Inst::new("1", "Controlled Inverter").attr("width", w)],
        );
    }

    // Shared tri-state bus: two controlled buffers drive tunnel "bus", a pull resistor on it.
    for w in [1, 8] {
        for (pull, out) in [
            (Some("1"), "Output01"),
            (Some("1"), "0Z"),
            (Some("X"), "0Z"),
            (Some("0"), "0Z"),
            (None, "0Z"),
        ] {
            let mut insts = vec![
                Inst::new("1", "Controlled Buffer")
                    .attr("width", w)
                    .attr("out", if out == "Output01" { "01" } else { out })
                    .outs("bus"),
                Inst::new("1", "Controlled Buffer")
                    .attr("width", w)
                    .attr("out", if out == "Output01" { "01" } else { out })
                    .outs("bus"),
                Inst::new("0", "Tunnel")
                    .attr("label", "bus")
                    .attr("width", w)
                    .conn(0, Conn::Out),
            ];
            if let Some(p) = pull {
                insts.push(Inst::new("0", "Pull Resistor").attr("pull", p).all("bus"));
            }
            add(
                "Controlled Buffer (shared bus)",
                format!("width={w} pull={} out={out}", pull.unwrap_or("none")),
                insts,
            );
        }
    }

    // Multiplexer, demultiplexer, decoder, priority encoder, bit selector.
    for s in [1, 2, 3] {
        for w in [1, 8, 64] {
            for en in [true, false] {
                add(
                    "Multiplexer",
                    format!("select={s} width={w} enable={en}"),
                    vec![Inst::new("3", "Multiplexer")
                        .attr("select", s)
                        .attr("width", w)
                        .attr("enable", en)],
                );
                add(
                    "Demultiplexer",
                    format!("select={s} width={w} enable={en}"),
                    vec![Inst::new("3", "Demultiplexer")
                        .attr("select", s)
                        .attr("width", w)
                        .attr("enable", en)],
                );
            }
        }
        for en in [true, false] {
            add(
                "Decoder",
                format!("select={s} enable={en}"),
                vec![Inst::new("3", "Decoder")
                    .attr("select", s)
                    .attr("enable", en)],
            );
        }
        add(
            "Priority Encoder",
            format!("select={s}"),
            vec![Inst::new("3", "Priority Encoder").attr("select", s)],
        );
        add(
            "Priority Encoder",
            format!("select={s} disabled=Z"),
            vec![Inst::new("3", "Priority Encoder")
                .attr("select", s)
                .attr("disabled", "Z")],
        );
    }
    for (w, g) in [(8, 1), (8, 2), (16, 4), (64, 8)] {
        add(
            "BitSelector",
            format!("width={w} group={g}"),
            vec![Inst::new("3", "BitSelector")
                .attr("width", w)
                .attr("group", g)],
        );
    }

    // Arithmetic: adder, subtractor, multiplier, divider, negator, comparator, shifter, bit adder.
    for name in ["Adder", "Subtractor", "Multiplier", "Divider", "Negator"] {
        for w in [1, 8, 64] {
            add(
                name,
                format!("width={w}"),
                vec![Inst::new("5", name).attr("width", w)],
            );
        }
    }
    for mode in ["twosComplement", "unsigned", "signedUnsigned"] {
        for w in [1, 8] {
            add(
                "Comparator",
                format!("width={w} mode={mode}"),
                vec![Inst::new("5", "Comparator")
                    .attr("width", w)
                    .attr("mode", mode)],
            );
        }
    }
    for sh in ["ll", "lr", "ar", "rl", "rr"] {
        add(
            "Shifter",
            format!("width=8 shift={sh}"),
            vec![Inst::new("5", "Shifter").attr("width", 8).attr("shift", sh)],
        );
    }
    // widths that are not a power of two (shift counts up to twice the width) and 1, 64 bits
    for w in [1, 5, 64] {
        for sh in ["ll", "lr", "ar", "rl", "rr"] {
            add(
                "Shifter",
                format!("width={w} shift={sh}"),
                vec![Inst::new("5", "Shifter").attr("width", w).attr("shift", sh)],
            );
        }
    }
    for (w, n) in [(1, 2), (8, 3), (8, 5)] {
        add(
            "BitAdder",
            format!("width={w} inputs={n}"),
            vec![Inst::new("5", "BitAdder")
                .attr("width", w)
                .attr("inputs", n)],
        );
    }

    // Bit extender, splitter, tunnel pair, constant, clock.
    for (i, o, t) in [
        (4, 12, "sign"),
        (4, 12, "zero"),
        (8, 64, "one"),
        (1, 8, "input"),
    ] {
        add(
            "Bit Extender",
            format!("in={i} out={o} type={t}"),
            vec![Inst::new("0", "Bit Extender")
                .attr("in_width", i)
                .attr("out_width", o)
                .attr("type", t)],
        );
    }
    for (inc, fan) in [(8, 4), (8, 8), (6, 3)] {
        add(
            "Splitter",
            format!("incoming={inc} fanout={fan}"),
            vec![Inst::new("0", "Splitter")
                .attr("incoming", inc)
                .attr("fanout", fan)],
        );
    }
    for w in [1, 8, 64] {
        add(
            "Tunnel",
            format!("width={w}"),
            vec![
                Inst::new("0", "Tunnel").attr("label", "x").attr("width", w),
                Inst::new("0", "Tunnel")
                    .attr("label", "x")
                    .attr("width", w)
                    .conn(0, Conn::Out),
            ],
        );
    }
    for (w, val) in [
        (1, "0x1"),
        (1, "0x0"),
        (8, "0xa5"),
        (8, "0xff"),
        (64, "0xdeadbeef"),
    ] {
        add(
            "Constant",
            format!("width={w} value={val}"),
            vec![Inst::new("0", "Constant")
                .attr("width", w)
                .attr("value", val)],
        );
    }
    add("Clock", "alone".to_string(), vec![Inst::new("0", "Clock")]);

    // Flip-flops (D, T, J-K, S-R): both clock edges, both clock sources. Clock input index:
    // D and T = 1, J-K and S-R = 2 (non-classic layout, `memory::ports`).
    let ffs: [(&'static str, i32, &[&str]); 4] = [
        ("D Flip-Flop", 1, &["rising", "falling", "high", "low"]),
        ("T Flip-Flop", 1, &["rising", "falling"]),
        ("J-K Flip-Flop", 2, &["rising", "falling"]),
        ("S-R Flip-Flop", 2, &["rising", "falling", "high", "low"]),
    ];
    for (name, ck, trigs) in ffs {
        for t in trigs {
            for clocked in [true, false] {
                let mut insts = vec![Inst::new("2", name).attr("trigger", t)];
                if clocked {
                    insts[0] = insts[0].clone().clocked(ck);
                    insts.push(Inst::new("0", "Clock").all("clk"));
                }
                add(
                    name,
                    format!(
                        "trigger={t} clock={}",
                        if clocked { "Clock" } else { "pin" }
                    ),
                    insts,
                );
            }
        }
    }

    // Register, counter, shift register, random: clock index from the layouts (`register.rs`,
    // `counter.rs`, `shiftreg.rs`, `random.rs`): Register CK=2, Counter CK=2, Shift CK=2, Random CK=1.
    for w in [1, 8, 64] {
        for t in ["rising", "falling", "high", "low"] {
            for clocked in [true, false] {
                let mut insts = vec![Inst::new("2", "Register")
                    .attr("width", w)
                    .attr("trigger", t)];
                if clocked {
                    insts[0] = insts[0].clone().clocked(2);
                    insts.push(Inst::new("0", "Clock").all("clk"));
                }
                add(
                    "Register",
                    format!(
                        "width={w} trigger={t} clock={}",
                        if clocked { "Clock" } else { "pin" }
                    ),
                    insts,
                );
            }
        }
    }
    for w in [4, 8, 64] {
        for t in ["rising", "falling"] {
            for clocked in [true, false] {
                let mut insts = vec![Inst::new("2", "Counter")
                    .attr("width", w)
                    .attr("trigger", t)];
                if clocked {
                    insts[0] = insts[0].clone().clocked(2);
                    insts.push(Inst::new("0", "Clock").all("clk"));
                }
                add(
                    "Counter",
                    format!(
                        "width={w} trigger={t} clock={}",
                        if clocked { "Clock" } else { "pin" }
                    ),
                    insts,
                );
            }
        }
    }
    for t in ["rising", "falling"] {
        for clocked in [true, false] {
            let mut insts = vec![Inst::new("2", "Shift Register")
                .attr("width", 8)
                .attr("length", 4)
                .attr("trigger", t)];
            if clocked {
                insts[0] = insts[0].clone().clocked(2);
                insts.push(Inst::new("0", "Clock").all("clk"));
            }
            add(
                "Shift Register",
                format!(
                    "width=8 length=4 trigger={t} clock={}",
                    if clocked { "Clock" } else { "pin" }
                ),
                insts,
            );
        }
    }
    for w in [1, 8, 64] {
        for t in ["rising", "falling"] {
            for clocked in [true, false] {
                let mut insts = vec![Inst::new("2", "Random").attr("width", w).attr("trigger", t)];
                if clocked {
                    insts[0] = insts[0].clone().clocked(1);
                    insts.push(Inst::new("0", "Clock").all("clk"));
                }
                add(
                    "Random",
                    format!(
                        "width={w} trigger={t} clock={}",
                        if clocked { "Clock" } else { "pin" }
                    ),
                    insts,
                );
            }
        }
    }

    // RAM (asynchronous and synchronous, clock port from the RAM layout) and ROM.
    add(
        "RAM",
        "addrWidth=2 dataWidth=8 asynchronous".to_string(),
        vec![Inst::new("2", "RAM")
            .attr("addrWidth", 2)
            .attr("dataWidth", 8)],
    );
    for t in ["rising", "falling"] {
        add(
            "RAM",
            format!("addrWidth=2 dataWidth=8 trigger={t} clock=Clock"),
            vec![
                Inst::new("2", "RAM")
                    .attr("addrWidth", 2)
                    .attr("dataWidth", 8)
                    .attr("trigger", t)
                    .clocked(-1),
                Inst::new("0", "Clock").all("clk"),
            ],
        );
    }
    add(
        "RAM",
        "addrWidth=2 dataWidth=1 bidir".to_string(),
        vec![Inst::new("2", "RAM")
            .attr("addrWidth", 2)
            .attr("dataWidth", 1)
            .attr("databus", "bidir")],
    );
    add(
        "ROM",
        "addrWidth=3 dataWidth=8 with contents".to_string(),
        vec![Inst::new("2", "ROM")
            .attr("addrWidth", 3)
            .attr("dataWidth", 8)
            .text("addr/data: 3 8\n01 02 03 04 05 06 07 08\n")],
    );
    add(
        "ROM",
        "addrWidth=3 dataWidth=1".to_string(),
        vec![Inst::new("2", "ROM")
            .attr("addrWidth", 3)
            .attr("dataWidth", 1)],
    );
    // RGB Video / Buffered RGB Video (port extension): every colour model, both reset modes,
    // small sizes so random X/Y land inside (and outside: width 5 needs 3 X bits).
    for name in ["RGB Video", "Buffered RGB Video"] {
        for color in logisim_core::std::video::ColorModel::ALL {
            for reset in ["Asynchronous", "Synchronous"] {
                add(
                    name,
                    format!("color={} reset={reset}", color.name()),
                    vec![
                        Inst::new("4", name)
                            .attr("color", color.name())
                            .attr("reset", reset)
                            .attr("width", 5)
                            .attr("height", 4)
                            .clocked(1),
                        Inst::new("0", "Clock").all("clk"),
                    ],
                );
            }
        }
        add(
            name,
            "128x128 cursor=No Cursor unclocked".to_string(),
            vec![Inst::new("4", name).attr("cursor", "No Cursor")],
        );
    }
    v
}

fn panic_text(e: Box<dyn std::any::Any + Send>) -> String {
    e.downcast_ref::<String>()
        .cloned()
        .or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()))
        .unwrap_or_default()
}

#[test]
fn fastsim_components() {
    components(false);
}

/// Native compiled mode on the same cases: it must agree wherever fast mode agrees.
#[test]
fn fastsim_components_native() {
    {
        let c = Circuit::new("main");
        let lib = [&c];
        let mut sim = Simulation::new();
        sim.propagate_lib(&c, &lib);
        if let Err(e) = FastSim::new(&c, &lib, &sim).unwrap().enable_native() {
            eprintln!("skipping native mode: {}", e.0);
            return;
        }
    }
    let fast = components(false);
    let native = components(true);
    // Random may seed itself from the clock (seed 0), so its runs are not repeatable
    let bad: Vec<String> = fast
        .iter()
        .zip(&native)
        .filter(|(f, n)| f.1 != n.1 && !f.0.starts_with("Random |"))
        .map(|(f, n)| format!("{} | fast: {} | native: {}", f.0, f.2, n.2))
        .collect();
    println!(
        "native: {} cases, {} differ from fast mode",
        native.len(),
        bad.len()
    );
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Runs every case; per case (name and config, verdict kind, verdict).
fn components(native: bool) -> Vec<(String, usize, String)> {
    let steps = if cfg!(debug_assertions) { 60 } else { 150 };
    // per component: [agree, differ, unsupported, panic]
    let mut summary: BTreeMap<&'static str, [usize; 4]> = BTreeMap::new();
    let mut lines = Vec::new();
    let mut res = Vec::new();
    for case in cases() {
        let xml = build(&case.insts);
        let base = fnv(case.comp) ^ fnv(&case.config).rotate_left(17);
        let mut kind = 0usize;
        let mut verdict = String::new();
        let (mut moved, mut state_moved, mut osc, mut total) = (0usize, 0usize, 0usize, 0usize);
        // mode 0..5 = zeros, ones, random, random with X, alternating, floating (no pokes)
        for mode in 0..6u32 {
            let seed = base ^ u64::from(mode).wrapping_mul(0x9e37_79b9_7f4a_7c15);
            match catch_unwind(AssertUnwindSafe(|| run(&xml, mode, seed, steps, native))) {
                Err(e) => {
                    kind = 3;
                    verdict = format!("PANIC (input mode {mode}): {}", panic_text(e));
                    break;
                }
                Ok(r) => {
                    if let Some(u) = r.unsupported {
                        kind = 2;
                        verdict = format!("UNSUPPORTED ({u})");
                        break;
                    }
                    if let Some((s, d)) = r.mismatch {
                        kind = 1;
                        verdict = format!(
                            "DIFFERS at half tick {s} (input mode {mode}): {}",
                            d.join("; ")
                        );
                        break;
                    }
                    moved += r.moved;
                    state_moved += r.state_moved;
                    osc += r.osc_acc + r.osc_fast;
                    total += r.steps;
                }
            }
        }
        if kind == 0 {
            let inert = if moved == 0 {
                " INERT: no output ever changed"
            } else {
                ""
            };
            let oscs = if osc > 0 {
                format!(", oscillating half ticks {osc}")
            } else {
                String::new()
            };
            let st = if state_moved > 0 {
                format!(", state changes {state_moved}")
            } else {
                String::new()
            };
            verdict =
                format!("agree ({total} half ticks, {moved} output changes{st}{oscs}){inert}");
        }
        summary.entry(case.comp).or_insert([0; 4])[kind] += 1;
        lines.push(format!("{} | {} | {}", case.comp, case.config, verdict));
        res.push((format!("{} | {}", case.comp, case.config), kind, verdict));
    }
    if !native {
        for l in &lines {
            println!("{l}");
        }
        println!("\ncomponent | agree | differs | unsupported | panic");
        for (c, n) in &summary {
            println!("{c} | {} | {} | {} | {}", n[0], n[1], n[2], n[3]);
        }
    }
    res
}

/// Probe: two inputs of an AND gate poked before one propagate. Variant `ui2` pokes both through
/// the UI path (store, poke `Simulation`, load); `ui1` pokes the first through the UI path and the
/// second with `FastSim::poke_pin`; `fast` uses `FastSim::poke_pin` for both. Prints the
/// differing settled lines for each variant.
#[test]
fn ui_double_poke_probe() {
    let xml = build(&[Inst::new("1", "AND Gate")
        .attr("inputs", 2)
        .attr("width", 1)]);
    for variant in ["fast", "ui1", "ui2"] {
        let project = file::read(&xml).unwrap();
        let lib = project.all_circuits();
        let root = *lib
            .iter()
            .find(|c| c.name == project.main)
            .unwrap_or(&lib[0]);
        let mut a = Simulation::new();
        a.set_options(project.options);
        a.propagate_lib(root, &lib);
        let mut b = a.snapshot();
        let mut f = FastSim::new(root, &lib, &b).unwrap_or_else(|e| panic!("{}", e.0));
        let ins: Vec<u32> = root
            .components
            .iter()
            .filter_map(|k| match &k.kind {
                Kind::Pin(p) if !p.output => Some(k.id),
                _ => None,
            })
            .collect();
        let one = Value::create_known_width(1, 1);
        for (n, &id) in ins.iter().enumerate() {
            a.poke_pin(root, id, one);
            let ui = match variant {
                "fast" => false,
                "ui1" => n == 0,
                _ => true,
            };
            if ui {
                f.store(&mut b);
                b.poke_pin(root, id, one);
                f.load(&b);
            } else {
                f.poke_pin(id, one);
            }
        }
        a.propagate_lib(root, &lib);
        f.propagate();
        f.store(&mut b);
        let (mut va, mut vb) = (Vec::new(), Vec::new());
        observe(&a, root, &lib, "", &mut va);
        observe(&b, root, &lib, "", &mut vb);
        let diff: Vec<String> = va
            .iter()
            .zip(&vb)
            .filter(|(x, y)| x != y)
            .take(3)
            .map(|(x, y)| format!("accurate {x} | fast {y}"))
            .collect();
        println!(
            "ui_double_poke_probe variant={variant}: {}",
            if diff.is_empty() {
                "agree".to_string()
            } else {
                diff.join("; ")
            }
        );
    }
}
