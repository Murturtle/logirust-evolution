import com.cburch.logisim.circuit.*;
import com.cburch.logisim.comp.*;
import com.cburch.logisim.data.*;
import com.cburch.logisim.file.*;
import com.cburch.logisim.instance.StdAttr;
import com.cburch.logisim.tools.*;
import java.io.*;
import java.lang.reflect.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;

/**
 * Canvas tool tips from the ORIGINAL code (`Canvas.getToolTipText` after `snapToGrid`): for every
 * ported factory, a few attribute variants (each attribute changed alone to each of its sampled
 * values, plus seeded random combinations), each in its own circuit at (400,400); subcircuit
 * instances of circuits with labelled and unlabelled pins; and overlapping pairs.
 *
 * Usage: GoldenTips <outdir>  -> writes <outdir>/tips.circ and <outdir>/tips.txt with lines
 * "circuit|x,y|tooltip" (tooltip "null" when Canvas shows none) for each end of each component,
 * each end snapped to the grid, and the snapped bounds centre.
 */
public class GoldenTips {
  /** The factories the Rust port loads (lib descriptor, name). */
  static final String[][] PORTED = {
    {"#Gates", "NOT Gate"}, {"#Gates", "Buffer"}, {"#Gates", "AND Gate"}, {"#Gates", "OR Gate"},
    {"#Gates", "NAND Gate"}, {"#Gates", "NOR Gate"}, {"#Gates", "XOR Gate"}, {"#Gates", "XNOR Gate"},
    {"#Gates", "Odd Parity"}, {"#Gates", "Even Parity"}, {"#Gates", "Controlled Buffer"},
    {"#Gates", "Controlled Inverter"}, {"#Gates", "PLA"},
    {"#Wiring", "Splitter"}, {"#Wiring", "Pin"}, {"#Wiring", "Probe"}, {"#Wiring", "Tunnel"},
    {"#Wiring", "Pull Resistor"}, {"#Wiring", "Clock"}, {"#Wiring", "POR"}, {"#Wiring", "Constant"},
    {"#Wiring", "Power"}, {"#Wiring", "Ground"}, {"#Wiring", "NoConnect"}, {"#Wiring", "Transistor"},
    {"#Wiring", "Transmission Gate"}, {"#Wiring", "Bit Extender"},
    {"#Plexers", "Multiplexer"}, {"#Plexers", "Demultiplexer"}, {"#Plexers", "Decoder"},
    {"#Plexers", "Priority Encoder"}, {"#Plexers", "BitSelector"},
    {"#Arithmetic", "Adder"}, {"#Arithmetic", "Subtractor"}, {"#Arithmetic", "Multiplier"},
    {"#Arithmetic", "Divider"}, {"#Arithmetic", "Negator"}, {"#Arithmetic", "Exponentiator"},
    {"#Arithmetic", "SquareRoot"}, {"#Arithmetic", "Absolute"}, {"#Arithmetic", "Comparator"},
    {"#Arithmetic", "MinMax"}, {"#Arithmetic", "Shifter"}, {"#Arithmetic", "BitAdder"},
    {"#Arithmetic", "BitFinder"},
    {"#FPArithmetic", "FPConstant"}, {"#FPArithmetic", "FPAdder"}, {"#FPArithmetic", "FPSubtractor"},
    {"#FPArithmetic", "FPMultiplier"}, {"#FPArithmetic", "FPDivider"}, {"#FPArithmetic", "FPNegator"},
    {"#FPArithmetic", "FPExponentiator"}, {"#FPArithmetic", "FPLogarithm"},
    {"#FPArithmetic", "FPSquareRoot"}, {"#FPArithmetic", "FPAbsolute"},
    {"#FPArithmetic", "FPComparator"}, {"#FPArithmetic", "FPMinMax"}, {"#FPArithmetic", "FPRound"},
    {"#FPArithmetic", "FPTrigonometry"}, {"#FPArithmetic", "FPClassificator"},
    {"#FPArithmetic", "FPToFP"}, {"#FPArithmetic", "FPToInt"}, {"#FPArithmetic", "IntToFP"},
    {"#Memory", "D Flip-Flop"}, {"#Memory", "T Flip-Flop"}, {"#Memory", "J-K Flip-Flop"},
    {"#Memory", "S-R Flip-Flop"}, {"#Memory", "Register"}, {"#Memory", "Counter"},
    {"#Memory", "Shift Register"}, {"#Memory", "Random"}, {"#Memory", "RAM"}, {"#Memory", "ROM"},
    {"#I/O", "Button"}, {"#I/O", "DipSwitch"}, {"#I/O", "Joystick"}, {"#I/O", "Keyboard"},
    {"#I/O", "LED"}, {"#I/O", "LedBar"}, {"#I/O", "7-Segment Display"},
    {"#I/O", "Hex Digit Display"}, {"#I/O", "DotMatrix"}, {"#I/O", "TTY"}, {"#I/O", "Telnet"},
    {"#I/O", "RealTimeClock"}, {"#I/O", "RGB Video"},
    {"#Input/Output-Extra", "Buzzer"},
  };

