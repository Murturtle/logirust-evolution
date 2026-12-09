//! Port of the data model of `gui.log` (`Model`, `Signal`, `SignalInfo`, `ClockSource`).
//!
//! DEVIATIONS: `Signal` keeps its history in one `Vec` instead of 512-entry chunks (same
//! semantics); `SignalInfo` is identified by component ids instead of listening to circuit
//! events (the UI rebuilds it when the circuit changes); the clock-source choice dialogs are
//! replaced by "the first clock" (STEP mode when there is none).

use crate::circuit::{Circuit, Kind};
use crate::data::{BitWidth, Location, Value};
use crate::sim::Simulation;
use crate::std::wiring::Radix;

pub const STEP: i32 = 10;
pub const REAL: i32 = 20;
const CLOCKED: i32 = 30;
pub const CLOCK_DUAL: i32 = 30;
pub const CLOCK_RISING: i32 = 40;
pub const CLOCK_FALLING: i32 = 50;
pub const CLOCK_HIGH: i32 = 60;
pub const CLOCK_LOW: i32 = 70;
pub const COARSE: i32 = 1;
pub const FINE: i32 = 2;

/// What `fetch_value` needs: the root simulation, the root circuit and the project's circuits.
pub struct Ctx<'a> {
    pub sim: &'a Simulation,
    pub root: &'a Circuit,
    pub lib: &'a [&'a Circuit],
}

// ---------------------------------------------------------------------------------------------
// SignalInfo

#[derive(Clone, Debug)]
pub struct SignalInfo {
    /// Subcircuit instance ids from the root circuit, then the loggable component's id.
    pub path: Vec<u32>,
    pub option: Option<i64>,
    pub radix: Radix,
    nickname: String,
    fullname: String,
    width: i32,
    is_input: bool,
}

impl PartialEq for SignalInfo {
    fn eq(&self, o: &Self) -> bool {
        self.path == o.path && self.option == o.option
    }
}

fn normalize(s: &str, o: Option<i64>) -> Option<String> {
    if s.is_empty() {
        None
    } else {
        Some(match o {
            None => s.to_string(),
            Some(o) => format!("{s}.{o}"),
        })
    }
}

/// Resolves the circuits along `path`: (circuit, component) pairs.
fn resolve<'a>(
    root: &'a Circuit,
    lib: &[&'a Circuit],
    path: &[u32],
) -> Option<Vec<(&'a Circuit, &'a crate::circuit::Component)>> {
    let mut out = Vec::new();
    let mut cur = root;
    for (i, id) in path.iter().enumerate() {
        let comp = cur.component(*id)?;
        out.push((cur, comp));
        if i + 1 < path.len() {
            let Kind::Subcircuit(a) = &comp.kind else {
                return None;
            };
            cur = lib.iter().find(|c| c.is_target_of(a)).copied()?;
        }
    }
    Some(out)
}

/// `Loggable.getLogOptions`: the option values of a component (`None` = no options).
pub fn log_options(kind: &Kind) -> Option<Vec<i64>> {
    match kind {
        Kind::ShiftReg(a) => Some((0..i64::from(a.length)).collect()),
        Kind::Ram(a) => {
            // `logOptions` has 9 entries: at most 8 address bits
            let bits = a.addr_bits.width().min(8);
            Some((0..(1i64 << bits)).collect())
        }
        _ => None,
    }
}

/// True for components with a `Loggable` feature.
pub fn is_loggable(kind: &Kind) -> bool {
    matches!(
        kind,
        Kind::Pin(_)
            | Kind::Probe(_)
            | Kind::Clock(_)
            | Kind::FlipFlop(..)
            | Kind::Register(_)
            | Kind::Counter(_)
            | Kind::ShiftReg(_)
            | Kind::Random(_)
            | Kind::Ram(_)
            | Kind::Led(_)
    )
}

fn log_width(kind: &Kind, probe_width: i32) -> i32 {
    match kind {
        Kind::Pin(a) => a.width.width(),
        Kind::Probe(_) => probe_width,
        Kind::Clock(_) | Kind::FlipFlop(..) | Kind::Led(_) => 1,
        Kind::Register(a) => a.width.width(),
        Kind::Counter(a) => a.width.width(),
        Kind::ShiftReg(a) => a.width.width(),
        Kind::Random(a) => a.width.width(),
        Kind::Ram(a) => a.data_bits.width(),
        _ => 1,
    }
}

fn is_input_kind(kind: &Kind) -> bool {
    match kind {
        Kind::Pin(a) => !a.output,
        Kind::Clock(_) | Kind::Random(_) => true,
        _ => false,
    }
}

