import com.cburch.logisim.circuit.*;
import com.cburch.logisim.comp.*;
import com.cburch.logisim.data.*;
import com.cburch.logisim.file.*;
import com.cburch.logisim.instance.*;
import com.cburch.logisim.proj.Project;
import com.cburch.logisim.tools.ToolTipMaker;
import java.awt.image.BufferedImage;
import java.awt.image.ColorModel;
import java.io.ByteArrayOutputStream;
import java.lang.reflect.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;

/**
 * RGB Video goldens from the ORIGINAL classes (std.io.Video), headless:
 *
 * <pre>
 *   javac -cp $JAR -d $CLS tools/golden/GoldenVideo.java
 *   java -Djava.awt.headless=true -cp $JAR:$CLS GoldenVideo crates/logisim-core/tests/golden/video
 * </pre>
 *
 * Writes cm.txt (colour models: pixel size, hash of getRGB over every pixel value, samples),
 * geom.txt + video_saved.circ.txt (random attributes loaded from a file: bounds, ends, resolution,
 * tool tips, then saved by the Java writer), and v*.circ + video.txt (simulation steps with the
 * image hash, lastX/lastY/color after every step, including attribute changes).
 */
public class GoldenVideo {
  static final String[] COLORS = {
    "888 RGB (24 bit)", "555 RGB (15 bit)", "565 RGB (16 bit)", "444 RGB (12 bit)", "8-Color RGB (3 bit)",
    "Atari 2600 (7 bit)", "XTerm16 (4 bit)", "XTerm256 (8 bit)", "Grayscale (4 bit)", "VGA256 (8 bit)"
  };
  static final String[] RES = {"128x128", "256x256", "320x240", "640x480", "960x540", "1024x768", "1280x720", "1920x1080", "Custom"};

  static long fnv(long h, int v) {
    for (int i = 0; i < 4; i++) {
      h ^= (v >>> (8 * i)) & 0xff;
      h *= 0x100000001b3L;
    }
    return h;
  }

  static String ser(Value v) {
    StringBuilder b = new StringBuilder().append(v.getWidth()).append(':');
    for (int i = v.getWidth() - 1; i >= 0; i--) {
      Value x = v.get(i);
      b.append(x == Value.TRUE ? '1' : x == Value.FALSE ? '0' : x == Value.UNKNOWN ? 'u' : 'e');
    }
    return b.toString();
  }

  static String attr(String n, Object v) { return "      <a name=\"" + n + "\" val=\"" + v + "\"/>\n"; }

  static String header() {
    return "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n<project source=\"5.1.0dev\" version=\"1.0\">\n"
        + "  <lib desc=\"#Wiring\" name=\"0\"/>\n  <lib desc=\"#Gates\" name=\"1\"/>\n  <lib desc=\"#Memory\" name=\"2\"/>\n"
        + "  <lib desc=\"#Plexers\" name=\"3\"/>\n  <lib desc=\"#I/O\" name=\"4\"/>\n  <lib desc=\"#Arithmetic\" name=\"5\"/>\n"
        + "  <main name=\"main\"/>\n  <circuit name=\"main\">\n";
  }

  static Project load(String text, Path file) throws Exception {
    Files.writeString(file, text);
    return new Project(LogisimFile.load(file.toFile(), new Loader(null)));
  }

  static Random R;

