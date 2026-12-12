//! Optional **fast simulation mode** (APPROVED DEVIATION, off by default; see `PLAN-UI.md`
//! section 8 and `QUIRKS.md` "Fast simulation mode").
//!
//! The faithful engine (`sim.rs`, port of `Propagator`/`CircuitState`) is untouched and stays the
//! reference. This module is an accelerator with the same per-component delays but none of the
//! interpreter overhead. It
//!
//! * flattens the instance tree of a settled [`Simulation`] (subcircuits, splitters, tunnels and
//!   pull resistors) into dense-indexed nets, reusing the very same bus/thread structure the
//!   faithful engine built (`sim::WireState`), so widths, pulls and splitter threads are identical;
//! * compiles every component to an op that calls the existing `std` component logic;
//! * at each instant runs every op whose inputs changed, then applies the values due at the next
//!   instant together (`Propagator`'s event queue), bounded by the project's `simlimit`.
//!
//! Telnet parts share the per-port servers of `std::telnet` with the accurate engine; bytes that
//! arrive re-run the part at the next `propagate` (like `Simulation::telnet_poll`).
//!
//! Anything it cannot simulate makes [`FastSim::new`] fail with a reason; the caller then keeps
//! using the accurate engine. State moves in and out of a [`Simulation`] through
//! [`FastSim::load`] / [`FastSim::store`], so the UI keeps painting and poking the `Simulation`.
//!
//! Differences left: `simrand` is ignored, and an oscillating circuit may stop at another point.

use crate::circuit::{Circuit, Kind};
use crate::data::{BitWidth, Location, Value};
use crate::sim::{IoData, PinState, Simulation};
use crate::std::{gates, memory, plexers, register, wiring};

mod native;

const NO: u32 = u32::MAX;

/// A driver slot that drives nothing (`BusConnection.drivenValue == null`). Driver slots are
/// plain `Value`s (not `Option`) so the native engine (`native.rs`) can share them.
pub(crate) const NONE: Value = Value::create_unsafe_const(-1, 0, 0, 0);

#[inline]
fn dopt(v: Value) -> Option<Value> {
    if v.width() < 0 {
        None
    } else {
        Some(v)
    }
}

#[inline]
fn from_opt(v: Option<Value>) -> Value {
    v.unwrap_or(NONE)
}

/// `Value.equal(drivenValue, v)` on a driver slot.
#[inline]
fn drv_equal(d: Value, v: Value) -> bool {
    Value::equal(dopt(d), Some(v))
}

/// Pending driven values by time (`Propagator`'s event queue) as a timing wheel: events due
/// within `WHEEL` instants go to the bucket of their time, later ones to `far` (in insertion
/// order; for one instant they always precede the bucket's events, which were queued later).
#[derive(Clone, Debug)]
pub(crate) struct Wheel {
    buckets: Vec<Vec<(u32, Value)>>,
    count: usize,
    far: Vec<(u64, u32, Value)>,
    spare: Vec<(u32, Value)>,
}

pub(crate) const WHEEL: u64 = 256;

impl Default for Wheel {
    fn default() -> Self {
        Wheel {
            buckets: vec![Vec::new(); WHEEL as usize],
            count: 0,
            far: Vec::new(),
            spare: Vec::new(),
        }
    }
}

impl Wheel {
    #[inline]
    fn push(&mut self, now: u64, at: u64, slot: u32, v: Value) {
        if at - now < WHEEL {
            self.buckets[(at % WHEEL) as usize].push((slot, v));
            self.count += 1;
        } else {
            self.far.push((at, slot, v));
        }
    }

    /// The time of the next pending events, after `now`.
    fn next_time(&self, now: u64) -> Option<u64> {
        let mut best = None;
        if self.count > 0 {
            for t in now + 1..now + WHEEL {
                if !self.buckets[(t % WHEEL) as usize].is_empty() {
                    best = Some(t);
                    break;
                }
            }
        }
        for &(t, _, _) in &self.far {
            if best.is_none_or(|b| t < b) {
                best = Some(t);
            }
        }
        best
    }

    /// Takes the events due at `t` (in queue order) into `list`.
    fn take(&mut self, t: u64, list: &mut Vec<(u32, Value)>) {
        list.clear();
        if !self.far.is_empty() {
            list.extend(
                self.far
                    .iter()
                    .filter(|e| e.0 == t)
                    .map(|&(_, s, v)| (s, v)),
            );
            self.far.retain(|e| e.0 != t);
        }
        let b = &mut self.buckets[(t % WHEEL) as usize];
        self.count -= b.len();
        list.append(b);
    }

    fn clear(&mut self) {
        for b in self.buckets.iter_mut() {
            b.clear();
        }
        self.count = 0;
        self.far.clear();
    }
}

/// Why a circuit cannot run in fast mode.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsupported(pub String);

impl std::fmt::Display for Unsupported {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Unsupported {}

/// One circuit instance of the flattened hierarchy.
#[derive(Clone, Debug)]
struct Instance {
    /// Subcircuit component ids from the root (empty for the root).
    path: Vec<u32>,
    circuit: String,
    lib_key: Option<String>,
    version: u64,
    net_base: u32,
    bus_at: crate::fxmap::FastMap<Location, u32>,
}

/// Per-op state (moved in from / out to the `Simulation` maps).
#[derive(Clone, Debug)]
enum St {
    None,
    /// Register / Counter (`ffs`, absent = never propagated).
    Ff(Option<(Value, Value)>),
    /// Flip-flop (cur, last clock).
    FlipFlop(Value, Value),
    Mem(Box<crate::std::ram::MemState>),
    Tty(Box<crate::std::tty::TtyState>),
    Shift(Box<crate::std::shiftreg::ShiftData>),
    Mat(Box<crate::std::dotmatrix::MatrixState>),
    Rng(Box<crate::std::random::RandomData>),
    Kbd(Box<crate::std::tty::KeyboardData>),
    /// RGB Video / Buffered RGB Video (`Simulation.videos`).
    Video(Box<crate::std::video::VideoState>),
    Clock(Value),
    /// An input pin; `child` = it is driven from the parent's subcircuit port (`ins[0]`).
    Pin {
        state: PinState,
        child: bool,
    },
    /// The output pin of a subcircuit: copies the child net (`ins[0]`) to the parent port.
    SubOut,
    Button(Value),
    /// `PORState`: the output drops when its wall-clock timer runs out.
    Por(Box<crate::std::por::PorState>),
    Dip(i32),
    Stick((i32, i32)),
    /// Telnet: the server and the `received` count last acted on (`Simulation.telnets`;
    /// absent = not opened yet, or the port could not be opened).
    Telnet(Option<(std::sync::Arc<crate::std::telnet::Server>, u64)>),
}

#[derive(Clone, Debug)]
struct Op {
    kind: Kind,
    st: St,
    inst: u32,
    comp: u32,
    /// Net per port (`NO` = no bundle: the port reads NIL).
    ins: Box<[u32]>,
    /// Driver slot per port (`NO` = setPort would be dropped).
    outs: Box<[u32]>,
    /// Nets whose changes re-run the op (`setValueByWire` listeners: input and in/out ports;
    /// pins listen to their own net).
    listen: Box<[u32]>,
    /// Gate inputs: `Circuit.isConnected` per port; plexer: [enable connected].
    connected: Box<[bool]>,
    seq: bool,
}

/// A component without an op whose UI-visible data is derived from nets at `store` time.
#[derive(Clone, Debug)]
struct Sink {
    kind: Kind,
    inst: u32,
    comp: u32,
    ins: Box<[u32]>,
}

#[derive(Clone, Debug)]
struct Net {
    width: i32,
    pull: Value,
    conn0: u32,
    conn1: u32,
    /// The connections that can ever be driven (`dlist[d0..d1]`, in connection order).
    d0: u32,
    d1: u32,
    /// Thread id per bit (empty = `threads == null`).
    thr0: u32,
    thr1: u32,
    dep0: u32,
    dep1: u32,
    rd0: u32,
    rd1: u32,
}

#[derive(Clone, Debug)]
struct Thread {
    steps: Vec<(u32, i32)>,
    pull_up: bool,
    pull_down: bool,
    pull_error: bool,
}

/// Net values and drivers.
#[derive(Clone, Debug, Default)]
struct Wires {
    nets: Vec<Net>,
    /// Driven value per bus connection (`BusConnection.drivenValue`), in connection order.
    drv: Vec<Value>,
    slot_net: Vec<u32>,
    local: Vec<Value>,
    val: Vec<Value>,
    net_thr: Vec<u32>,
    deps: Vec<u32>,
    readers: Vec<u32>,
    dlist: Vec<u32>,
    threads: Vec<Thread>,
    thr_val: Vec<Value>,
    thr_ok: Vec<bool>,
    scratch: Vec<Option<Value>>,
    /// Per-net marks for `update_net` (equal to `stamp_now` = already queued).
    stamp: Vec<u32>,
    stamp_now: u32,
    touched: Vec<(u32, Value)>,
}

impl Wires {
    #[inline]
    fn get(&self, n: u32) -> Value {
        if n == NO {
            Value::NIL
        } else {
            self.val[n as usize]
        }
    }

