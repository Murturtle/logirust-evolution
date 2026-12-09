import com.cburch.logisim.circuit.*;
import com.cburch.logisim.comp.*;
import com.cburch.logisim.data.*;
import com.cburch.logisim.file.*;
import com.cburch.logisim.instance.*;
import com.cburch.logisim.proj.Project;
import java.io.*;
import java.lang.reflect.*;
import java.nio.file.*;
import java.util.*;

/** Simulation golden vectors: random circuits run in the ORIGINAL Propagator/CircuitState. */
public class GoldenSim {
  static String ser(Value v) {
    StringBuilder b = new StringBuilder().append(v.getWidth()).append(':');
    for (int i = v.getWidth() - 1; i >= 0; i--) {
      Value x = v.get(i);
      b.append(x == Value.TRUE ? '1' : x == Value.FALSE ? '0' : x == Value.UNKNOWN ? 'u' : 'e');
    }
    return b.toString();
  }

  static class Spec { String lib, name; int x, y; String attrs = ""; boolean isPin, outPin; int nInputs; }
  static final Map<String, List<Integer>> TYPES = new HashMap<>();

  static String xml(List<Spec> comps, List<int[]> wires) {
    StringBuilder b = new StringBuilder();
    b.append("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n<project source=\"5.1.0dev\" version=\"1.0\">\n");
    b.append("  <lib desc=\"#Wiring\" name=\"0\"/>\n  <lib desc=\"#Gates\" name=\"1\"/>\n  <lib desc=\"#Memory\" name=\"2\"/>\n  <main name=\"main\"/>\n  <circuit name=\"main\">\n");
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
    Loader loader = new Loader(null);
    LogisimFile lf = LogisimFile.load(file.toFile(), loader);
    return new Project(lf);
  }