fn log_name(comp: &crate::circuit::Component, option: Option<i64>) -> String {
    let (display, label) = comp.display_and_label();
    // `InstanceLogger.getLogName` first (None when the component's logger gives no name)
    let from_logger = match &comp.kind {
        Kind::Ram(_) => {
            let base = if label.is_empty() {
                format!("{display}{}", comp.loc)
            } else {
                label.clone()
            };
            return match option {
                Some(o) => format!("{base}[{o}]"),
                None => {
                    if label.is_empty() {
                        format!("{display}{}", comp.loc)
                    } else {
                        label
                    }
                }
            };
        }
        Kind::ShiftReg(_) => {
            let base = if label.is_empty() {
                format!("{display}{}", comp.loc)
            } else {
                label.clone()
            };
            return match option {
                Some(o) => format!("{base}[{o}]"),
                None => base,
            };
        }
        Kind::Pin(a) => {
            // `PinLogger.getLogName`
            return if label.is_empty() {
                let ty = if a.output {
                    crate::library::STD.get("pinOutputName")
                } else {
                    crate::library::STD.get("pinInputName")
                };
                format!("{ty}{}", comp.loc)
            } else {
                label
            };
        }
        _ => normalize(&label, None),
    };
    if let Some(s) = from_logger {
        return s;
    }
    normalize(&format!("{display}{}", comp.loc), option).unwrap_or_default()
}

impl SignalInfo {
    pub fn new(ctx: &Ctx, path: Vec<u32>, option: Option<i64>) -> Option<SignalInfo> {
        let chain = resolve(ctx.root, ctx.lib, &path)?;
        let (_, last) = chain.last()?;
        if !is_loggable(&last.kind) {
            return None;
        }
        let mut s = SignalInfo {
            path,
            option,
            radix: Radix::R2,
            nickname: String::new(),
            fullname: String::new(),
            width: -1,
            is_input: is_input_kind(&last.kind),
        };
        s.compute_name(ctx);
        Some(s)
    }

    fn probe_width(&self, ctx: &Ctx) -> i32 {
        // a probe adopts the bundle width of its port
        let Some(chain) = resolve(ctx.root, ctx.lib, &self.path) else {
            return 1;
        };
        let (circ, comp) = chain[chain.len() - 1];
        if let Kind::Probe(a) = &comp.kind {
            let _ = circ;
            return a.width.get();
        }
        1
    }

    /// `computeName`: returns true when something changed.
    pub fn compute_name(&mut self, ctx: &Ctx) -> bool {
        let Some(chain) = resolve(ctx.root, ctx.lib, &self.path) else {
            return false;
        };
        let mut changed = false;
        let (_, last) = chain[chain.len() - 1];
        let w = log_width(&last.kind, self.probe_width(ctx));
        if w != self.width {
            changed = true;
            self.width = w;
        }
        let nick = log_name(last, self.option);
        if nick != self.nickname {
            changed = true;
            self.nickname = nick;
        }
        let mut buf = String::new();
        for (_, c) in &chain[..chain.len() - 1] {
            buf += &log_name(c, None);
            buf.push('/');
        }
        buf += &self.nickname;
        if self.width > 1 {
            buf += &format!("[{}..0]", self.width - 1);
        }
        if buf != self.fullname {
            changed = true;
            self.fullname = buf;
        }
        changed
    }

    /// `fetchValue(root state)`
    pub fn fetch_value(&mut self, ctx: &Ctx) -> Value {
        let Some(chain) = resolve(ctx.root, ctx.lib, &self.path) else {
            return Value::NIL;
        };
        let mut sim = ctx.sim;
        for (_, c) in &chain[..chain.len() - 1] {
            match sim.child(c.id) {
                Some(s) => sim = s,
                None => return Value::NIL,
            }
        }
        let (circ, comp) = chain[chain.len() - 1];
        let v = log_value(sim, circ, comp, self.option);
        if v.width() > 0
            && v.width() != self.width
            && !self.compute_name(ctx)
            && self.width != v.width()
        {
            self.width = v.width();
        }
        v
    }

    pub fn is_input(&self) -> bool {
        self.is_input
    }
    pub fn width(&self) -> i32 {
        self.width
    }
    pub fn display_name(&self) -> &str {
        &self.fullname
    }
    pub fn short_name(&self) -> &str {
        &self.nickname
    }
    pub fn depth(&self) -> usize {
        self.path.len()
    }
    pub fn component_id(&self) -> u32 {
        *self.path.last().unwrap()
    }
    pub fn format(&self, v: Value) -> String {
        self.radix.to_text(v)
    }
    pub fn location(&self, ctx: &Ctx) -> Location {
        resolve(ctx.root, ctx.lib, &self.path)
            .and_then(|c| c.last().map(|(_, c)| c.loc))
            .unwrap_or_else(|| Location::create(0, 0, false))
    }
    /// The clock's (hi, lo, phase) when this is a `Clock` component.
    pub fn cycle_info(&self, ctx: &Ctx) -> (i32, i32, i32) {
        if let Some(chain) = resolve(ctx.root, ctx.lib, &self.path) {
            if let Kind::Clock(a) = &chain[chain.len() - 1].1.kind {
                return (a.high, a.low, a.phase);
            }
        }
        (1, 1, 0)
    }
}

