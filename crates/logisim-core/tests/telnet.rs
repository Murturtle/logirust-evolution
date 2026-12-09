//! The Telnet server over a real socket.

use logisim_core::data::{BitWidth, Value};
use logisim_core::std::telnet::{server, TelnetAttributes, CLK, IN, RD, WR};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

#[test]
fn negotiates_receives_and_sends() {
    let port = 47231;
    let a = TelnetAttributes {
        mode: true,
        port,
        ..Default::default()
    };
    let srv = server(port, 2).unwrap();
    let run = |clk: Value, wr: Value, rd: Value| {
        srv.propagate(&a, &|i| match i {
            CLK => clk,
            WR => wr,
            RD => rd,
            IN => Value::create_known(BitWidth::create(8), 0x5a),
            _ => unreachable!(),
        })
    };
    let (t, f) = (Value::TRUE, Value::FALSE);
    run(f, f, f); // sets the protocol mode before the client connects
    let mut c = TcpStream::connect(("127.0.0.1", port as u16)).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
    let mut hello = [0u8; 6];
    c.read_exact(&mut hello).unwrap();
    assert_eq!(hello, [255, 251, 3, 255, 251, 1]);
    // An IAC sequence is skipped; the third byte overflows the 2-byte buffer.
    c.write_all(&[255, 253, 1, b'a', b'b', b'c']).unwrap();
    std::thread::sleep(Duration::from_millis(200));
    let known = |v: i64| Value::create_known(BitWidth::create(8), v);
    assert_eq!(run(f, f, t), (known(i64::from(b'a')), t));
    run(t, t, t); // edge: sends IN and drops 'a'
    let mut b = [0u8];
    c.read_exact(&mut b).unwrap();
    assert_eq!(b[0], 0x5a);
    assert_eq!(run(f, f, t), (known(i64::from(b'b')), t));
    run(t, f, t);
    assert_eq!(run(f, f, t), (known(255), f));
}
