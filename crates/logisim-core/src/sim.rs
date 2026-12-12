//! Port of the propagation engine: `circuit.Propagator` (timed event queue),
//! `circuit.CircuitState` (values, dirty points/components, per-component data) and the
//! bus/connection part of `circuit.CircuitWires` (`ValuedBus`, `BusConnection`, `State`).
//!
//! Scope: a single root circuit; wires + gates/NOT/Pin. Threads (splitters), tunnels and pull
//! resistors are structurally absent for now (every bus has no dependent buses). Where Java
//! iterates hash sets in identity order, this port iterates by component id; results that
//! depend on that order are non-deterministic in Java as well.

use crate::circuit::{Circuit, Component, Kind, PortType};
use crate::data::{BitWidth, Location, Value};
use crate::std::gates;
use crate::std::memory;
use crate::std::plexers;
use crate::std::register;
use crate::std::wiring;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;

fn nil_eq(a: Option<Value>, b: Option<Value>) -> bool {
    Value::equal(a, b)
}

/// `Options.ATTR_SIM_LIMIT` default.
pub const SIM_LIMIT: i32 = 1000;

/// The project options that influence the simulation (`file.Options`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SimOptions {
    /// `simlimit`
    pub sim_limit: i32,
    /// `gateUndefined == error`
    pub gate_undefined_error: bool,
    /// `simrand` (kept for saving; the random-noise option is not simulated)
    pub sim_rand: i32,
}

impl Default for SimOptions {
    fn default() -> Self {
        SimOptions {
            sim_limit: SIM_LIMIT,
            gate_undefined_error: false,
            sim_rand: 0,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Event {
    /// The `CircuitState` the event belongs to (`SimulatorEvent.state`).
    state: u32,
    time: i32,
    loc: Location,
    cause: u32,
    val: Value,
}

/// The propagation queue. `QNode.compareTo` orders by time, then serial number; serial numbers
/// only grow, so one FIFO list per time gives the same order without comparing events.
#[derive(Clone, Debug, Default)]
pub(crate) struct EventQueue {
    /// Sorted by time.
    pub(crate) buckets: VecDeque<(i32, Vec<Event>)>,
    pub(crate) spare: Vec<Vec<Event>>,
}

impl EventQueue {
    fn push(&mut self, ev: Event) {
        let mut at = self.buckets.len();
        while at > 0 && self.buckets[at - 1].0 > ev.time {
            at -= 1;
        }
        if at > 0 && self.buckets[at - 1].0 == ev.time {
            self.buckets[at - 1].1.push(ev);
        } else {
            let mut list = self.spare.pop().unwrap_or_default();
            let time = ev.time;
            list.push(ev);
            self.buckets.insert(at, (time, list));
        }
    }

    fn is_empty(&self) -> bool {
        self.buckets.is_empty()
    }

    fn clear(&mut self) {
        self.buckets.clear();
    }
}

/// `CircuitWires.BusConnection`
#[derive(Clone, Debug)]
pub(crate) struct BusConn {
    pub(crate) comp: u32,
    pub(crate) loc: Location,
    pub(crate) is_sink: bool,
    pub(crate) is_bidirectional: bool,
    pub(crate) driven: Option<Value>,
}

/// `CircuitWires.ValuedThread` (a `WireThread`: the bits connected through splitters).
#[derive(Clone, Debug)]
pub(crate) struct Thread {
    /// (bus, bit position within that bus) steps.
    pub(crate) steps: Vec<(usize, i32)>,
    pub(crate) pull_up: bool,
    pub(crate) pull_down: bool,
    pub(crate) pull_error: bool,
    /// Cached `threadVal`.
    pub(crate) value: Option<Value>,
}

/// `CircuitWires.ValuedBus`
#[derive(Clone, Debug)]
pub(crate) struct Bus {
    /// -1 when the bundle has no width or is invalid.
    pub(crate) width: i32,
    pub(crate) valid: bool,
    /// `WireBundle.isBus()` (see the QUIRK in the builder).
    pub(crate) is_bus: bool,
    pub(crate) conns: Vec<BusConn>,
    /// First connection per (component, location), kept for buses too long to scan.
    pub(crate) conn_index: crate::fxmap::FastMap<(u32, Location), u32>,
    /// Indexes of the connections that have a driven value, in connection order.
    pub(crate) driving: Vec<u32>,
    /// Indexes of the sink or bidirectional connections, in connection order.
    pub(crate) listeners: Vec<u32>,
    pub(crate) local_driven: Option<Value>,
    pub(crate) bus_val: Option<Value>,
    pub(crate) dirty: bool,
    /// `WireBundle.pullValue` (starts unknown; each pull resistor combines in its value).
    pub(crate) pull: Value,
    /// Thread id of each bit when any thread spans several buses (`threads` is null otherwise).
    pub(crate) threads: Option<Vec<usize>>,
    /// Other buses sharing a thread with this one (`dependentBuses`).
    pub(crate) dependents: Vec<usize>,
}

/// `CircuitWires.State`. `order[slot]` is the bus in array slot `slot` (Java's `buses[]`);
/// `slot_of[bus]` is Java's `vb.idx`. The first `num_dirty` slots hold the dirty buses.
#[derive(Clone, Debug)]
pub(crate) struct WireState {
    pub(crate) version: u64,
    /// [`ends_fingerprint`] of the circuit this state was built for.
    pub(crate) ends: u64,
    pub(crate) buses: Vec<Bus>,
    pub(crate) threads: Vec<Thread>,
    pub(crate) order: Vec<usize>,
    pub(crate) slot_of: Vec<usize>,
    pub(crate) bus_at: crate::fxmap::FastMap<Location, usize>,
    pub(crate) num_dirty: usize,
}

/// Everything whose change makes Java build a new `CircuitWires.State`: every component with its
/// ends (location, width, type), every wire, tunnel labels, pull types and splitter bit maps.
fn ends_fingerprint(c: &Circuit) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mut mix = |v: u64| {
        h = (h ^ v).wrapping_mul(0x100_0000_01b3);
    };
    for comp in &c.components {
        mix(u64::from(comp.id));
        for (p, w) in c.comp_ports(comp).iter().zip(comp.port_widths()) {
            mix(p.loc.x() as u32 as u64 | (u64::from(p.loc.y() as u32) << 32));
            mix(w.width() as u32 as u64 | ((p.ty as u64) << 32));
        }
        match &comp.kind {
            Kind::Tunnel(a) => {
                for b in a.label.bytes() {
                    mix(u64::from(b));
                }
            }
            // Java rebuilds the state when a splitter's bit mapping changes (checked against the
            // jar: a remap with unchanged ends gets a new `State`; a Constant's value does not).
            Kind::Pull(_) | Kind::Splitter(_) => {
                for b in format!("{:?}", comp.kind).bytes() {
                    mix(u64::from(b));
                }
            }
            _ => {}
        }
        mix(u64::MAX);
    }
    for w in &c.wires {
        mix(w.e0.x() as u32 as u64 | (u64::from(w.e0.y() as u32) << 32));
        mix(w.e1.x() as u32 as u64 | (u64::from(w.e1.y() as u32) << 32));
    }
    h
}

fn find(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x];
    }
    x
}