/// `InstanceLogger.getLogValue` of the loggable components.
pub fn log_value(
    sim: &Simulation,
    circ: &Circuit,
    comp: &crate::circuit::Component,
    option: Option<i64>,
) -> Value {
    let id = comp.id;
    match &comp.kind {
        Kind::Pin(a) => sim.pin_state(id).map_or_else(
            || {
                if a.tristate {
                    Value::create_unknown(a.width)
                } else {
                    Value::create_known(a.width, a.initial as i64)
                }
            },
            |p| p.intended,
        ),
        Kind::Probe(_) => {
            let ports = circ.comp_ports(comp);
            ports.first().map_or(Value::NIL, |p| sim.value_at(p.loc))
        }
        Kind::Clock(a) => sim.clock_sending(id).unwrap_or_else(|| {
            // `Clock.getState` creates the state from the current tick count (`ClockState.updateTick`)
            let cycle = a.high + a.low;
            let phase = ((a.phase % cycle) + cycle) % cycle;
            if (sim.tick_count().wrapping_add(phase)) % cycle < a.low {
                Value::FALSE
            } else {
                Value::TRUE
            }
        }),
        Kind::FlipFlop(..) => sim.ff_value(id).unwrap_or(Value::FALSE),
        Kind::Register(a) => sim
            .register_value(id)
            .unwrap_or_else(|| Value::create_known(a.width, 0)),
        Kind::Counter(a) => sim
            .ff_value(id)
            .unwrap_or_else(|| Value::create_known(a.width, 0)),
        Kind::ShiftReg(a) => match sim.shift_data(id) {
            Some(d) => d.get(option.unwrap_or(0) as usize),
            None => Value::create_known(a.width, 0),
        },
        Kind::Random(a) => sim
            .random_data(id)
            .map_or(Value::create_known(a.width, 0), |d| {
                Value::create_known(a.width, d.value as i64)
            }),
        Kind::Ram(a) => match (option, sim.ram_contents(id)) {
            (Some(addr), Some(m)) => Value::create_known(a.data_bits, m.get(addr)),
            (Some(_), None) => Value::create_known(a.data_bits, 0),
            _ => Value::NIL,
        },
        Kind::Led(_) => {
            let ports = circ.comp_ports(comp);
            let v = ports.first().map_or(Value::NIL, |p| sim.value_at(p.loc));
            if v == Value::TRUE {
                Value::TRUE
            } else {
                Value::FALSE
            }
        }
        _ => Value::NIL,
    }
}

// ---------------------------------------------------------------------------------------------
// Signal

pub struct Signal {
    pub idx: usize,
    pub info: SignalInfo,
    time_start: i64,
    /// (value, duration), oldest first
    vals: Vec<(Value, i64)>,
    last: Option<Value>,
    max_size: usize,
}

impl Signal {
    pub fn new(
        idx: usize,
        info: SignalInfo,
        initial: Value,
        duration: i64,
        time_start: i64,
        max_size: usize,
    ) -> Signal {
        let mut s = Signal {
            idx,
            info,
            time_start,
            vals: Vec::new(),
            last: None,
            max_size,
        };
        s.extend_value(Some(initial), duration);
        s
    }

    pub fn omitted_data_time(&self) -> i64 {
        if self.vals.len() == self.max_size {
            self.time_start
        } else {
            0
        }
    }

    pub fn start_time(&self) -> i64 {
        self.time_start
    }

    pub fn end_time(&self) -> i64 {
        self.time_start + self.vals.iter().map(|v| v.1).sum::<i64>()
    }

    /// `extend(duration)`
    pub fn extend(&mut self, duration: i64) {
        if self.last.is_none() || self.vals.is_empty() {
            self.time_start += duration;
        } else {
            self.vals.last_mut().unwrap().1 += duration;
        }
    }

    /// `extend(Value, duration)`
    pub fn extend_value(&mut self, v: Option<Value>, duration: i64) {
        let Some(v) = v else {
            self.extend(duration);
            return;
        };
        if !self.vals.is_empty() && self.last == Some(v) {
            self.vals.last_mut().unwrap().1 += duration;
            return;
        }
        self.last = Some(v);
        if self.max_size == 0 || self.vals.len() < self.max_size {
            self.vals.push((v, duration));
        } else {
            self.time_start += self.vals[0].1;
            self.vals.remove(0);
            self.vals.push((v, duration));
        }
    }

    /// `replaceRecent`
    pub fn replace_recent(&mut self, v: Option<Value>, duration: i64) {
        let Some(v) = v else {
            self.extend_value(None, duration);
            return;
        };
        if self.last.is_none() || self.vals.is_empty() {
            self.extend_value(Some(v), duration);
            return;
        }
        let n = self.vals.len();
        let last_dur = self.vals[n - 1].1;
        if last_dur == duration {
            self.vals[n - 1].0 = v;
            self.last = Some(v);
            if n > 1 && self.vals[n - 2].0 == v {
                self.vals[n - 2].1 += duration;
                self.vals.pop();
            }
        } else if last_dur > duration {
            self.vals[n - 1].1 -= duration;
            self.extend_value(Some(v), duration);
        } else if n == 1 && last_dur + self.time_start >= duration {
            self.time_start -= duration - last_dur;
            self.vals[0] = (v, duration);
            self.last = Some(v);
        } else {
            let mut remaining = duration;
            while !self.vals.is_empty() && remaining > 0 {
                let li = self.vals.len() - 1;
                let d = self.vals[li].1;
                if d == 0 {
                    self.vals.pop();
                } else if d <= remaining {
                    remaining -= d;
                    self.vals.pop();
                } else {
                    self.vals[li].1 = d - remaining;
                    remaining = 0;
                }
            }
            if self.vals.is_empty() {
                self.time_start -= remaining;
                self.extend_value(Some(v), duration);
            } else {
                self.last = None;
                self.extend_value(Some(v), duration);
            }
        }
    }

