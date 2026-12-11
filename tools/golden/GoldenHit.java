import com.cburch.logisim.circuit.*;
import com.cburch.logisim.data.Location;
import com.cburch.logisim.file.*;
import java.io.File;

/**
 * Hit areas of the subcircuit instances in the main circuit, from the ORIGINAL code: one line per
 * instance, "x,y|0101..." sampling its bounds (grown by 3) every 3 pixels, row by row.
 */
public class GoldenHit {
  public static void main(String[] a) throws Exception {
    final var circ = LogisimFile.load(new File(a[0]), new Loader(null)).getMainCircuit();
    for (final var c : circ.getNonWires()) {
      if (!(c.getFactory() instanceof SubcircuitFactory)) continue;
      final var b = c.getBounds();
      final var s = new StringBuilder(c.getLocation().getX() + "," + c.getLocation().getY() + "|");
      for (int y = b.getY() - 3; y <= b.getY() + b.getHeight() + 3; y += 3)
        for (int x = b.getX() - 3; x <= b.getX() + b.getWidth() + 3; x += 3)
          s.append(c.contains(Location.create(x, y, false)) ? '1' : '0');
      System.out.println(s);
    }
    System.exit(0);
  }
}