impl WireState {
    /// `new State(connectivity, prev)`: builds buses from the circuit and carries over the
    /// driven values of non-sink connections from `prev`.
    fn new(c: &Circuit, prev: Option<&WireState>) -> WireState {
        let ends = ends_fingerprint(c);
        if let Some(prev) = prev.filter(|p| p.ends == ends) {
            // Java builds a new `State` only after `voidConnectivity` (a component or wire
            // added or removed, an end replaced by a different one, a tunnel label or pull
            // type changed). Other edits (e.g. an attribute that leaves every end as it was)
            // keep the state with its values, pins' driven values included.
            let mut w = prev.clone();
            w.version = c.version();
            return w;
        }
        let mut index: HashMap<Location, usize> = HashMap::new();
        let mut points: Vec<Location> = Vec::new();
        let mut parent: Vec<usize> = Vec::new();
        let mut idx_of = |l: Location, points: &mut Vec<Location>, parent: &mut Vec<usize>| {
            *index.entry(l).or_insert_with(|| {
                points.push(l);
                parent.push(parent.len());
                parent.len() - 1
            })
        };
        let is_splitter = |k: &Component| matches!(k.kind, Kind::Splitter(_));
        // connectComponents: a bundle at every component end; connectWires: join wire ends.
        for comp in &c.components {
            // Tunnels live in their own set (`tunnels`), not in `components`.
            if matches!(comp.kind, Kind::Tunnel(_)) {
                continue;
            }
            for p in comp.ports() {
                // `connectComponents` skips INPUT_ONLY ends: an input no wire touches has no
                // bundle, so its value reads as NIL (gray) rather than unknown (blue).
                // Splitter ends always get a bundle.
                if p.ty != PortType::Input || is_splitter(comp) {
                    idx_of(p.loc, &mut points, &mut parent);
                }
            }
        }
        for w in &c.wires {
            let a = idx_of(w.e0, &mut points, &mut parent);
            let b = idx_of(w.e1, &mut points, &mut parent);
            let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
            parent[ra] = rb;
        }
        // connectTunnels: tunnels with the same (trimmed, non-empty) label share one bundle.
        let mut tunnel_sets: Vec<(String, Vec<Location>)> = Vec::new();
        for comp in &c.components {
            if let Kind::Tunnel(a) = &comp.kind {
                let label = crate::java::trim(&a.label);
                if !label.is_empty() {
                    match tunnel_sets.iter_mut().find(|(l, _)| l == label) {
                        Some((_, v)) => v.push(comp.loc),
                        None => tunnel_sets.push((label.to_string(), vec![comp.loc])),
                    }
                }
            }
        }
        for (_, set) in &tunnel_sets {
            let first = idx_of(set[0], &mut points, &mut parent);
            for loc in &set[1..] {
                let other = idx_of(*loc, &mut points, &mut parent);
                let (ra, rb) = (find(&mut parent, first), find(&mut parent, other));
                parent[ra] = rb;
            }
        }
        let mut group_of_root: HashMap<usize, usize> = HashMap::new();
        let mut groups: Vec<Vec<Location>> = Vec::new();
        for (i, p) in points.iter().enumerate() {
            let r = find(&mut parent, i);
            let g = *group_of_root.entry(r).or_insert_with(|| {
                groups.push(Vec::new());
                groups.len() - 1
            });
            groups[g].push(*p);
        }
        let ports: Vec<(&Component, Vec<crate::circuit::PortInfo>, Vec<BitWidth>)> = c
            .components
            .iter()
            .map(|k| (k, k.ports(), k.port_widths()))
            .collect();
        // Splitters are not bus connections (`componentsAtLocations` skips them) but their end
        // widths constrain the bundle width.
        let mut ends_at: HashMap<Location, Vec<(usize, usize)>> = HashMap::new();
        let mut splitter_widths: HashMap<Location, Vec<BitWidth>> = HashMap::new();
        for (ci, (comp, ps, ws)) in ports.iter().enumerate() {
            // Tunnels count here (`CircuitPoints` holds every component): their width constrains the
            // bundle and their INOUT end is a (bidirectional) connection.
            for (pi, p) in ps.iter().enumerate() {
                if is_splitter(comp) {
                    splitter_widths.entry(p.loc).or_default().push(ws[pi]);
                } else {
                    ends_at.entry(p.loc).or_default().push((ci, pi));
                }
            }
        }
        let mut buses = Vec::new();
        let mut bus_at = crate::fxmap::FastMap::default();
        for locs in groups {
            let mut conns = Vec::new();
            let mut width: Option<BitWidth> = None;
            let mut valid = true;
            let mut is_bus = false;
            let mut kept = Vec::new();
            // WireBundle.setWidth. QUIRK (kept): `isBus_` is only set by a *second* setWidth with
            // the same width (the first one just records it), and stays set after a later
            // mismatch; wire thickness/dots use it, not the width.
            let consider = |w: BitWidth, width: &mut Option<BitWidth>, valid: &mut bool| {
                if w != BitWidth::UNKNOWN {
                    match *width {
                        None => *width = Some(w),
                        Some(prev_w) if prev_w != w => *valid = false,
                        _ => {}
                    }
                }
            };
            // The setWidth call sequence of Connectivity: splitter ends, then one call per bundle
            // point (its first known width), then splitter ends again.
            // QUIRK (kept): the per-point pass walks `HashMap<Location, WireBundle>` in bucket order.
            let mut cap = 16usize;
            while points.len() * 4 > cap * 3 {
                cap *= 2;
            }
            let bucket = |l: &Location| {
                let h = l.java_hash_code() as u32;
                ((h ^ (h >> 16)) as usize) & (cap - 1)
            };
            let mut hloc: Vec<Location> = locs.clone();
            hloc.sort_by_key(bucket);
            let mut seq: Vec<BitWidth> = Vec::new();
            for p in &locs {
                if let Some(ws) = splitter_widths.get(p) {
                    seq.extend(ws.iter().copied());
                }
            }
            for p in &hloc {
                if let Some(ends) = ends_at.get(p) {
                    if let Some(w) = ends
                        .iter()
                        .map(|&(ci, pi)| ports[ci].2[pi])
                        .find(|w| *w != BitWidth::UNKNOWN)
                    {
                        seq.push(w);
                    }
                }
            }
            for p in &locs {
                if let Some(ws) = splitter_widths.get(p) {
                    seq.extend(ws.iter().copied());
                }
            }
            let mut first: Option<BitWidth> = None;
            for w in seq {
                if w == BitWidth::UNKNOWN {
                    continue;
                }
                match first {
                    None => first = Some(w),
                    Some(f) if f == w => is_bus = w.width() > 1,
                    Some(_) => break,
                }
            }
            for p in &locs {
                if let Some(ws) = splitter_widths.get(p) {
                    for w in ws {
                        consider(*w, &mut width, &mut valid);
                    }
                }
                let Some(ends) = ends_at.get(p) else {
                    if splitter_widths.contains_key(p) {
                        kept.push(*p);
                    }
                    continue;
                };
                kept.push(*p);
                for &(ci, pi) in ends {
                    let (comp, ps, ws) = &ports[ci];
                    consider(ws[pi], &mut width, &mut valid);
                    conns.push(BusConn {
                        comp: comp.id,
                        loc: *p,
                        is_sink: ps[pi].ty == PortType::Input || matches!(comp.kind, Kind::Pin(_)),
                        is_bidirectional: ps[pi].ty == PortType::InOut,
                        driven: None,
                    });
                }
            }
            let id = buses.len();
            for p in &locs {
                bus_at.insert(*p, id);
            }
            buses.push(Bus {
                width: if valid {
                    width.map_or(-1, |w| w.width())
                } else {
                    -1
                },
                valid,
                is_bus,
                conns,
                conn_index: Default::default(),
                driving: Vec::new(),
                listeners: Vec::new(),
                local_driven: None,
                bus_val: None,
                dirty: true,
                pull: Value::UNKNOWN,
                threads: None,
                dependents: Vec::new(),
            });
        }
        // connectPullResistors: every pull resistor adds its value to its port's bundle.
        for comp in &c.components {
            if let Kind::Pull(a) = &comp.kind {
                if let Some(p) = comp.ports().first() {
                    if let Some(&b) = bus_at.get(&p.loc) {
                        buses[b].pull = buses[b].pull.combine(a.pull);
                    }
                }
            }
        }
        // Threads: one per bit of every bus, united through the splitters.
        let mut base = Vec::with_capacity(buses.len());
        let mut total = 0usize;
        for vb in &buses {
            base.push(total);
            total += vb.width.max(0) as usize;
        }
        let mut tparent: Vec<usize> = (0..total).collect();
        for comp in &c.components {
            let Kind::Splitter(a) = &comp.kind else {
                continue;
            };
            let end_locs: Vec<Location> = comp.ports().iter().map(|p| p.loc).collect();
            let Some(&from) = bus_at.get(&end_locs[0]) else {
                continue;
            };
            if !buses[from].valid || buses[from].width <= 0 {
                continue;
            }
            let bit_thread = crate::splitter::bit_thread(a);
            for (i, &j) in a.bit_end.iter().enumerate() {
                if j <= 0 {
                    continue;
                }
                let thr = bit_thread[i];
                let Some(&to) = bus_at.get(&end_locs[j as usize]) else {
                    continue;
                };
                if buses[to].width <= 0 || !buses[to].valid {
                    continue;
                }
                if (i as i32) >= buses[from].width || thr >= buses[to].width {
                    continue; // Java would throw ArrayIndexOutOfBoundsException
                }
                let (x, y) = (base[from] + i, base[to] + thr as usize);
                let (rx, ry) = (find(&mut tparent, x), find(&mut tparent, y));
                tparent[rx] = ry;
            }
        }
        let mut thread_of_root: HashMap<usize, usize> = HashMap::new();
        let mut threads: Vec<Thread> = Vec::new();
        let mut bit_thread_ids: Vec<Vec<usize>> = Vec::with_capacity(buses.len());
        for (bi, vb) in buses.iter().enumerate() {
            let mut ids = Vec::new();
            for bit in 0..vb.width.max(0) {
                let r = find(&mut tparent, base[bi] + bit as usize);
                let t = *thread_of_root.entry(r).or_insert_with(|| {
                    threads.push(Thread {
                        steps: Vec::new(),
                        pull_up: false,
                        pull_down: false,
                        pull_error: false,
                        value: None,
                    });
                    threads.len() - 1
                });
                threads[t].steps.push((bi, bit));
                let pull = vb.pull;
                threads[t].pull_up |= pull == Value::TRUE;
                threads[t].pull_down |= pull == Value::FALSE;
                threads[t].pull_error |= pull == Value::ERROR;
                ids.push(t);
            }
            bit_thread_ids.push(ids);
        }
        for t in threads.iter_mut() {
            if t.pull_up && t.pull_down {
                t.pull_up = false;
                t.pull_down = false;
                t.pull_error = true;
            }
        }
        // `makeThreads` (degenerate buses keep no threads) and `dependentBuses`.
        for (bi, ids) in bit_thread_ids.into_iter().enumerate() {
            if ids.iter().all(|t| threads[*t].steps.len() <= 1) {
                continue;
            }
            let mut deps: Vec<usize> = Vec::new();
            for t in &ids {
                for (other, _) in &threads[*t].steps {
                    if *other != bi && !deps.contains(other) {
                        deps.push(*other);
                    }
                }
            }
            buses[bi].threads = Some(ids);
            buses[bi].dependents = deps;
        }
        if let Some(prev) = prev {
            for vb in &mut buses {
                for bc in &mut vb.conns {
                    if !bc.is_sink {
                        // A value driven before an edit may have a stale width (Java would throw
                        // IllegalArgumentException from `combineLikeWidths` here); drop it so
                        // the component re-drives the bus on its next propagate.
                        bc.driven = prev
                            .driven_value(bc.comp, bc.loc)
                            .filter(|v| *v == Value::NIL || v.width() == vb.width);
                    }
                }
            }
        }
        for vb in &mut buses {
            vb.driving.clear();
            vb.listeners.clear();
            vb.conn_index.clear();
            for (i, bc) in vb.conns.iter().enumerate() {
                if bc.driven.is_some() {
                    vb.driving.push(i as u32);
                }
                if bc.is_sink || bc.is_bidirectional {
                    vb.listeners.push(i as u32);
                }
                if vb.conns.len() > SCAN_LIMIT {
                    vb.conn_index.entry((bc.comp, bc.loc)).or_insert(i as u32);
                }
            }
        }
        let n = buses.len();
        WireState {
            version: c.version(),
            ends,
            buses,
            threads,
            order: (0..n).collect(),
            slot_of: (0..n).collect(),
            bus_at,
            num_dirty: n,
        }
    }

    fn driven_value(&self, comp: u32, loc: Location) -> Option<Value> {
        let vb = &self.buses[*self.bus_at.get(&loc)?];
        vb.conns
            .iter()
            .find(|bc| bc.comp == comp && bc.loc == loc)
            .and_then(|bc| bc.driven)
    }

    /// `State.markDirty`
    fn mark_dirty(&mut self, b: usize) {
        if self.buses[b].dirty {
            return;
        }
        assert!(
            self.slot_of[b] >= self.num_dirty,
            "bad position for clean element"
        );
        self.buses[b].local_driven = None;
        self.buses[b].bus_val = None;
        let slot = self.slot_of[b];
        if slot > self.num_dirty {
            let other = self.order[self.num_dirty];
            self.order[slot] = other;
            self.slot_of[other] = slot;
            self.order[self.num_dirty] = b;
            self.slot_of[b] = self.num_dirty;
        }
        if let Some(ids) = self.buses[b].threads.as_ref() {
            for &t in ids {
                self.threads[t].value = None; // invalidate threads
            }
        }
        self.buses[b].dirty = true;
        self.num_dirty += 1;
    }

    /// `ValuedThread.threadValue()`
    fn thread_value(&mut self, t: usize) -> Value {
        if let Some(v) = self.threads[t].value {
            return v;
        }
        let mut tv = Value::UNKNOWN;
        for &(bus, pos) in &self.threads[t].steps {
            if let Some(v) = self.buses[bus].local_driven {
                if v != Value::NIL {
                    tv = tv.combine(v.get(pos));
                }
            }
        }
        if tv == Value::UNKNOWN {
            let th = &self.threads[t];
            if th.pull_up {
                tv = Value::TRUE;
            } else if th.pull_down {
                tv = Value::FALSE;
            } else if th.pull_error {
                tv = Value::ERROR;
            }
        }
        self.threads[t].value = Some(tv);
        tv
    }

