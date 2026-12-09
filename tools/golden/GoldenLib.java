import com.cburch.logisim.circuit.*;
import com.cburch.logisim.comp.*;
import com.cburch.logisim.data.*;
import com.cburch.logisim.file.*;
import com.cburch.logisim.instance.*;
import com.cburch.logisim.proj.Project;
import java.lang.reflect.*;
import java.nio.file.*;
import java.util.*;

/**
 * External-library goldens: a main project that uses circuits of another .circ file (`file#`
 * library), including a name clash with a circuit of its own, from the ORIGINAL engine.
 */
public class GoldenLib {
  static String ser(Value v) {
    StringBuilder b = new StringBuilder().append(v.getWidth()).append(':');
    for (int i = v.getWidth() - 1; i >= 0; i--) {
      Value x = v.get(i);
      b.append(x == Value.TRUE ? '1' : x == Value.FALSE ? '0' : x == Value.UNKNOWN ? 'u' : 'e');
    }
    return b.toString();
  }

  static class Spec { String lib = "0", name; int x, y; String attrs = ""; }

  static String circuit(String name, List<Spec> comps, List<int[]> wires) {
    StringBuilder b = new StringBuilder();
    b.append("  <circuit name=\"").append(name).append("\">\n");
    b.append("    <a name=\"appearance\" val=\"classic\"/>\n    <a name=\"circuit\" val=\"").append(name).append("\"/>\n");
    for (Spec s : comps) {
      b.append("    <comp ").append(s.lib == null ? "" : "lib=\"" + s.lib + "\" ").append("loc=\"(").append(s.x).append(',').append(s.y).append(")\" name=\"").append(s.name).append("\"");
      if (s.attrs.isEmpty()) b.append("/>\n"); else b.append(">\n").append(s.attrs).append("    </comp>\n");
    }
    for (int[] w : wires) b.append("    <wire from=\"(").append(w[0]).append(',').append(w[1]).append(")\" to=\"(").append(w[2]).append(',').append(w[3]).append(")\"/>\n");
    b.append("  </circuit>\n");
    return b.toString();
  }

  static String project(String libs, String main, String circuits) {
    return "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n<project source=\"5.1.0dev\" version=\"1.0\">\n"
        + "  <lib desc=\"#Wiring\" name=\"0\"/>\n  <lib desc=\"#Gates\" name=\"1\"/>\n" + libs
        + "  <main name=\"" + main + "\"/>\n" + circuits + "</project>\n";
  }

  static String attr(String n, Object v) { return "      <a name=\"" + n + "\" val=\"" + v + "\"/>\n"; }

  static Project load(Path file) throws Exception {
    return new Project(new Loader(null).openLogisimFile(file.toFile()));
  }

  /** Ends of the non-pin components of circuit `cname`, sorted by location. */
  static List<List<EndData>> endsOf(Path file, String cname) throws Exception {
    Project p = load(file);
    Circuit c = p.getLogisimFile().getCircuit(cname);
    List<Component> cs = new ArrayList<>(c.getNonWires());
    cs.sort(Comparator.comparingInt((Component q) -> q.getLocation().x).thenComparingInt(q -> q.getLocation().y));
    List<List<EndData>> res = new ArrayList<>();
    for (Component q : cs) res.add(new ArrayList<>(q.getEnds()));
    return res;
  }

  static int tx = 0;
  static void route(List<int[]> w, int px, int py, int x, int y) { route(w, px, py, x, y, 300, 300); }
  static void route(List<int[]> w, int px, int py, int x, int y, int base, int span) {
    tx += 10;
    int t = base + tx % span;
    w.add(new int[]{px, py, t, py});
    w.add(new int[]{t, py, t, y});
    w.add(new int[]{t, y, x, y});
  }

  static Spec pin(List<Spec> comps, boolean in, int x, int y) {
    Spec p = new Spec(); p.name = "Pin"; p.x = x; p.y = y;
    if (!in) p.attrs = attr("type", "output") + attr("facing", "west");
    comps.add(p);
    return p;
  }