    /// `localDrivenValue` of net `n` (`Value.combineLikeWidths` over its drivers).
    fn combine(&mut self, n: usize) -> Value {
        let net = &self.nets[n];
        if net.width <= 0 {
            return Value::NIL;
        }
        let slots = &self.dlist[net.d0 as usize..net.d1 as usize];
        // Fast path: exactly one driver (the usual case) of the bus width.
        let mut only: Option<Value> = None;
        let mut count = 0;
        for &k in slots {
            if let Some(d) = dopt(self.drv[k as usize]) {
                count += 1;
                only = Some(d);
            }
        }
        if count == 0 {
            return Value::create_unknown(BitWidth::create(net.width));
        }
        if count == 1 {
            let v = only.unwrap();
            if v.width() == net.width && v != Value::NIL {
                return v;
            }
        }
        self.scratch.clear();
        let drv = &self.drv;
        self.scratch.extend(
            slots
                .iter()
                .map(|k| dopt(drv[*k as usize]))
                .filter(|d| d.is_some()),
        );
        Value::combine_like_widths(net.width, &self.scratch)
    }

    /// `ValuedThread.threadValue()`
    fn thread_value(&mut self, t: usize) -> Value {
        if self.thr_ok[t] {
            return self.thr_val[t];
        }
        let th = &self.threads[t];
        let mut tv = Value::UNKNOWN;
        for &(net, pos) in &th.steps {
            let v = self.local[net as usize];
            if v != Value::NIL {
                tv = tv.combine(v.get(pos));
            }
        }
        if tv == Value::UNKNOWN {
            if th.pull_up {
                tv = Value::TRUE;
            } else if th.pull_down {
                tv = Value::FALSE;
            } else if th.pull_error {
                tv = Value::ERROR;
            }
        }
        self.thr_val[t] = tv;
        self.thr_ok[t] = true;
        tv
    }

    /// `ValuedBus.recalculate()`
    fn value_of(&mut self, n: usize) -> Value {
        let net = &self.nets[n];
        let width = net.width;
        if width <= 0 {
            Value::NIL
        } else if net.dep0 == net.dep1 {
            self.local[n].pull_each_bit_towards(net.pull)
        } else if width == 1 {
            let t = self.net_thr[net.thr0 as usize] as usize;
            self.thread_value(t)
        } else {
            let (t0, t1) = (net.thr0 as usize, net.thr1 as usize);
            let (mut error, mut unknown, mut value) = (0i64, 0i64, 0i64);
            for (i, k) in (t0..t1).enumerate() {
                let mask = 1i64 << i;
                let tv = self.thread_value(self.net_thr[k] as usize);
                if tv == Value::TRUE {
                    value |= mask;
                } else if tv == Value::FALSE {
                } else if tv == Value::UNKNOWN {
                    unknown |= mask;
                } else {
                    error |= mask;
                }
            }
            Value::create_unsafe(width, error, unknown, value)
        }
    }
}

/// Dirty bookkeeping.
#[derive(Clone, Debug, Default)]
struct Sched {
    /// One bit per combinational op (op index = topological rank).
    bits: Vec<u64>,
    lo: usize,
    seq_flag: Vec<bool>,
    seq_list: Vec<u32>,
    ncomb: u32,
}

impl Sched {
    #[inline]
    fn mark(&mut self, op: u32) {
        if op < self.ncomb {
            let w = (op >> 6) as usize;
            self.bits[w] |= 1u64 << (op & 63);
            if w < self.lo {
                self.lo = w;
            }
        } else if !self.seq_flag[op as usize] {
            self.seq_flag[op as usize] = true;
            self.seq_list.push(op);
        }
    }

    #[inline]
    fn pop(&mut self) -> Option<u32> {
        while self.lo < self.bits.len() {
            let w = self.bits[self.lo];
            if w != 0 {
                let b = w.trailing_zeros();
                self.bits[self.lo] = w & (w - 1);
                return Some(((self.lo as u32) << 6) | b);
            }
            self.lo += 1;
        }
        None
    }

    fn clear(&mut self) {
        self.bits.iter_mut().for_each(|w| *w = 0);
        self.lo = self.bits.len();
        for &s in &self.seq_list {
            self.seq_flag[s as usize] = false;
        }
        self.seq_list.clear();
    }
}

/// Changes a driver slot and re-resolves the nets it affects, marking the readers of every net
/// whose value changed.
fn drive(w: &mut Wires, s: &mut Sched, slot: u32, v: Value) {
    let slot = slot as usize;
    let n = w.slot_net[slot] as usize;
    // `processDirtyPoints` skips buses without a width.
    if w.nets[n].width <= 0 {
        return;
    }
    if drv_equal(w.drv[slot], v) {
        return;
    }
    w.drv[slot] = v;
    update_net(w, s, n);
}

fn update_net(w: &mut Wires, s: &mut Sched, n: usize) {
    let local = w.combine(n);
    let old = w.local[n];
    if local == old {
        return; // nothing that depends on this bus can change
    }
    w.local[n] = local;
    let net = &w.nets[n];
    if net.dep0 == net.dep1 {
        recompute(w, s, n);
        return;
    }
    // Only the threads of the bits whose local value changed can change; the buses sharing
    // such a thread get that bit patched (same result as `ValuedBus.recalculate`).
    let (t0, width) = (net.thr0, net.width);
    let (oe, ou, ov) = old.masks();
    let (ne, nu, nv) = local.masks();
    let mut diff = ((oe ^ ne) | (ou ^ nu) | (ov ^ nv)) as u64;
    if old.width() != width || local.width() != width {
        diff = u64::MAX;
    }
    if width < 64 {
        diff &= (1u64 << width) - 1;
    }
    w.stamp_now = w.stamp_now.wrapping_add(1);
    if w.stamp_now == 0 {
        w.stamp.iter_mut().for_each(|x| *x = 0);
        w.stamp_now = 1;
    }
    let now = w.stamp_now;
    let mut touched = std::mem::take(&mut w.touched);
    touched.clear();
    while diff != 0 {
        let i = diff.trailing_zeros();
        diff &= diff - 1;
        let t = w.net_thr[(t0 + i) as usize] as usize;
        let (was_ok, old_tv) = (w.thr_ok[t], w.thr_val[t]);
        w.thr_ok[t] = false;
        let tv = w.thread_value(t);
        if was_ok && old_tv == tv {
            continue;
        }
        for k in 0..w.threads[t].steps.len() {
            let (m, pos) = w.threads[t].steps[k];
            let mu = m as usize;
            if w.stamp[mu] != now {
                w.stamp[mu] = now;
                touched.push((m, w.val[mu]));
            }
            let mn = &w.nets[mu];
            if mn.dep0 != mn.dep1 {
                w.val[mu] = if mn.width == 1 {
                    tv
                } else {
                    w.val[mu].set(pos, tv)
                };
            }
        }
    }
    for &(m, old_val) in &touched {
        let mu = m as usize;
        let mn = &w.nets[mu];
        if mn.dep0 == mn.dep1 {
            recompute(w, s, mu); // its value does not come from threads
        } else if w.val[mu] != old_val {
            for k in mn.rd0..mn.rd1 {
                s.mark(w.readers[k as usize]);
            }
        }
    }
    w.touched = touched;
}

#[inline]
fn recompute(w: &mut Wires, s: &mut Sched, n: usize) {
    let v = w.value_of(n);
    if v != w.val[n] {
        w.val[n] = v;
        let net = &w.nets[n];
        for k in net.rd0..net.rd1 {
            s.mark(w.readers[k as usize]);
        }
    }
}

/// The fast engine. See the module documentation.
#[derive(Clone, Debug)]
pub struct FastSim {
    instances: Vec<Instance>,
    inst_of_path: std::collections::HashMap<Vec<u32>, u32>,
    ops: Vec<Op>,
    op_of: crate::fxmap::FastMap<(u32, u32), u32>,
    sinks: Vec<Sink>,
    w: Wires,
    s: Sched,
    /// Ops in a combinational cycle (only those can run twice in one settle round).
    cyclic: Vec<bool>,
    /// Pending driven values by time (`Propagator`'s event queue), recycled buffers, the
    /// current time and the number of pending events per driver slot.
    events: Wheel,
    now: u64,
    queued: Vec<u32>,
    /// Strongly connected component of each combinational op (`u32::MAX` for sequential ops).
    scc: Vec<u32>,
    cyc_count: Vec<u32>,
    clocks: Vec<u32>,
    rtcs: Vec<u32>,
    pors: Vec<u32>,
    rtc_last: Option<std::time::Instant>,
    telnets: Vec<u32>,
    tick_count: i32,
    oscillating: bool,
    options: crate::sim::SimOptions,
    out: Vec<(usize, Value, i32)>,
    buf: Vec<Value>,
    /// Statistics: evaluated ops since construction.
    evals: u64,
    /// Native compiled mode (`native.rs`), when enabled.
    native: Option<Box<native::Native>>,
}

fn sub_target<'a>(
    lib: &[&'a Circuit],
    a: &crate::subcircuit::SubAttributes,
) -> Option<&'a Circuit> {
    lib.iter().find(|x| x.is_target_of(a)).copied()
}

fn label_of(c: &Circuit, id: u32) -> String {
    match c.component(id) {
        Some(k) => format!("{} at {} in circuit '{}'", k.name(), k.loc, c.name),
        None => format!("component {id} in circuit '{}'", c.name),
    }
}

/// Walks the state tree to the state of `path`.
fn state_at<'a>(sim: &'a Simulation, path: &[u32]) -> Option<&'a Simulation> {
    let mut s = sim;
    for id in path {
        s = s.child(*id)?;
    }
    Some(s)
}

fn state_at_mut<'a>(sim: &'a mut Simulation, path: &[u32]) -> Option<&'a mut Simulation> {
    let mut s = sim;
    for id in path {
        s = s.children.get_mut(id)?;
    }
    Some(s)
}

/// Whether components of this kind are sequential (evaluated at the end of a settle round).
fn is_seq(k: &Kind) -> bool {
    matches!(
        k,
        Kind::Register(_)
            | Kind::Counter(_)
            | Kind::FlipFlop(..)
            | Kind::Ram(_)
            | Kind::Tty(_)
            | Kind::ShiftReg(_)
            | Kind::DotMatrix(_)
            | Kind::Random(_)
            | Kind::Keyboard(_)
            | Kind::Telnet(_)
            | Kind::Video(_)
    )
}

