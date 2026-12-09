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
public class GoldenMix {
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
    b.append("  <lib desc=\"#Wiring\" name=\"0\"/>\n  <lib desc=\"#Gates\" name=\"1\"/>\n  <lib desc=\"#Memory\" name=\"2\"/>\n  <lib desc=\"#Plexers\" name=\"3\"/>\n  <lib desc=\"#I/O\" name=\"4\"/>\n  <lib desc=\"#Arithmetic\" name=\"5\"/>\n  <main name=\"main\"/>\n  <circuit name=\"main\">\n");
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

  static String at(String n, Object v) { return "      <a name=\"" + n + "\" val=\"" + v + "\"/>\n"; }

  static String dumpLog(com.cburch.logisim.gui.log.Model m) {
    StringBuilder b = new StringBuilder();
    for (int i = 0; i < m.getSignalCount(); i++) {
      com.cburch.logisim.gui.log.Signal sg = m.getSignal(i);
      if (i > 0) b.append(";");
      b.append(sg.getName().replace("|", "!").replace(";", ",")).append("{");
      com.cburch.logisim.gui.log.Signal.Iterator it = sg.new Iterator();
      boolean first = true;
      if (it.value != null) do { if (!first) b.append(","); first = false; b.append(it.time).append(":").append(it.duration).append(":").append(ser(it.value)); } while (it.advance());
      b.append("}");
    }
    return b.toString() + "@" + m.getEndTime();
  }

