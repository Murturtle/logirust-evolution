//! **Native compiled mode** (port extension, off by default; see `QUIRKS.md` "Fast simulation
//! mode"): the flattened [`FastSim`] is translated to C, built into a shared object with the
//! system C compiler and loaded with `dlopen`.
//!
//! The C code is the same algorithm as [`FastSim::propagate`] (scheduler bitmap, event wheel,
//! nets, splitter threads). The circuit is handed to it as tables (net layout, readers, threads,
//! and one kernel number plus parameters per op), so the C source is the same for every circuit
//! and is compiled once per process. The frequent components (pins, subcircuit ports, clocks,
//! gates, inverters, buffers, controlled buffers, multiplexers, bit extenders, registers,
//! flip-flops, and the fully defined cases of adders and comparators) have C kernels that mirror
//! the Rust code line by line. (An earlier version generated one C function per component; it
//! was barely faster and took seconds to compile for a CPU-sized circuit.) Every other component (memories, TTY, keyboard, Telnet, counters, ...) calls back
//! into [`eval_op`], so its behaviour and state stay exactly those of fast mode.
//!
//! Net values, driver slots and thread values stay in the [`FastSim`] vectors (the C code works
//! on them in place), so `store`, `load`, `value_at` and the UI work unchanged. The state of the
//! natively compiled stateful components (pin, clock, register, flip-flop) lives in
//! [`Native::st`] while native mode is on; `FastSim` reads and writes it there.
//!
//! Nothing from the circuit goes into the C source (no labels or names, not even numbers). The source and the library are built
//! in a fresh private directory (mode 0700) that is removed once the library is loaded; loaded
//! libraries are cached per process by source text, so restarting the simulation of an
//! unchanged circuit does not compile again.

// without dlopen (non-Unix builds) the loader is stubbed out and parts of it go unused
#![cfg_attr(not(unix), allow(dead_code))]

use super::{Op, St, Unsupported, NO};
use crate::circuit::Kind;
use crate::data::Value;
use crate::std::{arith, gates, memory, plexers, register};
use std::ffi::c_void;
use std::sync::{Arc, Mutex};

/// One output of a component evaluated by Rust for the C code (`Out` in the C runtime).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub(super) struct OutRec {
    pub slot: u32,
    pub delay: i32,
    pub v: Value,
}

type Callback = unsafe extern "C" fn(*mut c_void, u32, *mut *const OutRec) -> u32;

/// `Ctx` in the C runtime: everything one `lr_propagate` call works on.
#[repr(C)]
struct Ctx {
    val: *mut Value,
    local: *mut Value,
    drv: *mut Value,
    thr_val: *mut Value,
    thr_ok: *mut u8,
    bits: *mut u64,
    st: *mut Value,
    rs: *mut c_void,
    cb: Callback,
    eng: *mut c_void,
    ni: *const NetInfo,
    slot_net: *const u32,
    dl: *const u32,
    nt: *const u32,
    rd: *const u32,
    ts_off: *const u32,
    ts_net: *const u32,
    opk: *const u32,
    opp: *const u32,
    par: *const u32,
    ts_pos: *const i32,
    tpull: *const u8,
    lo: u64,
    nwords: u64,
    evals: u64,
    limit: u32,
    tick: i32,
    osc: i32,
    gue: i32,
}

const ABI: u32 = (std::mem::size_of::<NetInfo>() * 1_000_000
    + std::mem::size_of::<Ctx>() * 1000
    + std::mem::size_of::<Value>() * 10
    + std::mem::size_of::<OutRec>() / 8) as u32;

const RT_PRELUDE: &str = include_str!("native_rt.c");
const RT_NETS: &str = include_str!("native_nets.c");
const RT_OPS: &str = include_str!("native_ops.c");
const RT_LOOP: &str = include_str!("native_loop.c");