struct Builder<'a> {
    lib: &'a [&'a Circuit],
    fs: FastSim,
    /// (net global, conns) of every bus, to lay out driver slots.
    slot_of: crate::fxmap::FastMap<(u32, u32, Location), u32>,
}

impl<'a> Builder<'a> {
    fn net_at(&self, inst: u32, loc: Location) -> u32 {
        let i = &self.fs.instances[inst as usize];
        i.bus_at.get(&loc).map_or(NO, |b| i.net_base + b)
    }

    fn slot_at(&self, inst: u32, comp: u32, loc: Location) -> u32 {
        self.slot_of.get(&(inst, comp, loc)).copied().unwrap_or(NO)
    }

    /// Adds the nets of one state (and recursively its substates).
    fn add_instance(
        &mut self,
        c: &'a Circuit,
        st: &Simulation,
        path: Vec<u32>,
        parent: Option<(u32, u32)>,
    ) -> Result<u32, Unsupported> {
        let ws = st.wire.as_ref().ok_or_else(|| {
            Unsupported(format!(
                "circuit '{}' has not been propagated yet (no wire state)",
                c.name
            ))
        })?;
        if ws.version != c.version() {
            return Err(Unsupported(format!(
                "the simulation of circuit '{}' is out of date",
                c.name
            )));
        }
        let inst = self.fs.instances.len() as u32;
        let net_base = self.fs.w.nets.len() as u32;
        let thr_base = self.fs.w.threads.len() as u32;
        let mut bus_at = crate::fxmap::FastMap::default();
        for (l, b) in &ws.bus_at {
            bus_at.insert(*l, *b as u32);
        }
        for t in &ws.threads {
            self.fs.w.threads.push(Thread {
                steps: t
                    .steps
                    .iter()
                    .map(|(b, p)| (net_base + *b as u32, *p))
                    .collect(),
                pull_up: t.pull_up,
                pull_down: t.pull_down,
                pull_error: t.pull_error,
            });
        }
        for (bi, vb) in ws.buses.iter().enumerate() {
            let w = &mut self.fs.w;
            let conn0 = w.drv.len() as u32;
            for bc in &vb.conns {
                let slot = w.drv.len() as u32;
                self.slot_of.entry((inst, bc.comp, bc.loc)).or_insert(slot);
                w.drv.push(from_opt(bc.driven));
                w.slot_net.push(net_base + bi as u32);
            }
            let thr0 = w.net_thr.len() as u32;
            if let Some(ids) = &vb.threads {
                w.net_thr.extend(ids.iter().map(|t| thr_base + *t as u32));
            }
            let thr1 = w.net_thr.len() as u32;
            let dep0 = w.deps.len() as u32;
            w.deps
                .extend(vb.dependents.iter().map(|d| net_base + *d as u32));
            let dep1 = w.deps.len() as u32;
            w.nets.push(Net {
                width: vb.width,
                pull: vb.pull,
                conn0,
                conn1: w.drv.len() as u32,
                d0: 0,
                d1: 0,
                thr0,
                thr1,
                dep0,
                dep1,
                rd0: 0,
                rd1: 0,
            });
            w.val.push(vb.bus_val.unwrap_or(Value::NIL));
            w.local.push(vb.local_driven.unwrap_or(Value::NIL));
        }
        self.fs.instances.push(Instance {
            path: path.clone(),
            circuit: c.name.clone(),
            lib_key: c.lib_key.clone(),
            version: c.version(),
            net_base,
            bus_at,
        });
        self.fs.inst_of_path.insert(path.clone(), inst);
        for comp in &c.components {
            let ports: Vec<crate::circuit::PortInfo> = c.comp_ports(comp).to_vec();
            let ins: Box<[u32]> = ports.iter().map(|p| self.net_at(inst, p.loc)).collect();
            let outs: Box<[u32]> = ports
                .iter()
                .map(|p| self.slot_at(inst, comp.id, p.loc))
                .collect();
            let mut connected: Box<[bool]> = Box::new([]);
            let st_new = match &comp.kind {
                // structural / inert
                Kind::Pull(_)
                | Kind::Splitter(_)
                | Kind::Tunnel(_)
                | Kind::Text(_)
                | Kind::Image(_)
                | Kind::NoConnect(_)
                | Kind::Opaque(_) => continue,
                // constant drivers: their (imported) driven value never changes
                Kind::Power(_) | Kind::Ground(_) | Kind::Constant(_) => continue,
                // sinks: derived from the nets when storing
                Kind::Probe(_)
                | Kind::Led(_)
                | Kind::SevenSeg(_)
                | Kind::HexDigit(_)
                | Kind::Buzzer(_) => {
                    self.fs.sinks.push(Sink {
                        kind: comp.kind.clone(),
                        inst,
                        comp: comp.id,
                        ins,
                    });
                    continue;
                }
                Kind::Pin(a) => {
                    if a.output {
                        self.fs.sinks.push(Sink {
                            kind: comp.kind.clone(),
                            inst,
                            comp: comp.id,
                            ins: ins.clone(),
                        });
                        if let Some((pinst, pcomp)) = parent {
                            // the parent port of this output pin
                            self.add_sub_out(c, inst, comp.id, ins[0], pinst, pcomp)?;
                        }
                        continue;
                    }
                    let state = st.pins.get(&comp.id).copied().unwrap_or_else(|| {
                        let v = if a.tristate {
                            Value::create_unknown(a.width)
                        } else {
                            Value::create_known_width(a.width.width(), a.initial as i64)
                        };
                        PinState {
                            found: v,
                            intended: v,
                        }
                    });
                    self.fs.sinks.push(Sink {
                        kind: comp.kind.clone(),
                        inst,
                        comp: comp.id,
                        ins: ins.clone(),
                    });
                    match parent {
                        Some((pinst, pcomp)) => {
                            let src = self.parent_port_net(c, comp.id, pinst, pcomp)?;
                            self.push_op(Op {
                                kind: comp.kind.clone(),
                                st: St::Pin { state, child: true },
                                inst,
                                comp: comp.id,
                                ins: Box::new([src, ins[0]]),
                                outs,
                                listen: Box::new([src, ins[0]]),
                                connected,
                                seq: false,
                            });
                        }
                        None => self.push_op(Op {
                            kind: comp.kind.clone(),
                            st: St::Pin {
                                state,
                                child: false,
                            },
                            inst,
                            comp: comp.id,
                            ins: Box::new([ins[0]]),
                            outs,
                            listen: Box::new([ins[0]]),
                            connected,
                            seq: false,
                        }),
                    }
                    continue;
                }
                Kind::Subcircuit(a) => {
                    let cc = sub_target(self.lib, a).ok_or_else(|| {
                        Unsupported(format!(
                            "{}: the circuit '{}' is missing",
                            label_of(c, comp.id),
                            a.name
                        ))
                    })?;
                    let child = st.child(comp.id).ok_or_else(|| {
                        Unsupported(format!(
                            "{}: subcircuit state not created yet",
                            label_of(c, comp.id)
                        ))
                    })?;
                    let mut p = path.clone();
                    p.push(comp.id);
                    self.add_instance(cc, child, p, Some((inst, comp.id)))?;
                    continue;
                }
                Kind::Gate(..) => {
                    connected = ports
                        .iter()
                        .map(|p| c.is_connected(p.loc, comp.id))
                        .collect();
                    St::None
                }
                Kind::Plexer(_, a) => {
                    let inputs = a.inputs() as usize;
                    connected =
                        Box::new([a.enable && c.is_connected(ports[inputs + 1].loc, comp.id)]);
                    St::None
                }
                Kind::Not(_)
                | Kind::Buffer(_)
                | Kind::CtlBuffer(..)
                | Kind::Extender(_)
                | Kind::BitSelector(_)
                | Kind::Priority(_)
                | Kind::Arith(..)
                | Kind::Fp(..)
                | Kind::BitAdder(_)
                | Kind::BitFinder(_)
                | Kind::Pla(_)
                | Kind::Transistor(_)
                | Kind::TransGate(_)
                | Kind::Rtc(_) => St::None,
                Kind::Register(_) | Kind::Counter(_) => St::Ff(st.ffs.get(&comp.id).copied()),
                Kind::FlipFlop(..) => {
                    let (a, b) = st
                        .ffs
                        .get(&comp.id)
                        .copied()
                        .unwrap_or((Value::FALSE, Value::FALSE));
                    St::FlipFlop(a, b)
                }
                Kind::Ram(a) | Kind::Rom(a) => St::Mem(Box::new(
                    st.mems.get(&comp.id).cloned().unwrap_or_else(|| {
                        if a.is_rom {
                            crate::std::ram::MemState::new_rom(a)
                        } else {
                            crate::std::ram::MemState::new_ram(a)
                        }
                    }),
                )),
                Kind::Tty(a) => {
                    St::Tty(Box::new(st.ttys.get(&comp.id).cloned().unwrap_or_else(
                        || crate::std::tty::TtyState::new(a.rows, a.cols),
                    )))
                }
                Kind::ShiftReg(a) => {
                    St::Shift(Box::new(st.srs.get(&comp.id).cloned().unwrap_or_else(
                        || crate::std::shiftreg::ShiftData::new(a.width, a.length),
                    )))
                }
                Kind::DotMatrix(a) => St::Mat(Box::new(
                    st.mats.get(&comp.id).cloned().unwrap_or_else(|| {
                        crate::std::dotmatrix::MatrixState::new(
                            a.rows.width(),
                            a.cols.width(),
                            i64::from(st.tick_count()),
                        )
                    }),
                )),
                Kind::Clock(a) => {
                    St::Clock(st.clocks.get(&comp.id).copied().unwrap_or_else(|| {
                        let mut sending = Value::UNKNOWN;
                        wiring::clock_update_tick(&mut sending, st.tick_count(), a);
                        sending
                    }))
                }
                Kind::Button(a) => St::Button(match st.io.get(&comp.id) {
                    Some(IoData::Value(v)) => *v,
                    _ => crate::std::io::button_default(a),
                }),
                Kind::Dip(a) => {
                    let n = a.size.width();
                    St::Dip(match st.io.get(&comp.id) {
                        Some(IoData::Dip(v, size)) if *size == n => *v,
                        Some(IoData::Dip(v, _)) => *v & crate::std::io::dip_mask(n),
                        _ => crate::std::io::dip_initial(a),
                    })
                }
                Kind::Joystick(_) => St::Stick(st.stick_pos(comp.id)),
                Kind::Random(a) => St::Rng(Box::new(
                    st.rngs
                        .get(&comp.id)
                        .cloned()
                        .unwrap_or_else(|| crate::std::random::RandomData::new(a.seed)),
                )),
                Kind::Keyboard(a) => St::Kbd(Box::new(
                    st.kbds
                        .get(&comp.id)
                        .map(|d| d.borrow().clone())
                        .unwrap_or_else(|| crate::std::tty::KeyboardData::new(a.buflen)),
                )),
                Kind::Telnet(_) => St::Telnet(st.telnets.get(&comp.id).cloned()),
                Kind::Video(a) => St::Video(Box::new(
                    st.videos
                        .get(&comp.id)
                        .cloned()
                        .unwrap_or_else(|| crate::std::video::VideoState::for_attrs(a)),
                )),
                Kind::Por(a) => St::Por(Box::new(
                    st.pors
                        .get(&comp.id)
                        .cloned()
                        .unwrap_or_else(|| crate::std::por::PorState::new(a)),
                )),
            };
            let seq = is_seq(&comp.kind);
            let listen: Box<[u32]> = ports
                .iter()
                .zip(ins.iter())
                .filter(|(p, n)| p.ty != crate::circuit::PortType::Output && **n != NO)
                .map(|(_, n)| *n)
                .collect();
            self.push_op(Op {
                kind: comp.kind.clone(),
                st: st_new,
                inst,
                comp: comp.id,
                ins,
                outs,
                listen,
                connected,
                seq,
            });
        }
        Ok(inst)
    }