  public static void main(String[] a) throws Exception {
    Path dir = Paths.get(a[0]);
    Files.createDirectories(dir);
    Random r = new Random(a.length > 1 ? Long.parseLong(a[1]) : 31337L);
    StringBuilder out = new StringBuilder();
    Field clockF = Propagator.class.getDeclaredField("clock"); clockF.setAccessible(true);
    Class<?> pinC = Class.forName("com.cburch.logisim.std.wiring.Pin");
    Method getState = pinC.getDeclaredMethod("getState", InstanceState.class); getState.setAccessible(true);
    Class<?> pinStateC = Class.forName("com.cburch.logisim.std.wiring.Pin$PinState");
    Field intendedF = pinStateC.getDeclaredField("intendedValue"); intendedF.setAccessible(true);
    String[][] pal = {
      {"1","AND Gate"},{"1","OR Gate"},{"1","XOR Gate"},{"1","NAND Gate"},{"1","NOT Gate"},{"1","Buffer"},{"1","Controlled Buffer"},{"1","Controlled Inverter"},{"1","Odd Parity"},
      {"2","D Flip-Flop"},{"2","J-K Flip-Flop"},{"2","T Flip-Flop"},{"2","Register"},{"2","Counter"},
      {"3","Multiplexer"},{"3","Decoder"},{"3","Demultiplexer"},{"3","BitSelector"},{"3","Priority Encoder"},
      {"5","Adder"},{"5","Subtractor"},{"5","Comparator"},{"5","Shifter"},{"5","Negator"},{"5","Multiplier"},
      {"2","RAM"},{"2","ROM"},{"0","Bit Extender"},{"4","LED"},{"0","Tunnel"},{"0","Splitter"}
    };
    if (a.length > 4 && a[4].equals("mem")) pal = new String[][]{{"2","RAM"},{"2","RAM"},{"2","ROM"},{"2","Register"},{"2","Register"},{"2","Counter"},{"3","Multiplexer"},{"5","Adder"},{"3","BitSelector"},{"2","D Flip-Flop"},{"0","Bit Extender"},{"1","Controlled Buffer"},{"1","AND Gate"}};
    boolean arith2 = a.length > 4 && a[4].equals("arith2");
    if (arith2) pal = new String[][]{{"5","Absolute"},{"5","MinMax"},{"5","SquareRoot"},{"5","Exponentiator"},{"5","BitAdder"},{"5","BitFinder"},{"5","Adder"},{"5","Comparator"},{"4","LED"}};
    boolean rng = a.length > 4 && a[4].equals("rng");
    if (rng) pal = new String[][]{{"2","Random"},{"2","Random"},{"2","Register"},{"2","D Flip-Flop"},{"4","LED"},{"1","AND Gate"}};
    boolean trans = a.length > 4 && a[4].equals("trans");
    if (trans) pal = new String[][]{{"0","Transistor"},{"0","Transistor"},{"0","Transmission Gate"},{"0","Pull Resistor"},{"0","Power"},{"0","Ground"},{"4","LED"},{"1","NOT Gate"}};
    boolean pla = a.length > 4 && a[4].equals("pla");
    if (pla) pal = new String[][]{{"1","PLA"},{"1","PLA"},{"1","AND Gate"},{"4","LED"}};
    boolean logm = a.length > 4 && a[4].equals("log");
    if (logm) pal = new String[][]{{"0","Clock"},{"0","Clock"},{"2","D Flip-Flop"},{"2","Register"},{"2","Counter"},{"2","Shift Register"},{"2","RAM"},{"1","AND Gate"},{"1","NOT Gate"},{"4","LED"},{"2","T Flip-Flop"}};
    int circuits = a.length > 2 ? Integer.parseInt(a[2]) : 160;
    for (int n = 0; n < circuits; n++) {
      List<Spec> comps = new ArrayList<>();
      int W = new int[]{1, 4, 8}[r.nextInt(3)];
      int band = 0;
      String clkAttrs = "";
      if (logm && r.nextBoolean()) clkAttrs = at("highDuration", 1 + r.nextInt(3)) + at("lowDuration", 1 + r.nextInt(3)) + at("phaseOffset", r.nextInt(2));
      int nIn = 3 + r.nextInt(4);
      for (int i = 0; i < nIn; i++) { Spec s = new Spec(); s.name = "Pin"; s.x = 100; s.y = 100 + 150 * (band++); s.inPin = true; s.width = (rng || r.nextInt(3) == 0) ? 1 : W; if (s.width > 1) s.attrs = at("width", s.width); if (logm && r.nextBoolean()) s.attrs = (s.attrs == null ? "" : s.attrs) + at("label", "i" + i); comps.add(s); }
      int nc = a.length > 3 ? Integer.parseInt(a[3]) + r.nextInt(5) : 2 + r.nextInt(5);
      int tun = 0;
      for (int i = 0; i < nc; i++) {
        String[] p = pal[r.nextInt(pal.length)];
        Spec s = new Spec(); s.lib = p[0]; s.name = p[1]; s.x = 500 + 350 * r.nextInt(3); s.y = 100 + 150 * (band++);
        StringBuilder q = new StringBuilder();
        String nm = p[1];
        boolean wide = !nm.equals("Decoder") && !nm.equals("Priority Encoder") && !nm.equals("D Flip-Flop") && !nm.equals("J-K Flip-Flop") && !nm.equals("T Flip-Flop") && !nm.equals("LED") && !nm.equals("BitSelector") && !nm.equals("Bit Extender") && !nm.equals("Splitter") && !nm.equals("Tunnel") && !nm.equals("RAM") && !nm.equals("ROM");
        if (wide && r.nextInt(4) != 0) q.append(at("width", W));
        if (nm.equals("Counter")) { q.setLength(0); q.append(at("width", Math.min(W, 4))); }
        if (nm.equals("Multiplexer") || nm.equals("Demultiplexer")) q.append(at("select", 1 + r.nextInt(2)));
        if (nm.equals("Decoder")) q.append(at("select", 1 + r.nextInt(2)));
        if (nm.equals("Priority Encoder")) q.append(at("select", 1 + r.nextInt(2)));
        if (nm.equals("BitSelector")) { q.append(at("width", W)); }
        if (nm.equals("Bit Extender")) { q.append(at("in_width", W)); q.append(at("out_width", W + r.nextInt(4))); q.append(at("type", new String[]{"zero","one","sign"}[r.nextInt(3)])); }
        if (nm.equals("RAM") || nm.equals("ROM")) { q.append(at("addrWidth", 2 + r.nextInt(2))); q.append(at("dataWidth", Math.min(W, 8))); if (nm.equals("RAM")) { q.append(at("databus", r.nextInt(3) == 0 ? "bidir" : "bibus")); if (r.nextInt(3) == 0) q.append(at("trigger", new String[]{"rising","falling","high","low"}[r.nextInt(4)])); if (r.nextInt(4) == 0) q.append(at("enables", "line")); if (r.nextInt(4) == 0) q.append(at("asyncread", true)); } }
        if (nm.equals("ROM")) q.append("      <a name=\"contents\">addr/data: 3 " + Math.min(W,8) + "\n1 2 3 4 5 6 7 8\n</a>\n");
        if (nm.equals("Adder") || nm.equals("Multiplier") || nm.equals("Comparator")) { if (r.nextInt(3)==0) q.setLength(0); q.append(at("width", W)); }
        if (nm.equals("Shifter")) { q.setLength(0); q.append(at("width", Math.max(W, 4))); q.append(at("shift", new String[]{"ll","lr","ar","rl","rr"}[r.nextInt(5)])); }
        if (arith2 && !nm.equals("LED") && !nm.equals("Adder") && !nm.equals("Comparator")) {
          q.setLength(0);
          int w2 = r.nextInt(4) != 0 ? W : new int[]{2, 3, 5, 9, 16}[r.nextInt(5)];
          if (nm.equals("Exponentiator") || nm.equals("SquareRoot")) w2 = Math.min(w2, 8);
          if (nm.equals("BitAdder")) { q.append(at("width", w2)); q.append(at("inputs", 1 + r.nextInt(6))); }
          else if (nm.equals("BitFinder")) { q.append(at("width", w2)); q.append(at("type", new String[]{"low1","high1","low0","high0"}[r.nextInt(4)])); }
          else { q.append(at("width", w2)); if (nm.equals("MinMax") || nm.equals("Exponentiator")) q.append(at("mode", r.nextBoolean() ? "unsigned" : "twosComplement")); }
        }
        if (rng && nm.equals("Random")) {
          q.setLength(0);
          q.append(at("width", new int[]{1, 4, 8, 16, 32, 64}[r.nextInt(6)]));
          q.append(at("seed", 1 + r.nextInt(1000000) * (r.nextBoolean() ? 1 : -1)));
          if (r.nextBoolean()) q.append(at("trigger", "falling"));
          if (r.nextInt(3) == 0) q.append(at("appearance", "classic"));
        }
        if (pla && nm.equals("PLA")) {
          q.setLength(0);
          int iw = 1 + r.nextInt(4), ow = 1 + r.nextInt(4);
          q.append(at("in_width", iw)); q.append(at("out_width", ow));
          if (r.nextInt(3) == 0) q.append(at("facing", new String[]{"west","north","south"}[r.nextInt(3)]));
          StringBuilder tb = new StringBuilder();
          int nr = r.nextInt(6);
          for (int k = 0; k < nr; k++) {
            for (int b = 0; b < iw; b++) tb.append("01x".charAt(r.nextInt(3)));
            tb.append(' ');
            for (int b = 0; b < ow; b++) tb.append("01".charAt(r.nextInt(2)));
            if (r.nextInt(3) == 0) tb.append(" # c" + k);
            tb.append("\n");
          }
          q.append("      <a name=\"table\">" + tb + "</a>\n");
        }
        if (trans && (nm.equals("Transistor") || nm.equals("Transmission Gate"))) {
          q.setLength(0);
          if (nm.equals("Transistor") && r.nextBoolean()) q.append(at("type", "n"));
          q.append(at("facing", new String[]{"east","west","north","south"}[r.nextInt(4)]));
          if (r.nextBoolean()) q.append(at("selloc", "bl"));
          if (W != 1) q.append(at("width", W));
        }
        if (logm && nm.equals("Clock")) { q.setLength(0); q.append(clkAttrs); }
        if (logm && (nm.equals("Register") || nm.equals("Counter") || nm.equals("RAM") || nm.equals("Shift Register") || nm.endsWith("Flip-Flop")) && r.nextBoolean()) q.append(at("label", "c" + i));
        if (logm && nm.equals("Shift Register")) { q.append(at("stages", 2 + r.nextInt(3))); }
        if (nm.equals("Tunnel")) { q.setLength(0); q.append(at("label", "t" + (tun++ / 2))); if (W != 1) q.append(at("width", W)); }
        if (nm.equals("Splitter")) { q.setLength(0); s.splitter = true; s.incoming = W; s.fanout = Math.min(W, 2 + r.nextInt(3)); q.append(at("incoming", W)); q.append(at("fanout", s.fanout)); }
        s.attrs = q.toString();
        comps.add(s);
      }
      int nOut = 3 + r.nextInt(3);
      for (int i = 0; i < nOut; i++) { Spec s = new Spec(); s.name = "Pin"; s.x = 1700; s.y = 100 + 150 * (band++); s.outPin = true; s.width = r.nextInt(3) == 0 ? 1 : W;
        s.attrs = at("facing", "west") + at("type", "output") + (s.width != 1 ? at("width", s.width) : ""); comps.add(s); }

      Project p1 = load(xml(comps, new ArrayList<>()), dir.resolve("tmp.circ"));
      Map<String, List<EndData>> ends = new HashMap<>();
      for (Component comp : p1.getLogisimFile().getMainCircuit().getNonWires())
        ends.put(comp.getLocation().x + "," + comp.getLocation().y, new ArrayList<>(comp.getEnds()));
      List<Term> terms = new ArrayList<>();
      for (Spec s : comps) {
        List<EndData> es = ends.get(s.x + "," + s.y);
        if (es == null) continue;
        if (s.inPin) { terms.add(new Term(es.get(0).getLocation(), s.width, true)); continue; }
        if (s.outPin) { terms.add(new Term(es.get(0).getLocation(), s.width, false)); continue; }
        for (EndData e : es) {
          int w = e.getWidth().getWidth();
          if (e.getType() == EndData.INPUT_ONLY) terms.add(new Term(e.getLocation(), w, false));
          else if (e.getType() == EndData.OUTPUT_ONLY) terms.add(new Term(e.getLocation(), w, true));
          else if (s.name.equals("Tunnel")) { /* tunnels connect by label, wire each to a source/sink at random */ terms.add(new Term(e.getLocation(), w, r.nextBoolean())); }
        }
      }
      Map<Location, List<Location>> nets = new LinkedHashMap<>();
      for (Term sink : terms) {
        if (sink.src) continue;
        List<Term> cands = new ArrayList<>();
        for (Term t : terms) if (t.src && t.loc != sink.loc && (t.width == sink.width || r.nextInt(25) == 0)) cands.add(t);
        if (cands.isEmpty() || r.nextInt(12) == 0) continue;
        Term src = cands.get(r.nextInt(cands.size()));
        nets.computeIfAbsent(src.loc, k -> new ArrayList<>()).add(sink.loc);
      }
      List<int[]> wires = new ArrayList<>();
      int netIdx = 0;
      for (Map.Entry<Location, List<Location>> e : nets.entrySet()) {
        int tx = 1250 + 10 * netIdx++;
        List<Location> ts = new ArrayList<>(); ts.add(e.getKey()); ts.addAll(e.getValue());
        TreeSet<Integer> ys = new TreeSet<>();
        for (Location t : ts) { wires.add(new int[]{t.x, t.y, tx, t.y}); ys.add(t.y); }
        Integer prev = null;
        for (Integer y : ys) { if (prev != null) wires.add(new int[]{tx, prev, tx, y}); prev = y; }
      }
      String text = xml(comps, wires);
      Files.writeString(dir.resolve("x" + n + ".circ"), text);
      Project proj = load(text, dir.resolve("tmp.circ"));
      Circuit circ = proj.getLogisimFile().getMainCircuit();
      CircuitState state = CircuitState.createRootState(proj, circ, Thread.currentThread());
      Propagator prop = state.getPropagator();
      com.cburch.logisim.gui.log.Model logModel = null;
      if (logm) {
        logModel = new com.cburch.logisim.gui.log.Model(state);
        int hl = r.nextInt(3) == 0 ? 3 + r.nextInt(30) : 0;
        if (hl > 0) { logModel.setHistoryLimit(hl); out.append("log.hist|x").append(n).append("|").append(hl).append("\n"); }
        int mk = r.nextInt(6);
        long t = 1000 * (1 + r.nextInt(5)), d = 100 * (1 + r.nextInt(3));
        boolean fine = r.nextBoolean();
        boolean hasClk = false;
        for (Component comp : circ.getNonWires()) if (comp.getFactory().getName().equals("Clock")) hasClk = true;
        if (mk == 0 || mk == 1) { logModel.setStepMode(fine, t, d); out.append("log.mode|x").append(n).append("|step|").append(fine).append("|0|").append(t).append("|").append(d).append("\n"); }
        else if (hasClk && mk >= 2) {
          int disc = new int[]{30, 40, 50, 60, 70}[mk - 2 > 4 ? 4 : mk - 2];
          logModel.setClockMode(fine, disc, t, d);
          out.append("log.mode|x").append(n).append("|clock|").append(fine).append("|").append(disc).append("|").append(t).append("|").append(d).append("\n");
        }
        out.append("log.dump|x").append(n).append("|-1|").append(dumpLog(logModel)).append("\n");
      }
      TreeSet<String> locs = new TreeSet<>();
      for (Component comp : circ.getNonWires()) for (int i = 0; i < comp.getEnds().size(); i++) { Location l = comp.getEnd(i).getLocation(); locs.add(l.x + "," + l.y); }
      List<Component> pins = new ArrayList<>();
      for (Component comp : circ.getNonWires()) if (comp.getFactory().getClass().getSimpleName().equals("Pin") && comp.getEnd(0).getType() == EndData.OUTPUT_ONLY) pins.add(comp);
      pins.sort(Comparator.comparingInt((Component c) -> c.getLocation().y));
      for (int step = 0; step <= 40; step++) {
        String action = "init";
        boolean didTick = false;
        if (logm && step > 0 && r.nextInt(5) < 3) {
          prop.toggleClocks();
          action = "tick";
          didTick = true;
        } else if (step > 0 && !pins.isEmpty()) {
          Component pin = pins.get(r.nextInt(pins.size()));
          int w = pin.getEnd(0).getWidth().getWidth();
          Value[] bits = new Value[w];
          for (int i = 0; i < w; i++) { int q = r.nextInt(100); bits[i] = q < 48 ? Value.TRUE : q < 96 ? Value.FALSE : q < 98 ? Value.UNKNOWN : Value.ERROR; }
          Value v = Value.create(bits);
          InstanceState ist = state.getInstanceState(pin);
          Object ps = getState.invoke(null, ist);
          intendedF.set(ps, v);
          state.markComponentAsDirty(pin);
          action = pin.getLocation().x + "," + pin.getLocation().y + "=" + ser(v);
        }
        prop.propagate();
        if (logModel != null) logModel.propagationCompleted(didTick, false, true);
        StringBuilder vals = new StringBuilder();
        for (String ls : locs) { String[] xy = ls.split(","); vals.append(vals.length() == 0 ? "" : ";").append(ls).append("=").append(ser(state.getValue(Location.create(Integer.parseInt(xy[0]), Integer.parseInt(xy[1]), false)))); }
        out.append("sim.step|x").append(n).append("|").append(step).append("|").append(action).append("|").append(clockF.get(prop)).append("|").append(prop.isOscillating()).append("|").append(vals).append("\n");
        if (logModel != null) out.append("log.dump|x").append(n).append("|").append(step).append("|").append(dumpLog(logModel)).append("\n");
        if (prop.isOscillating()) break;
      }
    }
    Files.deleteIfExists(dir.resolve("tmp.circ"));
    Files.writeString(dir.resolve("mix.txt"), out.toString());
    System.exit(0);
  }
}
