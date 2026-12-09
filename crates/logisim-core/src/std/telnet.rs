//! Port of `std.io.Telnet` and `std.io.TelnetServer`: a TCP server on the chosen port.
//!
//! DEVIATION: Java's `fireInvalidated` on received data becomes a counter that
//! `Simulation::telnet_poll` watches. A port that cannot be opened is reported on stderr (Java
//! throws a RuntimeException).

use crate::circuit::PortType;
use crate::data::{BitWidth, Bounds, Direction, Location, Value};
use crate::gfx::{Font, Graphics};
use crate::std::gates::PaintInfo;
use crate::std::io::compute_label_field;
use crate::std::memory::{draw_clock, draw_port_label};
use crate::std::register::LabelLoc;
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

pub const NAME: &str = "Telnet";
pub const IN: usize = 0;
pub const OUT: usize = 1;
pub const CLK: usize = 2;
pub const WR: usize = 3;
pub const RD: usize = 4;
pub const AVAIL: usize = 5;
pub const MAX_BUFFER: i32 = 1024 * 16 * 1024;

#[derive(Clone, Debug, PartialEq)]
pub struct TelnetAttributes {
    pub mode: bool,
    pub port: i32,
    pub buflen: i32,
    /// QUIRK (kept): saved and editable, but `propagate` always uses the rising edge.
    pub falling: bool,
    pub label: String,
    pub label_loc: LabelLoc,
    pub label_font: Option<String>,
}

impl Default for TelnetAttributes {
    fn default() -> Self {
        TelnetAttributes {
            mode: false,
            port: 8000,
            buflen: 1024,
            falling: false,
            label: String::new(),
            label_loc: LabelLoc::Dir(Direction::North),
            label_font: None,
        }
    }
}

pub fn offset_bounds() -> Bounds {
    Bounds::create(-30, -20, 40, 60)
}

pub fn ports() -> Vec<(Location, PortType, BitWidth)> {
    let p = |x, y, t, w| (Location::create(x, y, true), t, BitWidth::create(w));
    vec![
        p(-30, 10, PortType::Input, 8),
        p(10, 10, PortType::Output, 8),
        p(-30, 20, PortType::Input, 1),
        p(-30, 30, PortType::Input, 1),
        p(10, 30, PortType::Input, 1),
        p(10, 20, PortType::Output, 1),
    ]
}

pub fn label_field(a: &TelnetAttributes, loc: Location) -> Option<(String, i32, i32, i32, i32)> {
    if a.label.is_empty() {
        return None;
    }
    let bds = offset_bounds().translate(loc.x(), loc.y());
    // `AVOID_SIDES` is 0; there is no facing attribute.
    let (x, y, h, v) = compute_label_field(0, a.label_loc, Direction::East, bds);
    Some((a.label.clone(), x, y, h, v))
}

#[derive(Debug)]
struct State {
    data: VecDeque<u8>,
    size: usize,
    last_clock: Option<Value>,
    client: Option<TcpStream>,
    /// Test hook (`set_capture`): a copy of every byte `propagate` sends.
    sent: Option<Vec<u8>>,
}

/// The engine-visible state of a [`Server`] (buffer, size, last clock, captured output), so a
/// test can run two engines side by side on the same port (`save_state` / `restore_state`).
#[derive(Clone, Debug, PartialEq)]
pub struct ServerState {
    pub data: VecDeque<u8>,
    pub size: usize,
    pub last_clock: Option<Value>,
    pub sent: Option<Vec<u8>>,
}

/// `TelnetServer`, shared by every component using the same port.
#[derive(Debug)]
pub struct Server {
    pub port: i32,
    state: Mutex<State>,
    escape: AtomicBool,
    pub received: AtomicU64,
}

/// `ServerHolder.getServer`: servers stay open for the life of the program.
pub fn server(port: i32, buflen: i32) -> std::io::Result<Arc<Server>> {
    static SERVERS: OnceLock<Mutex<HashMap<i32, Arc<Server>>>> = OnceLock::new();
    let mut map = SERVERS.get_or_init(Default::default).lock().unwrap();
    if let Some(s) = map.get(&port) {
        s.delete_all();
        s.set_buffer_size(buflen);
        return Ok(s.clone());
    }
    // Java's `new ServerSocket(port)` listens on every interface.
    let listener = TcpListener::bind(("::", port as u16))
        .or_else(|_| TcpListener::bind(("0.0.0.0", port as u16)))?;
    let s = Arc::new(Server {
        port,
        state: Mutex::new(State {
            data: VecDeque::new(),
            size: buflen as usize,
            last_clock: None,
            client: None,
            sent: None,
        }),
        escape: AtomicBool::new(false),
        received: AtomicU64::new(0),
    });
    let srv = s.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { break };
            accept(&srv, stream);
        }
    });
    map.insert(port, s.clone());
    Ok(s)
}

fn accept(srv: &Arc<Server>, mut stream: TcpStream) {
    if srv.escape.load(Ordering::SeqCst) {
        // IAC WILL SGA, IAC WILL ECHO
        if stream.write_all(&[255, 251, 3, 255, 251, 1]).is_err() {
            return;
        }
    }
    let Ok(writer) = stream.try_clone() else {
        return;
    };
    srv.state.lock().unwrap().client = Some(writer);
    let srv = srv.clone();
    std::thread::spawn(move || {
        let mut bytes = std::io::BufReader::new(stream).bytes();
        while let Some(Ok(b)) = bytes.next() {
            if b == 255 && srv.escape.load(Ordering::SeqCst) {
                let _command = bytes.next();
                let _option = bytes.next();
            } else {
                let mut st = srv.state.lock().unwrap();
                if st.data.len() < st.size {
                    st.data.push_back(b);
                }
                drop(st);
                srv.received.fetch_add(1, Ordering::SeqCst);
            }
        }
    });
}