    fn push_op(&mut self, op: Op) {
        let i = self.fs.ops.len() as u32;
        if matches!(op.kind, Kind::Clock(_)) {
            self.fs.clocks.push(i);
        }
        if matches!(op.kind, Kind::Rtc(_)) {
            self.fs.rtcs.push(i);
        }
        if matches!(op.kind, Kind::Por(_)) {
            self.fs.pors.push(i);
        }
        if matches!(op.kind, Kind::Telnet(_)) {
            self.fs.telnets.push(i);
        }
        self.fs.ops.push(op);
    }

    /// The parent's net at the subcircuit port that corresponds to pin `pin_id`.
    fn parent_port_net(
        &self,
        c: &Circuit,
        pin_id: u32,
        pinst: u32,
        pcomp: u32,
    ) -> Result<u32, Unsupported> {
        let (pc, i) = self.parent_port(c, pin_id, pinst, pcomp)?;
        let comp = pc.component(pcomp).unwrap();
        let loc = pc.comp_ports(comp)[i].loc;
        Ok(self.net_at(pinst, loc))
    }

    fn parent_port(
        &self,
        c: &Circuit,
        pin_id: u32,
        pinst: u32,
        pcomp: u32,
    ) -> Result<(&'a Circuit, usize), Unsupported> {
        let pi = &self.fs.instances[pinst as usize];
        let pc = self
            .lib
            .iter()
            .find(|x| x.name == pi.circuit && x.lib_key == pi.lib_key)
            .copied()
            .ok_or_else(|| Unsupported(format!("circuit '{}' is missing", pi.circuit)))?;
        let Some(Kind::Subcircuit(a)) = pc.component(pcomp).map(|k| &k.kind) else {
            return Err(Unsupported(format!("bad subcircuit in '{}'", pc.name)));
        };
        let i = a
            .info
            .pins
            .iter()
            .position(|p| *p == pin_id)
            .ok_or_else(|| {
                Unsupported(format!(
                    "{}: pin has no port on its subcircuit instance",
                    label_of(c, pin_id)
                ))
            })?;
        if i >= pc.comp_ports(pc.component(pcomp).unwrap()).len() {
            return Err(Unsupported(format!(
                "{}: port list out of date",
                label_of(c, pin_id)
            )));
        }
        Ok((pc, i))
    }

    fn add_sub_out(
        &mut self,
        c: &Circuit,
        inst: u32,
        pin_id: u32,
        child_net: u32,
        pinst: u32,
        pcomp: u32,
    ) -> Result<(), Unsupported> {
        let (pc, i) = self.parent_port(c, pin_id, pinst, pcomp)?;
        let comp = pc.component(pcomp).unwrap();
        let loc = pc.comp_ports(comp)[i].loc;
        let slot = self.slot_at(pinst, pcomp, loc);
        self.push_op(Op {
            kind: comp.kind.clone(),
            st: St::SubOut,
            inst,
            comp: pin_id,
            ins: Box::new([child_net]),
            outs: Box::new([slot]),
            listen: Box::new([child_net]),
            connected: Box::new([]),
            seq: false,
        });
        Ok(())
    }
}

/// `Comparator.propagate` for two fully defined inputs of the same width: the bit scan of
/// `arith::compare` (top bit swapped when signed) is a signed/unsigned integer comparison.
/// Returns `None` when the general (bit by bit) code must run. Checked against `arith::propagate`
/// by `comparator_fast_matches_std`.
fn comparator_fast(
    a: &crate::std::arith::ArithAttributes,
    x: Value,
    y: Value,
) -> Option<(Value, Value, Value)> {
    let w = x.width();
    if w <= 0 || w != y.width() || !x.is_fully_defined() || !y.is_fully_defined() {
        return None;
    }
    let signed = a.mode != crate::std::arith::Mode::Unsigned;
    let (xv, yv) = (x.to_long_value(), y.to_long_value());
    let ord = if signed {
        let sh = 64 - w as u32;
        ((xv << sh) >> sh).cmp(&((yv << sh) >> sh))
    } else {
        let mask = if w == 64 { u64::MAX } else { (1u64 << w) - 1 };
        ((xv as u64) & mask).cmp(&((yv as u64) & mask))
    };
    let b = |c: bool| if c { Value::TRUE } else { Value::FALSE };
    Some((
        b(ord == std::cmp::Ordering::Greater),
        b(ord == std::cmp::Ordering::Equal),
        b(ord == std::cmp::Ordering::Less),
    ))
}

