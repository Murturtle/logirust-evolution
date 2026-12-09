import com.cburch.logisim.circuit.*;
import com.cburch.logisim.comp.*;
import com.cburch.logisim.data.*;
import com.cburch.logisim.file.*;
import com.cburch.logisim.instance.*;
import com.cburch.logisim.proj.Project;
import java.lang.reflect.*;
import java.nio.file.*;
import java.util.*;

/** Bus/splitter simulation goldens from the ORIGINAL engine: multi-bit pins, splitters, pulls. */
public class GoldenBus {
  static String ser(Value v) {
    StringBuilder b = new StringBuilder().append(v.getWidth()).append(':');
    for (int i = v.getWidth() - 1; i >= 0; i--) {
      Value x = v.get(i);
      b.append(x == Value.TRUE ? '1' : x == Value.FALSE ? '0' : x == Value.UNKNOWN ? 'u' : 'e');
    }
    return b.toString();
  }

  static class Spec { String lib = "0", name; int x, y; String attrs = ""; int width = 1; boolean outPin, inPin, splitter; int fanout, incoming; int[] bits; }
  static class Term { Location loc; int width; boolean src; Term(Location l, int w, boolean s) { loc = l; width = w; src = s; } }

  static String xml(List<Spec> comps, List<int[]> wires) {
    StringBuilder b = new StringBuilder();
    b.append("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n<project source=\"5.1.0dev\" version=\"1.0\">\n");
    b.append("  <lib desc=\"#Wiring\" name=\"0\"/>\n  <lib desc=\"#Gates\" name=\"1\"/>\n  <main name=\"main\"/>\n  <circuit name=\"main\">\n");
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

  public static void main(String[] a) throws Exception {
    Path dir = Paths.get(a[0]);
    Files.createDirectories(dir);
    Random r = new Random(77);
    StringBuilder out = new StringBuilder();
    Field clockF = Propagator.class.getDeclaredField("clock"); clockF.setAccessible(true);
    Class<?> pinC = Class.forName("com.cburch.logisim.std.wiring.Pin");
    Method getState = pinC.getDeclaredMethod("getState", InstanceState.class); getState.setAccessible(true);
    Class<?> pinStateC = Class.forName("com.cburch.logisim.std.wiring.Pin$PinState");
    Field intendedF = pinStateC.getDeclaredField("intendedValue"); intendedF.setAccessible(true);

    int circuits = 120;
    for (int n = 0; n < circuits; n++) {
      List<Spec> comps = new ArrayList<>();
      int band = 0;
      int nIn = 1 + r.nextInt(3);
      for (int i = 0; i < nIn; i++) { Spec s = new Spec(); s.name = "Pin"; s.x = 100; s.y = 100 + 150 * (band++); s.inPin = true; s.width = 1 + r.nextInt(4); if (s.width > 1) s.attrs = "      <a name=\"width\" val=\"" + s.width + "\"/>\n"; comps.add(s); }
      int nConst = r.nextInt(2);
      for (int i = 0; i < nConst; i++) { Spec s = new Spec(); s.name = "Constant"; s.x = 100; s.y = 100 + 150 * (band++); s.width = 1 + r.nextInt(4);
        long v = r.nextInt(1 << s.width); s.attrs = (s.width != 1 ? "      <a name=\"width\" val=\"" + s.width + "\"/>\n" : "") + "      <a name=\"value\" val=\"0x" + Long.toHexString(v) + "\"/>\n"; comps.add(s); }
      if (r.nextInt(3) == 0) { Spec s = new Spec(); s.name = "Pull Resistor"; s.x = 100; s.y = 100 + 150 * (band++); String pv = new String[]{"0", "1", "X"}[r.nextInt(3)]; if (!pv.equals("0")) s.attrs = "      <a name=\"pull\" val=\"" + pv + "\"/>\n"; comps.add(s); }
      int nSpl = 1 + r.nextInt(3);
      for (int i = 0; i < nSpl; i++) {
        Spec s = new Spec(); s.name = "Splitter"; s.x = 400 + 200 * r.nextInt(3); s.y = 100 + 150 * (band++); s.splitter = true;
        s.incoming = 2 + r.nextInt(4); s.fanout = 1 + r.nextInt(4);
        boolean explicit = r.nextInt(4) != 0;
        StringBuilder at = new StringBuilder();
        if (s.fanout != 2) at.append("      <a name=\"fanout\" val=\"" + s.fanout + "\"/>\n");
        if (s.incoming != 2) at.append("      <a name=\"incoming\" val=\"" + s.incoming + "\"/>\n");
        int app = r.nextInt(4);
        if (app == 1) at.append("      <a name=\"appear\" val=\"right\"/>\n");
        if (app == 2) at.append("      <a name=\"appear\" val=\"center\"/>\n");
        s.bits = new int[s.incoming];
        for (int b = 0; b < s.incoming; b++) {
          // value mapping: end index 0 = none
          int e = r.nextInt(s.fanout + 1);
          s.bits[b] = e;
          if (explicit) at.append("      <a name=\"bit" + b + "\" val=\"" + (e == 0 ? "none" : "" + (e - 1)) + "\"/>\n");
        }
        s.attrs = at.toString();
        comps.add(s);
      }
      int nGate = r.nextInt(3);
      for (int i = 0; i < nGate; i++) { Spec s = new Spec(); s.lib = "1"; s.name = new String[]{"AND Gate", "OR Gate", "XOR Gate", "NOT Gate"}[r.nextInt(4)]; s.x = 600; s.y = 100 + 150 * (band++); comps.add(s); }
      int nOut = 1 + r.nextInt(3);
      for (int i = 0; i < nOut; i++) { Spec s = new Spec(); s.name = "Pin"; s.x = 1000; s.y = 100 + 150 * (band++); s.outPin = true; s.width = 1 + r.nextInt(4);
        s.attrs = "      <a name=\"facing\" val=\"west\"/>\n      <a name=\"type\" val=\"output\"/>\n" + (s.width != 1 ? "      <a name=\"width\" val=\"" + s.width + "\"/>\n" : ""); comps.add(s); }

      Project p1 = load(xml(comps, new ArrayList<>()), dir.resolve("tmp.circ"));
      Map<String, List<Location>> ports = new HashMap<>();
      Map<String, List<Integer>> widths = new HashMap<>();
      for (Component comp : p1.getLogisimFile().getMainCircuit().getNonWires()) {
        List<Location> l = new ArrayList<>(); List<Integer> w = new ArrayList<>();
        for (int i = 0; i < comp.getEnds().size(); i++) { l.add(comp.getEnd(i).getLocation()); w.add(comp.getEnd(i).getWidth().getWidth()); }
        ports.put(comp.getLocation().x + "," + comp.getLocation().y, l);
        widths.put(comp.getLocation().x + "," + comp.getLocation().y, w);
      }
      List<Term> terms = new ArrayList<>();
      for (Spec s : comps) {
        List<Location> l = ports.get(s.x + "," + s.y); List<Integer> w = widths.get(s.x + "," + s.y);
        if (s.splitter) {
          boolean split = r.nextBoolean();
          terms.add(new Term(l.get(0), w.get(0), !split));
          for (int i = 1; i < l.size(); i++) if (w.get(i) > 0) terms.add(new Term(l.get(i), w.get(i), split));
        } else if (s.name.equals("Pull Resistor")) {
          terms.add(new Term(l.get(0), 0, true));
        } else if (s.inPin || s.name.equals("Constant")) {
          terms.add(new Term(l.get(0), s.width, true));
        } else if (s.outPin) {
          terms.add(new Term(l.get(0), s.width, false));
        } else { // gate
          terms.add(new Term(l.get(0), 1, true));
          for (int i = 1; i < l.size(); i++) terms.add(new Term(l.get(i), 1, false));
        }
      }
      Map<Location, List<Location>> nets = new LinkedHashMap<>();
      for (Term sink : terms) {
        if (sink.src) continue;
        List<Term> cands = new ArrayList<>();
        for (Term t : terms) if (t.src && (t.width == sink.width || t.width == 0 || r.nextInt(12) == 0)) cands.add(t);
        if (cands.isEmpty()) continue;
        Term src = cands.get(r.nextInt(cands.size()));
        nets.computeIfAbsent(src.loc, k -> new ArrayList<>()).add(sink.loc);
      }
      List<int[]> wires = new ArrayList<>();
      int netIdx = 0;
      for (Map.Entry<Location, List<Location>> e : nets.entrySet()) {
        int tx = 1100 + 10 * netIdx++;
        List<Location> ts = new ArrayList<>(); ts.add(e.getKey()); ts.addAll(e.getValue());
        TreeSet<Integer> ys = new TreeSet<>();
        for (Location t : ts) { wires.add(new int[]{t.x, t.y, tx, t.y}); ys.add(t.y); }
        Integer prev = null;
        for (Integer y : ys) { if (prev != null) wires.add(new int[]{tx, prev, tx, y}); prev = y; }
      }
      String text = xml(comps, wires);
      Files.writeString(dir.resolve("b" + n + ".circ"), text);
      Project proj = load(text, dir.resolve("tmp.circ"));
      Circuit circ = proj.getLogisimFile().getMainCircuit();
      CircuitState state = CircuitState.createRootState(proj, circ, Thread.currentThread());
      Propagator prop = state.getPropagator();
      TreeSet<String> locs = new TreeSet<>();
      for (Component comp : circ.getNonWires()) for (int i = 0; i < comp.getEnds().size(); i++) { Location l = comp.getEnd(i).getLocation(); locs.add(l.x + "," + l.y); }
      List<Component> pins = new ArrayList<>();
      for (Component comp : circ.getNonWires()) if (comp.getFactory().getClass().getSimpleName().equals("Pin") && comp.getEnd(0).getType() == EndData.OUTPUT_ONLY) pins.add(comp);
      pins.sort(Comparator.comparingInt((Component c) -> c.getLocation().y));
      for (int step = 0; step <= 8; step++) {
        String action = "init";
        if (step > 0) {
          Component pin = pins.get(r.nextInt(pins.size()));
          int w = pin.getEnd(0).getWidth().getWidth();
          Value v = Value.createKnown(BitWidth.create(w), r.nextInt(1 << w));
          InstanceState ist = state.getInstanceState(pin);
          Object ps = getState.invoke(null, ist);
          intendedF.set(ps, v);
          state.markComponentAsDirty(pin);
          action = pin.getLocation().x + "," + pin.getLocation().y + "=" + ser(v);
        }
        prop.propagate();
        StringBuilder vals = new StringBuilder();
        for (String ls : locs) { String[] xy = ls.split(","); vals.append(vals.length() == 0 ? "" : ";").append(ls).append("=").append(ser(state.getValue(Location.create(Integer.parseInt(xy[0]), Integer.parseInt(xy[1]), false)))); }
        out.append("sim.step|b").append(n).append("|").append(step).append("|").append(action).append("|").append(clockF.get(prop)).append("|").append(prop.isOscillating()).append("|").append(vals).append("\n");
        if (prop.isOscillating()) break;
      }
    }
    Files.deleteIfExists(dir.resolve("tmp.circ"));
    Files.writeString(dir.resolve("bus.txt"), out.toString());
    System.exit(0);
  }
}