/// A loaded shared object and its entry points.
struct Lib {
    handle: *mut c_void,
    new: unsafe extern "C" fn(u32, u32) -> *mut c_void,
    free: unsafe extern "C" fn(*mut c_void),
    propagate: unsafe extern "C" fn(*mut Ctx) -> i32,
}

// The handle and the functions are immutable once loaded and the code keeps no global state.
unsafe impl Send for Lib {}
unsafe impl Sync for Lib {}

impl Drop for Lib {
    fn drop(&mut self) {
        unsafe {
            sys::dlclose(self.handle);
        }
    }
}

/// Native engine state attached to a [`FastSim`].
pub(crate) struct Native {
    lib: Arc<Lib>,
    eng: *mut c_void,
    nslots: u32,
    nnets: u32,
    /// Two values per op: the state of natively compiled stateful ops (`owner`).
    pub(super) st: Vec<Value>,
    /// Per op: its state lives in `st` instead of `Op::st`.
    pub(super) owner: Vec<bool>,
    pub(super) cbout: Vec<OutRec>,
    /// The circuit as tables for the C code.
    tables: Arc<Tables>,
    /// Compile statistics: (ops compiled to C, C source bytes, compile time in ms; 0 = cached).
    pub(super) info: (usize, usize, f64),
}

unsafe impl Send for Native {}

impl Drop for Native {
    fn drop(&mut self) {
        unsafe { (self.lib.free)(self.eng) }
    }
}

impl Clone for Native {
    fn clone(&self) -> Self {
        let eng = unsafe { (self.lib.new)(self.nslots, self.nnets) };
        assert!(!eng.is_null(), "native engine: out of memory");
        Native {
            lib: self.lib.clone(),
            eng,
            nslots: self.nslots,
            nnets: self.nnets,
            st: self.st.clone(),
            owner: self.owner.clone(),
            cbout: Vec::new(),
            tables: self.tables.clone(),
            info: self.info,
        }
    }
}

impl std::fmt::Debug for Native {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Native").field("info", &self.info).finish()
    }
}

#[cfg(unix)]
mod sys {
    use std::ffi::{c_char, c_int, c_void};
    extern "C" {
        pub fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
        pub fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        pub fn dlclose(handle: *mut c_void) -> c_int;
        pub fn dlerror() -> *mut c_char;
    }
    pub const RTLD_NOW: c_int = 2;
}

#[cfg(not(unix))]
mod sys {
    use std::ffi::{c_char, c_int, c_void};
    pub unsafe fn dlclose(_: *mut c_void) -> c_int {
        0
    }
    pub unsafe fn dlopen(_: *const c_char, _: c_int) -> *mut c_void {
        std::ptr::null_mut()
    }
    pub unsafe fn dlsym(_: *mut c_void, _: *const c_char) -> *mut c_void {
        std::ptr::null_mut()
    }
    pub unsafe fn dlerror() -> *mut c_char {
        std::ptr::null_mut()
    }
    pub const RTLD_NOW: c_int = 2;
}

/// Loaded libraries by C source (most recent last).
static CACHE: Mutex<Vec<(String, Arc<Lib>)>> = Mutex::new(Vec::new());
const CACHE_MAX: usize = 6;

fn out_mode(o: gates::OutputBehavior) -> u32 {
    match o {
        gates::OutputBehavior::Output01 => 0,
        gates::OutputBehavior::Output0Z => 1,
        gates::OutputBehavior::OutputZ1 => 2,
    }
}

fn trig(t: memory::Trigger) -> u32 {
    match t {
        memory::Trigger::Rising => 0,
        memory::Trigger::Falling => 1,
        memory::Trigger::High => 2,
        memory::Trigger::Low => 3,
    }
}

