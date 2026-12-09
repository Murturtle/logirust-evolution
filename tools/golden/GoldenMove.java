import com.cburch.logisim.circuit.*;
import com.cburch.logisim.comp.*;
import com.cburch.logisim.data.*;
import com.cburch.logisim.file.*;
import com.cburch.logisim.proj.Project;
import com.cburch.logisim.tools.move.*;
import java.nio.file.*;
import java.util.*;

/** Move-with-connections goldens (MoveGesture / Connector) from the ORIGINAL code. */
public class GoldenMove {
  static class Spec { String lib = "0", name; int x, y; String attrs = ""; }

  static String xml(List<Spec> comps, List<int[]> wires) {
    StringBuilder b = new StringBuilder();
    b.append("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n<project source=\"5.1.0dev\" version=\"1.0\">\n  <lib desc=\"#Wiring\" name=\"0\"/>\n  <lib desc=\"#Gates\" name=\"1\"/>\n  <main name=\"main\"/>\n  <circuit name=\"main\">\n");
    for (Spec s : comps) {
      b.append("    <comp lib=\"").append(s.lib).append("\" loc=\"(").append(s.x).append(',').append(s.y).append(")\" name=\"").append(s.name).append("\"");
      if (s.attrs.isEmpty()) b.append("/>\n"); else b.append(">\n").append(s.attrs).append("    </comp>\n");
    }
    for (int[] w : wires) b.append("    <wire from=\"(").append(w[0]).append(',').append(w[1]).append(")\" to=\"(").append(w[2]).append(',').append(w[3]).append(")\"/>\n");
    b.append("  </circuit>\n</project>\n");
    return b.toString();
  }

  static Project load(Path f) throws Exception { return new Project(new Loader(null).openLogisimFile(f.toFile())); }

  static String w2s(Wire w) { return "(" + w.getEnd0().x + "," + w.getEnd0().y + ")-(" + w.getEnd1().x + "," + w.getEnd1().y + ")"; }

  public static void main(String[] a) throws Exception {
    Path dir = Paths.get(a[0]);
    Files.createDirectories(dir);
    Random r = new Random(5150);
    StringBuilder out = new StringBuilder();
    String[] gates = {"NOT Gate", "AND Gate", "OR Gate", "XOR Gate"};
    for (int n = 0; n < 150; n++) {
      Path tmp = dir.resolve("tmp.circ");
      int k = 1 + r.nextInt(3);
      List<Spec> comps = new ArrayList<>();
      for (int i = 0; i < k; i++) {
        Spec g = new Spec(); g.lib = "1"; g.name = gates[r.nextInt(gates.length)];
        g.x = 400 + 10 * r.nextInt(8); g.y = 200 + 200 * i + 10 * r.nextInt(5);
        if (r.nextInt(3) == 0) g.attrs = "      <a name=\"facing\" val=\"" + new String[]{"north", "south", "west"}[r.nextInt(3)] + "\"/>\n";
        comps.add(g);
      }
      Files.writeString(tmp, xml(comps, new ArrayList<>()));
      Circuit trial = load(tmp).getLogisimFile().getMainCircuit();
      List<Component> cs = new ArrayList<>(trial.getNonWires());
      cs.sort(Comparator.comparingInt((Component c) -> c.getLocation().y));
      List<int[]> wires = new ArrayList<>();
      int tx = 0;
      for (Component c : cs) {
        List<EndData> ends = new ArrayList<>(c.getEnds());
        for (int i = 0; i < ends.size(); i++) {
          if (r.nextInt(5) == 0) continue; // leave some ends unconnected
          Location e = ends.get(i).getLocation();
          boolean in = ends.get(i).getType() == EndData.INPUT_ONLY;
          int px = in ? 100 : 900;
          tx += 10;
          int t = in ? 150 + tx % 200 : 700 + tx % 150;
          // pin-less stubs: a wire ending in free space is enough for the connection logic
          int py = e.y + (r.nextInt(3) - 1) * 10;
          if (py == e.y && r.nextBoolean()) { wires.add(new int[]{px, py, e.x, e.y}); continue; }
          wires.add(new int[]{px, py, t, py});
          wires.add(new int[]{t, py, t, e.y});
          if (t != e.x) wires.add(new int[]{t, e.y, e.x, e.y});
        }
      }
      Files.writeString(tmp, xml(comps, wires));
      String name = "v" + n;
      Files.writeString(dir.resolve(name + ".circ"), xml(comps, wires));
      Circuit circ = load(dir.resolve(name + ".circ")).getLogisimFile().getMainCircuit();
      List<Component> sel = new ArrayList<>();
      List<Component> all = new ArrayList<>(circ.getNonWires());
      all.sort(Comparator.comparingInt((Component c) -> c.getLocation().y));
      Component pick = all.get(r.nextInt(all.size()));
      sel.add(pick);
      for (int q = 0; q < 3; q++) {
        int dx = 10 * (r.nextInt(13) - 6), dy = 10 * (r.nextInt(13) - 6);
        if (dx == 0 && dy == 0) continue;
        MoveGesture gesture = new MoveGesture(null, circ, sel);
        MoveResult res = gesture.forceRequest(dx, dy);
        TreeSet<String> rem = new TreeSet<>(), add = new TreeSet<>(), unc = new TreeSet<>();
        for (Component c : res.getReplacementMap().getRemovals()) rem.add(w2s((Wire) c));
        for (Component c : res.getReplacementMap().getAdditions()) add.add(w2s((Wire) c));
        for (Location l : res.getUnconnectedLocations()) unc.add("(" + l.x + "," + l.y + ")");
        out.append("move|").append(name).append("|").append(pick.getLocation().x).append(",").append(pick.getLocation().y)
           .append("|").append(dx).append(",").append(dy).append("|").append(String.join(";", rem)).append("|").append(String.join(";", add)).append("|").append(String.join(";", unc)).append("\n");
      }
    }
    Files.deleteIfExists(dir.resolve("tmp.circ"));
    Files.writeString(dir.resolve("move.txt"), out.toString());
    System.exit(0);
  }
}