  static final String[] LIBS = {"#Wiring", "#Gates", "#Plexers", "#Arithmetic", "#Memory", "#I/O",
      "#FPArithmetic", "#Input/Output-Extra"};

  static String esc(String s) {
    return s.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;").replace("\"", "&quot;");
  }

  static Field field(Class<?> c, String name) {
    for (; c != null; c = c.getSuperclass()) {
      try {
        Field f = c.getDeclaredField(name);
        f.setAccessible(true);
        return f;
      } catch (NoSuchFieldException e) {
        // keep looking
      }
    }
    return null;
  }

  /** Sampled values (as standard strings) for an attribute, or empty when it is not varied. */
  @SuppressWarnings({"unchecked", "rawtypes"})
  static List<String> candidates(Attribute attr, Object def) throws Exception {
    List<String> out = new ArrayList<>();
    String n = attr.getName();
    if (n.equals("label") || def instanceof java.awt.Color || def instanceof java.awt.Font
        || n.equals("contents") || n.equals("mapInfo") || n.equals("table") || n.equals("text")) {
      return out;
    }
    if (def instanceof Direction) {
      for (Direction d : Direction.cardinals) out.add(attr.toStandardString(d));
      return out;
    }
    if (def instanceof Boolean) {
      out.add("true");
      out.add("false");
      return out;
    }
    Field vals = field(attr.getClass(), "vals");
    if (vals != null) {
      for (Object v : (Object[]) vals.get(attr)) out.add(attr.toStandardString(v));
      return out;
    }
    Field start = field(attr.getClass(), "start"), end = field(attr.getClass(), "end");
    if (start != null && end != null && def instanceof Integer) {
      int a = start.getInt(attr), b = end.getInt(attr);
      for (int v : new int[] {a, a + 1, a + 2, 5, 8, b}) if (v >= a && v <= b) out.add("" + v);
      return dedup(out);
    }
    if (def instanceof BitWidth) {
      Field min = field(attr.getClass(), "min"), max = field(attr.getClass(), "max");
      int a = min == null ? 1 : min.getInt(attr), b = max == null ? 32 : max.getInt(attr);
      for (int v : new int[] {a, a + 1, 3, 8, 12, b}) if (v >= a && v <= b && v <= 24) out.add("" + v);
      return dedup(out);
    }
    return out;
  }

  static List<String> dedup(List<String> l) {
    return new ArrayList<>(new LinkedHashSet<>(l));
  }

  static String attrs(Map<String, String> m) {
    StringBuilder b = new StringBuilder();
    for (var e : m.entrySet())
      b.append("      <a name=\"").append(esc(e.getKey())).append("\" val=\"").append(esc(e.getValue())).append("\"/>\n");
    return b.toString();
  }

  static String comp(String lib, String name, int x, int y, String attrText) {
    String l = lib == null ? "" : "lib=\"" + lib + "\" ";
    if (attrText.isEmpty()) return "    <comp " + l + "loc=\"(" + x + "," + y + ")\" name=\"" + esc(name) + "\"/>\n";
    return "    <comp " + l + "loc=\"(" + x + "," + y + ")\" name=\"" + esc(name) + "\">\n" + attrText + "    </comp>\n";
  }

  static int snap(int v) {
    return v < 0 ? -((-v + 5) / 10) * 10 : ((v + 5) / 10) * 10;
  }

  /** `Canvas.getToolTipText` without the preference check and the snapping. */
  static String tip(Circuit circ, Location loc) {
    for (Component c : circ.getAllContaining(loc)) {
      Object m = c.getFeature(ToolTipMaker.class);
      if (m instanceof ToolTipMaker maker) {
        String r = maker.getToolTip(new ComponentUserEvent(null, loc.getX(), loc.getY()));
        if (r != null) return r;
      }
    }
    return null;
  }

  static String pin(String label, boolean output, int width, int x, int y) {
    Map<String, String> m = new LinkedHashMap<>();
    if (output) {
      m.put("facing", "west");
      m.put("type", "output");
    }
    if (width != 1) m.put("width", "" + width);
    if (!label.isEmpty()) m.put("label", label);
    return comp("0", "Pin", x, y, attrs(m));
  }

  public static void main(String[] args) throws Exception {
    Path dir = Paths.get(args[0]);
    Files.createDirectories(dir);
    Loader loader = new Loader(null);
    Map<String, ComponentFactory> factories = new HashMap<>();
    for (Library lib : loader.getBuiltin().getLibraries())
      for (Tool t : lib.getTools())
        if (t instanceof AddTool at) factories.put("#" + lib.getName() + "|" + at.getFactory().getName(), at.getFactory());

    Random r = new Random(4242);
    List<String> circuits = new ArrayList<>();
    StringBuilder body = new StringBuilder();
    for (String[] p : PORTED) {
      ComponentFactory f = factories.get(p[0] + "|" + p[1]);
      if (f == null) throw new RuntimeException("no factory " + p[0] + " " + p[1]);
      String lib = "" + Arrays.asList(LIBS).indexOf(p[0]);
      AttributeSet as = f.createAttributeSet();
      List<Attribute<?>> attrList = new ArrayList<>(as.getAttributes());
      Map<String, List<String>> cand = new LinkedHashMap<>();
      for (Attribute<?> a : attrList) {
        List<String> c = candidates(a, as.getValue(a));
        if (!c.isEmpty()) cand.put(a.getName(), c);
      }
      List<Map<String, String>> variants = new ArrayList<>();
      variants.add(new LinkedHashMap<>());
      for (var e : cand.entrySet())
        for (String v : e.getValue()) {
          Map<String, String> m = new LinkedHashMap<>();
          m.put(e.getKey(), v);
          variants.add(m);
        }
      for (int k = 0; k < 6 && !cand.isEmpty(); k++) {
        Map<String, String> m = new LinkedHashMap<>();
        for (var e : cand.entrySet()) if (r.nextBoolean()) m.put(e.getKey(), e.getValue().get(r.nextInt(e.getValue().size())));
        variants.add(m);
      }
      for (Map<String, String> v : variants) {
        String name = "t" + circuits.size();
        circuits.add(name);
        body.append("  <circuit name=\"").append(name).append("\">\n");
        body.append(comp(lib, p[1], 400, 400, attrs(v)));
        body.append("  </circuit>\n");
      }
    }
    // Splitters with explicit bit maps (ranges, holes, unconnected bits).
    String[][] splits = {
      {"6", "3", "2", "0", "2", "1", "1", "2"},
      {"8", "2", "0", "0", "1", "1", "0", "0", "1", "none"},
      {"5", "4", "3", "3", "3", "none", "1"},
      {"4", "1", "1", "1", "1", "1"},
    };
    for (String[] sp : splits) {
      for (String facing : new String[] {"east", "north", "west", "south"}) {
        Map<String, String> m = new LinkedHashMap<>();
        m.put("facing", facing);
        m.put("fanout", sp[1]);
        m.put("incoming", sp[0]);
        for (int i = 2; i < sp.length; i++) m.put("bit" + (i - 2), sp[i]);
        String name = "t" + circuits.size();
        circuits.add(name);
        body.append("  <circuit name=\"").append(name).append("\">\n").append(comp("0", "Splitter", 400, 400, attrs(m))).append("  </circuit>\n");
      }
    }
    // Overlapping components: the first containing component whose tool tip is not null wins.
    String[][] pairs = {
      {"4", "D Flip-Flop", "0", "Pin"},
      {"0", "Pin", "4", "D Flip-Flop"},
      {"3", "Adder", "0", "Splitter"},
      {"1", "AND Gate", "4", "Register"},
      {"5", "LED", "3", "Comparator"},
    };
    for (String[] pr : pairs) {
      String name = "t" + circuits.size();
      circuits.add(name);
      body.append("  <circuit name=\"").append(name).append("\">\n");
      body.append(comp(pr[0], pr[1], 400, 400, "")).append(comp(pr[2], pr[3], 360, 400, ""));
      body.append(comp(pr[2], pr[3], 400, 400, ""));
      body.append("  </circuit>\n");
    }
    // Subcircuits: pins with and without labels, both default appearances, every facing.
    StringBuilder subs = new StringBuilder();
    String[] appear = {"classic", "logisim_evolution"};
    for (int k = 0; k < appear.length; k++) {
      subs.append("  <circuit name=\"sub").append(k).append("\">\n");
      subs.append("    <a name=\"appearance\" val=\"").append(appear[k]).append("\"/>\n");
      subs.append(pin("A", false, 1, 100, 100)).append(pin("", false, 1, 100, 200));
      subs.append(pin("dataIn", false, 8, 100, 300)).append(pin("Q", true, 1, 500, 100));
      subs.append(pin("", true, 4, 500, 200)).append(pin("x", false, 1, 300, 50));
      subs.append("  </circuit>\n");
      for (String facing : new String[] {"east", "north", "west", "south"}) {
        String name = "t" + circuits.size();
        circuits.add(name);
        Map<String, String> m = new LinkedHashMap<>();
        m.put("facing", facing);
        body.append("  <circuit name=\"").append(name).append("\">\n").append(comp(null, "sub" + k, 400, 400, attrs(m))).append("  </circuit>\n");
      }
    }
    StringBuilder xml = new StringBuilder("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n<project source=\"5.1.0dev\" version=\"1.0\">\n");
    for (int i = 0; i < LIBS.length; i++) xml.append("  <lib desc=\"").append(LIBS[i]).append("\" name=\"").append(i).append("\"/>\n");
    xml.append("  <main name=\"t0\"/>\n").append(subs).append(body).append("</project>\n");
    Path circ = dir.resolve("tips.circ");
    Files.writeString(circ, xml.toString());

    LogisimFile file = loader.openLogisimFile(circ.toFile());
    try (PrintStream out = new PrintStream(new FileOutputStream(dir.resolve("tips.txt").toFile()), false, StandardCharsets.UTF_8)) {
      for (String name : circuits) {
        Circuit c = file.getCircuit(name);
        Set<Location> qs = new LinkedHashSet<>();
        for (Component comp : c.getNonWires()) {
          for (EndData e : comp.getEnds()) {
            qs.add(e.getLocation());
            qs.add(Location.create(snap(e.getLocation().getX()), snap(e.getLocation().getY()), false));
          }
          Bounds b = comp.getBounds();
          qs.add(Location.create(snap(b.getX() + b.getWidth() / 2), snap(b.getY() + b.getHeight() / 2), false));
        }
        for (Location q : qs) {
          String t = tip(c, q);
          out.println(name + "|" + q.getX() + "," + q.getY() + "|" + (t == null ? "null" : t.replace("\\", "\\\\").replace("\n", "\\n")));
        }
      }
    }
    System.exit(0);
  }
}