// kernel numbers (`K_*` in native_ops.c)
const K_CB: u32 = 0;
const K_SUBOUT: u32 = 1;
const K_PIN: u32 = 2;
const K_CLOCK: u32 = 3;
const K_GATE: u32 = 4;
const K_NOT: u32 = 5;
const K_BUF: u32 = 6;
const K_CTL: u32 = 7;
const K_MUX: u32 = 8;
const K_EXT: u32 = 9;
const K_REG: u32 = 10;
const K_FF: u32 = 11;
const K_CMP: u32 = 12;
const K_ADD: u32 = 13;
const K_SUB: u32 = 14;
const K_SHIFT: u32 = 15;
const K_DEC: u32 = 16;

/// The C kernel of one op and its parameters (layouts in native_ops.c), or `K_CB` when it is
/// evaluated by Rust. The bool says whether its state moves to `Native::st`.
fn op_kernel(op: &Op, gue: bool, p: &mut Vec<u32>) -> (u32, bool) {
    let net = |k: usize| -> u32 { op.ins.get(k).copied().unwrap_or(NO) };
    let slot = |k: usize| -> u32 { op.outs.get(k).copied().unwrap_or(NO) };
    let w = |b: crate::data::BitWidth| b.width() as u32;
    match (&op.kind, &op.st) {
        (_, St::SubOut) => {
            p.extend([net(0), slot(0)]);
            (K_SUBOUT, false)
        }
        (Kind::Pin(a), St::Pin { child, .. }) => {
            let pull = match a.pull {
                None => 0,
                Some(true) => 1,
                Some(false) => 2,
            };
            let (own, src) = if *child {
                (net(1), net(0))
            } else {
                (net(0), NO)
            };
            p.extend([own, src, slot(0), w(a.width), pull, *child as u32]);
            (K_PIN, true)
        }
        (Kind::Clock(_), St::Clock(_)) => {
            p.extend([net(0), slot(0)]);
            (K_CLOCK, true)
        }
        (Kind::Gate(k, a), _) => {
            let n = op.ins.len();
            let mut ins = Vec::new();
            let mut missing = false;
            for i in 1..=a.inputs.max(0) as usize {
                if i < n && op.connected.get(i).copied().unwrap_or(false) {
                    let neg = (a.negated.wrapping_shr((i - 1) as u32) & 1) == 1;
                    ins.push((net(i), neg as u32));
                } else if gue {
                    missing = true;
                }
            }
            if ins.len() > 64 {
                return (K_CB, false);
            }
            let const_error = ins.is_empty() || missing;
            use gates::GateKind as G;
            let odd = a.xor == Some(gates::XorBehavior::Odd);
            let (f, not) = match k {
                G::And => (0, false),
                G::Or => (1, false),
                G::Nand => (0, true),
                G::Nor => (1, true),
                G::OddParity => (2, false),
                G::EvenParity => (2, true),
                G::Xor => (if odd { 2 } else { 3 }, false),
                G::Xnor => (if odd { 2 } else { 3 }, true),
            };
            p.extend([
                slot(0),
                w(a.width),
                f,
                not as u32,
                out_mode(a.out),
                const_error as u32,
                if const_error { 0 } else { ins.len() as u32 },
            ]);
            if !const_error {
                for (n, neg) in ins {
                    p.extend([n, neg]);
                }
            }
            (K_GATE, false)
        }
        (Kind::Not(a), _) => {
            p.extend([net(1), slot(0), w(a.width), out_mode(a.out)]);
            (K_NOT, false)
        }
        (Kind::Buffer(a), _) => {
            p.extend([net(1), slot(0), w(a.width), out_mode(a.out)]);
            (K_BUF, false)
        }
        (Kind::CtlBuffer(inv, a), _) => {
            p.extend([net(1), net(2), slot(0), w(a.width), *inv as u32]);
            (K_CTL, false)
        }
        (Kind::Plexer(plexers::PlexKind::Mux, a), _) => {
            let inputs = a.inputs() as usize;
            if !(1..=256).contains(&inputs) {
                return (K_CB, false);
            }
            p.extend([
                slot(inputs + if a.enable { 2 } else { 1 }),
                w(a.width),
                a.enable as u32,
                if a.enable { net(inputs + 1) } else { NO },
                op.connected.first().copied().unwrap_or(false) as u32,
                net(inputs),
                a.disabled_zero as u32,
                inputs as u32,
            ]);
            p.extend((0..inputs).map(net));
            (K_MUX, false)
        }
        (Kind::Extender(a), _) => {
            use crate::std::misc::ExtType;
            let ty = match a.ty {
                ExtType::Zero => 0,
                ExtType::One => 1,
                ExtType::Sign => 2,
                ExtType::Input => 3,
            };
            p.extend([net(1), net(2), slot(0), w(a.out_width), ty]);
            (K_EXT, false)
        }
        (Kind::Register(a), St::Ff(_)) => {
            p.extend([
                net(register::CK),
                net(register::CLR),
                net(register::EN),
                net(register::IN),
                slot(register::OUT),
                w(a.width),
                trig(a.trigger),
            ]);
            (K_REG, true)
        }
        (Kind::FlipFlop(k, a), St::FlipFlop(..)) => {
            use crate::std::memory::FfKind;
            let n = k.num_inputs();
            let kind = match k {
                FfKind::D => 0,
                FfKind::T => 1,
                FfKind::Jk => 2,
                FfKind::Sr => 3,
            };
            p.extend([
                kind,
                net(n),
                net(n + 3),
                net(n + 4),
                net(0),
                if n > 1 { net(1) } else { NO },
                slot(n + 1),
                slot(n + 2),
                trig(a.trigger),
            ]);
            (K_FF, true)
        }
        (Kind::Arith(arith::ArithKind::Comparator, a), _) => {
            p.extend([
                net(arith::IN0),
                net(arith::IN1),
                slot(arith::GT),
                slot(arith::EQ),
                slot(arith::LT),
                (a.width.width() + 2) as u32,
                (a.mode != arith::Mode::Unsigned) as u32,
            ]);
            (K_CMP, false)
        }
        (Kind::Arith(arith::ArithKind::Subtractor, a), _) => {
            p.extend([
                net(arith::IN0),
                net(arith::IN1),
                net(arith::C_IN),
                slot(arith::OUT),
                slot(arith::C_OUT),
                w(a.width),
            ]);
            (K_SUB, false)
        }
        (Kind::Arith(arith::ArithKind::Shifter, a), _) => {
            use crate::std::arith::Shift;
            let kind = match a.shift {
                Shift::LogicalLeft => 0,
                Shift::LogicalRight => 1,
                Shift::ArithmeticRight => 2,
                Shift::RollLeft => 3,
                Shift::RollRight => 4,
            };
            p.extend([
                net(arith::IN0),
                net(arith::IN1),
                slot(arith::OUT),
                w(a.width),
                kind,
            ]);
            (K_SHIFT, false)
        }
        (Kind::Plexer(k @ (plexers::PlexKind::Decoder | plexers::PlexKind::Demux), a), _) => {
            let inputs = a.inputs() as usize;
            if !(1..=256).contains(&inputs) {
                return (K_CB, false);
            }
            let demux = *k == plexers::PlexKind::Demux;
            p.extend([
                demux as u32,
                w(a.width),
                a.tristate as u32,
                a.enable as u32,
                if a.enable { net(inputs + 1) } else { NO },
                op.connected.first().copied().unwrap_or(false) as u32,
                net(inputs),
                a.disabled_zero as u32,
                if demux {
                    net(inputs + if a.enable { 2 } else { 1 })
                } else {
                    NO
                },
                inputs as u32,
            ]);
            p.extend((0..inputs).map(slot));
            (K_DEC, false)
        }
        (Kind::Arith(arith::ArithKind::Adder, a), _) => {
            p.extend([
                net(arith::IN0),
                net(arith::IN1),
                net(arith::C_IN),
                slot(arith::OUT),
                slot(arith::C_OUT),
                w(a.width),
            ]);
            (K_ADD, false)
        }
        _ => (K_CB, false),
    }
}