  public static void main(String[] a) throws Exception {
    Path dir = Paths.get(a[0]);
    Files.createDirectories(dir);
    Random r = new Random(2024);
    String[] gates = {"AND Gate", "OR Gate", "NAND Gate", "NOR Gate", "XOR Gate", "XNOR Gate", "NOT Gate"};
    StringBuilder out = new StringBuilder();
    Field clockF = Propagator.class.getDeclaredField("clock"); clockF.setAccessible(true);
    Class<?> pinC = Class.forName("com.cburch.logisim.std.wiring.Pin");
    Method getState = pinC.getDeclaredMethod("getState", InstanceState.class); getState.setAccessible(true);
    Class<?> pinStateC = Class.forName("com.cburch.logisim.std.wiring.Pin$PinState");
    Field intendedF = pinStateC.getDeclaredField("intendedValue"); intendedF.setAccessible(true);

    int circuits = 80;
    for (int n = 0; n < circuits; n++) {
      int nIn = 1 + r.nextInt(3), nGate = 1 + r.nextInt(6), nOut = 1 + r.nextInt(2);
      List<Spec> comps = new ArrayList<>();
      int band = 0;
      for (int i = 0; i < nIn; i++) { Spec s = new Spec(); s.lib = "0"; s.name = "Pin"; s.x = 100; s.y = 100 + 150 * (band++); s.isPin = true; comps.add(s); }
      boolean hasClock = r.nextInt(2) == 0;
      if (hasClock) {
        Spec s = new Spec(); s.lib = "0"; s.name = "Clock"; s.x = 100; s.y = 100 + 150 * (band++);
        int hi = 1 + r.nextInt(3), lo = 1 + r.nextInt(3), ph = r.nextInt(5);
        StringBuilder at = new StringBuilder();
        if (hi != 1) at.append("      <a name=\"highDuration\" val=\"" + hi + "\"/>\n");
        if (lo != 1) at.append("      <a name=\"lowDuration\" val=\"" + lo + "\"/>\n");
        if (ph != 0) at.append("      <a name=\"phaseOffset\" val=\"" + ph + "\"/>\n");
        s.attrs = at.toString();
        comps.add(s);
      }
      if (r.nextInt(3) == 0) {
        Spec s = new Spec(); s.lib = "0"; s.name = "Pull Resistor"; s.x = 100; s.y = 100 + 150 * (band++);
        String pv = new String[]{"0", "1", "X"}[r.nextInt(3)];
        if (!pv.equals("0")) s.attrs = "      <a name=\"pull\" val=\"" + pv + "\"/>\n";
        comps.add(s);
      }
      int nFf = r.nextInt(3);
      for (int i = 0; i < nFf; i++) {
        Spec s = new Spec(); s.lib = "2"; s.x = 500; s.y = 100 + 150 * (band++);
        String[] names = {"D Flip-Flop", "T Flip-Flop", "J-K Flip-Flop", "S-R Flip-Flop"};
        int k = r.nextInt(4);
        s.name = names[k];
        String[] trigs = (k == 0 || k == 3) ? new String[]{"rising", "falling", "high", "low"} : new String[]{"rising", "falling"};
        String tr = trigs[r.nextInt(trigs.length)];
        StringBuilder at = new StringBuilder();
        if (!tr.equals("rising")) at.append("      <a name=\"trigger\" val=\"" + tr + "\"/>\n");
        if (r.nextInt(3) == 0) at.append("      <a name=\"appearance\" val=\"classic\"/>\n");
        s.attrs = at.toString();
        comps.add(s);
      }
      int nConst = r.nextInt(3);
      for (int i = 0; i < nConst; i++) {
        Spec s = new Spec(); s.lib = "0"; s.x = 100; s.y = 100 + 150 * (band++);
        int kind = r.nextInt(3);
        if (kind == 0) {
          s.name = "Constant";
          int w = new int[]{1, 1, 1, 2, 3}[r.nextInt(5)];
          long v = r.nextInt(1 << w);
          s.attrs = (w != 1 ? "      <a name=\"width\" val=\"" + w + "\"/>\n" : "") + (v != 1 ? "      <a name=\"value\" val=\"0x" + Long.toHexString(v) + "\"/>\n" : "");
        } else {
          s.name = kind == 1 ? "Power" : "Ground";
          int w = r.nextInt(4) == 0 ? 2 : 1;
          s.attrs = w != 1 ? "      <a name=\"width\" val=\"" + w + "\"/>\n" : "";
        }
        comps.add(s);
      }
      for (int i = 0; i < nGate; i++) {
        Spec s = new Spec(); s.lib = "1"; s.name = gates[r.nextInt(gates.length)]; s.x = 400 + 200 * r.nextInt(3); s.y = 100 + 150 * (band++);
        if (!s.name.equals("NOT Gate")) {
          s.nInputs = 2 + r.nextInt(3);
          if (s.nInputs != 2) s.attrs = "      <a name=\"inputs\" val=\"" + s.nInputs + "\"/>\n";
        } else s.nInputs = 1;
        comps.add(s);
      }
      for (int i = 0; i < nOut; i++) { Spec s = new Spec(); s.lib = "0"; s.name = "Pin"; s.x = 1000; s.y = 100 + 150 * (band++); s.isPin = true; s.outPin = true;
        s.attrs = "      <a name=\"facing\" val=\"west\"/>\n      <a name=\"type\" val=\"output\"/>\n"; comps.add(s); }

      // Phase 1: load components only to learn port locations.
      Project p1 = load(xml(comps, new ArrayList<>()), dir.resolve("tmp.circ"));
      Circuit c1 = p1.getLogisimFile().getMainCircuit();
      Map<String, List<Location>> ports = new HashMap<>();
      for (Component comp : c1.getNonWires()) {
        List<Location> l = new ArrayList<>();
        List<Integer> ty = new ArrayList<>();
        for (int i = 0; i < comp.getEnds().size(); i++) { l.add(comp.getEnd(i).getLocation()); ty.add(comp.getEnd(i).getType()); }
        ports.put(comp.getLocation().x + "," + comp.getLocation().y, l);
        TYPES.put(comp.getLocation().x + "," + comp.getLocation().y, ty);
      }
      // Sources: input pins and gate outputs; sinks: gate inputs and output pins.
      List<Location> sources = new ArrayList<>();
      List<Location> sinks = new ArrayList<>();
      for (Spec s : comps) {
        List<Location> l = ports.get(s.x + "," + s.y);
        if (s.isPin && !s.outPin) sources.add(l.get(0));
        else if (s.isPin) sinks.add(l.get(0));
        else {
          List<Integer> ty = TYPES.get(s.x + "," + s.y);
          for (int i = 0; i < l.size(); i++) { if (ty.get(i) == EndData.INPUT_ONLY) sinks.add(l.get(i)); else sources.add(l.get(i)); }
        }
      }
      Map<Location, List<Location>> nets = new LinkedHashMap<>();
      for (Location sink : sinks) {
        Location src = sources.get(r.nextInt(sources.size()));
        nets.computeIfAbsent(src, k -> new ArrayList<>()).add(sink);
      }
      List<int[]> wires = new ArrayList<>();
      int netIdx = 0;
      for (Map.Entry<Location, List<Location>> e : nets.entrySet()) {
        int tx = 1100 + 10 * netIdx++;
        List<Location> terms = new ArrayList<>(); terms.add(e.getKey()); terms.addAll(e.getValue());
        TreeSet<Integer> ys = new TreeSet<>();
        for (Location t : terms) { wires.add(new int[]{t.x, t.y, tx, t.y}); ys.add(t.y); }
        Integer prev = null;
        for (Integer y : ys) { if (prev != null) wires.add(new int[]{tx, prev, tx, y}); prev = y; }
      }
      String text = xml(comps, wires);
      Files.writeString(dir.resolve("c" + n + ".circ"), text);
      Project proj = load(text, dir.resolve("tmp.circ"));
      Circuit circ = proj.getLogisimFile().getMainCircuit();
      CircuitState state = CircuitState.createRootState(proj, circ, Thread.currentThread());
      Propagator prop = state.getPropagator();
      TreeSet<String> locs = new TreeSet<>();
      for (Component comp : circ.getNonWires()) for (int i = 0; i < comp.getEnds().size(); i++) { Location l = comp.getEnd(i).getLocation(); locs.add(l.x + "," + l.y); }
      List<Component> pins = new ArrayList<>();
      for (Component comp : circ.getNonWires()) if (comp.getFactory().getClass().getSimpleName().equals("Pin") && comp.getEnd(0).getType() == EndData.OUTPUT_ONLY) pins.add(comp);
      pins.sort(Comparator.comparingInt((Component c) -> c.getLocation().y));
      for (int step = 0; step <= 10; step++) {
        String action = "init";
        if (step > 0 && hasClock && r.nextInt(3) == 0) {
          action = "tick";
          prop.toggleClocks();
        } else if (step > 0) {
          Component pin = pins.get(r.nextInt(pins.size()));
          Value v = r.nextBoolean() ? Value.TRUE : Value.FALSE;
          InstanceState ist = state.getInstanceState(pin);
          Object ps = getState.invoke(null, ist);
          intendedF.set(ps, v);
          state.markComponentAsDirty(pin);
          action = pin.getLocation().x + "," + pin.getLocation().y + "=" + ser(v);
        }
        prop.propagate();
        StringBuilder vals = new StringBuilder();
        for (String ls : locs) { String[] xy = ls.split(","); vals.append(vals.length() == 0 ? "" : ";").append(ls).append("=").append(ser(state.getValue(Location.create(Integer.parseInt(xy[0]), Integer.parseInt(xy[1]), false)))); }
        out.append("sim.step|c").append(n).append("|").append(step).append("|").append(action).append("|").append(clockF.get(prop)).append("|").append(prop.isOscillating()).append("|").append(vals).append("\n");
        if (prop.isOscillating()) break;
      }
    }
    Files.deleteIfExists(dir.resolve("tmp.circ"));
    Files.writeString(dir.resolve("sim.txt"), out.toString());
    System.exit(0); // the JVM otherwise lingers on non-daemon threads
  }
}