    /// `ValuedBus.recalculate()`
    fn recalculate(&mut self, b: usize) -> Value {
        let width = self.buses[b].width;
        let val = if width <= 0 {
            Value::NIL
        } else if self.buses[b].dependents.is_empty() {
            // `busVal = localDrivenValue.pullEachBitTowards(pullVal)` (unknown pull = no-op)
            self.buses[b]
                .local_driven
                .unwrap()
                .pull_each_bit_towards(self.buses[b].pull)
        } else if width == 1 {
            let t = self.buses[b].threads.as_ref().unwrap()[0];
            self.thread_value(t)
        } else {
            let ids = self.buses[b].threads.take().unwrap();
            let (mut error, mut unknown, mut value) = (0i64, 0i64, 0i64);
            for (i, &t) in ids.iter().enumerate() {
                let mask = 1i64 << i;
                let tv = self.thread_value(t);
                if tv == Value::TRUE {
                    value |= mask;
                } else if tv == Value::FALSE {
                } else if tv == Value::UNKNOWN {
                    unknown |= mask;
                } else {
                    error |= mask;
                }
            }
            self.buses[b].threads = Some(ids);
            Value::create_unsafe(width, error, unknown, value)
        };
        self.buses[b].bus_val = Some(val);
        self.buses[b].dirty = false;
        val
    }
}

/// Per-component data of the `std.io` components.
#[derive(Clone, Copy, Debug)]
pub(crate) enum IoData {
    Value(Value),
    /// DIP switch: (pattern, size)
    Dip(i32, i32),
    /// 7-segment / hex digit: the segment summary
    Seg(i32),
}

/// The keys the Keyboard poker handles in `keyPressed`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyboardKey {
    Delete,
    Left,
    Right,
    Home,
    End,
}

/// `Pin.PinState`
#[derive(Clone, Copy, Debug)]
pub struct PinState {
    pub found: Value,
    pub intended: Value,
}

/// `Propagator` data shared by every `CircuitState` of the hierarchy.
#[derive(Clone, Debug, Default)]
pub(crate) struct Global {
    pub(crate) clock: i32,
    pub(crate) queue: EventQueue,
    pub(crate) oscillating: bool,
    /// `halfClockCycles`
    pub(crate) tick_count: i32,
    pub(crate) next_state_id: u32,
    /// Substate id -> (containing state id, subcircuit component id), for event routing.
    pub(crate) parents: crate::fxmap::FastMap<u32, (u32, u32)>,
    pub(crate) options: SimOptions,
}

/// One `CircuitState` (the root state doubles as the `Propagator`'s owner). Subcircuit
/// instances own their substate in `children`.
#[derive(Debug)]
pub struct Simulation {
    pub(crate) g: Rc<RefCell<Global>>,
    pub(crate) id: u32,
    pub(crate) wire: Option<WireState>,
    pub(crate) pins: crate::fxmap::FastMap<u32, PinState>,
    /// `Clock.ClockState.sending` per clock component.
    pub(crate) clocks: crate::fxmap::FastMap<u32, Value>,
    /// Flip-flop state: (current value, last clock value) per component.
    pub(crate) ffs: crate::fxmap::FastMap<u32, (Value, Value)>,
    /// RAM/ROM state (`RamState`/`MemState`) per component.
    pub(crate) mems: crate::fxmap::FastMap<u32, crate::std::ram::MemState>,
    /// `InstanceDataSingleton` of LED/Button, and the DIP switch pattern, per component.
    pub(crate) io: crate::fxmap::FastMap<u32, IoData>,
    /// `TtyState` / `KeyboardData` per component.
    pub(crate) ttys: crate::fxmap::FastMap<u32, crate::std::tty::TtyState>,
    pub(crate) kbds: crate::fxmap::FastMap<u32, std::cell::RefCell<crate::std::tty::KeyboardData>>,
    /// `ShiftRegisterData` per component.
    pub(crate) srs: crate::fxmap::FastMap<u32, crate::std::shiftreg::ShiftData>,
    /// `Random.StateData` per component.
    pub(crate) rngs: crate::fxmap::FastMap<u32, crate::std::random::RandomData>,
    pub(crate) pors: crate::fxmap::FastMap<u32, crate::std::por::PorState>,
    /// Real-Time Clock components seen by `propagate` and when they last fired (see `rtc.rs`).
    pub(crate) rtcs: std::collections::BTreeSet<u32>,
    pub(crate) rtc_last: Option<std::time::Instant>,
    /// Telnet components: their server and the received-byte count last acted on.
    pub(crate) telnets:
        crate::fxmap::FastMap<u32, (std::sync::Arc<crate::std::telnet::Server>, u64)>,
    /// `Buzzer.Data` per component (read by the sound player).
    pub(crate) buzz: crate::fxmap::FastMap<u32, crate::std::dotmatrix::BuzzerState>,
    /// `DotMatrixBase.State` and the Joystick stick position per component.
    pub(crate) mats: crate::fxmap::FastMap<u32, crate::std::dotmatrix::MatrixState>,
    pub(crate) sticks: crate::fxmap::FastMap<u32, (i32, i32)>,
    /// `Video.State` per RGB Video / Buffered RGB Video component (cheap to clone: the images
    /// are copy-on-write bands).
    pub(crate) videos: crate::fxmap::FastMap<u32, crate::std::video::VideoState>,
    pub(crate) dirty_components: Vec<u32>,
    pub(crate) dirty_points: Vec<Event>,
    /// Components seen at the last sync (to mark new ones dirty, drop data of removed ones).
    pub(crate) known: Vec<u32>,
    /// Substates by subcircuit component id (`CircuitState.substates`; Java iterates a hash set,
    /// the port iterates in component id order).
    pub(crate) children: BTreeMap<u32, Box<Simulation>>,
    /// Reused buffers (the passes over the state tree run every half tick).
    pub(crate) scratch_ids: Vec<u32>,
    pub(crate) scratch_comps: Vec<u32>,
    pub(crate) scratch_points: Vec<Event>,
    pub(crate) scratch_pv: Vec<Option<Value>>,
}

/// The state that contains a substate while it runs `processDirtyComponents`
/// (`parentState`/`parentComp`).
struct ParentCtx<'a> {
    state: &'a mut Simulation,
    circuit: &'a Circuit,
    comp_id: u32,
}

impl Default for Simulation {
    fn default() -> Self {
        Self::new()
    }
}

/// The circuit a subcircuit component of `c` refers to.
fn sub_circuit<'a>(c: &Circuit, comp_id: u32, lib: &[&'a Circuit]) -> Option<&'a Circuit> {
    let comp = c.component(comp_id)?;
    let Kind::Subcircuit(a) = &comp.kind else {
        return None;
    };
    lib.iter().find(|x| x.is_target_of(a)).copied()
}

const DIRTY_LOOKBACK: usize = 16;
const SCAN_LIMIT: usize = 8;

impl Simulation {
    pub fn new() -> Self {
        let g = Rc::new(RefCell::new(Global::default()));
        Self::with_global(g)
    }

    fn with_global(g: Rc<RefCell<Global>>) -> Self {
        let id = {
            let mut gl = g.borrow_mut();
            gl.next_state_id += 1;
            gl.next_state_id
        };
        Simulation {
            g,
            id,
            wire: None,
            pins: Default::default(),
            clocks: Default::default(),
            ffs: Default::default(),
            mems: Default::default(),
            ttys: Default::default(),
            kbds: Default::default(),
            srs: Default::default(),
            rngs: Default::default(),
            pors: Default::default(),
            rtcs: Default::default(),
            rtc_last: None,
            telnets: Default::default(),
            buzz: Default::default(),
            mats: Default::default(),
            sticks: Default::default(),
            videos: Default::default(),
            io: Default::default(),
            dirty_components: Vec::new(),
            dirty_points: Vec::new(),
            known: Vec::new(),
            children: BTreeMap::new(),
            scratch_ids: Vec::new(),
            scratch_comps: Vec::new(),
            scratch_points: Vec::new(),
            scratch_pv: Vec::new(),
        }
    }

    /// Applies the project options (`Options.ATTR_SIM_LIMIT`, `ATTR_GATE_UNDEFINED`).
    pub fn set_options(&mut self, o: SimOptions) {
        self.g.borrow_mut().options = o;
    }

    fn gate_undefined_error(&self) -> bool {
        self.g.borrow().options.gate_undefined_error
    }

    pub fn clock(&self) -> i32 {
        self.g.borrow().clock
    }
    pub fn is_oscillating(&self) -> bool {
        self.g.borrow().oscillating
    }
    pub fn tick_count(&self) -> i32 {
        self.g.borrow().tick_count
    }

    /// Fast mode support (`fastsim.rs`): whether events or dirty components are pending.
    pub(crate) fn has_pending_work(&self) -> bool {
        !self.g.borrow().queue.is_empty() || self.has_work()
    }

    /// The project options applied with `set_options`.
    pub fn options(&self) -> SimOptions {
        self.g.borrow().options
    }

    /// Fast mode support: the most recent Real-Time Clock refresh in the state tree.
    pub(crate) fn rtc_last_poll(&self) -> Option<std::time::Instant> {
        let mut t = self.rtc_last;
        for c in self.children.values() {
            if let Some(x) = c.rtc_last_poll() {
                t = Some(t.map_or(x, |y| y.max(x)));
            }
        }
        t
    }

    /// Fast mode support: the tick count and oscillation flag after a fast run.
    pub(crate) fn set_tick_state(&mut self, tick_count: i32, oscillating: bool) {
        let mut g = self.g.borrow_mut();
        g.tick_count = tick_count;
        g.oscillating = oscillating;
    }

    /// The substate of a subcircuit instance (`CircuitState.getData(comp)`), once it exists.
    /// A deep copy of the whole state hierarchy (own `Propagator` data, not shared with `self`),
    /// used to show the state of a simulation that is being ticked on another thread.
    pub fn snapshot(&self) -> Simulation {
        let g = Rc::new(RefCell::new(self.g.borrow().clone()));
        self.clone_with(&g)
    }

    fn clone_with(&self, g: &Rc<RefCell<Global>>) -> Simulation {
        Simulation {
            g: g.clone(),
            id: self.id,
            wire: self.wire.clone(),
            pins: self.pins.clone(),
            clocks: self.clocks.clone(),
            ffs: self.ffs.clone(),
            mems: self.mems.clone(),
            ttys: self.ttys.clone(),
            kbds: self.kbds.clone(),
            srs: self.srs.clone(),
            rngs: self.rngs.clone(),
            pors: self.pors.clone(),
            rtcs: self.rtcs.clone(),
            rtc_last: self.rtc_last,
            telnets: self.telnets.clone(),
            buzz: self.buzz.clone(),
            mats: self.mats.clone(),
            sticks: self.sticks.clone(),
            videos: self.videos.clone(),
            io: self.io.clone(),
            dirty_components: self.dirty_components.clone(),
            dirty_points: self.dirty_points.clone(),
            known: self.known.clone(),
            children: self
                .children
                .iter()
                .map(|(k, v)| (*k, Box::new(v.clone_with(g))))
                .collect(),
            scratch_ids: Vec::new(),
            scratch_comps: Vec::new(),
            scratch_points: Vec::new(),
            scratch_pv: Vec::new(),
        }
    }