/// The circuit as the C engine reads it (`Ctx` table pointers point into these vectors).
#[derive(Debug, Default)]
pub(super) struct Tables {
    ni: Vec<NetInfo>,
    slot_net: Vec<u32>,
    dl: Vec<u32>,
    nt: Vec<u32>,
    rd: Vec<u32>,
    ts_off: Vec<u32>,
    ts_net: Vec<u32>,
    opk: Vec<u32>,
    opp: Vec<u32>,
    par: Vec<u32>,
    ts_pos: Vec<i32>,
    tpull: Vec<u8>,
}

/// `NetInfo` in the C runtime: one cache line of constants per net.
#[repr(C, align(64))]
#[derive(Clone, Copy, Debug)]
struct NetInfo {
    w: i32,
    dl0: u32,
    dl1: u32,
    nt0: u32,
    nt1: u32,
    rd0: u32,
    rd1: u32,
    dep: u8,
    pad: [u8; 3],
    pull: Value,
}

/// The tables for `fs`, the per-op owner flags and the number of ops with a C kernel.
fn tables(fs: &super::FastSim) -> (Tables, Vec<bool>, usize) {
    let w = &fs.w;
    let gue = fs.options.gate_undefined_error;
    let mut t = Tables {
        slot_net: w.slot_net.clone(),
        dl: w.dlist.clone(),
        nt: w.net_thr.clone(),
        rd: w.readers.clone(),
        ..Default::default()
    };
    for n in &w.nets {
        t.ni.push(NetInfo {
            w: n.width,
            dl0: n.d0,
            dl1: n.d1,
            nt0: n.thr0,
            nt1: n.thr1,
            rd0: n.rd0,
            rd1: n.rd1,
            dep: (n.dep0 != n.dep1) as u8,
            pad: [0; 3],
            pull: n.pull,
        });
    }
    for th in &w.threads {
        t.ts_off.push(t.ts_net.len() as u32);
        for &(n, p) in &th.steps {
            t.ts_net.push(n);
            t.ts_pos.push(p);
        }
        t.tpull
            .push(th.pull_up as u8 | (th.pull_down as u8) << 1 | (th.pull_error as u8) << 2);
    }
    t.ts_off.push(t.ts_net.len() as u32);
    let mut owner = vec![false; fs.ops.len()];
    let mut compiled = 0;
    for (i, op) in fs.ops.iter().enumerate() {
        t.opp.push(t.par.len() as u32);
        let (k, own) = op_kernel(op, gue, &mut t.par);
        t.opk.push(k);
        owner[i] = own;
        if k != K_CB {
            compiled += 1;
        }
    }
    // never empty (the C side indexes them)
    for v in [
        &mut t.slot_net,
        &mut t.dl,
        &mut t.nt,
        &mut t.rd,
        &mut t.ts_net,
        &mut t.opk,
        &mut t.opp,
        &mut t.par,
    ] {
        v.push(0);
    }
    t.ts_pos.push(0);
    t.tpull.push(0);
    (t, owner, compiled)
}