    pub fn resize(&mut self, new_max: usize) {
        if new_max == self.max_size {
            return;
        }
        if new_max != 0 && self.vals.len() > new_max {
            let discard = self.vals.len() - new_max;
            for (_, d) in self.vals.drain(..discard) {
                self.time_start += d;
            }
        }
        self.max_size = new_max;
    }

    pub fn reset(&mut self, v: Value, duration: i64) {
        self.vals.clear();
        self.last = None;
        self.time_start = 0;
        self.extend_value(Some(v), duration);
    }

    /// `getValue(t)`, widened to the info's current width.
    pub fn value_at(&self, t: i64) -> Option<Value> {
        if t < self.time_start || self.vals.is_empty() {
            return None;
        }
        let w = self.info.width();
        let mut tt = self.time_start;
        for (v, d) in &self.vals {
            if t < tt + d {
                return Some(v.extend_width(w, Value::FALSE));
            }
            tt += d;
        }
        None
    }

    pub fn formatted_value(&self, t: i64) -> String {
        self.value_at(t)
            .map_or("-".to_string(), |v| self.info.format(v))
    }

    /// (start time, duration, value) of every stored segment (`Signal.Iterator`).
    pub fn segments(&self) -> Vec<(i64, i64, Value)> {
        let w = self.info.width();
        let mut t = self.time_start;
        self.vals
            .iter()
            .map(|(v, d)| {
                let s = (t, *d, v.extend_width(w, Value::FALSE));
                t += d;
                s
            })
            .collect()
    }

    /// The stored segment containing `t`: (value, remaining duration from `t`).
    pub fn segment_at(&self, t: i64) -> Option<(Value, i64)> {
        let w = self.info.width();
        let mut tt = self.time_start;
        if t < tt {
            return None;
        }
        for (v, d) in &self.vals {
            if t < tt + d {
                return Some((v.extend_width(w, Value::FALSE), tt + d - t));
            }
            tt += d;
        }
        None
    }

    pub fn format_max(&self) -> String {
        self.info
            .format(Value::create_known(BitWidth::create(self.info.width()), -1))
    }
}

// ---------------------------------------------------------------------------------------------
// Model

pub struct Model {
    pub info_count: usize,
    signals: Vec<Signal>,
    time_end: i64,
    clock_source: Option<SignalInfo>,
    cur_clock_val: Value,
    mode: i32,
    granularity: i32,
    time_scale: i64,
    gate_delay: i64,
    history_limit: usize,
    elapsed_since_trigger: i64,
    last_real_update: Option<std::time::Instant>,
    /// bumped on every change; the UI redraws when it differs from the last version it saw
    pub version: u64,
    /// bumped when the signal list or the mode changed (UI must rebuild its tables)
    pub structure_version: u64,
    pub file_enabled: bool,
    pub file: Option<std::path::PathBuf>,
    pub file_header: bool,
}

fn collect_clocks(
    circ: &Circuit,
    lib: &[&Circuit],
    prefix: &mut Vec<u32>,
    out: &mut Vec<Vec<u32>>,
) {
    let mut comps: Vec<&crate::circuit::Component> = circ.components.iter().collect();
    comps.sort_by(|a, b| {
        let (da, _) = a.display_and_label();
        let (db, _) = b.display_and_label();
        da.to_lowercase()
            .cmp(&db.to_lowercase())
            .then_with(|| a.loc.to_string().cmp(&b.loc.to_string()))
    });
    for c in comps {
        match &c.kind {
            Kind::Clock(_) => {
                let mut p = prefix.clone();
                p.push(c.id);
                out.push(p);
            }
            Kind::Subcircuit(a) => {
                if let Some(sub) = lib.iter().find(|x| x.is_target_of(a)) {
                    prefix.push(c.id);
                    collect_clocks(sub, lib, prefix, out);
                    prefix.pop();
                }
            }
            _ => {}
        }
    }
}