    pub fn child(&self, comp_id: u32) -> Option<&Simulation> {
        self.children.get(&comp_id).map(|b| &**b)
    }

    /// The substate of a subcircuit instance, to poke what is in it.
    pub fn child_mut(&mut self, comp_id: u32) -> Option<&mut Simulation> {
        self.children.get_mut(&comp_id).map(|b| &mut **b)
    }

    /// `CircuitState.markComponentAsDirty`
    fn mark_component_dirty(&mut self, id: u32) {
        let n = self.dirty_components.len();
        let start = n.saturating_sub(DIRTY_LOOKBACK);
        if self.dirty_components[start..].contains(&id) {
            return;
        }
        self.dirty_components.push(id);
    }

    /// Keeps per-component data and the dirty set consistent with circuit edits
    /// (the `CircuitState.MyCircuitListener` bookkeeping).
    fn sync_components(&mut self, c: &Circuit) {
        // Fast path (every tick): the component list did not change.
        if self.known.len() == c.components.len()
            && self
                .known
                .iter()
                .zip(&c.components)
                .all(|(a, k)| *a == k.id)
        {
            return;
        }
        let now: Vec<u32> = c.components.iter().map(|k| k.id).collect();
        let set: std::collections::HashSet<u32> = now.iter().copied().collect();
        self.pins.retain(|id, _| set.contains(id));
        self.clocks.retain(|id, _| set.contains(id));
        self.ffs.retain(|id, _| set.contains(id));
        self.mems.retain(|id, _| set.contains(id));
        self.ttys.retain(|id, _| set.contains(id));
        self.kbds.retain(|id, _| set.contains(id));
        self.srs.retain(|id, _| set.contains(id));
        self.rngs.retain(|id, _| set.contains(id));
        self.pors.retain(|id, _| set.contains(id));
        self.rtcs.retain(|id| set.contains(id));
        self.telnets.retain(|id, _| set.contains(id));
        self.buzz.retain(|id, _| set.contains(id));
        self.mats.retain(|id, _| set.contains(id));
        self.sticks.retain(|id, _| set.contains(id));
        self.videos.retain(|id, _| set.contains(id));
        self.children.retain(|id, _| set.contains(id));
        self.io.retain(|id, _| set.contains(id));
        self.dirty_components.retain(|id| set.contains(id));
        let known: std::collections::HashSet<u32> = self.known.iter().copied().collect();
        for id in &now {
            if !known.contains(id) {
                self.dirty_components.push(*id); // new components start dirty
            }
        }
        self.known = now;
    }

    /// `CircuitWires.getBusValue`
    fn bus_value(&self, loc: Location) -> Value {
        self.wire
            .as_ref()
            .and_then(|s| s.bus_at.get(&loc).map(|b| &s.buses[*b]))
            .and_then(|vb| vb.bus_val)
            .unwrap_or(Value::NIL)
    }

    /// Public `CircuitWires.getBusValue(state, loc)`.
    pub fn bus_value_at(&self, loc: Location) -> Value {
        self.bus_value(loc)
    }

    /// Width of the bundle at `loc` (-1 if none/invalid).
    pub fn bus_width_at(&self, loc: Location) -> i32 {
        self.wire
            .as_ref()
            .and_then(|s| s.bus_at.get(&loc).map(|b| s.buses[*b].width))
            .unwrap_or(-1)
    }

    /// `WireBundle.isBus()` of the bundle at `loc` (false when there is none).
    pub fn is_bus_at(&self, loc: Location) -> bool {
        self.wire
            .as_ref()
            .and_then(|s| s.bus_at.get(&loc).map(|b| s.buses[*b].is_bus))
            .unwrap_or(false)
    }

    /// Digest of every visible value in the state tree, for before/after regression traces.
    #[doc(hidden)]
    pub fn trace_digest(&self, c: &Circuit, lib: &[&Circuit], h: &mut u64) {
        let mut mix = |s: String| {
            for b in s.bytes() {
                *h = (*h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3);
            }
        };
        for k in &c.components {
            for p in c.comp_ports(k).iter() {
                mix(format!("{}", self.value_at(p.loc)));
            }
        }
        for w in &c.wires {
            mix(format!("{}", self.value_at(w.e0)));
        }
        for (id, child) in &self.children {
            if let Some(cc) = sub_circuit(c, *id, lib) {
                child.trace_digest(cc, lib, h);
            }
        }
    }

    /// `CircuitState.getValue(loc)`
    pub fn value_at(&self, loc: Location) -> Value {
        self.bus_value(loc)
    }

    /// Whether the bundle at `loc` is valid (`WireBundle.isValid`); wires with no bundle are valid.
    pub fn bundle_valid_at(&self, loc: Location) -> bool {
        self.wire
            .as_ref()
            .and_then(|s| s.bus_at.get(&loc).map(|b| s.buses[*b].valid))
            .unwrap_or(true)
    }

    /// `Connectivity.isValid()`: only cleared by `invalidate()` during editing, so it is true for
    /// a freshly built connectivity. (A width mismatch is per-bundle, see `bundle_valid_at`.)
    pub fn is_valid(&self) -> bool {
        true
    }

    pub fn pin_state(&self, id: u32) -> Option<PinState> {
        self.pins.get(&id).copied()
    }

    /// POR timers (`PORState.actionPerformed`): marks the components whose time is up dirty.
    fn por_poll(&mut self) {
        if self.pors.is_empty() {
            return;
        }
        let fired: Vec<u32> = self
            .pors
            .iter_mut()
            .filter_map(|(id, st)| st.poll().then_some(*id))
            .collect();
        for id in fired {
            self.mark_component_dirty(id);
        }
    }

    /// Real-Time Clock timers (`TimeState`'s 10 ms Swing timer): marks the clocks dirty.
    fn rtc_poll(&mut self) {
        for child in self.children.values_mut() {
            child.rtc_poll();
        }
        if self.rtcs.is_empty() {
            return;
        }
        let due = self
            .rtc_last
            .is_none_or(|t| t.elapsed() >= std::time::Duration::from_millis(10));
        if due {
            self.rtc_last = Some(std::time::Instant::now());
            let ids: Vec<u32> = self.rtcs.iter().copied().collect();
            for id in ids {
                self.mark_component_dirty(id);
            }
        }
    }

    /// True when a Real-Time Clock exists (the UI keeps propagating so it keeps counting).
    pub fn rtc_pending(&self) -> bool {
        !self.rtcs.is_empty() || self.children.values().any(|c| c.rtc_pending())
    }

    /// `TelnetServer.dataReceived` -> `fireInvalidated`.
    fn telnet_poll(&mut self) {
        for child in self.children.values_mut() {
            child.telnet_poll();
        }
        let mut fired = Vec::new();
        for (id, (server, seen)) in self.telnets.iter_mut() {
            let n = server.received.load(std::sync::atomic::Ordering::SeqCst);
            if n != *seen {
                *seen = n;
                fired.push(*id);
            }
        }
        for id in fired {
            self.mark_component_dirty(id);
        }
    }

    /// True when a Telnet component exists (the UI keeps propagating to notice input).
    pub fn telnet_pending(&self) -> bool {
        !self.telnets.is_empty() || self.children.values().any(|c| c.telnet_pending())
    }

    /// True while a POR timer is still running (the UI keeps propagating until it fires).
    pub fn por_pending(&self) -> bool {
        self.pors.values().any(|s| s.value)
    }

    /// `PowerOnReset.Poker.mouseReleased`
    pub fn por_reset(&mut self, c: &Circuit, id: u32) {
        self.sync_components(c);
        if let Some(Component {
            kind: Kind::Por(a), ..
        }) = c.component(id)
        {
            match self.pors.get_mut(&id) {
                Some(st) => st.reset(a),
                None => {
                    self.pors.insert(id, crate::std::por::PorState::new(a));
                }
            }
            self.mark_component_dirty(id);
        }
    }

    /// `Propagator.setValue(state, pt, val, cause, delay)`.
    fn set_value(&mut self, pt: Location, val: Value, cause: u32, delay: i32) {
        let delay = if delay <= 0 { 1 } else { delay };
        let mut g = self.g.borrow_mut();
        let ev = Event {
            state: self.id,
            time: g.clock + delay,
            loc: pt,
            cause,
            val,
        };
        g.queue.push(ev);
    }

    /// The Poke tool's effect on a pin (`Pin.Poker`): set the intended value and invalidate.
    pub fn poke_pin(&mut self, c: &Circuit, id: u32, v: Value) {
        self.sync_components(c);
        self.ensure_pin(c, id);
        if let Some(p) = self.pins.get_mut(&id) {
            p.intended = v;
        }
        self.mark_component_dirty(id);
    }

    /// `Pin.getState`: creates the state on first use.
    fn ensure_pin(&mut self, c: &Circuit, id: u32) {
        if let Some(st) = self.pins.get_mut(&id) {
            // `Pin.getState`: a width change extends the stored values
            if let Some(Component {
                kind: Kind::Pin(a), ..
            }) = c.component(id)
            {
                let w = a.width.width();
                if st.intended.width() != w {
                    let dflt = if a.output {
                        Value::UNKNOWN
                    } else if a.pull == Some(true) {
                        Value::TRUE
                    } else {
                        Value::FALSE
                    };
                    st.intended = st.intended.extend_width(w, dflt);
                }
                if st.found.width() != w {
                    st.found = st.found.extend_width(w, Value::UNKNOWN);
                }
            }
            return;
        }
        if let Some(Component {
            kind: Kind::Pin(a), ..
        }) = c.component(id)
        {
            let v = if a.tristate {
                Value::create_unknown(a.width)
            } else {
                // `Pin.ATTR_INITIAL`
                Value::create_known_width(a.width.width(), a.initial as i64)
            };
            self.pins.insert(
                id,
                PinState {
                    found: v,
                    intended: v,
                },
            );
        }
    }

    /// `Propagator.reset` + `CircuitState.reset`.
    pub fn reset(&mut self, c: &Circuit) {
        self.reset_lib(c, &[]);
    }

    /// `Propagator.reset` for a hierarchy: `lib` holds the other circuits of the project.
    pub fn reset_lib(&mut self, c: &Circuit, lib: &[&Circuit]) {
        {
            let mut g = self.g.borrow_mut();
            g.tick_count = 0;
            g.queue.clear();
            g.oscillating = false;
        }
        self.reset_state(c, lib);
    }