/// The C source of the engine (the same for every circuit).
fn source() -> String {
    [RT_PRELUDE, RT_NETS, RT_OPS, RT_LOOP].concat()
}

fn cc_error(msg: &str) -> Unsupported {
    Unsupported(format!("native mode: {msg}"))
}

/// A fresh private directory for one build (like `mkdtemp`: created with mode 0700, never an
/// existing path).
#[cfg(unix)]
fn private_dir() -> Result<std::path::PathBuf, Unsupported> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let base = std::env::temp_dir();
    for _ in 0..64 {
        let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64);
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for x in [nanos, seq, std::process::id() as u64] {
            h = (h ^ x).wrapping_mul(0x0100_0000_01b3);
            h ^= h >> 29;
        }
        let dir = base.join(format!("logisim-native-{h:016x}"));
        match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
            Ok(()) => {
                let m = std::fs::symlink_metadata(&dir)
                    .map_err(|e| cc_error(&format!("temporary directory: {e}")))?;
                let uid = std::fs::metadata("/proc/self").map(|m| m.uid()).ok();
                if !m.is_dir()
                    || m.permissions().mode() & 0o077 != 0
                    || uid.is_some_and(|u| u != m.uid())
                {
                    return Err(cc_error("temporary directory is not private"));
                }
                return Ok(dir);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(cc_error(&format!(
                    "cannot create a temporary directory: {e}"
                )))
            }
        }
    }
    Err(cc_error("cannot create a temporary directory"))
}