  public static void main(String[] a) throws Exception {
    Path dir = Paths.get(a[0]);
    Files.createDirectories(dir);
    Random r = new Random(9191);
    StringBuilder out = new StringBuilder();
    Field clockF = Propagator.class.getDeclaredField("clock"); clockF.setAccessible(true);
    Class<?> pinC = Class.forName("com.cburch.logisim.std.wiring.Pin");
    Method getState = pinC.getDeclaredMethod("getState", InstanceState.class); getState.setAccessible(true);
    Class<?> pinStateC = Class.forName("com.cburch.logisim.std.wiring.Pin$PinState");
    Field intendedF = pinStateC.getDeclaredField("intendedValue"); intendedF.setAccessible(true);
    String[] gates = {"AND Gate", "OR Gate", "XOR Gate", "NAND Gate", "NOR Gate"};
    for (int n = 0; n < 60; n++) {
      Path tmp = dir.resolve("tmp.circ");
      // ---------- the library file: leaf (2-input gate), mid (two leafs) ----------
      String gname = gates[r.nextInt(gates.length)];
      List<Spec> lc = new ArrayList<>(); List<int[]> lw = new ArrayList<>();
      Spec la = pin(lc, true, 100, 100), lb = pin(lc, true, 100, 200);
      Spec g = new Spec(); g.lib = "1"; g.name = gname; g.x = 600; g.y = 150; lc.add(g);
      Spec ly = pin(lc, false, 900, 150);
      Files.writeString(tmp, project("", "leaf", circuit("leaf", Arrays.asList(g), new ArrayList<>())));
      List<EndData> ge = endsOf(tmp, "leaf").get(0);
      route(lw, la.x, la.y, ge.get(1).getLocation().x, ge.get(1).getLocation().y);
      route(lw, lb.x, lb.y, ge.get(2).getLocation().x, ge.get(2).getLocation().y);
      route(lw, ly.x, ly.y, ge.get(0).getLocation().x, ge.get(0).getLocation().y, 700, 150);
      String leafText = circuit("leaf", lc, lw);

      List<Spec> mc = new ArrayList<>(); List<int[]> mw = new ArrayList<>();
      Spec mp = pin(mc, true, 100, 100), mq = pin(mc, true, 100, 400), mr = pin(mc, true, 100, 700);
      Spec l1 = new Spec(); l1.lib = null; l1.name = "leaf"; l1.x = 500; l1.y = 250;
      Spec l2 = new Spec(); l2.lib = null; l2.name = "leaf"; l2.x = 800; l2.y = 550;
      Spec my = pin(mc, false, 1300, 550);
      Files.writeString(tmp, project("", "leaf", leafText + circuit("mid", Arrays.asList(l1, l2), new ArrayList<>())));
      List<List<EndData>> me = endsOf(tmp, "mid");   // sorted by x: l1, l2
      mc.add(l1); mc.add(l2);
      List<EndData> e1 = me.get(0), e2 = me.get(1);
      List<EndData> in1 = new ArrayList<>(), in2 = new ArrayList<>(); EndData out1 = null, out2 = null;
      for (EndData e : e1) { if (e.getType() == EndData.INPUT_ONLY) in1.add(e); else out1 = e; }
      for (EndData e : e2) { if (e.getType() == EndData.INPUT_ONLY) in2.add(e); else out2 = e; }
      in1.sort(Comparator.comparingInt((EndData e) -> e.getLocation().y));
      in2.sort(Comparator.comparingInt((EndData e) -> e.getLocation().y));
      route(mw, mp.x, mp.y, in1.get(0).getLocation().x, in1.get(0).getLocation().y);
      route(mw, mq.x, mq.y, in1.get(1).getLocation().x, in1.get(1).getLocation().y);
      route(mw, out1.getLocation().x, out1.getLocation().y, in2.get(0).getLocation().x, in2.get(0).getLocation().y, 560, 150);
      route(mw, mr.x, mr.y, in2.get(1).getLocation().x, in2.get(1).getLocation().y);
      route(mw, my.x, my.y, out2.getLocation().x, out2.getLocation().y, 1000, 250);
      String libName = "lib" + n + ".circ";
      Files.writeString(dir.resolve(libName), project("", "mid", leafText + circuit("mid", mc, mw)));

      // ---------- the main file ----------
      // own circuit "leaf" (a NOT gate: name clash with the library's leaf)
      List<Spec> oc = new ArrayList<>(); List<int[]> ow = new ArrayList<>();
      Spec oi = pin(oc, true, 100, 100);
      Spec ng = new Spec(); ng.lib = "1"; ng.name = "NOT Gate"; ng.x = 500; ng.y = 100; oc.add(ng);
      Spec oo = pin(oc, false, 900, 100);
      Files.writeString(tmp, project("", "leaf", circuit("leaf", Arrays.asList(ng), new ArrayList<>())));
      List<EndData> ne = endsOf(tmp, "leaf").get(0);
      route(ow, oi.x, oi.y, ne.get(1).getLocation().x, ne.get(1).getLocation().y);
      route(ow, oo.x, oo.y, ne.get(0).getLocation().x, ne.get(0).getLocation().y, 700, 150);
      String ownLeaf = circuit("leaf", oc, ow);

      String libs = "  <lib desc=\"file#" + libName + "\" name=\"6\"/>\n";
      List<Spec> mainC = new ArrayList<>(); List<int[]> mainW = new ArrayList<>();
      Spec i1 = new Spec(); i1.lib = "6"; i1.name = "mid"; i1.x = 700; i1.y = 400;
      Spec i2 = new Spec(); i2.lib = "6"; i2.name = "leaf"; i2.x = 700; i2.y = 1000;
      Spec i3 = new Spec(); i3.lib = null; i3.name = "leaf"; i3.x = 700; i3.y = 1500;
      if (r.nextBoolean()) i1.attrs = attr("facing", new String[]{"north", "west", "south"}[r.nextInt(3)]);
      List<Spec> inst = Arrays.asList(i1, i2, i3);
      Files.writeString(tmp, project(libs, "main", ownLeaf + circuit("main", inst, new ArrayList<>())));
      List<List<EndData>> ie = endsOf(tmp, "main"); // sorted by (x, y): i1, i2, i3
      mainC.addAll(inst);
      int band = 0;
      for (int k = 0; k < 3; k++) {
        for (EndData e : ie.get(k)) {
          boolean in = e.getType() == EndData.INPUT_ONLY;
          Spec p = pin(mainC, in, in ? 100 : 1800, 100 + 150 * (band++));
          if (in) route(mainW, p.x, p.y, e.getLocation().x, e.getLocation().y, 300, 300); else route(mainW, p.x, p.y, e.getLocation().x, e.getLocation().y, 1000, 600);
        }
      }
      String mainName = "m" + n;
      Files.writeString(dir.resolve(mainName + ".circ"), project(libs, "main", ownLeaf + circuit("main", mainC, mainW)));

      Project proj = load(dir.resolve(mainName + ".circ"));
      Circuit circ = proj.getLogisimFile().getMainCircuit();
      CircuitState state = CircuitState.createRootState(proj, circ, Thread.currentThread());
      Propagator prop = state.getPropagator();
      TreeSet<String> locs = new TreeSet<>();
      for (Component comp : circ.getNonWires()) for (int i = 0; i < comp.getEnds().size(); i++) { Location l = comp.getEnd(i).getLocation(); locs.add(l.x + "," + l.y); }
      List<Component> pins = new ArrayList<>();
      for (Component comp : circ.getNonWires()) if (comp.getFactory().getClass().getSimpleName().equals("Pin") && comp.getEnd(0).getType() == EndData.OUTPUT_ONLY) pins.add(comp);
      pins.sort(Comparator.comparingInt((Component c) -> c.getLocation().y));
      for (int step = 0; step <= 30; step++) {
        String action = "init";
        if (step > 0 && !pins.isEmpty()) {
          Component pin = pins.get(r.nextInt(pins.size()));
          Value v = r.nextInt(100) < 10 ? Value.UNKNOWN : r.nextBoolean() ? Value.TRUE : Value.FALSE;
          InstanceState ist = state.getInstanceState(pin);
          Object ps = getState.invoke(null, ist);
          intendedF.set(ps, v);
          state.markComponentAsDirty(pin);
          action = pin.getLocation().x + "," + pin.getLocation().y + "=" + ser(v);
        }
        prop.propagate();
        StringBuilder vals = new StringBuilder();
        for (String ls : locs) { String[] xy = ls.split(","); vals.append(vals.length() == 0 ? "" : ";").append(ls).append("=").append(ser(state.getValue(Location.create(Integer.parseInt(xy[0]), Integer.parseInt(xy[1]), false)))); }
        out.append("sim.step|").append(mainName).append("|").append(step).append("|").append(action).append("|").append(clockF.get(prop)).append("|").append(prop.isOscillating()).append("|").append(vals).append("\n");
        if (prop.isOscillating()) break;
      }
    }
    Files.deleteIfExists(dir.resolve("tmp.circ"));
    Files.writeString(dir.resolve("lib.txt"), out.toString());
    System.exit(0);
  }
}