thread_local! {
    /// Reused output list for the components whose propagate appends (port, value) pairs.
    static SCRATCH: std::cell::RefCell<Vec<(usize, Value)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Evaluates one op on the current net values; outputs go to `out` as (port, value).
fn eval_op(
    op: &mut Op,
    w: &Wires,
    tick: i32,
    gue: bool,
    out: &mut Vec<(usize, Value, i32)>,
    buf: &mut Vec<Value>,
) {
    let Op {
        kind,
        st,
        ins,
        connected,
        ..
    } = op;
    let rd = |i: usize| w.get(ins[i]);
    match (&*kind, st) {
        (_, St::SubOut) => out.push((0, rd(0), 1)),
        (Kind::Pin(a), St::Pin { state, child }) => {
            let own = if *child { rd(1) } else { rd(0) };
            if *child {
                let mut v = rd(0);
                if v == Value::NIL {
                    v = Value::create_unknown(a.width);
                }
                state.intended = v;
            }
            let intended = state.intended;
            let drive = if intended == Value::NIL {
                Value::create_unknown(a.width)
            } else {
                match a.pull {
                    Some(true) => intended.pull_each_bit_towards(Value::TRUE),
                    Some(false) => intended.pull_each_bit_towards(Value::FALSE),
                    None => intended,
                }
            };
            // `Pin.propagate`: only when the pin's net shows another value
            if drive != own {
                out.push((0, drive, 1));
            }
        }
        (Kind::Gate(k, a), _) => {
            let n = ins.len();
            let mut arr: [Option<Value>; 40] = [None; 40];
            let mut heap: Vec<Option<Value>> = Vec::new();
            let pv: &mut [Option<Value>] = if n <= 40 {
                &mut arr[..n]
            } else {
                heap.resize(n, None);
                &mut heap
            };
            for (i, p) in pv.iter_mut().enumerate() {
                if connected[i] {
                    *p = Some(w.get(ins[i]));
                }
            }
            out.push((0, gates::propagate_with(*k, a, pv, gue, buf), gates::DELAY));
        }
        (Kind::Not(a), _) => out.push((0, gates::not_propagate(a, rd(1), gue), gates::DELAY)),
        (Kind::Buffer(a), _) => out.push((
            0,
            crate::std::buffers::buffer_propagate(a, rd(1), gue),
            gates::DELAY,
        )),
        (Kind::CtlBuffer(inv, a), _) => {
            let control = rd(2);
            let input = if control == Value::TRUE {
                rd(1)
            } else {
                Value::NIL
            };
            out.push((
                0,
                crate::std::buffers::ctl_propagate(*inv, a, control, input, gue),
                gates::DELAY,
            ));
        }
        (Kind::Plexer(plexers::PlexKind::Mux, a), _) => {
            let (p, v) = plexers::mux_output(a, &rd, connected[0]);
            out.push((p, v, plexers::DELAY));
        }
        (Kind::Plexer(k, a), _) => SCRATCH.with_borrow_mut(|outs| {
            outs.clear();
            plexers::propagate_into(*k, a, &rd, connected[0], outs);
            out.extend(outs.iter().map(|&(i, v)| (i, v, plexers::DELAY)));
        }),
        (Kind::Extender(a), _) => {
            let extra = if a.ty == crate::std::misc::ExtType::Input {
                Some(rd(2))
            } else {
                None
            };
            out.push((0, crate::std::misc::extender_propagate(a, rd(1), extra), 1));
        }
        (Kind::BitSelector(a), _) => out.push((
            0,
            crate::std::misc::bitsel_propagate(a, rd(1), rd(2)),
            plexers::DELAY,
        )),
        (Kind::Priority(a), _) => out.extend(
            crate::std::misc::priority_propagate(a, &rd)
                .into_iter()
                .map(|(i, v)| (i, v, plexers::DELAY)),
        ),
        (Kind::Arith(crate::std::arith::ArithKind::Comparator, a), _)
            if comparator_fast(a, rd(0), rd(1)).is_some() =>
        {
            use crate::std::arith::{EQ, GT, LT};
            let (gt, eq, lt) = comparator_fast(a, rd(0), rd(1)).unwrap();
            let d = a.width.width() + 2;
            out.push((GT, gt, d));
            out.push((EQ, eq, d));
            out.push((LT, lt, d));
        }
        (Kind::Arith(crate::std::arith::ArithKind::Adder, a), _) => {
            // `arith::propagate` (Adder) without its result vector
            use crate::std::arith::{C_IN, C_OUT, IN0, IN1, OUT};
            let (sum, cout) = crate::std::arith::compute_sum(a.width, rd(IN0), rd(IN1), rd(C_IN));
            let delay = a.width.width() + 2;
            out.push((OUT, sum, delay));
            out.push((C_OUT, cout, delay));
        }
        (Kind::Fp(k, a), _) => out.extend(crate::std::fparith::propagate(*k, a, &rd)),
        (Kind::Arith(k, a), _) => crate::std::arith::propagate_into(*k, a, &rd, out),
        (Kind::BitAdder(a), _) => {
            let (v, d) = crate::std::arith::bit_adder_propagate(a, &rd);
            out.push((0, v, d));
        }
        (Kind::BitFinder(a), _) => {
            let (p, i, d) = crate::std::arith::bit_finder_propagate(a, rd(2));
            out.push((0, p, d));
            out.push((1, i, d));
        }
        (Kind::Pla(a), _) => out.push((1, crate::std::pla::propagate(a, rd(0)), 1)),
        (Kind::Transistor(a), _) => out.push((
            0,
            crate::std::transistor::transistor_output(a, rd(2), rd(1)),
            1,
        )),
        (Kind::TransGate(a), _) => out.push((
            0,
            crate::std::transistor::transgate_output(a, rd(1), rd(2), rd(3)),
            1,
        )),
        (Kind::Rtc(a), _) => out.push((
            0,
            Value::create_known(BitWidth::create(64), crate::std::rtc::now_value(a)),
            0,
        )),
        (Kind::Por(_), St::Por(p)) => {
            out.push((0, Value::create_known(BitWidth::ONE, p.output()), 0))
        }
        (Kind::Clock(_), St::Clock(sending)) => {
            // `Clock.propagate`: only when the net shows another value
            if rd(0) != *sending {
                out.push((0, *sending, 1));
            }
        }
        (Kind::Button(_), St::Button(v)) => out.push((0, *v, 1)),
        (Kind::Dip(a), St::Dip(pins)) => {
            for i in 0..a.size.width() {
                let v = if *pins & 1i32.wrapping_shl(i as u32) != 0 {
                    Value::TRUE
                } else {
                    Value::FALSE
                };
                out.push((i as usize, v, 1));
            }
        }
        (Kind::Joystick(a), St::Stick(pos)) => {
            let [vx, vy] = crate::std::dotmatrix::joystick_propagate(a, *pos);
            out.push((0, vx, 1));
            out.push((1, vy, 1));
        }
        (Kind::Register(a), St::Ff(state)) => {
            let (value, last) = register::propagate(
                a,
                *state,
                rd(register::CK),
                rd(register::CLR),
                rd(register::EN),
                rd(register::IN),
            );
            *state = Some((value, last));
            out.push((register::OUT, value, register::DELAY));
        }
        (Kind::Counter(a), St::Ff(state)) => {
            let res = crate::std::counter::propagate(a, *state, &rd);
            *state = Some((res.value, res.last_clock));
            if let Some((v, carry)) = res.outputs {
                use crate::std::counter::{CARRY, DELAY, OUT};
                out.push((OUT, v, DELAY));
                out.push((CARRY, if carry { Value::TRUE } else { Value::FALSE }, DELAY));
            }
        }
        (Kind::FlipFlop(k, a), St::FlipFlop(cur, last)) => {
            let n = k.num_inputs();
            let triggered = memory::update_clock(last, rd(n), a.trigger);
            let reset = rd(n + 3);
            let preset = rd(n + 4);
            if reset == Value::TRUE {
                *cur = Value::FALSE;
            } else if preset == Value::TRUE {
                *cur = Value::TRUE;
            } else if triggered {
                let inputs = [rd(0), if n > 1 { rd(1) } else { Value::NIL }];
                let new_val = k.compute_value(&inputs[..n], *cur);
                if new_val == Value::TRUE || new_val == Value::FALSE {
                    *cur = new_val;
                }
            }
            out.push((n + 1, *cur, memory::DELAY));
            out.push((n + 2, cur.not(), memory::DELAY));
        }
        (Kind::Ram(a) | Kind::Rom(a), St::Mem(m)) => {
            m.sync_dimensions(a);
            SCRATCH.with_borrow_mut(|outs| {
                outs.clear();
                if a.is_rom {
                    crate::std::ram::propagate_rom_into(a, m, &rd, outs);
                } else {
                    crate::std::ram::propagate_ram_into(a, m, &rd, outs);
                }
                out.extend(outs.iter().map(|&(i, v)| (i, v, crate::std::ram::DELAY)));
            });
        }
        (Kind::Tty(a), St::Tty(t)) => crate::std::tty::tty_propagate(a, t, &rd),
        (Kind::Video(a), St::Video(v)) => crate::std::video::propagate(a, v, &rd),
        (Kind::ShiftReg(a), St::Shift(d)) => out.extend(
            crate::std::shiftreg::propagate(a, d, &rd)
                .into_iter()
                .map(|(i, v)| (i, v, crate::std::shiftreg::DELAY)),
        ),
        (Kind::Random(a), St::Rng(d)) => out.push((
            0,
            crate::std::random::propagate(a, d, &rd),
            crate::std::random::DELAY,
        )),
        (Kind::Keyboard(a), St::Kbd(d)) => {
            let (o, avl) = crate::std::tty::keyboard_propagate(a, d, &rd);
            out.push((crate::std::tty::KB_OUT, o, crate::std::tty::KB_DELAY0));
            out.push((crate::std::tty::KB_AVL, avl, crate::std::tty::KB_DELAY1));
        }
        (Kind::DotMatrix(a), St::Mat(m)) => {
            crate::std::dotmatrix::matrix_propagate(a, m, i64::from(tick), &rd)
        }
        (Kind::Telnet(a), St::Telnet(cur)) => {
            use crate::std::telnet::{server, AVAIL, OUT};
            // `Telnet.getData`, as in `Simulation::propagate_component`
            let srv = match cur {
                Some((s, _)) if s.port == a.port => {
                    if s.buffer_size() != a.buflen {
                        s.set_buffer_size(a.buflen);
                    }
                    s.clone()
                }
                _ => match server(a.port, a.buflen) {
                    Ok(s) => {
                        let seen = s.received.load(std::sync::atomic::Ordering::SeqCst);
                        *cur = Some((s.clone(), seen));
                        s
                    }
                    Err(e) => {
                        eprintln!("Telnet: cannot open port {}: {e}", a.port);
                        return;
                    }
                },
            };
            let (o, avail) = srv.propagate(a, &rd);
            out.push((AVAIL, avail, 0));
            out.push((OUT, o, 0));
        }
        _ => unreachable!("fast mode op without evaluator"),
    }
}

impl FastSim {
    /// Compiles the settled state `sim` of `root` (with the project's circuits in `lib`) into a
    /// fast engine and loads its state. Fails with a reason when a component cannot be
    /// simulated in fast mode or `sim` has not been propagated; keep using `sim` then.
    pub fn new(root: &Circuit, lib: &[&Circuit], sim: &Simulation) -> Result<FastSim, Unsupported> {
        if sim.is_oscillating() {
            return Err(Unsupported(
                "the circuit oscillates (the accurate engine did not settle); fast mode starts \
                 from a settled state"
                    .into(),
            ));
        }
        if sim.has_pending_work() {
            return Err(Unsupported(
                "the simulation is not settled (call propagate first)".into(),
            ));
        }
        let mut fs = empty_fast();
        fs.tick_count = sim.tick_count();
        fs.oscillating = sim.is_oscillating();
        fs.options = sim.options();
        // `lib` must contain `root` for the parent lookups of subcircuit pins.
        let mut all: Vec<&Circuit> = lib.to_vec();
        if !all.iter().any(|x| std::ptr::eq(*x, root)) {
            all.push(root);
        }
        let mut b = Builder {
            lib: &all,
            fs,
            slot_of: Default::default(),
        };
        b.add_instance(root, sim, Vec::new(), None)?;
        let mut fs = b.fs;
        fs.rtc_last = sim.rtc_last_poll();
        fs.finish();
        fs.load_values();
        Ok(fs)
    }

    /// Levelizes the combinational ops, builds the reader lists and the scheduler.
    fn finish(&mut self) {
        let n = self.ops.len();
        // readers per net (before renumbering)
        let nn = self.w.nets.len();
        let mut rd_of: Vec<Vec<u32>> = vec![Vec::new(); nn];
        for (i, op) in self.ops.iter().enumerate() {
            for &net in op.listen.iter() {
                if net != NO {
                    let v = &mut rd_of[net as usize];
                    if v.last() != Some(&(i as u32)) {
                        v.push(i as u32);
                    }
                }
            }
        }
        // successors of combinational ops
        let succ = |u: usize, ops: &Vec<Op>, w: &Wires, out: &mut Vec<u32>| {
            out.clear();
            for &slot in ops[u].outs.iter() {
                if slot == NO {
                    continue;
                }
                let net = w.slot_net[slot as usize] as usize;
                let nt = &w.nets[net];
                let visit = |m: usize, out: &mut Vec<u32>| {
                    for &r in &rd_of[m] {
                        if !ops[r as usize].seq {
                            out.push(r);
                        }
                    }
                };
                visit(net, out);
                for k in nt.dep0..nt.dep1 {
                    visit(w.deps[k as usize] as usize, out);
                }
            }
            out.sort_unstable();
            out.dedup();
        };
        let mut adj: Vec<Vec<u32>> = vec![Vec::new(); n];
        let mut tmp = Vec::new();
        for (u, a) in adj.iter_mut().enumerate() {
            if !self.ops[u].seq {
                succ(u, &self.ops, &self.w, &mut tmp);
                a.extend_from_slice(&tmp);
            }
        }
        // Tarjan (iterative); SCCs come out in reverse topological order.
        let mut index = vec![u32::MAX; n];
        let mut low = vec![0u32; n];
        let mut on = vec![false; n];
        let mut stack: Vec<u32> = Vec::new();
        let mut sccs: Vec<Vec<u32>> = Vec::new();
        let mut next = 0u32;
        let mut call: Vec<(u32, usize)> = Vec::new();
        for root in 0..n {
            if self.ops[root].seq || index[root] != u32::MAX {
                continue;
            }
            call.push((root as u32, 0));
            index[root] = next;
            low[root] = next;
            next += 1;
            stack.push(root as u32);
            on[root] = true;
            while let Some(&mut (v, ref mut ei)) = call.last_mut() {
                let v = v as usize;
                if *ei < adj[v].len() {
                    let wv = adj[v][*ei] as usize;
                    *ei += 1;
                    if index[wv] == u32::MAX {
                        index[wv] = next;
                        low[wv] = next;
                        next += 1;
                        stack.push(wv as u32);
                        on[wv] = true;
                        call.push((wv as u32, 0));
                    } else if on[wv] {
                        low[v] = low[v].min(index[wv]);
                    }
                } else {
                    call.pop();
                    if let Some(&(p, _)) = call.last() {
                        low[p as usize] = low[p as usize].min(low[v]);
                    }
                    if low[v] == index[v] {
                        let mut comp = Vec::new();
                        loop {
                            let x = stack.pop().unwrap();
                            on[x as usize] = false;
                            comp.push(x);
                            if x as usize == v {
                                break;
                            }
                        }
                        sccs.push(comp);
                    }
                }
            }
        }
        let mut order: Vec<u32> = Vec::with_capacity(n);
        let mut cyclic_old = vec![false; n];
        let mut scc_old = vec![u32::MAX; n];
        for (si, comp) in sccs.iter().rev().enumerate() {
            let cyc = comp.len() > 1 || adj[comp[0] as usize].contains(&comp[0]);
            for &x in comp.iter().rev() {
                cyclic_old[x as usize] = cyc;
                scc_old[x as usize] = si as u32;
                order.push(x);
            }
        }
        let ncomb = n as u32;
        self.queued = vec![0; self.w.drv.len()];
        for (i, op) in self.ops.iter().enumerate() {
            if op.seq {
                order.push(i as u32);
            }
        }
        let mut new_of = vec![0u32; n];
        for (new, &old) in order.iter().enumerate() {
            new_of[old as usize] = new as u32;
        }
        let mut old_ops: Vec<Option<Op>> = std::mem::take(&mut self.ops)
            .into_iter()
            .map(Some)
            .collect();
        self.ops = order
            .iter()
            .map(|&o| old_ops[o as usize].take().unwrap())
            .collect();
        self.cyclic = order.iter().map(|&o| cyclic_old[o as usize]).collect();
        self.scc = order.iter().map(|&o| scc_old[o as usize]).collect();
        self.cyc_count = vec![0; n];
        for c in self
            .clocks
            .iter_mut()
            .chain(self.rtcs.iter_mut())
            .chain(self.pors.iter_mut())
            .chain(self.telnets.iter_mut())
        {
            *c = new_of[*c as usize];
        }
        self.op_of.clear();
        for (i, op) in self.ops.iter().enumerate() {
            if !matches!(op.st, St::SubOut) {
                self.op_of.insert((op.inst, op.comp), i as u32);
            }
        }
        // drivable connections per net: op outputs and anything driven at load (constants)
        let mut drivable = vec![false; self.w.drv.len()];
        for op in &self.ops {
            for &slot in op.outs.iter() {
                if slot != NO {
                    drivable[slot as usize] = true;
                }
            }
        }
        for (k, d) in self.w.drv.iter().enumerate() {
            if dopt(*d).is_some() {
                drivable[k] = true;
            }
        }
        self.w.dlist.clear();
        for net in self.w.nets.iter_mut() {
            net.d0 = self.w.dlist.len() as u32;
            for k in net.conn0..net.conn1 {
                if drivable[k as usize] {
                    self.w.dlist.push(k);
                }
            }
            net.d1 = self.w.dlist.len() as u32;
        }
        // readers in new numbering, CSR
        self.w.readers.clear();
        for (net, list) in rd_of.iter().enumerate() {
            let rd0 = self.w.readers.len() as u32;
            let mut l: Vec<u32> = list.iter().map(|o| new_of[*o as usize]).collect();
            l.sort_unstable();
            self.w.readers.extend(l);
            self.w.nets[net].rd0 = rd0;
            self.w.nets[net].rd1 = self.w.readers.len() as u32;
        }
        let words = (ncomb as usize).div_ceil(64);
        self.s = Sched {
            bits: vec![0; words],
            lo: words,
            seq_flag: vec![false; n],
            seq_list: Vec::new(),
            ncomb,
        };
        let nt = self.w.threads.len();
        self.w.thr_val = vec![Value::UNKNOWN; nt];
        self.w.thr_ok = vec![false; nt];
        self.w.stamp = vec![0; self.w.nets.len()];
    }

    /// Recomputes every net from its drivers; nets whose value differs from the imported one
    /// get their readers marked (only happens when the imported state was not consistent).
    fn load_values(&mut self) {
        for t in self.w.thr_ok.iter_mut() {
            *t = false;
        }
        for n in 0..self.w.nets.len() {
            self.w.local[n] = self.w.combine(n);
        }
        for n in 0..self.w.nets.len() {
            recompute(&mut self.w, &mut self.s, n);
        }
    }

    /// Whether the engine still matches the circuits (no structural edit since `new`).
    pub fn is_current(&self, root: &Circuit, lib: &[&Circuit]) -> bool {
        self.instances.iter().all(|i| {
            if i.path.is_empty() {
                return root.name == i.circuit && root.version() == i.version;
            }
            lib.iter()
                .chain(std::iter::once(&root))
                .any(|c| c.name == i.circuit && c.lib_key == i.lib_key && c.version() == i.version)
        })
    }

    /// Number of (nets, ops, combinational ops, ops in combinational cycles, evaluations so far).
    pub fn stats(&self) -> (usize, usize, usize, usize, u64) {
        (
            self.w.nets.len(),
            self.ops.len(),
            self.s.ncomb as usize,
            self.cyclic.iter().filter(|c| **c).count(),
            self.evals,
        )
    }

    /// The combinational loops (ops of one strongly connected component), largest first, as
    /// (instance path, component id, factory name) lists. Diagnostics only.
    pub fn loops(&self) -> Vec<Vec<(Vec<u32>, u32, String)>> {
        let mut by: std::collections::BTreeMap<u32, Vec<(Vec<u32>, u32, String)>> =
            Default::default();
        for (i, op) in self.ops.iter().enumerate() {
            if self.cyclic[i] {
                let name = if matches!(op.st, St::SubOut) {
                    "subcircuit output".to_string()
                } else {
                    kind_name(&op.kind)
                };
                by.entry(self.scc[i]).or_default().push((
                    self.instances[op.inst as usize].path.clone(),
                    op.comp,
                    name,
                ));
            }
        }
        let mut v: Vec<_> = by.into_values().collect();
        v.sort_by_key(|l| std::cmp::Reverse(l.len()));
        v
    }

    pub fn tick_count(&self) -> i32 {
        self.tick_count
    }

    /// Whether the last `propagate` stopped on a loop that did not settle within `simlimit`.
    pub fn is_oscillating(&self) -> bool {
        self.oscillating
    }

    /// True when a Real-Time Clock exists (keep propagating so it keeps counting).
    pub fn rtc_pending(&self) -> bool {
        !self.rtcs.is_empty()
    }

    /// True when a Telnet part has an open server (keep propagating to notice received bytes),
    /// like `Simulation::telnet_pending`.
    pub fn telnet_pending(&self) -> bool {
        self.telnets
            .iter()
            .any(|&i| matches!(self.ops[i as usize].st, St::Telnet(Some(_))))
    }

    /// `Simulation::telnet_poll`: parts whose server received bytes since they last looked are
    /// re-run (Java's `TelnetServer.dataReceived` -> `fireInvalidated`).
    fn telnet_poll(&mut self) {
        for k in 0..self.telnets.len() {
            let i = self.telnets[k];
            if let St::Telnet(Some((srv, seen))) = &mut self.ops[i as usize].st {
                let n = srv.received.load(std::sync::atomic::Ordering::SeqCst);
                if n != *seen {
                    *seen = n;
                    self.s.mark(i);
                }
            }
        }
    }

    /// `toggleClocks`: counts a half clock cycle and ticks every clock of the hierarchy.
    /// Returns whether there are clocks. Call `propagate` afterwards.
    pub fn toggle_clocks(&mut self) -> bool {
        self.tick_count = self.tick_count.wrapping_add(1);
        let ticks = self.tick_count;
        for k in 0..self.clocks.len() {
            let i = self.clocks[k];
            let op = &mut self.ops[i as usize];
            if let (Kind::Clock(a), St::Clock(s)) = (&op.kind, &mut op.st) {
                let s = match self.native.as_mut() {
                    Some(n) if n.owner[i as usize] => &mut n.st[2 * i as usize],
                    _ => s,
                };
                if wiring::clock_update_tick(s, ticks, a) {
                    self.s.mark(i);
                }
            }
        }
        !self.clocks.is_empty()
    }

    /// Settles the circuit. Returns whether any op ran.
    pub fn propagate(&mut self) -> bool {
        // Real-Time Clocks refresh every 10 ms of wall time, like `Simulation::rtc_poll`.
        if !self.rtcs.is_empty() {
            let due = self
                .rtc_last
                .is_none_or(|t| t.elapsed() >= std::time::Duration::from_millis(10));
            if due {
                self.rtc_last = Some(std::time::Instant::now());
                for k in 0..self.rtcs.len() {
                    self.s.mark(self.rtcs[k]);
                }
            }
        }
        // POR timers, like `Simulation::por_poll`
        for k in 0..self.pors.len() {
            let i = self.pors[k];
            if let St::Por(p) = &mut self.ops[i as usize].st {
                if p.poll() {
                    self.s.mark(i);
                }
            }
        }
        self.telnet_poll();
        self.oscillating = false;
        if self.native.is_some() {
            // SAFETY: `self` is exclusively borrowed for the whole call
            return unsafe { native::propagate(self) };
        }
        let before = self.evals;
        let limit = self.options.sim_limit.max(1) as u32;
        let gue = self.options.gate_undefined_error;
        let mut steps = 0u32;
        loop {
            // every component whose inputs changed samples now and schedules its outputs
            while let Some(i) = self.s.pop() {
                self.evals += 1;
                self.out.clear();
                let op = &mut self.ops[i as usize];
                eval_op(
                    op,
                    &self.w,
                    self.tick_count,
                    gue,
                    &mut self.out,
                    &mut self.buf,
                );
                for &(p, v, delay) in &self.out {
                    let slot = op.outs.get(p).copied().unwrap_or(NO);
                    if slot == NO {
                        continue;
                    }
                    // nothing would change: no event needed
                    if self.queued[slot as usize] == 0 && drv_equal(self.w.drv[slot as usize], v) {
                        continue;
                    }
                    self.queued[slot as usize] += 1;
                    // `CircuitState.setValue`: a delay of 0 becomes 1
                    let at = self.now + delay.max(1) as u64;
                    self.events.push(self.now, at, slot, v);
                }
            }
            // the next instant: apply all its values together
            let Some(time) = self.events.next_time(self.now) else {
                break;
            };
            let mut list = std::mem::take(&mut self.events.spare);
            self.events.take(time, &mut list);
            self.now = time;
            steps += 1;
            if steps > limit {
                self.events.spare = list;
                self.oscillate();
                return true;
            }
            for &(slot, v) in &list {
                self.queued[slot as usize] -= 1;
                drive(&mut self.w, &mut self.s, slot, v);
            }
            list.clear();
            self.events.spare = list;
        }
        self.evals > before
    }

    fn oscillate(&mut self) {
        self.oscillating = true;
        self.s.clear();
        self.drop_events();
    }

    fn drop_events(&mut self) {
        self.events.clear();
        self.queued.iter_mut().for_each(|q| *q = 0);
    }

    /// The state of op `i` (native mode keeps some of it on the C side).
    fn live_st(&self, i: usize) -> std::borrow::Cow<'_, St> {
        match self.native.as_ref() {
            Some(n) if n.owner[i] => {
                std::borrow::Cow::Owned(native::live_state(n, i, &self.ops[i]))
            }
            _ => std::borrow::Cow::Borrowed(&self.ops[i].st),
        }
    }

    fn inst(&self, path: &[u32]) -> Option<&Instance> {
        self.inst_of_path
            .get(path)
            .map(|i| &self.instances[*i as usize])
    }

    fn op(&self, path: &[u32], id: u32) -> Option<&Op> {
        let i = *self.inst_of_path.get(path)?;
        self.op_of.get(&(i, id)).map(|o| &self.ops[*o as usize])
    }

    /// The value at `loc` in the circuit instance `path` (subcircuit component ids from the
    /// root; empty = root), like `Simulation::value_at`.
    pub fn value_at(&self, path: &[u32], loc: Location) -> Value {
        self.inst(path)
            .and_then(|i| {
                i.bus_at
                    .get(&loc)
                    .map(|b| self.w.val[(i.net_base + b) as usize])
            })
            .unwrap_or(Value::NIL)
    }

    /// The stored value of a Register / Counter, like `Simulation::register_value`.
    pub fn register_value(&self, path: &[u32], id: u32) -> Option<Value> {
        let i = *self.op_of.get(&(*self.inst_of_path.get(path)?, id))? as usize;
        match &*self.live_st(i) {
            St::Ff(s) => s.map(|(v, _)| v),
            St::FlipFlop(v, _) => Some(*v),
            _ => None,
        }
    }

    /// RAM/ROM state, like `Simulation::mem_state`.
    pub fn mem_state(&self, path: &[u32], id: u32) -> Option<&crate::std::ram::MemState> {
        match &self.op(path, id)?.st {
            St::Mem(m) => Some(m),
            _ => None,
        }
    }

    /// TTY state, like `Simulation::tty_state`.
    pub fn tty_state(&self, path: &[u32], id: u32) -> Option<&crate::std::tty::TtyState> {
        match &self.op(path, id)?.st {
            St::Tty(t) => Some(t),
            _ => None,
        }
    }

    /// RGB Video state, like `Simulation::video_state`.
    pub fn video_state(&self, path: &[u32], id: u32) -> Option<&crate::std::video::VideoState> {
        match &self.op(path, id)?.st {
            St::Video(v) => Some(v),
            _ => None,
        }
    }

    /// The Poke tool on an input pin of the root circuit (`Simulation::poke_pin`).
    pub fn poke_pin(&mut self, id: u32, v: Value) -> bool {
        let Some(&i) = self.op_of.get(&(0, id)) else {
            return false;
        };
        if let St::Pin {
            state,
            child: false,
        } = &mut self.ops[i as usize].st
        {
            state.intended = v;
            if let Some(n) = self.native.as_mut() {
                if n.owner[i as usize] {
                    n.st[2 * i as usize] = v;
                }
            }
            self.s.mark(i);
            return true;
        }
        false
    }

    /// KNOWN GAP: two pin pokes made through `Simulation` before one `propagate` lose the first
    /// one (`store` clears the dirty lists that `load` would re-mark). The app does not use this
    /// path: a UI poke stops the worker, and the next run builds a new `FastSim`.
    /// Re-imports the component state and driven values of `sim` (same structure as at `new`),
    /// e.g. after the UI poked or edited memory through the `Simulation`.
    pub fn load(&mut self, sim: &Simulation) {
        self.tick_count = sim.tick_count();
        self.oscillating = sim.is_oscillating();
        self.s.clear();
        self.drop_events();
        for inst in &self.instances {
            let Some(st) = state_at(sim, &inst.path) else {
                continue;
            };
            let Some(ws) = st.wire.as_ref() else {
                continue;
            };
            for (bi, vb) in ws.buses.iter().enumerate() {
                let net = &self.w.nets[(inst.net_base as usize) + bi];
                for (k, bc) in vb.conns.iter().enumerate() {
                    self.w.drv[net.conn0 as usize + k] = from_opt(bc.driven);
                }
                self.w.val[(inst.net_base as usize) + bi] = vb.bus_val.unwrap_or(Value::NIL);
            }
        }
        for op in self.ops.iter_mut() {
            let path = &self.instances[op.inst as usize].path;
            let Some(st) = state_at(sim, path) else {
                continue;
            };
            let id = op.comp;
            match (&op.kind, &mut op.st) {
                (_, St::SubOut) => {}
                (Kind::Pin(_), St::Pin { state, .. }) => {
                    if let Some(p) = st.pins.get(&id) {
                        *state = *p;
                    }
                }
                (_, St::Ff(s)) => *s = st.ffs.get(&id).copied(),
                (_, St::FlipFlop(a, b)) => {
                    if let Some(&(x, y)) = st.ffs.get(&id) {
                        *a = x;
                        *b = y;
                    }
                }
                (_, St::Mem(m)) => {
                    if let Some(x) = st.mems.get(&id) {
                        **m = x.clone();
                    }
                }
                (_, St::Tty(t)) => {
                    if let Some(x) = st.ttys.get(&id) {
                        **t = x.clone();
                    }
                }
                (_, St::Video(v)) => {
                    if let Some(x) = st.videos.get(&id) {
                        **v = x.clone();
                    }
                }
                (_, St::Shift(d)) => {
                    if let Some(x) = st.srs.get(&id) {
                        **d = x.clone();
                    }
                }
                (_, St::Mat(m)) => {
                    if let Some(x) = st.mats.get(&id) {
                        **m = x.clone();
                    }
                }
                (_, St::Rng(d)) => {
                    if let Some(x) = st.rngs.get(&id) {
                        **d = x.clone();
                    }
                }
                (_, St::Kbd(d)) => {
                    if let Some(x) = st.kbds.get(&id) {
                        **d = x.borrow().clone();
                    }
                }
                (_, St::Clock(s)) => {
                    if let Some(x) = st.clocks.get(&id) {
                        *s = *x;
                    }
                }
                (_, St::Por(p)) => {
                    if let Some(x) = st.pors.get(&id) {
                        **p = x.clone();
                    }
                }
                (_, St::Button(v)) => {
                    if let Some(IoData::Value(x)) = st.io.get(&id) {
                        *v = *x;
                    }
                }
                (_, St::Dip(v)) => {
                    if let Some(IoData::Dip(x, _)) = st.io.get(&id) {
                        *v = *x;
                    }
                }
                (_, St::Stick(p)) => *p = st.stick_pos(id),
                (_, St::Telnet(t)) => *t = st.telnets.get(&id).cloned(),
                _ => {}
            }
        }
        if let Some(n) = self.native.as_mut() {
            native::push_state(n, &self.ops);
        }
        self.load_values();
        // pokes made through the `Simulation` leave dirty components behind: run them here
        self.mark_dirty_from(sim);
    }

    /// Marks the ops whose components are dirty in `sim` (e.g. a poked pin).
    fn mark_dirty_from(&mut self, sim: &Simulation) {
        for (ii, inst) in self.instances.iter().enumerate() {
            let Some(st) = state_at(sim, &inst.path) else {
                continue;
            };
            for id in &st.dirty_components {
                if let Some(&o) = self.op_of.get(&(ii as u32, *id)) {
                    self.s.mark(o);
                }
            }
        }
    }

    /// Writes the fast state back into `sim` (net values, driven values, pins, registers,
    /// memories, TTYs, display data, tick count), so the UI can paint it or the accurate engine
    /// can continue from it. `sim` must be the simulation `new` was built from (or a snapshot).
    pub fn store(&self, sim: &mut Simulation) {
        sim.set_tick_state(self.tick_count, self.oscillating);
        for inst in &self.instances {
            let Some(st) = state_at_mut(sim, &inst.path) else {
                continue;
            };
            st.dirty_components.clear();
            st.dirty_points.clear();
            if !self.rtcs.is_empty() {
                st.rtc_last = self.rtc_last;
            }
            let Some(ws) = st.wire.as_mut() else {
                continue;
            };
            for (bi, vb) in ws.buses.iter_mut().enumerate() {
                let n = inst.net_base as usize + bi;
                let net = &self.w.nets[n];
                vb.driving.clear();
                for (k, bc) in vb.conns.iter_mut().enumerate() {
                    bc.driven = dopt(self.w.drv[net.conn0 as usize + k]);
                    if bc.driven.is_some() {
                        vb.driving.push(k as u32);
                    }
                }
                vb.local_driven = Some(self.w.local[n]);
                vb.bus_val = Some(self.w.val[n]);
                vb.dirty = false;
            }
            for t in ws.threads.iter_mut() {
                t.value = None;
            }
            ws.num_dirty = 0;
        }
        for (i, op) in self.ops.iter().enumerate() {
            let path = &self.instances[op.inst as usize].path;
            let Some(st) = state_at_mut(sim, path) else {
                continue;
            };
            let id = op.comp;
            let live;
            let op_st = match self.native.as_ref() {
                Some(n) if n.owner[i] => {
                    live = native::live_state(n, i, op);
                    &live
                }
                _ => &op.st,
            };
            match op_st {
                St::None | St::SubOut => {
                    if matches!(op.kind, Kind::Rtc(_)) {
                        st.rtcs.insert(id);
                    }
                }
                St::Pin { state, .. } => {
                    let e = st.pins.entry(id).or_insert(*state);
                    e.intended = state.intended;
                }
                St::Ff(s) => match s {
                    Some(v) => {
                        st.ffs.insert(id, *v);
                    }
                    None => {
                        st.ffs.remove(&id);
                    }
                },
                St::FlipFlop(a, b) => {
                    st.ffs.insert(id, (*a, *b));
                }
                St::Mem(m) => {
                    st.mems.insert(id, (**m).clone());
                }
                St::Tty(t) => {
                    st.ttys.insert(id, (**t).clone());
                }
                St::Video(v) => {
                    st.videos.insert(id, (**v).clone());
                }
                St::Shift(d) => {
                    st.srs.insert(id, (**d).clone());
                }
                St::Mat(m) => {
                    st.mats.insert(id, (**m).clone());
                }
                St::Clock(s) => {
                    st.clocks.insert(id, *s);
                }
                St::Rng(d) => {
                    st.rngs.insert(id, (**d).clone());
                }
                St::Kbd(d) => {
                    st.kbds.insert(id, std::cell::RefCell::new((**d).clone()));
                }
                St::Button(v) => {
                    st.io.insert(id, IoData::Value(*v));
                }
                St::Por(p) => {
                    st.pors.insert(id, (**p).clone());
                }
                St::Dip(v) => {
                    if let Kind::Dip(a) = &op.kind {
                        st.io.insert(id, IoData::Dip(*v, a.size.width()));
                    }
                }
                St::Stick(_) => {}
                St::Telnet(t) => match t {
                    Some(x) => {
                        st.telnets.insert(id, x.clone());
                    }
                    None => {
                        st.telnets.remove(&id);
                    }
                },
            }
        }
        for sk in &self.sinks {
            let path = &self.instances[sk.inst as usize].path;
            let Some(st) = state_at_mut(sim, path) else {
                continue;
            };
            let w = &self.w;
            let rd = |i: usize| w.get(sk.ins[i]);
            let id = sk.comp;
            match &sk.kind {
                Kind::Pin(a) => {
                    let found = rd(0);
                    if a.output {
                        let found = if found == Value::NIL {
                            Value::create_unknown(a.width)
                        } else {
                            found
                        };
                        st.pins.insert(
                            id,
                            PinState {
                                found,
                                intended: found,
                            },
                        );
                    } else if let Some(p) = st.pins.get_mut(&id) {
                        p.found = found;
                    }
                }
                Kind::Probe(_) | Kind::Led(_) => {
                    st.io.insert(id, IoData::Value(rd(0)));
                }
                Kind::SevenSeg(a) => {
                    st.io
                        .insert(id, IoData::Seg(crate::std::io::seven_seg_summary(a, &rd)));
                }
                Kind::HexDigit(a) => {
                    let dp = if sk.ins.len() > 1 { Some(rd(1)) } else { None };
                    st.io
                        .insert(id, IoData::Seg(crate::std::io::hex_summary(a, rd(0), dp)));
                }
                Kind::Buzzer(a) => {
                    st.buzz
                        .insert(id, crate::std::dotmatrix::buzzer_propagate(a, &rd));
                }
                _ => {}
            }
        }
    }
}