impl Model {
    pub fn new(ctx: &Ctx) -> Model {
        let mut m = Model {
            info_count: 0,
            signals: Vec::new(),
            time_end: -1,
            clock_source: None,
            cur_clock_val: Value::FALSE,
            mode: STEP,
            granularity: COARSE,
            time_scale: 5000,
            gate_delay: 200,
            history_limit: 400,
            elapsed_since_trigger: 0,
            last_real_update: None,
            version: 0,
            structure_version: 0,
            file_enabled: false,
            file: None,
            file_header: true,
        };
        let circ = ctx.root;
        let mut comps: Vec<&crate::circuit::Component> = circ.components.iter().collect();
        comps.sort_by(|a, b| {
            let (da, _) = a.display_and_label();
            let (db, _) = b.display_and_label();
            da.to_lowercase()
                .cmp(&db.to_lowercase())
                .then_with(|| a.loc.to_string().cmp(&b.loc.to_string()))
        });
        let mut info: Vec<SignalInfo> = Vec::new();
        for c in comps {
            // `makeIfDefaultComponent`: loggable components without options
            if matches!(c.kind, Kind::Subcircuit(_)) || !is_loggable(&c.kind) {
                continue;
            }
            if log_options(&c.kind).is_some_and(|o| !o.is_empty()) {
                continue;
            }
            if let Some(s) = SignalInfo::new(ctx, vec![c.id], None) {
                info.push(s);
            }
        }
        // sort: left before right (ties top before bottom), inputs before outputs
        info.sort_by_key(|s| {
            let l = s.location(ctx);
            (l.x(), l.y())
        });
        let (mut ins, outs): (Vec<_>, Vec<_>) = info.into_iter().partition(|s| s.is_input());
        ins.extend(outs);
        let mut info = ins;

        let mut clocks = Vec::new();
        collect_clocks(circ, ctx.lib, &mut Vec::new(), &mut clocks);
        let clock_info: Vec<SignalInfo> = clocks
            .into_iter()
            .filter_map(|p| SignalInfo::new(ctx, p, None))
            .collect();
        // allEquivalent: all share hi:lo:phase; otherwise STEP (no dialog)
        let first = clock_info.first().map(|c| c.cycle_info(ctx));
        let all_eq = clock_info.iter().all(|c| Some(c.cycle_info(ctx)) == first);
        if !clock_info.is_empty() && all_eq {
            let cs = clock_info[0].clone();
            if let Some(i) = info.iter().position(|s| *s == cs) {
                let s = info.remove(i);
                info.insert(0, s);
            } else {
                info.insert(0, cs.clone());
            }
            m.clock_source = Some(cs);
            m.mode = CLOCK_DUAL;
        }
        // collapse equivalent Clock components, one per hi:lo:phase
        let mut seen = std::collections::HashSet::new();
        info.retain(|s| {
            let is_clock = resolve(ctx.root, ctx.lib, &s.path)
                .and_then(|c| c.last().map(|(_, c)| matches!(c.kind, Kind::Clock(_))))
                .unwrap_or(false);
            !is_clock || seen.insert(s.cycle_info(ctx))
        });
        if let Some(cs) = &mut m.clock_source {
            m.cur_clock_val = cs.fetch_value(ctx);
        }
        let duration = m.initial_duration(ctx);
        for (i, mut item) in info.into_iter().enumerate() {
            let v = item.fetch_value(ctx);
            m.signals
                .push(Signal::new(i, item, v, duration, 0, m.history_limit));
        }
        m.time_end = duration;
        m.info_count = m.signals.len();
        m
    }

    // ---- accessors ----
    pub fn signals(&self) -> &[Signal] {
        &self.signals
    }
    pub fn time_end(&self) -> i64 {
        self.time_end
    }
    pub fn start_time(&self) -> i64 {
        self.signals
            .iter()
            .map(Signal::start_time)
            .min()
            .unwrap_or(0)
    }
    pub fn mode(&self) -> i32 {
        self.mode
    }
    pub fn is_fine(&self) -> bool {
        self.granularity == FINE
    }
    pub fn time_scale(&self) -> i64 {
        self.time_scale
    }
    pub fn gate_delay(&self) -> i64 {
        self.gate_delay
    }
    pub fn history_limit(&self) -> usize {
        self.history_limit
    }

    pub fn set_history_limit(&mut self, limit: usize) {
        if self.history_limit == limit {
            return;
        }
        self.history_limit = limit;
        for s in &mut self.signals {
            s.resize(limit);
        }
        self.version += 1;
    }

    fn capture_continuous(&self) -> bool {
        self.is_fine()
            || (self.mode == CLOCK_HIGH && self.cur_clock_val == Value::TRUE)
            || (self.mode == CLOCK_LOW && self.cur_clock_val == Value::FALSE)
    }

    fn cycle(&self, ctx: &Ctx) -> (i32, i32, i32) {
        self.clock_source
            .as_ref()
            .map_or((1, 1, 0), |c| c.cycle_info(ctx))
    }

    fn real_time_event_duration(&self) -> i64 {
        self.gate_delay.min(self.time_scale)
    }

    fn initial_duration(&self, ctx: &Ctx) -> i64 {
        if self.mode >= CLOCKED {
            if self.capture_continuous() {
                return self.gate_delay;
            }
            let (hi, lo, _) = self.cycle(ctx);
            if self.mode == CLOCK_HIGH || self.mode == CLOCK_LOW {
                return i64::from(if self.mode == CLOCK_HIGH { lo } else { hi }) * self.time_scale;
            }
            let ticks = if self.mode == CLOCK_DUAL {
                if self.cur_clock_val == Value::FALSE {
                    lo
                } else {
                    hi
                }
            } else {
                hi + lo
            };
            return self.time_scale * i64::from(ticks);
        }
        if self.mode == STEP {
            self.time_scale
        } else {
            self.real_time_event_duration()
        }
    }

    // ---- mode changes (`setStepMode`, `setRealMode`, `setClockMode`) ----
    pub fn set_step_mode(&mut self, ctx: &Ctx, fine: bool, t: i64, d: i64) {
        self.time_scale = t;
        self.gate_delay = d;
        self.set_mode(ctx, STEP, if fine { FINE } else { COARSE });
    }

    pub fn set_real_mode(&mut self, ctx: &Ctx, t: i64, fine: bool) {
        self.time_scale = t;
        self.set_mode(ctx, REAL, if fine { FINE } else { COARSE });
    }