impl Server {
    pub fn delete_all(&self) {
        self.state.lock().unwrap().data.clear();
    }

    pub fn buffer_size(&self) -> i32 {
        self.state.lock().unwrap().size as i32
    }

    /// `setBufferSize` replaces the buffer.
    pub fn set_buffer_size(&self, n: i32) {
        let mut st = self.state.lock().unwrap();
        st.size = n as usize;
        st.data.clear();
    }

    /// Test hook: `bytes` as if a client had sent them (raw data, no telnet escapes), with the
    /// buffering and `received` counting of the reader thread.
    pub fn inject(&self, bytes: &[u8]) {
        for &b in bytes {
            let mut st = self.state.lock().unwrap();
            if st.data.len() < st.size {
                st.data.push_back(b);
            }
            drop(st);
            self.received.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// Test hook: starts (or stops) keeping a copy of the bytes sent to the client.
    pub fn set_capture(&self, on: bool) {
        self.state.lock().unwrap().sent = on.then(Vec::new);
    }

    /// Test hook: the bytes captured since the last call.
    pub fn take_sent(&self) -> Vec<u8> {
        let mut st = self.state.lock().unwrap();
        st.sent.as_mut().map(std::mem::take).unwrap_or_default()
    }

    pub fn save_state(&self) -> ServerState {
        let st = self.state.lock().unwrap();
        ServerState {
            data: st.data.clone(),
            size: st.size,
            last_clock: st.last_clock,
            sent: st.sent.clone(),
        }
    }

    pub fn restore_state(&self, s: &ServerState) {
        let mut st = self.state.lock().unwrap();
        st.data = s.data.clone();
        st.size = s.size;
        st.last_clock = s.last_clock;
        st.sent = s.sent.clone();
    }

    /// `Telnet.propagate`: returns (OUT, AVAIL). `read_port` gives the input port values.
    pub fn propagate(
        &self,
        a: &TelnetAttributes,
        read_port: &dyn Fn(usize) -> Value,
    ) -> (Value, Value) {
        self.escape.store(a.mode, Ordering::SeqCst);
        let clock = read_port(CLK);
        let write = read_port(WR);
        let read = read_port(RD);
        let input = read_port(IN);
        let mut st = self.state.lock().unwrap();
        let last = st.last_clock.replace(clock);
        // QUIRK (kept): Java reads `StdAttr.TRIGGER` while the component declares
        // `EDGE_TRIGGER`, so the configured edge is never seen.
        let go = last == Some(Value::FALSE) && clock == Value::TRUE;
        let avail = if st.data.is_empty() {
            Value::FALSE
        } else {
            Value::TRUE
        };
        let out = if read == Value::TRUE {
            // `peek` of an empty buffer is -1.
            let b = st.data.front().map_or(-1, |b| i64::from(*b));
            Value::create_known(BitWidth::create(8), b)
        } else {
            Value::UNKNOWN
        };
        if go {
            if write == Value::TRUE {
                let b = input.to_long_value() as u8;
                if let Some(c) = st.client.as_mut() {
                    let _ = c.write_all(&[b]);
                }
                if let Some(sent) = st.sent.as_mut() {
                    sent.push(b);
                }
            }
            if read == Value::TRUE {
                st.data.pop_front();
            }
        }
        (out, avail)
    }
}

pub fn paint(g: &mut dyn Graphics, info: &PaintInfo, a: &TelnetAttributes) {
    let ps = ports();
    let bds = offset_bounds().translate(info.loc.x(), info.loc.y());
    g.set_color(info.component_color);
    let base = Font::DEFAULT;
    g.set_font(Font { size: 12, ..base });
    g.set_stroke_width(2.0);
    g.draw_rect(bds.x(), bds.y(), bds.width(), bds.height());
    g.set_stroke_width(1.0);
    draw_port_label(g, info, ps[IN].0, IN, "in", Direction::East);
    draw_port_label(g, info, ps[OUT].0, OUT, "out", Direction::West);
    draw_clock(g, info, ps[CLK].0, Direction::East);
    g.set_stroke_width(1.0);
    draw_port_label(g, info, ps[WR].0, WR, "wr", Direction::East);
    draw_port_label(g, info, ps[RD].0, RD, "rd", Direction::West);
    draw_port_label(g, info, ps[AVAIL].0, AVAIL, "av", Direction::West);
    let height = g.font_height();
    g.set_color(info.component_color);
    let x0 = bds.x() + bds.width() / 2;
    let y0 = bds.y() + height + 2;
    g.draw_text("Telnet", x0, y0, crate::gfx::H_CENTER, crate::gfx::V_BOTTOM);
    // 12 * 0.8 = 9.6
    g.set_font(Font { size: 10, ..base });
    g.draw_text(
        &a.port.to_string(),
        x0,
        y0 + height - 4,
        crate::gfx::H_CENTER,
        crate::gfx::V_BOTTOM,
    );
}
