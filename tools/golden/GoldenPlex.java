import com.cburch.logisim.circuit.*;
import com.cburch.logisim.comp.*;
import com.cburch.logisim.data.*;
import com.cburch.logisim.file.*;
import com.cburch.logisim.instance.*;
import com.cburch.logisim.proj.Project;
import java.lang.reflect.*;
import java.nio.file.*;
import java.util.*;

/** Plexer (Multiplexer/Demultiplexer/Decoder) simulation goldens from the ORIGINAL engine. */
public class GoldenPlex {
  static String ser(Value v) {
    StringBuilder b = new StringBuilder().append(v.getWidth()).append(':');
    for (int i = v.getWidth() - 1; i >= 0; i--) {
      Value x = v.get(i);
      b.append(x == Value.TRUE ? '1' : x == Value.FALSE ? '0' : x == Value.UNKNOWN ? 'u' : 'e');
    }
    return b.toString();
  }

  static class Spec { String lib = "0", name; int x, y; String attrs = ""; }

  static String xml(String source, List<Spec> comps, List<int[]> wires) {
    StringBuilder b = new StringBuilder();
    b.append("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n<project source=\"" + source + "\" version=\"1.0\">\n");
    b.append("  <lib desc=\"#Wiring\" name=\"0\"/>\n  <lib desc=\"#Gates\" name=\"1\"/>\n  <lib desc=\"#Memory\" name=\"2\"/>\n  <lib desc=\"#Plexers\" name=\"3\"/>\n  <main name=\"main\"/>\n  <circuit name=\"main\">\n");
    for (Spec s : comps) {
      b.append("    <comp lib=\"").append(s.lib).append("\" loc=\"(").append(s.x).append(',').append(s.y).append(")\" name=\"").append(s.name).append("\"");
      if (s.attrs.isEmpty()) b.append("/>\n"); else b.append(">\n").append(s.attrs).append("    </comp>\n");
    }
    for (int[] w : wires) b.append("    <wire from=\"(").append(w[0]).append(',').append(w[1]).append(")\" to=\"(").append(w[2]).append(',').append(w[3]).append(")\"/>\n");
    b.append("  </circuit>\n</project>\n");
    return b.toString();
  }

  static Project load(String text, Path file) throws Exception {
    Files.writeString(file, text);
    return new Project(LogisimFile.load(file.toFile(), new Loader(null)));
  }

  static String attr(String n, Object v) { return "      <a name=\"" + n + "\" val=\"" + v + "\"/>\n"; }