    /// Returns false when the circuit has no clock to follow.
    pub fn set_clock_mode(
        &mut self,
        ctx: &Ctx,
        fine: bool,
        discipline: i32,
        t: i64,
        d: i64,
    ) -> bool {
        if self.clock_source.is_none() {
            let mut clocks = Vec::new();
            collect_clocks(ctx.root, ctx.lib, &mut Vec::new(), &mut clocks);
            let Some(p) = clocks.into_iter().next() else {
                return false;
            };
            let Some(cs) = SignalInfo::new(ctx, p, None) else {
                return false;
            };
            if !self.signals.iter().any(|s| s.info == cs) {
                let mut cs2 = cs.clone();
                let v = cs2.fetch_value(ctx);
                self.signals.insert(
                    0,
                    Signal::new(0, cs2, v, 1, self.time_end - 1, self.history_limit),
                );
                self.renumber();
                self.structure_version += 1;
            }
            self.clock_source = Some(cs);
        }
        self.time_scale = t;
        self.gate_delay = d;
        self.set_mode(ctx, discipline, if fine { FINE } else { COARSE });
        true
    }

    fn set_mode(&mut self, ctx: &Ctx, m: i32, g: i32) {
        self.mode = m;
        self.granularity = g;
        self.simulator_reset(ctx);
        self.structure_version += 1;
    }

    fn renumber(&mut self) {
        for (i, s) in self.signals.iter_mut().enumerate() {
            s.idx = i;
        }
    }

    // ---- selection edits ----
    pub fn add_signal(&mut self, ctx: &Ctx, mut info: SignalInfo) -> bool {
        if self.signals.iter().any(|s| s.info == info) {
            return false;
        }
        let v = info.fetch_value(ctx);
        let idx = self.signals.len();
        self.signals.push(Signal::new(
            idx,
            info,
            v,
            self.time_end.max(1),
            0,
            self.history_limit,
        ));
        self.structure_version += 1;
        self.version += 1;
        true
    }

    pub fn remove_signal(&mut self, idx: usize) {
        if idx < self.signals.len() {
            self.signals.remove(idx);
            self.renumber();
            self.structure_version += 1;
            self.version += 1;
        }
    }

    pub fn move_signal(&mut self, from: usize, to: usize) {
        if from < self.signals.len() && to < self.signals.len() && from != to {
            let s = self.signals.remove(from);
            self.signals.insert(to, s);
            self.renumber();
            self.structure_version += 1;
            self.version += 1;
        }
    }

    pub fn set_radix(&mut self, idx: usize, r: Radix) {
        if let Some(s) = self.signals.get_mut(idx) {
            if s.info.radix != r {
                s.info.radix = r;
                self.structure_version += 1;
                self.version += 1;
            }
        }
    }

    // ---- recording ----
    fn extend_with_old_values(&mut self, duration: i64) {
        for s in &mut self.signals {
            s.extend(duration);
        }
        self.elapsed_since_trigger += duration;
        self.time_end += duration;
        self.version += 1;
    }

    fn extend_with_new_values(&mut self, ctx: &Ctx, duration: i64) {
        for s in &mut self.signals {
            let v = s.info.fetch_value(ctx);
            s.extend_value(Some(v), duration);
        }
        self.elapsed_since_trigger += duration;
        self.time_end += duration;
        self.version += 1;
    }

    fn replace_with_new_values(&mut self, ctx: &Ctx, duration: i64) {
        for s in &mut self.signals {
            let v = s.info.fetch_value(ctx);
            s.replace_recent(Some(v), duration);
        }
        self.version += 1;
    }

    /// `propagationCompleted(ticked, stepped, propagated)`
    pub fn propagation_completed(
        &mut self,
        ctx: &Ctx,
        _ticked: bool,
        stepped: bool,
        propagated: bool,
    ) {
        if !stepped && !propagated {
            return;
        }
        if self.granularity != FINE && !propagated {
            return;
        }
        if self.mode == STEP {
            let d = if propagated {
                self.time_scale
            } else {
                self.gate_delay
            };
            self.extend_with_new_values(ctx, d);
        } else if self.mode == REAL {
            self.update_real(ctx);
        } else if self.mode >= CLOCKED {
            self.update_clock_mode(ctx);
        }
    }

    fn update_real(&mut self, ctx: &Ctx) {
        let now = std::time::Instant::now();
        let last = self.last_real_update.unwrap_or(now);
        let elapsed_ns = now.duration_since(last).as_nanos() as f64;
        let duration = ((elapsed_ns * self.time_scale as f64 / 1e9) as i64).max(1);
        // extendRealTimeWithNewValues
        let mut values = Vec::new();
        let mut changed = self.time_end <= 0;
        for s in &mut self.signals {
            let v = s.info.fetch_value(ctx);
            values.push(v);
            if !changed {
                let prev = s.value_at(self.time_end - 1);
                changed = prev.is_none_or(|p| p != v);
            }
            s.extend(duration);
        }
        let ev = if changed {
            self.real_time_event_duration()
        } else {
            0
        };
        if changed {
            for (s, v) in self.signals.iter_mut().zip(values) {
                s.extend_value(Some(v), ev);
            }
        }
        self.elapsed_since_trigger += duration + ev;
        self.time_end += duration + ev;
        self.last_real_update = Some(now);
        self.version += 1;
    }

