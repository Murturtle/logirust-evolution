import com.cburch.logisim.circuit.*;
import com.cburch.logisim.comp.*;
import com.cburch.logisim.data.*;
import com.cburch.logisim.file.*;
import com.cburch.logisim.proj.Project;
import java.awt.*;
import java.awt.image.BufferedImage;
import java.io.File;
import javax.imageio.ImageIO;

/** Renders a .circ with the ORIGINAL code, the way ExportImage does (scale 1, state shown). */
public class GoldenPngBatch {
  public static void main(String[] args) throws Exception {
    for (File f : new File(args[0]).listFiles((d, n) -> n.matches("x\\d+\\.circ"))) {
      try { one(new String[]{f.getPath(), args[1] + "/" + f.getName().replace(".circ", ".png")}); } catch (Throwable t) { System.out.println("FAIL " + f + " " + t); }
    }
    System.exit(0);
  }

  static void one(String[] a) throws Exception {
    Loader loader = new Loader(null);
    LogisimFile lf = LogisimFile.load(new File(a[0]), loader);
    Project proj = new Project(lf);
    Circuit circ = a.length > 2 ? lf.getCircuit(a[2]) : lf.getMainCircuit();
    CircuitState state = CircuitState.createRootState(proj, circ, Thread.currentThread());
    state.getPropagator().propagate();
    BufferedImage tmp = new BufferedImage(1, 1, BufferedImage.TYPE_INT_RGB);
    Bounds bds = circ.getBounds().expand(5); // no text fields: font metrics are platform specific
    int w = bds.getWidth(), h = bds.getHeight();
    BufferedImage img = new BufferedImage(w, h, BufferedImage.TYPE_INT_RGB);
    Graphics base = img.getGraphics();
    Graphics g = base.create();
    g.setColor(Color.WHITE);
    g.fillRect(0, 0, w, h);
    g.setColor(Color.BLACK);
    ((Graphics2D) g).scale(1, 1);
    g.translate(-bds.getX(), -bds.getY());
    ComponentDrawContext ctx = new ComponentDrawContext(new javax.swing.JPanel(), circ, state, base, g, false);
    circ.draw(ctx, null);
    ImageIO.write(img, "PNG", new File(a[1]));
    System.out.println(bds.getX() + "," + bds.getY() + "," + w + "," + h);
  }
}