    /// `CircuitState.reset` (recursing into the substates).
    fn reset_state(&mut self, c: &Circuit, lib: &[&Circuit]) {
        self.pins.clear();
        self.clocks.clear();
        self.ffs.clear();
        self.io.clear();
        self.ttys.clear();
        self.kbds.clear();
        self.srs.clear();
        self.rngs.clear();
        self.pors.clear();
        self.rtcs.clear();
        for (server, _) in self.telnets.values() {
            server.delete_all();
        }
        self.telnets.clear();
        self.buzz.clear();
        self.mats.clear();
        self.sticks.clear();
        self.videos.clear();
        // `CircuitState.reset`: a RAM keeps its state (volatile contents are cleared), every
        // other component's data (a ROM's included) is dropped.
        self.mems.retain(|id, st| {
            match c.components.iter().find(|k| k.id == *id).map(|k| &k.kind) {
                Some(Kind::Ram(a)) => {
                    st.reset(a);
                    true
                }
                _ => false,
            }
        });
        self.wire = None;
        self.dirty_points.clear();
        self.dirty_components = c.components.iter().map(|k| k.id).collect();
        self.known = self.dirty_components.clone();
        let ids: Vec<u32> = self.children.keys().copied().collect();
        for id in ids {
            let cc = sub_circuit(c, id, lib);
            if let (Some(cc), Some(child)) = (cc, self.children.get_mut(&id)) {
                child.reset_state(cc, lib);
            }
        }
    }

    /// `Propagator.propagate()`: runs until the event queue is empty or the circuit oscillates.
    /// Returns whether anything happened.
    pub fn propagate(&mut self, c: &Circuit) -> bool {
        self.propagate_lib(c, &[])
    }

    /// `propagate` for a hierarchy: `lib` holds the other circuits of the project (the ones
    /// subcircuit components refer to by name).
    pub fn propagate_lib(&mut self, c: &Circuit, lib: &[&Circuit]) -> bool {
        self.sync_components(c);
        self.por_poll();
        self.rtc_poll();
        self.telnet_poll();
        self.process_dirty_points(c, lib);
        self.process_dirty_components(c, lib, None);
        let osc_threshold = self.g.borrow().options.sim_limit;
        let mut iters = 0;
        while !self.g.borrow().queue.is_empty() {
            iters += 1;
            if iters < osc_threshold {
                self.step_internal(c, lib);
            } else {
                self.g.borrow_mut().oscillating = true;
                return true;
            }
        }
        self.g.borrow_mut().oscillating = false;
        iters > 0
    }

    /// An LED's last value / a Button's current value (`InstanceDataSingleton`).
    pub fn io_value(&self, id: u32) -> Option<Value> {
        match self.io.get(&id) {
            Some(IoData::Value(v)) => Some(*v),
            _ => None,
        }
    }

    /// A 7-segment / hex digit display's segment summary, once propagated.
    pub fn seg_summary(&self, id: u32) -> Option<i32> {
        match self.io.get(&id) {
            Some(IoData::Seg(v)) => Some(*v),
            _ => None,
        }
    }

    /// A DIP switch's pattern, once it has been propagated.
    pub fn dip_state(&self, id: u32) -> Option<i32> {
        match self.io.get(&id) {
            Some(IoData::Dip(v, _)) => Some(*v),
            _ => None,
        }
    }

    /// `Button.Poker`: sets the pressed state (`pressed` = mouse button down).
    pub fn set_button(&mut self, c: &Circuit, id: u32, pressed: bool) {
        self.sync_components(c);
        if let Some(Component {
            kind: Kind::Button(a),
            ..
        }) = c.component(id)
        {
            let v = if pressed != a.passive {
                Value::TRUE
            } else {
                Value::FALSE
            };
            self.io.insert(id, IoData::Value(v));
            self.mark_component_dirty(id);
        }
    }

    /// The stored value of a Register (`RegisterData.value`), if it has state.
    pub fn register_value(&self, id: u32) -> Option<Value> {
        self.ffs.get(&id).map(|(v, _)| *v)
    }

    /// `RegisterPoker`: sets the stored value and invalidates the component
    /// (`InstanceState.fireInvalidated`). Creates the data for a register that has none.
    pub fn poke_register(&mut self, c: &Circuit, id: u32, value: Value) {
        self.sync_components(c);
        if let Some(Component {
            kind: Kind::Register(_) | Kind::Counter(_),
            ..
        }) = c.component(id)
        {
            // `new RegisterData(width)`: the clock memory starts as FALSE
            let last = self.ffs.get(&id).map_or(Value::FALSE, |(_, l)| *l);
            self.ffs.insert(id, (value, last));
            self.mark_component_dirty(id);
        }
    }

    /// `DipSwitch.Poker`: toggles switch `bit`.
    pub fn toggle_dip(&mut self, c: &Circuit, id: u32, bit: i32) {
        self.sync_components(c);
        if let Some(Component {
            kind: Kind::Dip(a), ..
        }) = c.component(id)
        {
            let n = a.size.width();
            let cur = match self.io.get(&id) {
                Some(IoData::Dip(v, size)) if *size == n => *v,
                Some(IoData::Dip(v, _)) => *v & crate::std::io::dip_mask(n),
                _ => crate::std::io::dip_initial(a),
            };
            let mut v = cur;
            if bit >= 0 && bit < n {
                v ^= 1i32.wrapping_shl(bit as u32);
            }
            self.io.insert(id, IoData::Dip(v, n));
            self.mark_component_dirty(id);
        }
    }

    /// A RAM's contents, once the component has been propagated.
    pub fn ram_contents(&self, id: u32) -> Option<&crate::std::memcontents::MemContents> {
        self.mems.get(&id).and_then(|m| m.contents.as_ref())
    }

    /// `HexFile.open` into a RAM: copies `loaded` over the RAM contents and re-propagates.
    pub fn load_mem_image(
        &mut self,
        c: &Circuit,
        id: u32,
        loaded: &crate::std::memcontents::MemContents,
    ) -> bool {
        self.sync_components(c);
        let Some(Component {
            kind: Kind::Ram(a), ..
        }) = c.component(id)
        else {
            return false;
        };
        let st = self
            .mems
            .entry(id)
            .or_insert_with(|| crate::std::ram::MemState::new_ram(a));
        st.sync_dimensions(a);
        if let Some(dst) = st.contents.as_mut() {
            let n = (loaded.last_offset() + 1) as i32;
            dst.copy_from(0, loaded, 0, n);
        }
        self.mark_component_dirty(id);
        true
    }

    /// The current contents of RAM `id` (created on first use, like `Ram.getState`).
    pub fn ram_contents_or_new(
        &mut self,
        c: &Circuit,
        id: u32,
    ) -> Option<crate::std::memcontents::MemContents> {
        self.sync_components(c);
        let Some(Component {
            kind: Kind::Ram(a), ..
        }) = c.component(id)
        else {
            return None;
        };
        let st = self
            .mems
            .entry(id)
            .or_insert_with(|| crate::std::ram::MemState::new_ram(a));
        st.sync_dimensions(a);
        st.contents.clone()
    }

    /// Edits RAM `id` through `f` (the hex editor); the component is re-propagated.
    pub fn edit_ram(
        &mut self,
        c: &Circuit,
        id: u32,
        f: impl FnOnce(&mut crate::std::memcontents::MemContents),
    ) -> bool {
        self.sync_components(c);
        let Some(Component {
            kind: Kind::Ram(a), ..
        }) = c.component(id)
        else {
            return false;
        };
        let st = self
            .mems
            .entry(id)
            .or_insert_with(|| crate::std::ram::MemState::new_ram(a));
        st.sync_dimensions(a);
        if let Some(m) = st.contents.as_mut() {
            f(m);
        }
        self.mark_component_dirty(id);
        true
    }

    /// Mutable RAM/ROM state (the Poke tool moves the cursor and scroll position).
    pub fn mem_state_mut(&mut self, id: u32) -> Option<&mut crate::std::ram::MemState> {
        self.mems.get_mut(&id)
    }

    /// The RAM/ROM state, once the component has been propagated.
    pub fn mem_state(&self, id: u32) -> Option<&crate::std::ram::MemState> {
        self.mems.get(&id)
    }

    /// A flip-flop's stored value (`StateData.curValue`), once it has been propagated.
    pub fn stick_pos(&self, id: u32) -> (i32, i32) {
        self.sticks.get(&id).copied().unwrap_or((0, 0))
    }

    pub fn matrix_state(&self, id: u32) -> Option<&crate::std::dotmatrix::MatrixState> {
        self.mats.get(&id)
    }

    /// The Joystick poker: the stick position (`updateState` clamps it); marks it dirty.
    pub fn set_stick(&mut self, c: &Circuit, id: u32, dx: i32, dy: i32) {
        self.sync_components(c);
        self.sticks
            .insert(id, crate::std::dotmatrix::joystick_clamp(dx, dy));
        self.mark_component_dirty(id);
    }

    /// The state of every Buzzer of this circuit and of its subcircuits, keyed by the path of
    /// component ids (`Buzzer.Data`).
    pub fn collect_buzzers(
        &self,
        prefix: &mut Vec<u32>,
        out: &mut Vec<(Vec<u32>, crate::std::dotmatrix::BuzzerState)>,
    ) {
        for (id, st) in &self.buzz {
            let mut k = prefix.clone();
            k.push(*id);
            out.push((k, st.clone()));
        }
        for (id, ch) in &self.children {
            prefix.push(*id);
            ch.collect_buzzers(prefix, out);
            prefix.pop();
        }
    }

    pub fn random_data(&self, id: u32) -> Option<&crate::std::random::RandomData> {
        self.rngs.get(&id)
    }

    pub fn shift_data(&self, id: u32) -> Option<&crate::std::shiftreg::ShiftData> {
        self.srs.get(&id)
    }

    pub fn tty_state(&self, id: u32) -> Option<&crate::std::tty::TtyState> {
        self.ttys.get(&id)
    }

    /// The RGB Video state (`Video.State`), once the component has been propagated.
    pub fn video_state(&self, id: u32) -> Option<&crate::std::video::VideoState> {
        self.videos.get(&id)
    }

    /// The RGB Video state, writable (benchmarks and tests poke pictures directly).
    pub fn video_state_mut(&mut self, id: u32) -> Option<&mut crate::std::video::VideoState> {
        self.videos.get_mut(&id)
    }

    pub fn keyboard_data(
        &self,
        id: u32,
    ) -> Option<&std::cell::RefCell<crate::std::tty::KeyboardData>> {
        self.kbds.get(&id)
    }

    /// `Keyboard.getKeyboardState`: the data, created on first use, resized to `buflen`.
    fn keyboard_state_for(&mut self, c: &Circuit, id: u32) -> Option<()> {
        let Some(Component {
            kind: Kind::Keyboard(a),
            ..
        }) = c.component(id)
        else {
            return None;
        };
        let len = a.buflen;
        match self.kbds.get(&id) {
            Some(d) => d.borrow_mut().update_buffer_length(len),
            None => {
                self.kbds.insert(
                    id,
                    std::cell::RefCell::new(crate::std::tty::KeyboardData::new(len)),
                );
            }
        }
        Some(())
    }