    fn update_clock_mode(&mut self, ctx: &Ctx) {
        let Some(cs) = self.clock_source.as_mut() else {
            return;
        };
        let v = cs.fetch_value(ctx);
        let (hi, lo, _) = self.cycle(ctx);
        let (hi, lo) = (i64::from(hi), i64::from(lo));
        let ts = self.time_scale;
        let hi_v = Value::TRUE;
        let lo_v = Value::FALSE;
        if (self.mode == CLOCK_HIGH && v == hi_v) || (self.mode == CLOCK_LOW && v == lo_v) {
            let active = (if self.mode == CLOCK_HIGH { hi } else { lo }) * ts;
            let stable = (if self.mode == CLOCK_HIGH { lo } else { hi }) * ts;
            if v != self.cur_clock_val {
                if self.elapsed_since_trigger < active {
                    self.extend_with_old_values(stable - self.elapsed_since_trigger);
                }
                self.elapsed_since_trigger = 0;
                self.cur_clock_val = v;
            }
            let d = self.gate_delay;
            self.extend_with_new_values(ctx, d);
        } else if self.mode == CLOCK_HIGH || self.mode == CLOCK_LOW {
            let active = (if self.mode == CLOCK_HIGH { hi } else { lo }) * ts;
            let stable = (if self.mode == CLOCK_HIGH { lo } else { hi }) * ts;
            if v != self.cur_clock_val {
                if self.elapsed_since_trigger < active {
                    self.extend_with_old_values(active - self.elapsed_since_trigger);
                }
                self.elapsed_since_trigger = 0;
                self.cur_clock_val = v;
                let d = if self.is_fine() {
                    self.gate_delay
                } else {
                    stable
                };
                self.extend_with_new_values(ctx, d);
            } else if !self.is_fine() {
                self.replace_with_new_values(ctx, stable);
            } else {
                let d = self.gate_delay;
                self.extend_with_new_values(ctx, d);
            }
        } else {
            let ticks = if self.mode == CLOCK_DUAL {
                if v == lo_v {
                    lo
                } else {
                    hi
                }
            } else {
                hi + lo
            };
            let prev_ticks = if self.mode == CLOCK_DUAL {
                if v == lo_v {
                    hi
                } else {
                    lo
                }
            } else {
                hi + lo
            };
            let stable = ts * ticks;
            let prev_dur = ts * prev_ticks;
            let duration = if self.is_fine() {
                self.gate_delay
            } else {
                stable
            };
            let triggered = (self.mode == CLOCK_DUAL && v != self.cur_clock_val)
                || (self.mode == CLOCK_RISING && v == hi_v && self.cur_clock_val != hi_v)
                || (self.mode == CLOCK_FALLING && v == lo_v && self.cur_clock_val != lo_v);
            self.cur_clock_val = v;
            if triggered {
                if self.is_fine() && self.elapsed_since_trigger < prev_dur {
                    self.extend_with_old_values(prev_dur - self.elapsed_since_trigger);
                }
                self.elapsed_since_trigger = 0;
                self.extend_with_new_values(ctx, duration);
            } else if !self.is_fine() {
                self.replace_with_new_values(ctx, stable);
            } else {
                self.extend_with_new_values(ctx, duration);
            }
        }
    }

    /// `simulatorReset`
    pub fn simulator_reset(&mut self, ctx: &Ctx) {
        if self.mode >= CLOCKED {
            if let Some(cs) = self.clock_source.as_mut() {
                self.cur_clock_val = cs.fetch_value(ctx);
            }
        }
        let duration = self.initial_duration(ctx);
        if self.mode == REAL {
            self.last_real_update = Some(std::time::Instant::now());
        }
        self.elapsed_since_trigger = 0;
        for s in &mut self.signals {
            let v = s.info.fetch_value(ctx);
            s.reset(v, duration);
        }
        self.elapsed_since_trigger += duration;
        self.time_end = duration;
        self.version += 1;
    }
}

/// `Model.formatDuration` (English strings of `nsFormat` etc.).
pub fn format_duration(t: i64) -> String {
    if t < 1000 || t % 100 != 0 {
        format!("{t} ns")
    } else if t < 1_000_000 || t % 100_000 != 0 {
        format!("{:.1} µs", t as f64 / 1000.0)
    } else if t < 100_000_000 || t % 100_000_000 != 0 {
        format!("{:.1} ms", t as f64 / 1_000_000.0)
    } else {
        format!("{:.1} s", t as f64 / 1e9)
    }
}

/// `LogThread`: appends the recorded values to the log file.
#[derive(Default)]
pub struct LogWriter {
    file: Option<std::fs::File>,
    next_write: i64,
    header_dirty: bool,
    mode_dirty: bool,
    seen_structure: u64,
    path: Option<std::path::PathBuf>,
}

impl LogWriter {
    pub fn new() -> LogWriter {
        LogWriter {
            header_dirty: true,
            mode_dirty: true,
            ..Default::default()
        }
    }

    fn writing(m: &Model) -> bool {
        m.file_enabled && m.file.is_some()
    }

