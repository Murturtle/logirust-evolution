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
public class GoldenSub {
  static String ser(Value v) {
    StringBuilder b = new StringBuilder().append(v.getWidth()).append(':');
    for (int i = v.getWidth() - 1; i >= 0; i--) {
      Value x = v.get(i);
      b.append(x == Value.TRUE ? '1' : x == Value.FALSE ? '0' : x == Value.UNKNOWN ? 'u' : 'e');
    }
    return b.toString();
  }

  static class Spec { String lib = "0", name; int x, y; String attrs = ""; }

  static class CDef { String name; String style; List<Spec> comps = new ArrayList<>(); List<int[]> wires = new ArrayList<>(); String extra = ""; }

  static String xmlMulti(List<CDef> defs, String main) {
    StringBuilder b = new StringBuilder();
    b.append("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n<project source=\"5.1.0dev\" version=\"1.0\">\n");
    b.append("  <lib desc=\"#Wiring\" name=\"0\"/>\n  <lib desc=\"#Gates\" name=\"1\"/>\n  <lib desc=\"#Memory\" name=\"2\"/>\n  <main name=\"" + main + "\"/>\n");
    for (CDef d : defs) {
      b.append("  <circuit name=\"").append(d.name).append("\">\n");
      b.append("    <a name=\"appearance\" val=\"").append(d.style).append("\"/>\n    <a name=\"circuit\" val=\"").append(d.name).append("\"/>\n");
      for (Spec s : d.comps) {
        b.append("    <comp ").append(s.lib == null ? "" : "lib=\"" + s.lib + "\" ").append("loc=\"(").append(s.x).append(',').append(s.y).append(")\" name=\"").append(s.name).append("\"");
        if (s.attrs.isEmpty()) b.append("/>\n"); else b.append(">\n").append(s.attrs).append("    </comp>\n");
      }
      for (int[] w : d.wires) b.append("    <wire from=\"(").append(w[0]).append(',').append(w[1]).append(")\" to=\"(").append(w[2]).append(',').append(w[3]).append(")\"/>\n");
      b.append("  </circuit>\n");
    }
    b.append("</project>\n");
    return b.toString();
  }

  static Project load(String text, Path file) throws Exception {
    Files.writeString(file, text);
    return new Project(LogisimFile.load(file.toFile(), new Loader(null)));
  }

  static String attr(String n, Object v) { return "      <a name=\"" + n + "\" val=\"" + v + "\"/>\n"; }

  static Path TMP;
  static List<CDef> done = new ArrayList<>();

  /** Port locations (and types) of component number idx (by x) in a trial circuit holding only the given components. */
  static List<List<EndData>> trialEnds(CDef target, List<Spec> comps) throws Exception {
    CDef t = new CDef(); t.name = "trial"; t.style = "classic"; t.comps.addAll(comps);
    List<CDef> defs = new ArrayList<>(done); defs.add(t);
    Project p = load(xmlMulti(defs, "trial"), TMP);
    Circuit c = p.getLogisimFile().getCircuit("trial");
    List<Component> cs = new ArrayList<>(c.getNonWires());
    cs.sort(Comparator.comparingInt((Component q) -> q.getLocation().x).thenComparingInt(q -> q.getLocation().y));
    List<List<EndData>> res = new ArrayList<>();
    for (Component q : cs) res.add(new ArrayList<>(q.getEnds()));
    return res;
  }

  static int tx = 0;
  static void route(CDef d, int px, int py, int x, int y) {
    tx += 10;
    int t = 300 + tx % 1100;
    d.wires.add(new int[]{px, py, t, py});
    d.wires.add(new int[]{t, py, t, y});
    d.wires.add(new int[]{t, y, x, y});
  }

  static Spec pin(CDef d, boolean in, int y, String label, Random r, boolean classic) {
    Spec pin = new Spec(); pin.name = "Pin"; pin.lib = "0"; pin.y = y;
    StringBuilder pa = new StringBuilder();
    String[] dirs = {"east", "north", "west", "south"};
    if (in) { pin.x = 100; if (classic && r.nextInt(4) == 0) pa.append(attr("facing", dirs[r.nextInt(4)])); }
    else { pin.x = 1800; pa.append(attr("type", "output")); if (classic && r.nextInt(4) == 0) pa.append(attr("facing", dirs[r.nextInt(4)])); else pa.append(attr("facing", "west")); }
    if (!label.isEmpty()) pa.append(attr("label", label));
    pin.attrs = pa.toString();
    d.comps.add(pin);
    return pin;
  }