  /** Random attributes for one Video (some of them written explicitly at their default). */
  static String randomAttrs(boolean small) {
    StringBuilder at = new StringBuilder();
    if (R.nextInt(3) == 0) at.append(attr("cursor", R.nextBoolean() ? "No Cursor" : "Blinking Dot"));
    if (R.nextInt(2) == 0) at.append(attr("reset", R.nextBoolean() ? "Synchronous" : "Asynchronous"));
    if (R.nextInt(5) != 0) at.append(attr("color", COLORS[R.nextInt(COLORS.length)]));
    if (!small && R.nextInt(6) == 0) at.append(attr("resolution", RES[R.nextInt(RES.length)]));
    if (small) {
      int k = R.nextInt(10);
      if (k < 7) {
        at.append(attr("width", 2 + R.nextInt(R.nextInt(3) == 0 ? 40 : 12)));
        at.append(attr("height", 2 + R.nextInt(R.nextInt(3) == 0 ? 40 : 12)));
      } else if (k < 9) {
        String[] p = {"320x240", "256x256"};
        String s = p[R.nextInt(p.length)];
        at.append(attr("width", s.split("x")[0])).append(attr("height", s.split("x")[1]));
      }
    } else {
      int k = R.nextInt(6);
      if (k == 0) {
        String s = RES[R.nextInt(RES.length - 1)];
        at.append(attr("width", s.split("x")[0])).append(attr("height", s.split("x")[1]));
      } else if (k <= 3) {
        if (R.nextInt(4) != 0) at.append(attr("width", 2 + R.nextInt(R.nextInt(4) == 0 ? 4095 : 300)));
        if (R.nextInt(4) != 0) at.append(attr("height", 2 + R.nextInt(R.nextInt(8) == 0 ? 1000 : 300)));
      } else if (k == 4) {
        at.append(attr("width", 128)).append(attr("height", 2 + R.nextInt(4)));
      }
    }
    if (R.nextInt(2) == 0) at.append(attr("scale", 1 + R.nextInt(8)));
    return at.toString();
  }

