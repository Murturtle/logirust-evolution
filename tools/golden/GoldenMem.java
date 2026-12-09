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
public class GoldenMem {
  static String ser(Value v) {
    StringBuilder b = new StringBuilder().append(v.getWidth()).append(':');
    for (int i = v.getWidth() - 1; i >= 0; i--) {
      Value x = v.get(i);
      b.append(x == Value.TRUE ? '1' : x == Value.FALSE ? '0' : x == Value.UNKNOWN ? 'u' : 'e');
    }
    return b.toString();
  }

  static String OPTS = "";
  static class Spec { String lib = "0", name; int x, y; String attrs = ""; }

  static String xml(String source, List<Spec> comps, List<int[]> wires) {
    StringBuilder b = new StringBuilder();
    b.append("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n<project source=\"" + source + "\" version=\"1.0\">\n");
    b.append("  <lib desc=\"#Wiring\" name=\"0\"/>\n  <lib desc=\"#Gates\" name=\"1\"/>\n  <lib desc=\"#Memory\" name=\"2\"/>\n  <lib desc=\"#Plexers\" name=\"3\"/>\n  <lib desc=\"#I/O\" name=\"4\"/>\n  <lib desc=\"#Arithmetic\" name=\"5\"/>\n  <main name=\"main\"/>\n" + OPTS + "  <circuit name=\"main\">\n");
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

  static String hex(long v) { return Long.toHexString(v); }

  public static void main(String[] a) throws Exception {
    Path dir = Paths.get(a[0]);
    Files.createDirectories(dir);
    boolean rom = a.length > 1 && a[1].equals("rom");
    boolean isArith = a.length > 1 && a[1].equals("arith");
    boolean isCounter = a.length > 1 && a[1].equals("counter");
    boolean isPin = a.length > 1 && a[1].equals("pin");
    boolean isMisc = a.length > 1 && a[1].equals("misc");
    boolean isGu = a.length > 1 && a[1].equals("gu");
    boolean isTty = a.length > 1 && a[1].equals("tty");
    boolean isSr = a.length > 1 && a[1].equals("shreg");
    boolean buf = a.length > 1 && (a[1].equals("buf") || a[1].equals("io") || isArith || isCounter || isPin || isMisc || isGu || isTty || isSr);
    boolean isIo = a.length > 1 && a[1].equals("io");
    Random r = new Random(isSr ? 7011 : isTty ? 7010 : rom ? 7001 : isGu ? 7009 : isMisc ? 7008 : isPin ? 7007 : isCounter ? 7006 : isArith ? 7005 : isIo ? 7004 : buf ? 7003 : 7002);
    StringBuilder out = new StringBuilder();
    StringBuilder saves = new StringBuilder();
    Field clockF = Propagator.class.getDeclaredField("clock"); clockF.setAccessible(true);
    Class<?> pinC = Class.forName("com.cburch.logisim.std.wiring.Pin");
    Method getState = pinC.getDeclaredMethod("getState", InstanceState.class); getState.setAccessible(true);
    Class<?> pinStateC = Class.forName("com.cburch.logisim.std.wiring.Pin$PinState");
    Field intendedF = pinStateC.getDeclaredField("intendedValue"); intendedF.setAccessible(true);
    OPTS = "";
    String pre = isSr ? "h" : isTty ? "t" : rom ? "m" : isGu ? "g" : isMisc ? "x" : isPin ? "p" : isCounter ? "k" : isArith ? "z" : isIo ? "i" : buf ? "b" : "a";

    int circuits = isSr ? 200 : isTty ? 150 : rom ? 90 : isGu ? 200 : isMisc ? 240 : isPin ? 120 : isCounter ? 200 : isArith ? 260 : isIo ? 100 : buf ? 120 : 220;
    for (int n = 0; n < circuits; n++) {
      String source = "5.1.0dev";
      Spec pl = new Spec(); pl.lib = "2"; pl.name = rom ? "ROM" : "RAM"; pl.x = 800; pl.y = 2005;
      StringBuilder at = new StringBuilder();
      boolean ttyKb = false;
      if (isSr) {
        pl.lib = "2"; pl.name = "Shift Register"; pl.x = 800; pl.y = 2005;
        if (r.nextInt(3) != 0) at.append(attr("width", 1 + r.nextInt(r.nextInt(4) == 0 ? 16 : 5)));
        if (r.nextInt(3) != 0) at.append(attr("length", 1 + r.nextInt(r.nextInt(4) == 0 ? 12 : 5)));
        if (r.nextInt(3) != 0) at.append(attr("parallel", r.nextBoolean()));
        if (r.nextInt(2) == 0) at.append(attr("trigger", r.nextBoolean() ? "rising" : "falling"));
        if (r.nextInt(2) == 0) at.append(attr("appearance", r.nextBoolean() ? "classic" : "logisim_evolution"));
        pl.attrs = at.toString();
      }
      boolean isProbe = false;
      if (isSr) {
      } else if (isTty && r.nextInt(3) == 0) {
        isProbe = true;
        pl.lib = "0"; pl.name = "Probe"; pl.x = 800; pl.y = 2005;
        if (r.nextInt(2) == 0) at.append(attr("facing", new String[]{"east", "north", "west", "south"}[r.nextInt(4)]));
        if (r.nextInt(2) == 0) at.append(attr("radix", new String[]{"2", "8", "10signed", "10unsigned", "16", "float"}[r.nextInt(6)]));
        if (r.nextInt(2) == 0) at.append(attr("appearance", r.nextBoolean() ? "NewPins" : "classic"));
        pl.attrs = at.toString();
      } else if (isTty) {
        pl.lib = "4"; pl.x = 800; pl.y = 2005;
        ttyKb = r.nextBoolean();
        if (ttyKb) {
          pl.name = "Keyboard";
          if (r.nextInt(3) != 0) at.append(attr("buflen", 1 + r.nextInt(r.nextInt(3) == 0 ? 40 : 6)));
        } else {
          pl.name = "TTY";
          if (r.nextInt(3) != 0) at.append(attr("rows", 1 + r.nextInt(6)));
          if (r.nextInt(3) != 0) at.append(attr("cols", 1 + r.nextInt(r.nextInt(3) == 0 ? 20 : 8)));
        }
        if (r.nextInt(2) == 0) at.append(attr("trigger", r.nextBoolean() ? "rising" : "falling"));
        pl.attrs = at.toString();
      } else if (isGu) {
        OPTS = "  <options>\n    <a name=\"gateUndefined\" val=\"error\"/>\n  </options>\n";
        String[] gn = {"NOT Gate", "AND Gate", "NAND Gate", "XOR Gate", "OR Gate", "Buffer", "Controlled Buffer", "Controlled Inverter", "Odd Parity"};
        pl.lib = "1"; pl.name = gn[r.nextInt(gn.length)]; pl.x = 800; pl.y = 2005;
        if (r.nextInt(2) == 0) at.append(attr("facing", new String[]{"east", "north", "west", "south"}[r.nextInt(4)]));
        if (r.nextInt(2) == 0) at.append(attr("width", 1 + r.nextInt(3)));
        if (pl.name.contains("Gate") && !pl.name.startsWith("NOT") && r.nextInt(2) == 0) at.append(attr("inputs", 2 + r.nextInt(4)));
        if ((pl.name.equals("Buffer") || pl.name.contains("Gate")) && r.nextInt(3) == 0) at.append(attr("out", new String[]{"01", "0Z", "Z1"}[r.nextInt(3)]));
        pl.attrs = at.toString();
      } else if (isMisc) {
        int which = r.nextInt(3);
        pl.x = 800; pl.y = 2005;
        String[] dirs2 = {"east", "north", "west", "south"};
        if (which == 0) {
          pl.lib = "0"; pl.name = "Bit Extender";
          if (r.nextInt(3) != 0) at.append(attr("in_width", 1 + r.nextInt(10)));
          if (r.nextInt(3) != 0) at.append(attr("out_width", 1 + r.nextInt(14)));
          if (r.nextInt(3) != 0) at.append(attr("type", new String[]{"zero", "one", "sign", "input"}[r.nextInt(4)]));
        } else if (which == 1) {
          pl.lib = "3"; pl.name = "BitSelector";
          if (r.nextInt(2) == 0) at.append(attr("facing", dirs2[r.nextInt(4)]));
          if (r.nextInt(2) == 0) at.append(attr("selloc", r.nextBoolean() ? "tr" : "bl"));
          if (r.nextInt(3) != 0) at.append(attr("width", 1 + r.nextInt(12)));
          if (r.nextInt(3) != 0) at.append(attr("group", 1 + r.nextInt(4)));
        } else {
          pl.lib = "3"; pl.name = "Priority Encoder";
          if (r.nextInt(2) == 0) at.append(attr("facing", dirs2[r.nextInt(4)]));
          if (r.nextInt(3) != 0) at.append(attr("select", 1 + r.nextInt(4)));
          if (r.nextInt(2) == 0) at.append(attr("disabled", r.nextBoolean() ? "Z" : "0"));
        }
        pl.attrs = at.toString();
      } else if (isPin) {
        pl.lib = "0"; pl.name = "Pin"; pl.x = 800; pl.y = 2005;
        int pw = 1 + r.nextInt(4);
        if (pw != 1) at.append(attr("width", pw));
        String bh = new String[]{"simple", "tristate", "pulldown", "pullup"}[r.nextInt(4)];
        if (!bh.equals("simple")) at.append(attr("behavior", bh));
        if (r.nextInt(2) == 0) at.append(attr("initial", "0x" + Integer.toHexString(r.nextInt(16))));
        if (r.nextInt(3) == 0) at.append(attr("facing", new String[]{"east", "north", "west", "south"}[r.nextInt(4)]));
        pl.attrs = at.toString();
      } else if (isCounter) {
        pl.lib = "2"; pl.name = "Counter"; pl.x = 800; pl.y = 2005;
        int ww = r.nextInt(6) == 0 ? new int[]{16, 32, 33, 64}[r.nextInt(4)] : 1 + r.nextInt(6);
        if (r.nextInt(4) != 0) at.append(attr("width", ww));
        if (r.nextInt(2) == 0) at.append(attr("max", "0x" + Long.toHexString(r.nextInt(4) == 0 ? r.nextLong() : (r.nextLong() & ((1L << Math.min(ww, 62)) - 1)))));
        if (r.nextInt(2) == 0) at.append(attr("ongoal", new String[]{"wrap", "stay", "continue", "load"}[r.nextInt(4)]));
        if (r.nextInt(2) == 0) at.append(attr("trigger", r.nextBoolean() ? "rising" : "falling"));
        if (r.nextInt(3) == 0) at.append(attr("appearance", "classic"));
        pl.attrs = at.toString();
      } else if (isArith) {
        String[] bn = {"Adder", "Subtractor", "Multiplier", "Divider", "Negator", "Comparator", "Shifter"};
        pl.lib = "5"; pl.name = bn[r.nextInt(bn.length)]; pl.x = 800; pl.y = 2005;
        int ww = r.nextInt(6) == 0 ? new int[]{16, 32, 33, 48, 63, 64}[r.nextInt(6)] : 1 + r.nextInt(9);
        if (r.nextInt(5) != 0) at.append(attr("width", ww));
        if (pl.name.equals("Multiplier") && r.nextInt(3) != 0) at.append(attr("mode", new String[]{"twosComplement", "signedUnsigned", "unsigned"}[r.nextInt(3)]));
        if ((pl.name.equals("Divider") || pl.name.equals("Comparator")) && r.nextInt(3) != 0) at.append(attr("mode", r.nextBoolean() ? "twosComplement" : "unsigned"));
        if (pl.name.equals("Shifter") && r.nextInt(3) != 0) at.append(attr("shift", new String[]{"ll", "lr", "ar", "rl", "rr"}[r.nextInt(5)]));
        pl.attrs = at.toString();
      } else if (isIo) {
        String[] bn = {"Button", "DipSwitch", "LED"};
        pl.lib = "4"; pl.name = bn[r.nextInt(3)]; pl.x = 800; pl.y = 2005;
        if (r.nextInt(2) == 0) at.append(attr("facing", new String[]{"east", "north", "west", "south"}[r.nextInt(4)]));
        if (pl.name.equals("Button") && r.nextInt(2) == 0) at.append(attr("press", r.nextBoolean() ? "passive" : "active"));
        if (pl.name.equals("DipSwitch")) {
          int nn = 1 + r.nextInt(r.nextInt(4) == 0 ? 32 : 10);
          if (r.nextInt(3) != 0) at.append(attr("number", nn));
          String rb = new String[]{"open", "closed", "last"}[r.nextInt(3)];
          if (r.nextInt(2) == 0) at.append(attr("resetbehavior", rb));
          if (r.nextInt(2) == 0) at.append(attr("positions", "0x" + Integer.toHexString(r.nextInt())));
        }
        if (pl.name.equals("LED") && r.nextInt(2) == 0) at.append(attr("active", r.nextBoolean()));
        pl.attrs = at.toString();
      } else if (buf) {
        String[] bn = {"Buffer", "Controlled Buffer", "Controlled Inverter", "Odd Parity", "Even Parity"};
        pl.lib = "1"; pl.name = bn[r.nextInt(5)];
        if (pl.name.endsWith("Parity")) { if (r.nextInt(2) == 0) at.append(attr("inputs", 2 + r.nextInt(5))); if (r.nextInt(2) == 0) at.append(attr("size", new int[]{30, 50, 70}[r.nextInt(3)])); } pl.x = 800; pl.y = 2005;
        if (r.nextInt(3) != 0) at.append(attr("facing", new String[]{"east", "north", "west", "south"}[r.nextInt(4)]));
        if (r.nextInt(2) == 0) at.append(attr("width", 1 + r.nextInt(4)));
        if ((pl.name.equals("Buffer") || pl.name.endsWith("Parity")) && r.nextInt(2) == 0) at.append(attr("out", new String[]{"01", "0Z", "Z1"}[r.nextInt(3)]));
        if (pl.name.equals("Controlled Inverter") && r.nextInt(2) == 0) at.append(attr("size", r.nextBoolean() ? 20 : 30));
        if (pl.name.startsWith("Controlled") && r.nextInt(2) == 0) at.append(attr("control", r.nextBoolean() ? "left" : "right"));
        pl.attrs = at.toString();
      }
      int addrBits = 2 + r.nextInt(r.nextInt(4) == 0 ? 5 : 3);
      int dataBits = rom ? 1 + r.nextInt(r.nextInt(3) == 0 ? 20 : 12) : 1 + r.nextInt(r.nextInt(3) == 0 ? 20 : 12);
      if (!buf) {
      if (r.nextInt(5) != 0) at.append(attr("addrWidth", addrBits)); else addrBits = 8;
      if (r.nextInt(5) != 0) at.append(attr("dataWidth", dataBits)); else dataBits = 8;
      }
      boolean lineMode = false;
      String[] lines = {"single", "dual", "quad", "octo"};
      if (!rom && !buf) {
        if (r.nextInt(3) == 0) { lineMode = true; at.append(attr("enables", "line")); }
        if (r.nextInt(4) == 0) at.append(attr("type", r.nextBoolean() ? "volatile" : "nonvolatile"));
        if (r.nextInt(4) == 0) at.append(attr("clearpin", r.nextBoolean()));
        if (r.nextInt(2) == 0) at.append(attr("trigger", new String[]{"rising", "falling", "high", "low"}[r.nextInt(4)]));
        if (r.nextInt(3) == 0) at.append(attr("asyncread", r.nextBoolean()));
        if (r.nextInt(3) == 0) at.append(attr("readbehav", r.nextBoolean() ? "war" : "raw"));
        if (r.nextInt(2) == 0) at.append(attr("byteenables", r.nextBoolean() ? "byteEnables" : "NobyteEnables"));
        if (r.nextInt(2) == 0) at.append(attr("databus", new String[]{"bidir", "bibus", "bibusControlled"}[r.nextInt(3)]));
      }
      if (!buf && (rom || lineMode || r.nextInt(5) == 0)) { if (r.nextInt(3) != 0) at.append(attr("line", lines[r.nextInt(4)])); }
      if (!buf && r.nextInt(3) == 0) at.append(attr("misaligned", r.nextBoolean()));
      if (!buf && r.nextInt(3) == 0) at.append(attr("appearance", "classic"));
      if (rom) {
        long mask = dataBits >= 63 ? -1L : (1L << dataBits) - 1;
        int cnt = r.nextInt((1 << addrBits) + 6);
        StringBuilder c = new StringBuilder("addr/data: " + addrBits + " " + dataBits + "\n");
        int toks = 0;
        for (int i = 0; i < cnt; ) {
          long v = r.nextLong() & (r.nextInt(8) == 0 ? -1L : mask);
          if (r.nextInt(8) == 0) v = 0;
          if (toks > 0) c.append(toks % 8 == 0 ? '\n' : ' ');
          if (r.nextInt(4) == 0) { int run = 1 + r.nextInt(9); c.append(run).append('*'); i += run; } else i++;
          c.append(hex(v)); toks++;
        }
        c.append('\n');
        at.append("      <a name=\"contents\">").append(c).append("</a>\n");
      }
      if (!buf) pl.attrs = at.toString();
      List<Spec> comps = new ArrayList<>();
      comps.add(pl);
      Project p1 = load(xml(source, comps, new ArrayList<>()), dir.resolve("tmp.circ"));
      Component pc = null;
      for (Component comp : p1.getLogisimFile().getMainCircuit().getNonWires()) pc = comp;
      if (rom) {
        for (Attribute<?> at2 : pc.getAttributeSet().getAttributes()) if (at2.getName().equals("contents")) {
          @SuppressWarnings("unchecked") Attribute<Object> ao = (Attribute<Object>) at2;
          String s = ao.toStandardString(pc.getAttributeSet().getValue(ao));
          saves.append("mem.contents|").append(pre).append(n).append("|").append(s.replace("\\", "\\\\").replace("\n", "\\n")).append("\n");
        }
      }
      int ne = pc.getEnds().size();
      List<int[]> wires = new ArrayList<>();
      int band = 0;
      for (int i = 0; i < ne; i++) {
        EndData e = pc.getEnd(i);
        boolean in = e.getType() == EndData.INPUT_ONLY;
        boolean io = e.getType() == EndData.INPUT_OUTPUT;
        for (int side = 0; side < (io ? 2 : 1); side++) {
          boolean asIn = io ? side == 0 : in;
          if (r.nextInt(100) < (asIn ? 94 : 92)) {
            Spec pin = new Spec(); pin.name = "Pin";
            int w = e.getWidth().getWidth();
            if (w == 0) w = 1 + r.nextInt(r.nextInt(3) == 0 ? 64 : 9);
            pin.y = 100 + 150 * (band++);
            StringBuilder pa = new StringBuilder();
            if (asIn) { pin.x = 100; if (io) pa.append(attr("behavior", "tristate")); } else { pin.x = 1800; pa.append(attr("facing", "west")).append(attr("type", "output")); }
            if (w != 1) pa.append(attr("width", w));
            pin.attrs = pa.toString();
            comps.add(pin);
            int tx = asIn ? 300 + 10 * i : 1400 + 10 * i;
            int px = e.getLocation().x, py = e.getLocation().y;
            wires.add(new int[]{pin.x, pin.y, tx, pin.y});
            wires.add(new int[]{tx, pin.y, tx, py});
            wires.add(new int[]{tx, py, px, py});
          }
        }
      }
      String text = xml(source, comps, wires);
      Files.writeString(dir.resolve(pre + n + ".circ"), text);
      Project proj = load(text, dir.resolve("tmp.circ"));
      Circuit circ = proj.getLogisimFile().getMainCircuit();
      CircuitState state = CircuitState.createRootState(proj, circ, Thread.currentThread());
      Propagator prop = state.getPropagator();
      TreeSet<String> locs = new TreeSet<>();
      for (Component comp : circ.getNonWires()) for (int i = 0; i < comp.getEnds().size(); i++) { Location l = comp.getEnd(i).getLocation(); locs.add(l.x + "," + l.y); }
      List<Component> pins = new ArrayList<>();
      for (Component comp : circ.getNonWires()) if (comp.getFactory().getClass().getSimpleName().equals("Pin") && comp.getEnd(0).getType() == EndData.OUTPUT_ONLY) pins.add(comp);
      pins.sort(Comparator.comparingInt((Component c) -> c.getLocation().y));
      int steps = isSr ? 70 : isCounter ? 50 : rom || buf ? 14 : 60;
      for (int step = 0; step <= steps; step++) {
        String action = "init";
        boolean keyStep = isTty && ttyKb && step > 0 && r.nextInt(100) < 40;
        if (step > 0 && !pins.isEmpty() && !keyStep) {
          Component pin = pins.get(r.nextInt(pins.size()));
          int w = pin.getEnd(0).getWidth().getWidth();
          Value[] bits = new Value[w];
          for (int i = 0; i < w; i++) {
            int k = r.nextInt(100);
            bits[i] = k < 48 ? Value.TRUE : k < 95 ? Value.FALSE : k < 98 ? Value.UNKNOWN : Value.ERROR;
          }
          Value v = Value.create(bits);
          InstanceState ist = state.getInstanceState(pin);
          Object ps = getState.invoke(null, ist);
          intendedF.set(ps, v);
          state.markComponentAsDirty(pin);
          action = pin.getLocation().x + "," + pin.getLocation().y + "=" + ser(v);
        }
        if (keyStep) {
          Component kb = null;
          for (Component comp : circ.getNonWires()) if (comp.getFactory().getClass().getSimpleName().equals("Keyboard")) kb = comp;
          int[] pool = {97, 98, 99, 65, 90, 32, 8, 10, 12, 33, 48, 126};
          char ch = (char) pool[r.nextInt(pool.length)];
          // Keyboard.addToBuffer with no chars creates the data; insert() says whether it fit,
          // and the poker only invalidates the component when it did.
          Class.forName("com.cburch.logisim.std.io.Keyboard").getMethod("addToBuffer", InstanceState.class, char[].class).invoke(null, state.getInstanceState(kb), new char[0]);
          Object kd = state.getInstanceState(kb).getData();
          Method ins = kd.getClass().getDeclaredMethod("insert", char.class); ins.setAccessible(true);
          if ((Boolean) ins.invoke(kd, ch)) state.markComponentAsDirty(kb);
          action = "key=" + (int) ch;
        }
        prop.propagate();
        StringBuilder vals = new StringBuilder();
        for (String ls : locs) { String[] xy = ls.split(","); vals.append(vals.length() == 0 ? "" : ";").append(ls).append("=").append(ser(state.getValue(Location.create(Integer.parseInt(xy[0]), Integer.parseInt(xy[1]), false)))); }
        if (isProbe) {
          Component pr = null;
          for (Component comp : circ.getNonWires()) if (comp.getFactory().getClass().getSimpleName().equals("Probe")) pr = comp;
          Value pv = (Value) Class.forName("com.cburch.logisim.std.wiring.Probe").getMethod("getValue", InstanceState.class).invoke(null, state.getInstanceState(pr));
          com.cburch.logisim.data.Bounds pb = pr.getBounds();
          vals.append(vals.length() == 0 ? "" : ";").append("probe=").append(pb.getX()).append(",").append(pb.getY()).append(",").append(pb.getWidth()).append(",").append(pb.getHeight()).append(":").append(ser(pv));
        }
        if (isTty && !ttyKb && !isProbe) {
          Component tt = null;
          for (Component comp : circ.getNonWires()) if (comp.getFactory().getClass().getSimpleName().equals("Tty")) tt = comp;
          Object ts = state.getInstanceState(tt).getData();
          if (ts != null) {
            Class<?> tc = ts.getClass();
            Method nr = tc.getDeclaredMethod("getNrRows"); nr.setAccessible(true);
            Method rs = tc.getDeclaredMethod("getRowString", int.class); rs.setAccessible(true);
            Method cr = tc.getDeclaredMethod("getCursorRow"); cr.setAccessible(true);
            Method cc = tc.getDeclaredMethod("getCursorColumn"); cc.setAccessible(true);
            StringBuilder tv = new StringBuilder();
            int nrows = (Integer) nr.invoke(ts);
            for (int i = 0; i < nrows; i++) {
              if (i > 0) tv.append(',');
              for (char ch2 : ((String) rs.invoke(ts, i)).toCharArray()) tv.append(String.format("%02x", (int) ch2));
            }
            tv.append(':').append(cr.invoke(ts)).append(',').append(cc.invoke(ts));
            vals.append(vals.length() == 0 ? "" : ";").append("tty=").append(tv);
          }
        }
        out.append("sim.step|").append(pre).append(n).append("|").append(step).append("|").append(action).append("|").append(clockF.get(prop)).append("|").append(prop.isOscillating()).append("|").append(vals).append("\n");
        if (prop.isOscillating()) break;
      }
    }
    Files.deleteIfExists(dir.resolve("tmp.circ"));
    Files.writeString(dir.resolve(rom ? "rom.txt" : isSr ? "shreg.txt" : isTty ? "tty.txt" : isGu ? "gu.txt" : isMisc ? "misc.txt" : isPin ? "pin.txt" : isCounter ? "counter.txt" : isArith ? "arith.txt" : isIo ? "io.txt" : buf ? "buf.txt" : "ram.txt"), out.toString());
    if (rom) Files.writeString(dir.resolve("rom_contents.txt"), saves.toString());
    System.exit(0);
  }
}