/// The C compilers tried, in order (`LOGISIM_CC` first when set).
fn compilers() -> Vec<String> {
    let mut v = Vec::new();
    if let Ok(c) = std::env::var("LOGISIM_CC") {
        if !c.is_empty() {
            v.push(c);
        }
    }
    for c in ["cc", "gcc", "clang"] {
        v.push(c.to_string());
    }
    v
}

#[cfg(unix)]
fn build(src: &str) -> Result<Arc<Lib>, Unsupported> {
    let dir = private_dir()?;
    let result = build_in(&dir, src);
    // LOGISIM_NATIVE_DUMP (debugging) keeps the build so profilers can read its symbols
    if std::env::var_os("LOGISIM_NATIVE_DUMP").is_none() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    result
}

#[cfg(not(unix))]
fn build(_src: &str) -> Result<Arc<Lib>, Unsupported> {
    Err(cc_error("only available on Linux and other Unix systems"))
}

#[cfg(unix)]
fn build_in(dir: &std::path::Path, src: &str) -> Result<Arc<Lib>, Unsupported> {
    use std::ffi::{CStr, CString};
    use std::os::unix::ffi::OsStrExt;
    let c_path = dir.join("circuit.c");
    let so_path = dir.join("circuit.so");
    std::fs::write(&c_path, src).map_err(|e| cc_error(&format!("cannot write the C file: {e}")))?;
    let mut last_err = String::from("no C compiler found (install gcc, or set LOGISIM_CC)");
    let mut built = false;
    for cc in compilers() {
        let out = std::process::Command::new(&cc)
            .args([
                "-O2",
                "-fwrapv",
                "-fno-strict-aliasing",
                "-shared",
                "-fPIC",
                "-w",
                "-o",
            ])
            .arg(&so_path)
            .arg(&c_path)
            .stdin(std::process::Stdio::null())
            .output();
        match out {
            Ok(o) if o.status.success() => {
                built = true;
                break;
            }
            Ok(o) => {
                let err = String::from_utf8_lossy(&o.stderr);
                let first: Vec<&str> = err.lines().take(4).collect();
                last_err = format!("the C compiler ({cc}) failed: {}", first.join(" / "));
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => {
                last_err = format!("cannot run the C compiler ({cc}): {e}");
                break;
            }
        }
    }
    if !built {
        return Err(cc_error(&last_err));
    }
    let path =
        CString::new(so_path.as_os_str().as_bytes()).map_err(|_| cc_error("bad temporary path"))?;
    let handle = unsafe { sys::dlopen(path.as_ptr(), sys::RTLD_NOW) };
    if handle.is_null() {
        let e = unsafe { sys::dlerror() };
        let msg = if e.is_null() {
            String::new()
        } else {
            unsafe { CStr::from_ptr(e) }.to_string_lossy().into_owned()
        };
        return Err(cc_error(&format!(
            "cannot load the compiled circuit: {msg}"
        )));
    }
    let sym = |name: &str| -> Result<*mut c_void, Unsupported> {
        let n = CString::new(name).unwrap();
        let p = unsafe { sys::dlsym(handle, n.as_ptr()) };
        if p.is_null() {
            Err(cc_error(&format!("symbol {name} missing")))
        } else {
            Ok(p)
        }
    };
    let get = || -> Result<Lib, Unsupported> {
        let abi: unsafe extern "C" fn() -> u32 = unsafe { std::mem::transmute(sym("lr_abi")?) };
        if unsafe { abi() } != ABI {
            return Err(cc_error(
                "the compiled code does not match this program (ABI)",
            ));
        }
        unsafe {
            Ok(Lib {
                handle,
                new: std::mem::transmute::<
                    *mut c_void,
                    unsafe extern "C" fn(u32, u32) -> *mut c_void,
                >(sym("lr_new")?),
                free: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void)>(sym(
                    "lr_free",
                )?),
                propagate: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut Ctx) -> i32>(
                    sym("lr_propagate")?,
                ),
            })
        }
    };
    match get() {
        Ok(lib) => Ok(Arc::new(lib)),
        Err(e) => {
            unsafe { sys::dlclose(handle) };
            Err(e)
        }
    }
}

