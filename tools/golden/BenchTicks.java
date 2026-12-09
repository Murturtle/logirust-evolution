import com.cburch.logisim.circuit.*;
import com.cburch.logisim.file.*;
import com.cburch.logisim.proj.Project;
import java.io.File;
import java.lang.reflect.Field;

/** Speed test: loads a .circ and times half-ticks (toggleClocks + propagate), like the Rust bench_ticks. */
public class BenchTicks {
  public static void main(String[] args) throws Exception {
    int ticks = Integer.parseInt(args[1]);
    Project proj = new Project(LogisimFile.load(new File(args[0]), new Loader(null)));
    Circuit circ = proj.getLogisimFile().getMainCircuit();
    CircuitState state = CircuitState.createRootState(proj, circ, Thread.currentThread());
    Propagator prop = state.getPropagator();
    prop.propagate();
    for (int i = 0; i < ticks / 4; i++) { prop.toggleClocks(); prop.propagate(); } // warm-up (JIT)
    long t0 = System.nanoTime();
    for (int i = 0; i < ticks; i++) { prop.toggleClocks(); prop.propagate(); }
    double secs = (System.nanoTime() - t0) / 1e9;
    System.out.printf("JAVA %s: %.0f ticks/s = %.1f kHz%n", args[0].replaceAll(".*/", ""), ticks / secs, ticks / secs / 2000.0);
    System.exit(0);
  }
}