    /// `Keyboard.Poker.keyTyped`: inserts a typed character; marks the component dirty.
    pub fn keyboard_type(&mut self, c: &Circuit, id: u32, ch: u16) -> bool {
        self.sync_components(c);
        if self.keyboard_state_for(c, id).is_none() {
            return false;
        }
        let changed = self.kbds[&id].borrow_mut().insert(ch);
        if changed {
            self.mark_component_dirty(id);
        }
        changed
    }

    /// `Keyboard.Poker.keyPressed` for DELETE / LEFT / RIGHT / HOME / END.
    pub fn keyboard_key(&mut self, c: &Circuit, id: u32, key: KeyboardKey) -> bool {
        self.sync_components(c);
        if self.keyboard_state_for(c, id).is_none() {
            return false;
        }
        let mut d = self.kbds[&id].borrow_mut();
        let changed = match key {
            KeyboardKey::Delete => d.delete(),
            KeyboardKey::Left => {
                d.move_cursor_by(-1);
                false
            }
            KeyboardKey::Right => {
                d.move_cursor_by(1);
                false
            }
            KeyboardKey::Home => {
                d.set_cursor(0);
                false
            }
            KeyboardKey::End => {
                d.set_cursor(i32::MAX);
                false
            }
        };
        drop(d);
        if changed {
            self.mark_component_dirty(id);
        }
        true
    }

    pub fn ff_value(&self, id: u32) -> Option<Value> {
        self.ffs.get(&id).map(|s| s.0)
    }

    /// The flip-flop poker: clicking the state circle toggles the stored value.
    pub fn poke_ff(&mut self, c: &Circuit, id: u32) {
        self.sync_components(c);
        if let Some(s) = self.ffs.get_mut(&id) {
            s.0 = s.0.not();
            self.mark_component_dirty(id);
        }
    }

    /// The value a clock is currently sending (`ClockState.sending`).
    pub fn clock_sending(&self, id: u32) -> Option<Value> {
        self.clocks.get(&id).copied()
    }

    /// `Propagator.toggleClocks` + `CircuitState.toggleClocks`: counts a half clock cycle and
    /// ticks every clock. Returns whether the circuit has clocks. Call `propagate` afterwards.
    pub fn toggle_clocks(&mut self, c: &Circuit) -> bool {
        self.toggle_clocks_lib(c, &[])
    }

    pub fn toggle_clocks_lib(&mut self, c: &Circuit, lib: &[&Circuit]) -> bool {
        self.sync_components(c);
        let ticks = {
            let mut g = self.g.borrow_mut();
            g.tick_count += 1;
            g.tick_count
        };
        self.toggle_clocks_state(c, lib, ticks)
    }

    /// `CircuitState.toggleClocks` (recursing into the substates).
    fn toggle_clocks_state(&mut self, c: &Circuit, lib: &[&Circuit], ticks: i32) -> bool {
        let mut has_clocks = false;
        for comp in &c.components {
            if let Kind::Clock(a) = &comp.kind {
                has_clocks = true;
                let dirty = match self.clocks.get_mut(&comp.id) {
                    None => {
                        let mut sending = Value::UNKNOWN;
                        wiring::clock_update_tick(&mut sending, ticks, a);
                        self.clocks.insert(comp.id, sending);
                        true
                    }
                    Some(s) => wiring::clock_update_tick(s, ticks, a),
                };
                if dirty {
                    self.mark_component_dirty(comp.id);
                }
            }
        }
        let ids: Vec<u32> = self.children.keys().copied().collect();
        for id in ids {
            let cc = sub_circuit(c, id, lib);
            if let (Some(cc), Some(child)) = (cc, self.children.get_mut(&id)) {
                child.sync_components(cc);
                has_clocks |= child.toggle_clocks_state(cc, lib, ticks);
            }
        }
        has_clocks
    }

    fn step_internal(&mut self, c: &Circuit, lib: &[&Circuit]) {
        let g = self.g.clone();
        {
            let mut guard = g.borrow_mut();
            let gl = &mut *guard;
            let Some((clock, mut events)) = gl.queue.buckets.pop_front() else {
                return;
            };
            gl.clock = clock;
            // `state.markPointAsDirty(ev)` on the state each event belongs to
            for ev in events.drain(..) {
                self.route_event(ev, &gl.parents);
            }
            gl.queue.spare.push(events);
        }
        self.process_dirty_points(c, lib);
        self.process_dirty_components(c, lib, None);
    }

    /// Hands the event to the state it belongs to (dropped if that state no longer exists).
    fn route_event(&mut self, ev: Event, parents: &crate::fxmap::FastMap<u32, (u32, u32)>) {
        if let Some(state) = self.find_state(ev.state, parents) {
            state.dirty_points.push(ev);
        }
    }

    fn find_state(
        &mut self,
        id: u32,
        parents: &crate::fxmap::FastMap<u32, (u32, u32)>,
    ) -> Option<&mut Simulation> {
        if id == self.id {
            return Some(self);
        }
        let &(parent, comp) = parents.get(&id)?;
        let child = self.find_state(parent, parents)?.children.get_mut(&comp)?;
        (child.id == id).then_some(&mut **child)
    }

    /// Whether this state or any substate has queued events or dirty components (an idle
    /// substate can be skipped by the passes that walk the state tree).
    fn has_work(&self) -> bool {
        !self.dirty_points.is_empty()
            || !self.dirty_components.is_empty()
            || self.children.values().any(|c| c.has_work())
    }

    /// `CircuitState.processDirtyComponents`
    fn process_dirty_components(
        &mut self,
        c: &Circuit,
        lib: &[&Circuit],
        mut parent: Option<ParentCtx>,
    ) {
        // `substatesWorking`: the substates that exist when the pass starts
        let mut child_ids = std::mem::take(&mut self.scratch_ids);
        child_ids.clear();
        child_ids.extend(self.children.keys().copied());
        let spare = std::mem::take(&mut self.scratch_comps);
        let mut working = std::mem::replace(&mut self.dirty_components, spare);
        for &id in &working {
            if let Some(comp) = c.component(id) {
                self.propagate_component(c, lib, comp);
                // pin values also get propagated to the parent state
                if matches!(comp.kind, Kind::Pin(_)) {
                    if let Some(p) = parent.as_mut() {
                        if let Some(pcomp) = p.circuit.component(p.comp_id) {
                            p.state.propagate_subcircuit(p.circuit, lib, pcomp, self);
                        }
                    }
                }
            }
        }
        working.clear();
        self.scratch_comps = working;
        for &id in &child_ids {
            if !self.children.get(&id).is_some_and(|c| c.has_work()) {
                continue;
            }
            let Some(cc) = sub_circuit(c, id, lib) else {
                continue;
            };
            if let Some(mut child) = self.children.remove(&id) {
                child.process_dirty_components(
                    cc,
                    lib,
                    Some(ParentCtx {
                        state: self,
                        circuit: c,
                        comp_id: id,
                    }),
                );
                self.children.insert(id, child);
            }
        }
        child_ids.clear();
        self.scratch_ids = child_ids;
    }

    /// `SubcircuitFactory.propagate` with the substate taken out of `self.children`.
    fn propagate_subcircuit(
        &mut self,
        c: &Circuit,
        lib: &[&Circuit],
        comp: &Component,
        child: &mut Simulation,
    ) {
        let Kind::Subcircuit(a) = &comp.kind else {
            return;
        };
        let Some(cc) = lib.iter().find(|x| x.is_target_of(a)).copied() else {
            return;
        };
        let _ = c;
        for (i, pin_id) in a.info.pins.iter().enumerate() {
            let Some(pin) = cc.component(*pin_id) else {
                continue;
            };
            let Kind::Pin(pa) = &pin.kind else {
                continue;
            };
            if !pa.output {
                // input pin of the subcircuit
                let mut new_val = self.port_value(c, comp, i);
                if new_val == Value::NIL {
                    new_val = Value::create_unknown(pa.width);
                }
                child.ensure_pin(cc, *pin_id);
                let old_val = child.pins.get(pin_id).map(|p| p.intended);
                if old_val != Some(new_val) {
                    if let Some(p) = child.pins.get_mut(pin_id) {
                        p.intended = new_val;
                    }
                    child.propagate_component(cc, lib, pin);
                }
            } else {
                // output-only pin
                let val = child.value_at(pin.loc);
                self.set_port(c, comp, i, val, 1);
            }
        }
    }

    /// `CircuitState.processDirtyPoints` -> `CircuitWires.propagate`.
    fn process_dirty_points(&mut self, c: &Circuit, lib: &[&Circuit]) {
        let mut child_ids = std::mem::take(&mut self.scratch_ids);
        child_ids.clear();
        child_ids.extend(self.children.keys().copied());
        let spare = std::mem::take(&mut self.scratch_points);
        let mut dirty_points = std::mem::replace(&mut self.dirty_points, spare);
        let stale = self.wire.as_ref().is_none_or(|s| s.version != c.version());
        if stale {
            let new = WireState::new(c, self.wire.as_ref());
            self.wire = Some(new);
            self.dirty_components
                .extend(c.components.iter().map(|k| k.id));
            // every component is now known (a substate is never `sync_components`'d before)
            self.known = c.components.iter().map(|k| k.id).collect();
        }
        let mut s = self.wire.take().unwrap();
        for ev in &dirty_points {
            let Some(&b) = s.bus_at.get(&ev.loc) else {
                continue;
            };
            if s.buses[b].width <= 0 {
                continue;
            }
            // A driven value of another width is accepted like in Java: `combineLikeWidths`
            // reads the first driver's raw bits without a width check (a narrower value reads
            // as zero-extended); a mismatch among later drivers throws there (see value.rs).
            let vb = &s.buses[b];
            let hit = if vb.conns.len() > SCAN_LIMIT {
                vb.conn_index.get(&(ev.cause, ev.loc)).map(|i| *i as usize)
            } else {
                vb.conns
                    .iter()
                    .position(|bc| bc.loc == ev.loc && bc.comp == ev.cause)
            };
            if let Some(ci) = hit {
                let old = s.buses[b].conns[ci].driven;
                if nil_eq(old, Some(ev.val)) {
                    continue;
                }
                s.buses[b].conns[ci].driven = Some(ev.val);
                if old.is_none() {
                    let driving = &mut s.buses[b].driving;
                    let at = driving.partition_point(|i| (*i as usize) < ci);
                    driving.insert(at, ci as u32);
                }
                s.mark_dirty(b);
                for k in 0..s.buses[b].dependents.len() {
                    let dep = s.buses[b].dependents[k];
                    s.mark_dirty(dep);
                }
            }
        }
        if s.num_dirty > 0 {
            let mut drivers: Vec<Option<Value>> = Vec::new();
            for i in 0..s.num_dirty {
                let b = s.order[i];
                let vb = &mut s.buses[b];
                vb.local_driven = Some(if vb.width <= 0 {
                    Value::NIL
                } else {
                    drivers.clear();
                    drivers.extend(vb.driving.iter().map(|i| vb.conns[*i as usize].driven));
                    Value::combine_like_widths(vb.width, &drivers)
                });
            }
            for i in 0..s.num_dirty {
                let b = s.order[i];
                let old = s.buses[b].bus_val;
                let val = s.recalculate(b);
                if nil_eq(old, Some(val)) {
                    continue;
                }
                // CircuitState.setValueByWire (`value_at` reads the bus value directly)
                let vb = &s.buses[b];
                for &i in &vb.listeners {
                    let bc = &vb.conns[i as usize];
                    if bc.is_sink || (bc.is_bidirectional && !nil_eq(Some(val), bc.driven)) {
                        self.mark_component_dirty(bc.comp);
                    }
                }
            }
            s.num_dirty = 0;
        }
        self.wire = Some(s);
        dirty_points.clear();
        self.scratch_points = dirty_points;
        for &id in &child_ids {
            if !self.children.get(&id).is_some_and(|c| c.has_work()) {
                continue;
            }
            if let Some(cc) = sub_circuit(c, id, lib) {
                if let Some(child) = self.children.get_mut(&id) {
                    child.process_dirty_points(cc, lib);
                }
            }
        }
        child_ids.clear();
        self.scratch_ids = child_ids;
    }