/// Builds (or takes from the cache) the library for `src`; the bool says it was compiled now.
/// (The source is the same for every circuit, so in practice this compiles once per process.)
fn library(src: &str) -> Result<(Arc<Lib>, bool), Unsupported> {
    {
        let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(k) = c.iter().position(|(s, _)| s == src) {
            let e = c.remove(k);
            let lib = e.1.clone();
            c.push(e);
            return Ok((lib, false));
        }
    }
    // debugging aid: LOGISIM_NATIVE_DUMP=<file> saves the generated source
    if let Some(p) = std::env::var_os("LOGISIM_NATIVE_DUMP") {
        let _ = std::fs::write(p, src);
    }
    let lib = build(src)?;
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    c.push((src.to_string(), lib.clone()));
    while c.len() > CACHE_MAX {
        c.remove(0);
    }
    Ok((lib, true))
}

impl super::FastSim {
    /// Switches this engine to native code (see the module documentation). On `Err` the engine
    /// keeps running as plain fast mode. Compiles on the calling thread (may take a second or
    /// more for a big circuit the first time; cached afterwards).
    pub fn enable_native(&mut self) -> Result<(), Unsupported> {
        if self.native.is_some() {
            return Ok(());
        }
        if !cfg!(unix) {
            return Err(cc_error("only available on Linux and other Unix systems"));
        }
        let t0 = std::time::Instant::now();
        let (tables, owner, compiled) = tables(self);
        let src = source();
        let (lib, fresh) = library(&src)?;
        let nslots = self.w.drv.len() as u32;
        let nnets = self.w.nets.len() as u32;
        let eng = unsafe { (lib.new)(nslots, nnets) };
        if eng.is_null() {
            return Err(cc_error("out of memory"));
        }
        let ms = if fresh {
            t0.elapsed().as_secs_f64() * 1000.0
        } else {
            0.0
        };
        let mut n = Native {
            lib,
            eng,
            nslots,
            nnets,
            st: vec![Value::NIL; 2 * self.ops.len()],
            owner,
            cbout: Vec::new(),
            tables: Arc::new(tables),
            info: (compiled, src.len(), ms),
        };
        push_state(&mut n, &self.ops);
        self.native = Some(Box::new(n));
        Ok(())
    }

    /// Whether native mode is on.
    pub fn is_native(&self) -> bool {
        self.native.is_some()
    }

    /// Native mode statistics: (ops compiled to C, C source bytes, compile time in ms, 0 when
    /// the library came from the cache).
    pub fn native_info(&self) -> Option<(usize, usize, f64)> {
        self.native.as_ref().map(|n| n.info)
    }
}

/// `Op::st` -> `Native::st` for the ops whose state lives in C.
pub(super) fn push_state(n: &mut Native, ops: &[Op]) {
    for (i, op) in ops.iter().enumerate() {
        if !n.owner[i] {
            continue;
        }
        let (a, b) = match &op.st {
            St::Pin { state, .. } => (state.intended, Value::NIL),
            St::Clock(s) => (*s, Value::NIL),
            St::Ff(Some((v, l))) => (*v, *l),
            St::Ff(None) => (super::NONE, Value::NIL),
            St::FlipFlop(v, l) => (*v, *l),
            _ => continue,
        };
        n.st[2 * i] = a;
        n.st[2 * i + 1] = b;
    }
}