  public static void main(String[] a) throws Exception {
    Path dir = Paths.get(a[0]);
    Files.createDirectories(dir);
    Random r = new Random(5150);
    StringBuilder out = new StringBuilder();
    Field clockF = Propagator.class.getDeclaredField("clock"); clockF.setAccessible(true);
    Class<?> pinC = Class.forName("com.cburch.logisim.std.wiring.Pin");
    Method getState = pinC.getDeclaredMethod("getState", InstanceState.class); getState.setAccessible(true);
    Class<?> pinStateC = Class.forName("com.cburch.logisim.std.wiring.Pin$PinState");
    Field intendedF = pinStateC.getDeclaredField("intendedValue"); intendedF.setAccessible(true);
    boolean reg = a.length > 1 && a[1].equals("reg");
    String[] names = {"Multiplexer", "Demultiplexer", "Decoder"};
    String[] dirs = {"east", "north", "west", "south"};

    int circuits = 160;
    for (int n = 0; n < circuits; n++) {
      String source = r.nextInt(4) == 0 ? (r.nextBoolean() ? "3.6.1" : "3.6.2") : "5.1.0dev";
      Spec pl = new Spec(); pl.lib = "3"; pl.name = names[r.nextInt(3)]; pl.x = 800; pl.y = 2005;
      StringBuilder at = new StringBuilder();
      if (reg) {
        pl.lib = "2"; pl.name = "Register"; source = "5.1.0dev";
        if (r.nextInt(3) != 0) at.append(attr("width", 1 + r.nextInt(8)));
        if (r.nextInt(2) == 0) at.append(attr("trigger", new String[]{"rising", "falling", "high", "low"}[r.nextInt(4)]));
        if (r.nextInt(3) == 0) at.append(attr("appearance", "classic"));
        pl.attrs = at.toString();
      }
      boolean mux = pl.name.equals("Multiplexer"), dec = pl.name.equals("Decoder");
      if (!reg) {
      if (r.nextInt(3) != 0) at.append(attr("facing", dirs[r.nextInt(4)]));
      if (mux && r.nextInt(2) == 0) at.append(attr("size", r.nextBoolean() ? 20 : 40));
      if (r.nextInt(2) == 0) at.append(attr("selloc", r.nextBoolean() ? "bl" : "tr"));
      if (r.nextInt(4) != 0) at.append(attr("select", 1 + r.nextInt(4)));
      if (!dec && r.nextInt(3) != 0) at.append(attr("width", 1 + r.nextInt(4)));
      if (!mux && r.nextInt(2) == 0) at.append(attr("tristate", r.nextBoolean()));
      if (r.nextInt(2) == 0) at.append(attr("disabled", r.nextBoolean() ? "Z" : "0"));
      if (r.nextInt(2) == 0) at.append(attr("enable", r.nextBoolean()));
      pl.attrs = at.toString();
      }
      List<Spec> comps = new ArrayList<>();
      comps.add(pl);
      Project p1 = load(xml(source, comps, new ArrayList<>()), dir.resolve("tmp.circ"));
      Component pc = null;
      for (Component comp : p1.getLogisimFile().getMainCircuit().getNonWires()) pc = comp;
      int ne = pc.getEnds().size();
      List<int[]> wires = new ArrayList<>();
      int band = 0;
      for (int i = 0; i < ne; i++) {
        EndData e = pc.getEnd(i);
        boolean in = e.getType() == EndData.INPUT_ONLY;
        if (r.nextInt(100) < (in ? 88 : 92)) {
          Spec pin = new Spec(); pin.name = "Pin";
          int w = e.getWidth().getWidth();
          pin.y = 100 + 150 * (band++);
          StringBuilder pa = new StringBuilder();
          if (in) { pin.x = 100; } else { pin.x = 1800; pa.append(attr("facing", "west")).append(attr("type", "output")); }
          if (w != 1) pa.append(attr("width", w));
          pin.attrs = pa.toString();
          comps.add(pin);
          int tx = in ? 300 + 10 * i : 1400 + 10 * i;
          int px = e.getLocation().x, py = e.getLocation().y;
          wires.add(new int[]{pin.x, pin.y, tx, pin.y});
          wires.add(new int[]{tx, pin.y, tx, py});
          wires.add(new int[]{tx, py, px, py});
        }
      }
      String text = xml(source, comps, wires);
      Files.writeString(dir.resolve((reg ? "r" : "p") + n + ".circ"), text);
      Project proj = load(text, dir.resolve("tmp.circ"));
      Circuit circ = proj.getLogisimFile().getMainCircuit();
      CircuitState state = CircuitState.createRootState(proj, circ, Thread.currentThread());
      Propagator prop = state.getPropagator();
      TreeSet<String> locs = new TreeSet<>();
      for (Component comp : circ.getNonWires()) for (int i = 0; i < comp.getEnds().size(); i++) { Location l = comp.getEnd(i).getLocation(); locs.add(l.x + "," + l.y); }
      List<Component> pins = new ArrayList<>();
      for (Component comp : circ.getNonWires()) if (comp.getFactory().getClass().getSimpleName().equals("Pin") && comp.getEnd(0).getType() == EndData.OUTPUT_ONLY) pins.add(comp);
      pins.sort(Comparator.comparingInt((Component c) -> c.getLocation().y));
      for (int step = 0; step <= (reg ? 30 : 14); step++) {
        String action = "init";
        if (step > 0 && !pins.isEmpty()) {
          Component pin = pins.get(r.nextInt(pins.size()));
          int w = pin.getEnd(0).getWidth().getWidth();
          Value[] bits = new Value[w];
          for (int i = 0; i < w; i++) {
            int k = r.nextInt(100);
            bits[i] = k < (reg ? 38 : 46) ? Value.TRUE : k < 92 ? Value.FALSE : k < 97 ? Value.UNKNOWN : Value.ERROR;
          }
          Value v = Value.create(bits);
          InstanceState ist = state.getInstanceState(pin);
          Object ps = getState.invoke(null, ist);
          intendedF.set(ps, v);
          state.markComponentAsDirty(pin);
          action = pin.getLocation().x + "," + pin.getLocation().y + "=" + ser(v);
        }
        prop.propagate();
        StringBuilder vals = new StringBuilder();
        for (String ls : locs) { String[] xy = ls.split(","); vals.append(vals.length() == 0 ? "" : ";").append(ls).append("=").append(ser(state.getValue(Location.create(Integer.parseInt(xy[0]), Integer.parseInt(xy[1]), false)))); }
        out.append("sim.step|" + (reg ? "r" : "p") + "").append(n).append("|").append(step).append("|").append(action).append("|").append(clockF.get(prop)).append("|").append(prop.isOscillating()).append("|").append(vals).append("\n");
        if (prop.isOscillating()) break;
      }
    }
    Files.deleteIfExists(dir.resolve("tmp.circ"));
    Files.writeString(dir.resolve(reg ? "reg.txt" : "plex.txt"), out.toString());
    System.exit(0);
  }
}