    /// Called after every change of the model; `reset` after `simulatorReset`.
    pub fn update(&mut self, m: &Model, reset: bool) {
        use std::io::Write;
        if !Self::writing(m) {
            self.file = None;
            self.path = None;
            return;
        }
        if self.path != m.file {
            self.file = None;
            self.path = m.file.clone();
        }
        if reset {
            self.next_write = 0;
        }
        if self.seen_structure != m.structure_version {
            self.seen_structure = m.structure_version;
            self.header_dirty = true;
            self.mode_dirty = true;
        }
        if self.file.is_none() {
            self.file = m.file.as_ref().and_then(|p| {
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(p)
                    .ok()
            });
        }
        let Some(f) = self.file.as_mut() else {
            return;
        };
        if self.mode_dirty {
            let mode = if m.mode == STEP {
                "step"
            } else if m.mode == REAL {
                "real-time"
            } else {
                "clocked"
            };
            let gran = if m.is_fine() { "fine" } else { "coarse" };
            let _ = writeln!(f, "# mode: {mode} granularity: {gran}");
            self.mode_dirty = false;
        }
        if self.header_dirty {
            if m.file_header {
                let names: Vec<&str> = m.signals.iter().map(|s| s.info.display_name()).collect();
                let _ = writeln!(f, "{}", names.join("\t"));
            }
            self.header_dirty = false;
        }
        let stop = m.time_end;
        while self.next_write < stop {
            let mut duration = stop - self.next_write;
            let mut cells = Vec::new();
            for s in &m.signals {
                match s.segment_at(self.next_write) {
                    Some((v, rem)) => {
                        cells.push(s.info.format(v));
                        duration = duration.min(rem);
                    }
                    None => {
                        cells.push("-".to_string());
                        duration = 0;
                    }
                }
            }
            if duration <= 0 {
                // nothing stored for this time (history limit): skip ahead
                self.next_write = m.start_time().max(self.next_write + 1);
                continue;
            }
            let _ = writeln!(f, "{}\t# {}", cells.join("\t"), format_duration(duration));
            self.next_write += duration;
        }
        let _ = f.flush();
    }
}

/// Every signal the selector (`ComponentSelector` in `ANY_SIGNAL` mode) offers: the loggable
/// components of the root circuit and, recursively, of its subcircuits; one entry per option.
pub fn candidates(ctx: &Ctx) -> Vec<SignalInfo> {
    fn walk(
        ctx: &Ctx,
        circ: &Circuit,
        prefix: &mut Vec<u32>,
        out: &mut Vec<SignalInfo>,
        depth: usize,
    ) {
        if depth > 16 {
            return;
        }
        let mut comps: Vec<&crate::circuit::Component> = circ.components.iter().collect();
        comps.sort_by(|a, b| {
            let (da, _) = a.display_and_label();
            let (db, _) = b.display_and_label();
            da.to_lowercase()
                .cmp(&db.to_lowercase())
                .then_with(|| a.loc.to_string().cmp(&b.loc.to_string()))
        });
        for c in comps {
            if let Kind::Subcircuit(a) = &c.kind {
                if let Some(sub) = ctx.lib.iter().find(|x| x.is_target_of(a)) {
                    prefix.push(c.id);
                    walk(ctx, sub, prefix, out, depth + 1);
                    prefix.pop();
                }
                continue;
            }
            if !is_loggable(&c.kind) {
                continue;
            }
            let mut path = prefix.clone();
            path.push(c.id);
            match log_options(&c.kind) {
                Some(opts) => {
                    for o in opts {
                        if let Some(s) = SignalInfo::new(ctx, path.clone(), Some(o)) {
                            out.push(s);
                        }
                    }
                }
                None => {
                    if let Some(s) = SignalInfo::new(ctx, path, None) {
                        out.push(s);
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(ctx, ctx.root, &mut Vec::new(), &mut out, 0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::circuit::PinAttributes;

    #[test]
    fn records_a_clock_and_a_pin() {
        let mut c = Circuit::new("main");
        let clk = Location::create(100, 100, true);
        c.add_component(
            clk,
            Kind::Clock(crate::std::wiring::ClockAttributes::default()),
        );
        let out = Location::create(200, 100, true);
        let mut p = PinAttributes::new(true);
        p.facing = crate::data::Direction::West;
        c.add_component(out, Kind::Pin(p));
        c.add_wire(clk, out);
        let mut sim = Simulation::new();
        sim.propagate(&c);
        let lib = [&c];
        let ctx = Ctx {
            sim: &sim,
            root: &c,
            lib: &lib,
        };
        let mut m = Model::new(&ctx);
        assert_eq!(m.mode(), CLOCK_DUAL);
        assert_eq!(m.signals().len(), 2);
        let n = m.signals().len();
        for _ in 0..4 {
            sim.toggle_clocks(&c);
            sim.propagate(&c);
            let ctx = Ctx {
                sim: &sim,
                root: &c,
                lib: &lib,
            };
            m.propagation_completed(&ctx, true, false, true);
        }
        assert_eq!(m.signals().len(), n);
        let s = &m.signals()[0];
        assert!(s.segments().len() >= 4, "{:?}", s.segments());
        assert!(m.time_end() > 0);
    }
}