  public static void main(String[] a) throws Exception {
    Path dir = Paths.get(a[0]);
    Files.createDirectories(dir);
    TMP = dir.resolve("tmp.circ");
    Random r = new Random(4242);
    StringBuilder out = new StringBuilder();
    StringBuilder geom = new StringBuilder();
    Field clockF = Propagator.class.getDeclaredField("clock"); clockF.setAccessible(true);
    Class<?> pinC = Class.forName("com.cburch.logisim.std.wiring.Pin");
    Method getState = pinC.getDeclaredMethod("getState", InstanceState.class); getState.setAccessible(true);
    Class<?> pinStateC = Class.forName("com.cburch.logisim.std.wiring.Pin$PinState");
    Field intendedF = pinStateC.getDeclaredField("intendedValue"); intendedF.setAccessible(true);
    String[] gates = {"AND Gate", "OR Gate", "XOR Gate", "NAND Gate", "NOR Gate", "NOT Gate"};
    String[] dirs = {"east", "north", "west", "south"};
    String[] styles = {"classic", "logisim_evolution"};
    for (int n = 0; n < 90; n++) {
      done.clear();
      // ---- leaf ----
      CDef leaf = new CDef(); leaf.name = "leaf"; leaf.style = styles[r.nextInt(2)];
      boolean lc = leaf.style.equals("classic");
      int k = 1 + r.nextInt(3), m = 1 + r.nextInt(3);
      List<Spec> lin = new ArrayList<>();
      for (int i = 0; i < k; i++) lin.add(pin(leaf, true, 100 + 150 * i, r.nextInt(5) == 0 ? "" : "i" + i, r, lc));
      List<Spec> lgates = new ArrayList<>();
      for (int j = 0; j < m; j++) { Spec g = new Spec(); g.lib = "1"; g.name = gates[r.nextInt(gates.length)]; g.x = 900; g.y = 150 + 200 * j; leaf.comps.add(g); lgates.add(g); }
      List<List<EndData>> ge = trialEnds(leaf, lgates);
      for (int j = 0; j < m; j++) {
        List<EndData> es = ge.get(j);   // sorted by x,y: lgates share x, sorted by y = j order
        for (int q = 1; q < es.size(); q++) {
          Spec src = lin.get(r.nextInt(k));
          route(leaf, src.x, src.y, es.get(q).getLocation().x, es.get(q).getLocation().y);
        }
        Spec po = pin(leaf, false, 150 + 200 * j, r.nextInt(5) == 0 ? "" : "o" + j, r, lc);
        route(leaf, po.x, po.y, es.get(0).getLocation().x, es.get(0).getLocation().y);
      }
      if (r.nextInt(2) == 0) {
        Spec ck = new Spec(); ck.lib = "0"; ck.name = "Clock"; ck.x = 1300; ck.y = 1000 + 50;
        Spec ff = new Spec(); ff.lib = "2"; ff.name = new String[]{"D Flip-Flop", "T Flip-Flop", "J-K Flip-Flop", "Register"}[r.nextInt(4)]; ff.x = 1500; ff.y = 1500;
        leaf.comps.add(ck); leaf.comps.add(ff);
        List<List<EndData>> fe = trialEnds(leaf, Arrays.asList(ck, ff));
        // sorted by (x, y): clock first, then the flip-flop
        int inCnt = 0;
        for (EndData e : fe.get(1)) {
          int ex = e.getLocation().x, ey = e.getLocation().y;
          if (e.getType() == EndData.INPUT_ONLY) {
            int w = e.getWidth().getWidth();
            if (inCnt == 0 && w == 1) { Spec src = lin.get(r.nextInt(k)); route(leaf, src.x, src.y, ex, ey); }
            else if (inCnt == 1 && w == 1) { route(leaf, fe.get(0).get(0).getLocation().x, fe.get(0).get(0).getLocation().y, ex, ey); }
            inCnt++;
          } else if (e.getType() == EndData.OUTPUT_ONLY && e.getWidth().getWidth() == 1) {
            Spec po = pin(leaf, false, 150 + 200 * m + 150 * inCnt, "q" + inCnt, r, lc);
            route(leaf, po.x, po.y, ex, ey);
            inCnt += 10;
          }
        }
      }
      done.add(leaf);
      // ---- mid ----
      CDef mid = new CDef(); mid.name = "mid"; mid.style = styles[r.nextInt(2)];
      boolean mc = mid.style.equals("classic");
      int copies = 1 + r.nextInt(2);
      List<Spec> inst = new ArrayList<>();
      for (int i = 0; i < copies; i++) { Spec s = new Spec(); s.lib = null; s.name = "leaf"; s.x = 700 + 500 * i; s.y = 500 + 200 * i;
        if (r.nextInt(2) == 0) s.attrs = attr("facing", dirs[r.nextInt(4)]); mid.comps.add(s); inst.add(s); }
      List<List<EndData>> ie = trialEnds(mid, inst);
      int pi = 0, po = 0;
      List<int[]> prevOuts = new ArrayList<>();
      for (int i = 0; i < copies; i++) {
        List<int[]> outs = new ArrayList<>();
        for (EndData e : ie.get(i)) {
          int ex = e.getLocation().x, ey = e.getLocation().y;
          if (e.getType() == EndData.INPUT_ONLY) {
            if (!prevOuts.isEmpty() && r.nextInt(2) == 0) { int[] o = prevOuts.get(r.nextInt(prevOuts.size())); route(mid, o[0], o[1], ex, ey); }
            else { Spec p = pin(mid, true, 100 + 150 * (pi), r.nextInt(5) == 0 ? "" : "a" + pi, r, mc); pi++; route(mid, p.x, p.y, ex, ey); }
          } else {
            Spec p = pin(mid, false, 100 + 150 * (po), r.nextInt(5) == 0 ? "" : "b" + po, r, mc); po++; route(mid, p.x, p.y, ex, ey);
            outs.add(new int[]{ex, ey});
          }
        }
        prevOuts = outs;
      }
      done.add(mid);
      // ---- main ----
      CDef main = new CDef(); main.name = "main"; main.style = "logisim_evolution";
      int mcopies = 1 + r.nextInt(2);
      List<Spec> minst = new ArrayList<>();
      for (int i = 0; i < mcopies; i++) { Spec s = new Spec(); s.lib = null; s.name = "mid"; s.x = 700 + 400 * i; s.y = 600 + 400 * i;
        if (r.nextInt(2) == 0) s.attrs = attr("facing", dirs[r.nextInt(4)]); main.comps.add(s); minst.add(s); }
      List<List<EndData>> me = trialEnds(main, minst);
      int qi = 0, qo = 0;
      for (int i = 0; i < mcopies; i++) {
        for (EndData e : me.get(i)) {
          int ex = e.getLocation().x, ey = e.getLocation().y;
          if (e.getType() == EndData.INPUT_ONLY) { Spec p = pin(main, true, 100 + 150 * (qi++), "", r, false); route(main, p.x, p.y, ex, ey); }
          else { Spec p = pin(main, false, 100 + 150 * (qo++), "", r, false); route(main, p.x, p.y, ex, ey); }
        }
      }
      String text = xmlMulti(Arrays.asList(leaf, mid, main), "main");
      Files.writeString(dir.resolve("s" + n + ".circ"), text);
      Project proj = load(text, TMP);
      Circuit circ = proj.getLogisimFile().getMainCircuit();
      CircuitState state = CircuitState.createRootState(proj, circ, Thread.currentThread());
      Propagator prop = state.getPropagator();
      TreeSet<String> locs = new TreeSet<>();
      for (Component comp : circ.getNonWires()) for (int i = 0; i < comp.getEnds().size(); i++) { Location l = comp.getEnd(i).getLocation(); locs.add(l.x + "," + l.y); }
      for (Component comp : circ.getNonWires()) if (!comp.getFactory().getClass().getSimpleName().equals("Pin")) {
        geom.append("sub.geom|s").append(n).append("|").append(comp.getLocation().x).append(",").append(comp.getLocation().y).append("|").append(comp.getBounds().getX()).append(",").append(comp.getBounds().getY()).append(",").append(comp.getBounds().getWidth()).append(",").append(comp.getBounds().getHeight());
        for (int i = 0; i < comp.getEnds().size(); i++) geom.append("|").append(comp.getEnd(i).getLocation().x).append(",").append(comp.getEnd(i).getLocation().y).append(":").append(comp.getEnd(i).getType() == EndData.INPUT_ONLY ? "i" : "o");
        geom.append("\n");
      }
      List<Component> pins = new ArrayList<>();
      for (Component comp : circ.getNonWires()) if (comp.getFactory().getClass().getSimpleName().equals("Pin") && comp.getEnd(0).getType() == EndData.OUTPUT_ONLY) pins.add(comp);
      pins.sort(Comparator.comparingInt((Component c) -> c.getLocation().y));
      for (int step = 0; step <= 16; step++) {
        String action = "init";
        if (step > 0 && r.nextInt(4) == 0) {
          prop.toggleClocks();
          action = "tick";
        } else if (step > 0 && !pins.isEmpty()) {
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
        out.append("sim.step|s").append(n).append("|").append(step).append("|").append(action).append("|").append(clockF.get(prop)).append("|").append(prop.isOscillating()).append("|").append(vals).append("\n");
        if (prop.isOscillating()) break;
      }
    }
    Files.deleteIfExists(TMP);
    Files.writeString(dir.resolve("sub.txt"), out.toString());
    Files.writeString(dir.resolve("sub_geom.txt"), geom.toString());
    System.exit(0);
  }
}