fn kind_name(k: &Kind) -> String {
    crate::circuit::Component {
        id: 0,
        loc: Location::create(0, 0, false),
        kind: k.clone(),
    }
    .name()
    .to_string()
}

fn empty_fast() -> FastSim {
    FastSim {
        instances: Vec::new(),
        inst_of_path: Default::default(),
        ops: Vec::new(),
        op_of: Default::default(),
        sinks: Vec::new(),
        w: Wires::default(),
        s: Sched::default(),
        cyclic: Vec::new(),
        events: Default::default(),
        now: 0,
        queued: Vec::new(),
        scc: Vec::new(),
        cyc_count: Vec::new(),
        clocks: Vec::new(),
        rtcs: Vec::new(),
        pors: Vec::new(),
        rtc_last: None,
        telnets: Vec::new(),
        tick_count: 0,
        oscillating: false,
        options: Default::default(),
        out: Vec::new(),
        buf: Vec::new(),
        evals: 0,
        native: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::std::arith::{ArithAttributes, ArithKind, Mode};

    #[test]
    fn comparator_fast_matches_std() {
        let mut seed = 0x1234_5678_9abc_def0u64;
        let mut rnd = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for mode in [Mode::Signed, Mode::Unsigned] {
            for w in 1..=64 {
                let mut a = ArithAttributes::new(ArithKind::Comparator);
                a.width = BitWidth::create(w);
                a.mode = mode;
                let n = if w <= 4 { 1 << (2 * w) } else { 400 };
                for i in 0..n {
                    let (xv, yv) = if w <= 4 {
                        ((i >> w) as i64, (i & ((1 << w) - 1)) as i64)
                    } else if i % 3 == 0 {
                        let v = rnd() as i64;
                        (v, v)
                    } else {
                        (rnd() as i64, rnd() as i64)
                    };
                    let x = Value::create_known_width(w, xv);
                    let y = Value::create_known_width(w, yv);
                    let rd = |p: usize| if p == 0 { x } else { y };
                    let std: Vec<Value> =
                        crate::std::arith::propagate(ArithKind::Comparator, &a, &rd)
                            .into_iter()
                            .map(|(_, v, _)| v)
                            .collect();
                    let (gt, eq, lt) = comparator_fast(&a, x, y).unwrap();
                    assert_eq!(std, vec![gt, eq, lt], "w={w} {mode:?} {x} {y}");
                }
            }
        }
    }
}
