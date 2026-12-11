import com.cburch.logisim.circuit.*;
import com.cburch.logisim.file.*;
import com.cburch.logisim.proj.Project;
import java.io.*;
import java.net.Socket;
import java.util.concurrent.atomic.*;

/**
 * Echo circuits with a wired Telnet part, driven over a real socket in the ORIGINAL engine.
 * Usage: TelnetEcho file.circ port scenario(live|burst|telnet). Prints "scenario|hex bytes
 * received from the circuit". Rust runs the same scenarios in tests/telnet_echo.rs.
 */
public class TelnetEcho {
  public static void main(String[] a) throws Exception {
    final int port = Integer.parseInt(a[1]);
    final String scenario = a[2];
    Project proj = new Project(LogisimFile.load(new File(a[0]), new Loader(null)));
    Circuit circ = proj.getLogisimFile().getMainCircuit();
    CircuitState state = CircuitState.createRootState(proj, circ, Thread.currentThread());
    Propagator prop = state.getPropagator();
    prop.propagate(); // opens the server and applies the protocol mode
    final AtomicBoolean go = new AtomicBoolean(!scenario.equals("burst"));
    final AtomicBoolean done = new AtomicBoolean(false);
    final ByteArrayOutputStream got = new ByteArrayOutputStream();
    Thread client = new Thread(() -> {
      try (Socket s = new Socket("127.0.0.1", port)) {
        s.setSoTimeout(100);
        InputStream in = s.getInputStream();
        OutputStream out = s.getOutputStream();
        switch (scenario) {
          case "live" -> {
            Thread.sleep(400);
            out.write("hello".getBytes());
            out.flush();
          }
          case "burst" -> {
            Thread.sleep(300);
            out.write("0123456789".getBytes());
            out.flush();
            Thread.sleep(300);
            go.set(true);
          }
          case "telnet" -> {
            Thread.sleep(300);
            out.write(new byte[] {(byte) 255, (byte) 253, 1, 'h', 'i'});
            out.flush();
          }
          default -> throw new IllegalArgumentException(scenario);
        }
        long end = System.currentTimeMillis() + 2000;
        byte[] b = new byte[64];
        while (System.currentTimeMillis() < end) {
          try {
            int n = in.read(b);
            if (n < 0) break;
            got.write(b, 0, n);
          } catch (java.net.SocketTimeoutException e) {
            // keep waiting
          }
        }
      } catch (Exception e) {
        e.printStackTrace();
      }
      done.set(true);
    });
    client.start();
    while (!done.get()) {
      if (go.get()) {
        for (int i = 0; i < 100; i++) {
          prop.toggleClocks();
          prop.propagate();
        }
      }
      Thread.sleep(1);
    }
    StringBuilder hex = new StringBuilder();
    for (byte b : got.toByteArray()) hex.append(String.format("%02x", b & 0xff));
    System.out.println(scenario + "|" + hex);
    System.exit(0);
  }
}