    /// `InstanceStateImpl.getPortValue`
    fn port_value(&self, c: &Circuit, comp: &Component, i: usize) -> Value {
        self.value_at(c.comp_ports(comp)[i].loc)
    }

    /// `InstanceStateImpl.setPort`
    fn set_port(&mut self, c: &Circuit, comp: &Component, i: usize, v: Value, delay: i32) {
        let loc = c.comp_ports(comp)[i].loc;
        self.set_value(loc, v, comp.id, delay);
    }

    /// `Component.propagate(state)` for the supported factories.
    fn propagate_component(&mut self, c: &Circuit, lib: &[&Circuit], comp: &Component) {
        match &comp.kind {
            Kind::Subcircuit(a) => {
                // `SubcircuitFactory.getSubstate` creates the substate on first use.
                let mut child = match self.children.remove(&comp.id) {
                    Some(ch) => ch,
                    None => {
                        let child = Box::new(Simulation::with_global(self.g.clone()));
                        self.g
                            .borrow_mut()
                            .parents
                            .insert(child.id, (self.id, comp.id));
                        child
                    }
                };
                if lib.iter().any(|x| x.is_target_of(a)) {
                    self.propagate_subcircuit(c, lib, comp, &mut child);
                }
                self.children.insert(comp.id, child);
            }
            Kind::Gate(k, a) => {
                let ports = c.comp_ports(comp);
                let mut pv = std::mem::take(&mut self.scratch_pv);
                pv.clear();
                for (i, p) in ports.iter().enumerate() {
                    pv.push(if c.is_connected(p.loc, comp.id) {
                        Some(self.value_at(ports[i].loc))
                    } else {
                        None
                    });
                }
                // Options.ATTR_GATE_UNDEFINED defaults to "ignore".
                let out = gates::propagate(*k, a, &pv, self.gate_undefined_error());
                self.scratch_pv = pv;
                self.set_port(c, comp, 0, out, gates::DELAY);
            }
            Kind::Not(a) => {
                let out = gates::not_propagate(
                    a,
                    self.port_value(c, comp, 1),
                    self.gate_undefined_error(),
                );
                self.set_port(c, comp, 0, out, gates::DELAY);
            }
            Kind::FlipFlop(k, a) => {
                let n = k.num_inputs();
                // `AppPreferences.Memory_Startup_Unknown` defaults to false.
                let data = self
                    .ffs
                    .entry(comp.id)
                    .or_insert((Value::FALSE, Value::FALSE));
                let (mut cur, mut last) = (data.0, data.1);
                let clk = self.value_at(c.comp_ports(comp)[n].loc);
                let triggered = memory::update_clock(&mut last, clk, a.trigger);
                let reset = self.value_at(c.comp_ports(comp)[n + 3].loc);
                let preset = self.value_at(c.comp_ports(comp)[n + 4].loc);
                if reset == Value::TRUE {
                    cur = Value::FALSE;
                } else if preset == Value::TRUE {
                    cur = Value::TRUE;
                } else if triggered {
                    let inputs: Vec<Value> = (0..n)
                        .map(|i| self.value_at(c.comp_ports(comp)[i].loc))
                        .collect();
                    let new_val = k.compute_value(&inputs, cur);
                    if new_val == Value::TRUE || new_val == Value::FALSE {
                        cur = new_val;
                    }
                }
                self.ffs.insert(comp.id, (cur, last));
                self.set_port(c, comp, n + 1, cur, memory::DELAY);
                self.set_port(c, comp, n + 2, cur.not(), memory::DELAY);
            }
            Kind::Plexer(k, a) => {
                let ports = c.comp_ports(comp);
                let inputs = a.inputs() as usize;
                let en_connected = a.enable && c.is_connected(ports[inputs + 1].loc, comp.id);
                let outs = {
                    let me: &Simulation = self;
                    plexers::propagate(*k, a, &|i| me.value_at(ports[i].loc), en_connected)
                };
                for (i, v) in outs {
                    self.set_port(c, comp, i, v, plexers::DELAY);
                }
            }
            Kind::Register(a) => {
                let ports = c.comp_ports(comp);
                let rd = |i: usize| self.value_at(ports[i].loc);
                let (ck, clr, en, din) = (
                    rd(register::CK),
                    rd(register::CLR),
                    rd(register::EN),
                    rd(register::IN),
                );
                let st = self.ffs.get(&comp.id).copied();
                let (value, last) = register::propagate(a, st, ck, clr, en, din);
                self.ffs.insert(comp.id, (value, last));
                self.set_port(c, comp, register::OUT, value, register::DELAY);
            }
            Kind::Extender(a) => {
                let input = self.port_value(c, comp, 1);
                let extra = if a.ty == crate::std::misc::ExtType::Input {
                    Some(self.port_value(c, comp, 2))
                } else {
                    None
                };
                let out = crate::std::misc::extender_propagate(a, input, extra);
                self.set_port(c, comp, 0, out, 1);
            }
            Kind::BitSelector(a) => {
                let out = crate::std::misc::bitsel_propagate(
                    a,
                    self.port_value(c, comp, 1),
                    self.port_value(c, comp, 2),
                );
                self.set_port(c, comp, 0, out, plexers::DELAY);
            }
            Kind::Priority(a) => {
                let ports = c.comp_ports(comp);
                let outs = {
                    let me: &Simulation = self;
                    let rd = |i: usize| me.value_at(ports[i].loc);
                    crate::std::misc::priority_propagate(a, &rd)
                };
                for (i, v) in outs {
                    self.set_port(c, comp, i, v, plexers::DELAY);
                }
            }
            Kind::DotMatrix(a) => {
                let ports = c.comp_ports(comp);
                let clock = i64::from(self.g.borrow().tick_count);
                let mut st = self.mats.remove(&comp.id).unwrap_or_else(|| {
                    crate::std::dotmatrix::MatrixState::new(a.rows.width(), a.cols.width(), clock)
                });
                {
                    let me: &Simulation = self;
                    let rd = |i: usize| me.value_at(ports[i].loc);
                    crate::std::dotmatrix::matrix_propagate(a, &mut st, clock, &rd);
                }
                self.mats.insert(comp.id, st);
            }
            Kind::Joystick(a) => {
                let pos = self.sticks.get(&comp.id).copied().unwrap_or((0, 0));
                let [vx, vy] = crate::std::dotmatrix::joystick_propagate(a, pos);
                self.set_port(c, comp, 0, vx, 1);
                self.set_port(c, comp, 1, vy, 1);
            }
            Kind::Buzzer(a) => {
                let ports = c.comp_ports(comp);
                let st = {
                    let me: &Simulation = self;
                    let rd = |i: usize| me.value_at(ports[i].loc);
                    crate::std::dotmatrix::buzzer_propagate(a, &rd)
                };
                self.buzz.insert(comp.id, st);
            }
            Kind::ShiftReg(a) => {
                let ports = c.comp_ports(comp);
                let mut st = self
                    .srs
                    .remove(&comp.id)
                    .unwrap_or_else(|| crate::std::shiftreg::ShiftData::new(a.width, a.length));
                let outs = {
                    let me: &Simulation = self;
                    let rd = |i: usize| me.value_at(ports[i].loc);
                    crate::std::shiftreg::propagate(a, &mut st, &rd)
                };
                self.srs.insert(comp.id, st);
                for (i, v) in outs {
                    self.set_port(c, comp, i, v, crate::std::shiftreg::DELAY);
                }
            }
            Kind::Random(a) => {
                let ports = c.comp_ports(comp);
                let mut st = self
                    .rngs
                    .remove(&comp.id)
                    .unwrap_or_else(|| crate::std::random::RandomData::new(a.seed));
                let v = {
                    let me: &Simulation = self;
                    let rd = |i: usize| me.value_at(ports[i].loc);
                    crate::std::random::propagate(a, &mut st, &rd)
                };
                self.rngs.insert(comp.id, st);
                self.set_port(c, comp, 0, v, crate::std::random::DELAY);
            }
            Kind::Probe(a) => {
                // `Probe.propagate`
                let ports = c.comp_ports(comp);
                let new = self.value_at(ports[0].loc);
                let old = match self.io.get(&comp.id) {
                    Some(IoData::Value(v)) => *v,
                    _ => Value::NIL,
                };
                if old != new {
                    self.io.insert(comp.id, IoData::Value(new));
                    if old.width() != new.width() {
                        a.width.set(new.width());
                    }
                }
            }
            Kind::Tty(a) => {
                let ports = c.comp_ports(comp);
                let mut st = self
                    .ttys
                    .remove(&comp.id)
                    .unwrap_or_else(|| crate::std::tty::TtyState::new(a.rows, a.cols));
                {
                    let me: &Simulation = self;
                    let rd = |i: usize| me.value_at(ports[i].loc);
                    crate::std::tty::tty_propagate(a, &mut st, &rd);
                }
                self.ttys.insert(comp.id, st);
            }
            Kind::Video(a) => {
                let ports = c.comp_ports(comp);
                let mut st = self
                    .videos
                    .remove(&comp.id)
                    .unwrap_or_else(|| crate::std::video::VideoState::for_attrs(a));
                {
                    let me: &Simulation = self;
                    let rd = |i: usize| me.value_at(ports[i].loc);
                    crate::std::video::propagate(a, &mut st, &rd);
                }
                self.videos.insert(comp.id, st);
            }
            Kind::Keyboard(a) => {
                let ports = c.comp_ports(comp);
                let _ = self.keyboard_state_for(c, comp.id);
                let (out, avl) = {
                    let me: &Simulation = self;
                    let rd = |i: usize| me.value_at(ports[i].loc);
                    let mut d = me.kbds[&comp.id].borrow_mut();
                    crate::std::tty::keyboard_propagate(a, &mut d, &rd)
                };
                self.set_port(
                    c,
                    comp,
                    crate::std::tty::KB_OUT,
                    out,
                    crate::std::tty::KB_DELAY0,
                );
                self.set_port(
                    c,
                    comp,
                    crate::std::tty::KB_AVL,
                    avl,
                    crate::std::tty::KB_DELAY1,
                );
            }
            Kind::Counter(a) => {
                let ports = c.comp_ports(comp);
                let st = self.ffs.get(&comp.id).copied();
                let res = {
                    let me: &Simulation = self;
                    let rd = |i: usize| me.value_at(ports[i].loc);
                    crate::std::counter::propagate(a, st, &rd)
                };
                self.ffs.insert(comp.id, (res.value, res.last_clock));
                if let Some((v, carry)) = res.outputs {
                    use crate::std::counter::{CARRY, DELAY, OUT};
                    self.set_port(c, comp, OUT, v, DELAY);
                    self.set_port(
                        c,
                        comp,
                        CARRY,
                        if carry { Value::TRUE } else { Value::FALSE },
                        DELAY,
                    );
                }
            }
            Kind::Fp(k, a) => {
                let ports = c.comp_ports(comp);
                let outs = {
                    let me: &Simulation = self;
                    let rd = |i: usize| me.value_at(ports[i].loc);
                    crate::std::fparith::propagate(*k, a, &rd)
                };
                for (i, v, d) in outs {
                    self.set_port(c, comp, i, v, d);
                }
            }
            Kind::Arith(k, a) => {
                let ports = c.comp_ports(comp);
                let outs = {
                    let me: &Simulation = self;
                    let rd = |i: usize| me.value_at(ports[i].loc);
                    crate::std::arith::propagate(*k, a, &rd)
                };
                for (i, v, d) in outs {
                    self.set_port(c, comp, i, v, d);
                }
            }
            Kind::BitAdder(a) => {
                let ports = c.comp_ports(comp);
                let (v, d) = {
                    let me: &Simulation = self;
                    let rd = |i: usize| me.value_at(ports[i].loc);
                    crate::std::arith::bit_adder_propagate(a, &rd)
                };
                self.set_port(c, comp, 0, v, d);
            }
            Kind::Transistor(a) => {
                let ports = c.comp_ports(comp);
                let v = crate::std::transistor::transistor_output(
                    a,
                    self.value_at(ports[2].loc),
                    self.value_at(ports[1].loc),
                );
                self.set_port(c, comp, 0, v, 1);
            }
            Kind::TransGate(a) => {
                let ports = c.comp_ports(comp);
                let v = crate::std::transistor::transgate_output(
                    a,
                    self.value_at(ports[1].loc),
                    self.value_at(ports[2].loc),
                    self.value_at(ports[3].loc),
                );
                self.set_port(c, comp, 0, v, 1);
            }
            Kind::Telnet(a) => {
                use crate::std::telnet::{server, AVAIL, OUT};
                // `Telnet.getData`
                let current = self.telnets.get(&comp.id).map(|t| t.0.clone());
                let srv = match current {
                    Some(s) if s.port == a.port => {
                        if s.buffer_size() != a.buflen {
                            s.set_buffer_size(a.buflen);
                        }
                        s
                    }
                    _ => match server(a.port, a.buflen) {
                        Ok(s) => {
                            let seen = s.received.load(std::sync::atomic::Ordering::SeqCst);
                            self.telnets.insert(comp.id, (s.clone(), seen));
                            s
                        }
                        Err(e) => {
                            eprintln!("Telnet: cannot open port {}: {e}", a.port);
                            return;
                        }
                    },
                };
                let ports = c.comp_ports(comp);
                let (out, avail) = {
                    let me: &Simulation = self;
                    srv.propagate(a, &|i| me.value_at(ports[i].loc))
                };
                self.set_port(c, comp, AVAIL, avail, 0);
                self.set_port(c, comp, OUT, out, 0);
            }
            Kind::Rtc(a) => {
                self.rtcs.insert(comp.id);
                let v = Value::create_known(BitWidth::create(64), crate::std::rtc::now_value(a));
                self.set_port(c, comp, 0, v, 0);
            }
            Kind::Por(a) => {
                let st = self
                    .pors
                    .entry(comp.id)
                    .or_insert_with(|| crate::std::por::PorState::new(a));
                let v = Value::create_known(BitWidth::ONE, st.output());
                // `state.setPort(0, ..., 0)`: delay 0 (becomes 1 in `setValue`)
                self.set_port(c, comp, 0, v, 0);
            }
            Kind::Pla(a) => {
                let ports = c.comp_ports(comp);
                let v = crate::std::pla::propagate(a, self.value_at(ports[0].loc));
                self.set_port(c, comp, 1, v, 1);
            }
            Kind::BitFinder(a) => {
                let ports = c.comp_ports(comp);
                let input = self.value_at(ports[2].loc);
                let (p, i, d) = crate::std::arith::bit_finder_propagate(a, input);
                self.set_port(c, comp, 0, p, d);
                self.set_port(c, comp, 1, i, d);
            }
            Kind::SevenSeg(a) => {
                let ports = c.comp_ports(comp);
                let summary = {
                    let me: &Simulation = self;
                    let rd = |i: usize| me.value_at(ports[i].loc);
                    crate::std::io::seven_seg_summary(a, &rd)
                };
                self.io.insert(comp.id, IoData::Seg(summary));
            }
            Kind::HexDigit(a) => {
                let ports = c.comp_ports(comp);
                let hex = self.value_at(ports[0].loc);
                let dp = ports.get(1).map(|p| self.value_at(p.loc));
                let summary = crate::std::io::hex_summary(a, hex, dp);
                self.io.insert(comp.id, IoData::Seg(summary));
            }
            Kind::Led(_) => {
                // `Led.propagate`: remember the port value
                let v = self.port_value(c, comp, 0);
                self.io.insert(comp.id, IoData::Value(v));
            }
            Kind::Button(a) => {
                let v = match self.io.get(&comp.id) {
                    Some(IoData::Value(v)) => *v,
                    _ => crate::std::io::button_default(a),
                };
                self.set_port(c, comp, 0, v, 1);
            }
            Kind::Dip(a) => {
                let n = a.size.width();
                let pins = match self.io.get(&comp.id) {
                    Some(IoData::Dip(v, size)) if *size == n => *v,
                    Some(IoData::Dip(v, _)) => *v & crate::std::io::dip_mask(n),
                    _ => crate::std::io::dip_initial(a),
                };
                self.io.insert(comp.id, IoData::Dip(pins, n));
                for i in 0..n {
                    let pinstate = if pins & 1i32.wrapping_shl(i as u32) != 0 {
                        Value::TRUE
                    } else {
                        Value::FALSE
                    };
                    self.set_port(c, comp, i as usize, pinstate, 1);
                }
            }
            Kind::Buffer(a) => {
                let v = crate::std::buffers::buffer_propagate(
                    a,
                    self.port_value(c, comp, 1),
                    self.gate_undefined_error(),
                );
                self.set_port(c, comp, 0, v, gates::DELAY);
            }
            Kind::CtlBuffer(inv, a) => {
                let control = self.port_value(c, comp, 2);
                let input = if control == Value::TRUE {
                    self.port_value(c, comp, 1)
                } else {
                    Value::NIL
                };
                let v = crate::std::buffers::ctl_propagate(
                    *inv,
                    a,
                    control,
                    input,
                    self.gate_undefined_error(),
                );
                self.set_port(c, comp, 0, v, gates::DELAY);
            }
            Kind::Ram(a) | Kind::Rom(a) => {
                use crate::std::ram::{self, MemState};
                let ports = c.comp_ports(comp);
                let mut st = self.mems.remove(&comp.id).unwrap_or_else(|| {
                    if a.is_rom {
                        MemState::new_rom(a)
                    } else {
                        MemState::new_ram(a)
                    }
                });
                st.sync_dimensions(a);
                let outs = {
                    let me: &Simulation = self;
                    let rd = |i: usize| me.value_at(ports[i].loc);
                    if a.is_rom {
                        ram::propagate_rom(a, &mut st, &rd)
                    } else {
                        ram::propagate_ram(a, &mut st, &rd)
                    }
                };
                self.mems.insert(comp.id, st);
                for (i, v) in outs {
                    self.set_port(c, comp, i, v, ram::DELAY);
                }
            }
            // Pull resistors and splitters never propagate (their `propagate` is empty).
            Kind::Pull(_)
            | Kind::Splitter(_)
            | Kind::Tunnel(_)
            | Kind::Opaque(_)
            | Kind::Text(_)
            | Kind::Image(_) => {}
            Kind::Power(a) => {
                let v = Value::repeat(Value::TRUE, a.width.width());
                self.set_port(c, comp, 0, v, 1);
            }
            Kind::NoConnect(_) => {} // DoNotConnect.propagate does nothing
            Kind::Ground(a) => {
                let v = Value::repeat(Value::FALSE, a.width.width());
                self.set_port(c, comp, 0, v, 1);
            }
            Kind::Constant(a) => {
                self.set_port(
                    c,
                    comp,
                    0,
                    Value::create_known(a.width, a.value.to_long_value()),
                    1,
                );
            }
            Kind::Clock(a) => {
                // Clock.propagate: getState creates the state from the current tick count.
                if !self.clocks.contains_key(&comp.id) {
                    let mut sending = Value::UNKNOWN;
                    wiring::clock_update_tick(&mut sending, self.g.borrow().tick_count, a);
                    self.clocks.insert(comp.id, sending);
                }
                let sending = self.clocks[&comp.id];
                let val = self.port_value(c, comp, 0);
                if val != sending {
                    self.set_port(c, comp, 0, sending, 1);
                }
            }
            Kind::Pin(a) => {
                self.ensure_pin(c, comp.id);
                let found = self.port_value(c, comp, 0);
                let intended = self.pins[&comp.id].intended;
                if a.output {
                    let q = self.pins.get_mut(&comp.id).unwrap();
                    // `CircuitState.getValue`: `Value.createUnknown(circuit.getWidth(p))` when
                    // nothing drives (or is wired to) the pin
                    let found = if found == Value::NIL {
                        Value::create_unknown(a.width)
                    } else {
                        found
                    };
                    q.found = found;
                    q.intended = found;
                } else {
                    self.pins.get_mut(&comp.id).unwrap().found = found;
                    // `Pin.pull`: NIL becomes unknown, pull-up/down pull unknown bits
                    let drive = if intended == Value::NIL {
                        Value::create_unknown(a.width)
                    } else {
                        match a.pull {
                            Some(true) => intended.pull_each_bit_towards(Value::TRUE),
                            Some(false) => intended.pull_each_bit_towards(Value::FALSE),
                            None => intended,
                        }
                    };
                    if drive != found {
                        self.set_port(c, comp, 0, drive, 1);
                    }
                }
            }
        }
    }
}

impl crate::splitter::ValueAt for Simulation {
    fn value_at(&self, loc: Location) -> Value {
        Simulation::value_at(self, loc)
    }
}