/// The live state of op `i` (from `Native::st` when it lives there).
pub(super) fn live_state(n: &Native, i: usize, op: &Op) -> St {
    let (a, b) = (n.st[2 * i], n.st[2 * i + 1]);
    match &op.st {
        St::Pin { state, child } => St::Pin {
            state: crate::sim::PinState {
                found: state.found,
                intended: a,
            },
            child: *child,
        },
        St::Clock(_) => St::Clock(a),
        St::Ff(_) => St::Ff(if a.width() < 0 { None } else { Some((a, b)) }),
        St::FlipFlop(..) => St::FlipFlop(a, b),
        other => other.clone(),
    }
}

/// `FastSim::propagate` in native code.
///
/// # Safety
/// `me` must point to a live `FastSim` with native mode on, not otherwise borrowed.
pub(super) unsafe fn propagate(me: *mut super::FastSim) -> bool {
    let fs = &mut *me;
    let limit = fs.options.sim_limit.max(1) as u32;
    let tick = fs.tick_count;
    let lo = fs.s.lo as u64;
    let nwords = fs.s.bits.len() as u64;
    let nat = fs.native.as_mut().unwrap();
    let f = nat.lib.propagate;
    let eng = nat.eng;
    let st = nat.st.as_mut_ptr();
    let t: &Tables = &nat.tables;
    let mut ctx = Ctx {
        val: fs.w.val.as_mut_ptr(),
        local: fs.w.local.as_mut_ptr(),
        drv: fs.w.drv.as_mut_ptr(),
        thr_val: fs.w.thr_val.as_mut_ptr(),
        thr_ok: fs.w.thr_ok.as_mut_ptr() as *mut u8,
        bits: fs.s.bits.as_mut_ptr(),
        st,
        rs: me as *mut c_void,
        cb: callback,
        eng,
        ni: t.ni.as_ptr(),
        slot_net: t.slot_net.as_ptr(),
        dl: t.dl.as_ptr(),
        nt: t.nt.as_ptr(),
        rd: t.rd.as_ptr(),
        ts_off: t.ts_off.as_ptr(),
        ts_net: t.ts_net.as_ptr(),
        opk: t.opk.as_ptr(),
        opp: t.opp.as_ptr(),
        par: t.par.as_ptr(),
        ts_pos: t.ts_pos.as_ptr(),
        tpull: t.tpull.as_ptr(),
        lo,
        nwords,
        evals: 0,
        limit,
        tick,
        osc: 0,
        gue: fs.options.gate_undefined_error as i32,
    };
    let ran = f(&mut ctx) != 0;
    let fs = &mut *me;
    fs.s.lo = ctx.lo as usize;
    fs.evals += ctx.evals;
    if ctx.osc != 0 {
        fs.oscillating = true;
        // `FastSim::oscillate`: the C code cleared the bitmap and its events
        fs.s.clear();
    }
    ran
}

/// Evaluates op `op` with [`eval_op`] for the C code.
unsafe extern "C" fn callback(rs: *mut c_void, op: u32, out: *mut *const OutRec) -> u32 {
    let fs = &mut *(rs as *mut super::FastSim);
    let gue = fs.options.gate_undefined_error;
    fs.out.clear();
    let o = &mut fs.ops[op as usize];
    super::eval_op(o, &fs.w, fs.tick_count, gue, &mut fs.out, &mut fs.buf);
    let n = fs.native.as_mut().unwrap();
    n.cbout.clear();
    for &(p, v, delay) in &fs.out {
        let slot = o.outs.get(p).copied().unwrap_or(NO);
        if slot != NO {
            n.cbout.push(OutRec { slot, delay, v });
        }
    }
    *out = n.cbout.as_ptr();
    n.cbout.len() as u32
}
