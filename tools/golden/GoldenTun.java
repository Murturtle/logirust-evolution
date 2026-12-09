import com.cburch.logisim.circuit.*;
import com.cburch.logisim.comp.*;
import com.cburch.logisim.data.*;
import com.cburch.logisim.file.*;
import com.cburch.logisim.instance.*;
import com.cburch.logisim.proj.Project;
import java.lang.reflect.*;
import java.nio.file.*;
import java.util.*;

/** RAM/ROM simulation goldens from the ORIGINAL engine. */
public class GoldenTun {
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
    Random r = new Random(9101);
    StringBuilder out = new StringBuilder();
    Field clockF = Propagator.class.getDeclaredField("clock"); clockF.setAccessible(true);
    Class<?> pinC = Class.forName("com.cburch.logisim.std.wiring.Pin");
    Method getState = pinC.getDeclaredMethod("getState", InstanceState.class); getState.setAccessible(true);
    Class<?> pinStateC = Class.forName("com.cburch.logisim.std.wiring.Pin$PinState");
    Field intendedF = pinStateC.getDeclaredField("intendedValue"); intendedF.setAccessible(true);
    String[] labels = {"a", "b", "a ", "", "b", "ab", " b"};
    for (int n = 0; n < 120; n++) {
      List<Spec> comps = new ArrayList<>();
      List<int[]> wires = new ArrayList<>();
      int k = 2 + r.nextInt(5);
      for (int i = 0; i < k; i++) {
        int y = 100 + 100 * i;
        Spec t = new Spec(); t.name = "Tunnel"; t.x = 800; t.y = y;
        StringBuilder ta = new StringBuilder();
        if (r.nextInt(2) == 0) ta.append(attr("facing", new String[]{"east", "north", "south", "west"}[r.nextInt(4)]));
        String lab = labels[r.nextInt(labels.length)];
        if (!lab.isEmpty()) ta.append(attr("label", lab));
        int w = r.nextInt(5) == 0 ? 2 : 1;
        if (w != 1) ta.append(attr("width", w));
        t.attrs = ta.toString();
        comps.add(t);
        boolean in = r.nextInt(3) != 0;
        Spec pin = new Spec(); pin.name = "Pin"; pin.y = y;
        StringBuilder pa = new StringBuilder();
        if (in) { pin.x = 100; } else { pin.x = 1800; pa.append(attr("facing", "west")).append(attr("type", "output")); }
        if (w != 1) pa.append(attr("width", w));
        pin.attrs = pa.toString();
        comps.add(pin);
        wires.add(new int[]{pin.x, y, 800, y});
      }
      String text = xml("5.1.0dev", comps, wires);
      Files.writeString(dir.resolve("t" + n + ".circ"), text);
      Project proj = load(text, dir.resolve("tmp.circ"));
      Circuit circ = proj.getLogisimFile().getMainCircuit();
      CircuitState state = CircuitState.createRootState(proj, circ, Thread.currentThread());
      Propagator prop = state.getPropagator();
      TreeSet<String> locs = new TreeSet<>();
      for (Component comp : circ.getNonWires()) if (!comp.getFactory().getClass().getSimpleName().equals("Tunnel")) for (int i = 0; i < comp.getEnds().size(); i++) { Location l = comp.getEnd(i).getLocation(); locs.add(l.x + "," + l.y); }
      for (Component comp : circ.getNonWires()) if (comp.getFactory().getClass().getSimpleName().equals("Tunnel")) { Location l = comp.getEnd(0).getLocation(); locs.add(l.x + "," + l.y); }
      List<Component> pins = new ArrayList<>();
      for (Component comp : circ.getNonWires()) if (comp.getFactory().getClass().getSimpleName().equals("Pin") && comp.getEnd(0).getType() == EndData.OUTPUT_ONLY) pins.add(comp);
      pins.sort(Comparator.comparingInt((Component c) -> c.getLocation().y));
      for (int step = 0; step <= 10; step++) {
        String action = "init";
        if (step > 0 && !pins.isEmpty()) {
          Component pin = pins.get(r.nextInt(pins.size()));
          int w = pin.getEnd(0).getWidth().getWidth();
          Value[] bits = new Value[w];
          for (int i = 0; i < w; i++) { int q = r.nextInt(100); bits[i] = q < 48 ? Value.TRUE : q < 94 ? Value.FALSE : q < 98 ? Value.UNKNOWN : Value.ERROR; }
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
        out.append("sim.step|t").append(n).append("|").append(step).append("|").append(action).append("|").append(clockF.get(prop)).append("|").append(prop.isOscillating()).append("|").append(vals).append("\n");
        if (prop.isOscillating()) break;
      }
    }
    Files.deleteIfExists(dir.resolve("tmp.circ"));
    Files.writeString(dir.resolve("tun.txt"), out.toString());
    System.exit(0);
  }
}
