import com.cburch.logisim.circuit.*;
import com.cburch.logisim.file.*;
import com.cburch.logisim.gui.main.TickCounter;
import com.cburch.logisim.proj.Project;
import java.io.File;

/** The real auto-tick path: Simulator thread at 2048 kHz, rate read from the GUI's TickCounter. */
public class BenchAuto {
  public static void main(String[] args) throws Exception {
    Project proj = new Project(LogisimFile.load(new File(args[0]), new Loader(null)));
    Simulator sim = proj.getSimulator();
    TickCounter tc = new TickCounter();
    sim.addSimulatorListener(tc);
    sim.setAutoPropagation(true);
    sim.setTickFrequency(2048000.0);
    sim.setAutoTicking(true);
    Thread.sleep(2000);
    tc.clear(sim); // restart the measuring window after warm-up
    String last = "";
    for (int i = 0; i < 6; i++) { Thread.sleep(1000); last = tc.getTickRate(); }
    System.out.println("JAVA-AUTO " + args[0].replaceAll(".*/", "") + ": " + last);
    System.exit(0);
  }
}