  public static void main(String[] a) throws Exception {
    Path dir = Paths.get(a[0]);
    Files.createDirectories(dir);
    R = new Random(7101);
    Class<?> videoC = Class.forName("com.cburch.logisim.std.io.Video");
    Method getCM = videoC.getDeclaredMethod("getColorModel", Object.class);
    getCM.setAccessible(true);

    // ---- colour models ----
    StringBuilder cm = new StringBuilder();
    for (String m : COLORS) {
      // the option strings are the interned constants of Video, as after parsing
      Field f = null;
      for (Field ff : videoC.getDeclaredFields()) {
        if (ff.getType() == String.class && Modifier.isStatic(ff.getModifiers())) {
          ff.setAccessible(true);
          if (m.equals(ff.get(null))) f = ff;
        }
      }
      Object key = f.get(null);
      ColorModel c = (ColorModel) getCM.invoke(null, key);
      int bpp = c.getPixelSize();
      long h = 0xcbf29ce484222325L;
      for (int p = 0; p < (1 << bpp); p++) h = fnv(h, c.getRGB(p) & 0xffffff);
      cm.append("cm|").append(m).append('|').append(bpp).append('|').append(Long.toHexString(h)).append('\n');
      int[] samples = {-1, -2, 1 << bpp, (1 << bpp) + 5, 255, 256, 4095, 65535, 0x7fffffff, 0x80000000, 0x12345678};
      List<Integer> ps = new ArrayList<>();
      for (int s : samples) ps.add(s);
      for (int i = 0; i < 24; i++) ps.add(R.nextInt());
      for (int i = 0; i < 24; i++) ps.add(R.nextInt(1 << bpp));
      for (int p : ps) cm.append("px|").append(m).append('|').append(p).append('|').append(Integer.toHexString(c.getRGB(p) & 0xffffff)).append('\n');
    }
    Files.writeString(dir.resolve("cm.txt"), cm.toString());

    // ---- geometry, tool tips, load + save ----
    {
      StringBuilder b = new StringBuilder(header());
      int n = 48;
      for (int i = 0; i < n; i++) {
        String at = randomAttrs(false);
        b.append("    <comp lib=\"4\" loc=\"(").append(1000 + 5000 * (i % 8)).append(',').append(5000 + 5000 * (i / 8)).append(")\" name=\"RGB Video\"");
        if (at.isEmpty()) b.append("/>\n"); else b.append(">\n").append(at).append("    </comp>\n");
      }
      b.append("  </circuit>\n</project>\n");
      Path in = dir.resolve("tmp.circ");
      Project proj = load(b.toString(), in);
      Files.writeString(dir.resolve("video_geom_in.circ.txt"), b.toString());
      Circuit circ = proj.getLogisimFile().getMainCircuit();
      List<Component> comps = new ArrayList<>(circ.getNonWires());
      comps.sort(Comparator.comparingInt((Component c) -> c.getLocation().y).thenComparingInt(c -> c.getLocation().x));
      StringBuilder g = new StringBuilder();
      for (Component c : comps) {
        Bounds bd = c.getBounds();
        g.append("geom|(").append(c.getLocation().x).append(',').append(c.getLocation().y).append(")|");
        g.append(bd.getX()).append(',').append(bd.getY()).append(',').append(bd.getWidth()).append(',').append(bd.getHeight()).append('|');
        for (int i = 0; i < c.getEnds().size(); i++) {
          EndData e = c.getEnd(i);
          g.append('(').append(e.getLocation().x).append(',').append(e.getLocation().y).append("):").append(e.getWidth().getWidth()).append(' ');
        }
        AttributeSet as = c.getAttributeSet();
        g.append('|');
        for (Attribute<?> at : as.getAttributes()) {
          if (at.isHidden()) continue;
          @SuppressWarnings("unchecked") Attribute<Object> ao = (Attribute<Object>) at;
          g.append(at.getName()).append('=').append(ao.toStandardString(as.getValue(ao))).append(';');
        }
        g.append('\n');
        // tool tips around the ends
        ToolTipMaker tm = (ToolTipMaker) c.getFeature(ToolTipMaker.class);
        int lx = c.getLocation().x, ly = c.getLocation().y;
        for (int dx = -8; dx <= 70; dx += 3) {
          for (int dy : new int[] {-6, 0, 4, 11}) {
            String t = tm.getToolTip(new ComponentUserEvent(null, lx + dx, ly + dy));
            g.append("tip|(").append(lx).append(',').append(ly).append(")|").append(dx).append(',').append(dy).append('|').append(t).append('\n');
          }
        }
      }
      Files.writeString(dir.resolve("geom.txt"), g.toString());
      ByteArrayOutputStream bos = new ByteArrayOutputStream();
      proj.getLogisimFile().write(bos, proj.getLogisimFile().getLoader());
      Files.writeString(dir.resolve("video_saved.circ.txt"), bos.toString(StandardCharsets.UTF_8));
      Files.deleteIfExists(in);
    }

    // ---- simulation ----
    Field clockF = Propagator.class.getDeclaredField("clock"); clockF.setAccessible(true);
    Class<?> pinC = Class.forName("com.cburch.logisim.std.wiring.Pin");
    Method getState = pinC.getDeclaredMethod("getState", InstanceState.class); getState.setAccessible(true);
    Class<?> pinStateC = Class.forName("com.cburch.logisim.std.wiring.Pin$PinState");
    Field intendedF = pinStateC.getDeclaredField("intendedValue"); intendedF.setAccessible(true);
    Class<?> stC = Class.forName("com.cburch.logisim.std.io.Video$State");
    Field imgF = stC.getDeclaredField("img"); imgF.setAccessible(true);
    Field lxF = stC.getDeclaredField("lastX"); lxF.setAccessible(true);
    Field lyF = stC.getDeclaredField("lastY"); lyF.setAccessible(true);
    Field colF = stC.getDeclaredField("color"); colF.setAccessible(true);
    StringBuilder out = new StringBuilder();
    int circuits = 120;
    for (int n = 0; n < circuits; n++) {
      String at = randomAttrs(true);
      // every colour model and both reset modes appear
      if (!at.contains("\"color\"")) at += attr("color", COLORS[n % COLORS.length]);
      if (!at.contains("\"reset\"")) at += attr("reset", (n / COLORS.length) % 2 == 0 ? "Asynchronous" : "Synchronous");
      StringBuilder b0 = new StringBuilder(header());
      b0.append("    <comp lib=\"4\" loc=\"(800,1500)\" name=\"RGB Video\">\n").append(at).append("    </comp>\n  </circuit>\n</project>\n");
      Project p1 = load(b0.toString(), dir.resolve("tmp.circ"));
      Component vc = p1.getLogisimFile().getMainCircuit().getNonWires().iterator().next();
      StringBuilder comps = new StringBuilder();
      StringBuilder wires = new StringBuilder();
      comps.append("    <comp lib=\"4\" loc=\"(800,1500)\" name=\"RGB Video\">\n").append(at).append("    </comp>\n");
      for (int i = 0; i < vc.getEnds().size(); i++) {
        if (R.nextInt(100) >= 95) continue; // an unconnected input now and then
        EndData e = vc.getEnd(i);
        int w = e.getWidth().getWidth();
        int py = 100 + 100 * i;
        StringBuilder pa = new StringBuilder();
        if (w != 1) pa.append(attr("width", w));
        // initial values make the first propagation write (the null lastClock counts as an edge)
        if (R.nextInt(3) == 0) pa.append(attr("initial", "0x" + Long.toHexString(R.nextLong() & ((1L << w) - 1))));
        comps.append("    <comp lib=\"0\" loc=\"(100,").append(py).append(")\" name=\"Pin\"");
        if (pa.length() == 0) comps.append("/>\n"); else comps.append(">\n").append(pa).append("    </comp>\n");
        int tx = 300 + 10 * i;
        int px = e.getLocation().x, ppy = e.getLocation().y, ly = ppy + 40 + 10 * i;
        wires.append("    <wire from=\"(100,").append(py).append(")\" to=\"(").append(tx).append(',').append(py).append(")\"/>\n");
        wires.append("    <wire from=\"(").append(tx).append(',').append(py).append(")\" to=\"(").append(tx).append(',').append(ly).append(")\"/>\n");
        wires.append("    <wire from=\"(").append(tx).append(',').append(ly).append(")\" to=\"(").append(px).append(',').append(ly).append(")\"/>\n");
        wires.append("    <wire from=\"(").append(px).append(',').append(ly).append(")\" to=\"(").append(px).append(',').append(ppy).append(")\"/>\n");
      }
      String text = header() + comps + wires + "  </circuit>\n</project>\n";
      Files.writeString(dir.resolve("v" + n + ".circ"), text);
      Project proj = load(text, dir.resolve("tmp.circ"));
      Circuit circ = proj.getLogisimFile().getMainCircuit();
      CircuitState state = CircuitState.createRootState(proj, circ, Thread.currentThread());
      Propagator prop = state.getPropagator();
      Component video = null;
      List<Component> pins = new ArrayList<>();
      for (Component comp : circ.getNonWires()) {
        if (comp.getFactory().getName().equals("RGB Video")) video = comp;
        else pins.add(comp);
      }
      pins.sort(Comparator.comparingInt((Component c) -> c.getLocation().y));
      Component clkPin = null;
      for (Component p : pins) if (p.getLocation().y == 100 + 100 * 1) clkPin = p;
      int steps = 90;
      for (int step = 0; step <= steps; step++) {
        String action = "init";
        int k = R.nextInt(100);
        if (step > 0 && k < 4) {
          // attribute change on the video (ends may change width: the pins then mismatch)
          AttributeSet as = video.getAttributeSet();
          String an, av;
          int which = R.nextInt(6);
          if (which == 0) { an = "width"; av = "" + (2 + R.nextInt(30)); }
          else if (which == 1) { an = "height"; av = "" + (2 + R.nextInt(30)); }
          else if (which == 2) { an = "color"; av = COLORS[R.nextInt(COLORS.length)]; }
          else if (which == 3) { an = "reset"; av = R.nextBoolean() ? "Synchronous" : "Asynchronous"; }
          else if (which == 4) { an = "scale"; av = "" + (1 + R.nextInt(8)); }
          else { an = "resolution"; av = R.nextBoolean() ? "Custom" : RES[R.nextInt(3)]; }
          @SuppressWarnings("unchecked") Attribute<Object> ao = (Attribute<Object>) as.getAttribute(an);
          CircuitMutation m = new CircuitMutation(circ);
          m.set(video, ao, ao.parse(av));
          m.execute();
          action = "attr=" + an + ":" + av;
        } else if (step > 0 && !pins.isEmpty()) {
          Component pin;
          Value v;
          if (clkPin != null && k < 45) {
            pin = clkPin;
            InstanceState ist = state.getInstanceState(pin);
            Value cur = (Value) intendedF.get(getState.invoke(null, ist));
            v = R.nextInt(30) == 0 ? (R.nextBoolean() ? Value.UNKNOWN : Value.ERROR) : cur == Value.TRUE ? Value.FALSE : Value.TRUE;
          } else {
            pin = pins.get(R.nextInt(pins.size()));
            int w = pin.getEnd(0).getWidth().getWidth();
            Value[] bits = new Value[w];
            boolean big = R.nextInt(6) == 0;
            for (int i = 0; i < w; i++) {
              int kk = R.nextInt(100);
              // mostly small coordinates (inside the screen), sometimes undefined bits
              boolean zero = !big && w > 3 && i >= w - 2;
              bits[i] = kk < 2 ? Value.UNKNOWN : kk < 3 ? Value.ERROR : zero ? Value.FALSE : kk < 50 ? Value.TRUE : Value.FALSE;
            }
            v = Value.create(bits);
          }
          InstanceState ist = state.getInstanceState(pin);
          Object ps = getState.invoke(null, ist);
          intendedF.set(ps, v);
          state.markComponentAsDirty(pin);
          action = pin.getLocation().x + "," + pin.getLocation().y + "=" + ser(v);
        }
        prop.propagate();
        StringBuilder vals = new StringBuilder();
        TreeSet<String> locs = new TreeSet<>();
        for (Component comp : circ.getNonWires()) for (int i = 0; i < comp.getEnds().size(); i++) { Location l = comp.getEnd(i).getLocation(); locs.add(l.x + "," + l.y); }
        for (String ls : locs) { String[] xy = ls.split(","); vals.append(vals.length() == 0 ? "" : ";").append(ls).append("=").append(ser(state.getValue(Location.create(Integer.parseInt(xy[0]), Integer.parseInt(xy[1]), false)))); }
        Object st = state.getData(video);
        if (st != null) {
          BufferedImage img = (BufferedImage) imgF.get(st);
          long h = 0xcbf29ce484222325L;
          for (int y = 0; y < img.getHeight(); y++) for (int x = 0; x < img.getWidth(); x++) h = fnv(h, img.getRGB(x, y));
          vals.append(";video=").append(img.getWidth()).append('x').append(img.getHeight()).append(',').append(Long.toHexString(h)).append(',')
              .append(lxF.get(st)).append(',').append(lyF.get(st)).append(',').append(colF.get(st));
        }
        Bounds bd = video.getBounds();
        vals.append(";vbounds=").append(bd.getX()).append(',').append(bd.getY()).append(',').append(bd.getWidth()).append(',').append(bd.getHeight());
        out.append("sim.step|v").append(n).append("|").append(step).append("|").append(action).append("|").append(clockF.get(prop)).append("|").append(prop.isOscillating()).append("|").append(vals).append("\n");
        if (prop.isOscillating()) break;
      }
    }
    Files.deleteIfExists(dir.resolve("tmp.circ"));
    Files.writeString(dir.resolve("video.txt"), out.toString());
    System.exit(0);
  }
}
