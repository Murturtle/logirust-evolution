import com.cburch.logisim.circuit.*;
import com.cburch.logisim.comp.*;
import com.cburch.logisim.data.*;
import com.cburch.logisim.file.*;
import com.cburch.logisim.instance.*;
import com.cburch.logisim.proj.Project;
import java.lang.reflect.*;
import java.nio.file.*;
import java.util.*;

/** Pin poker: handleBitPress and getBit of the ORIGINAL code on random pins. */
public class GoldenPoke {
  static String ser(Value v) {
    StringBuilder b = new StringBuilder().append(v.getWidth()).append(':');
    for (int i = v.getWidth() - 1; i >= 0; i--) {
      Value x = v.get(i);
      b.append(x == Value.TRUE ? '1' : x == Value.FALSE ? '0' : x == Value.UNKNOWN ? 'u' : 'e');
    }
    return b.toString();
  }

  public static void main(String[] a) throws Exception {
    Path dir = Paths.get(a[0]);
    Files.createDirectories(dir);
    Random r = new Random(99);
    Class<?> pinC = Class.forName("com.cburch.logisim.std.wiring.Pin");
    Method getState = pinC.getDeclaredMethod("getState", InstanceState.class); getState.setAccessible(true);
    Class<?> pinStateC = Class.forName("com.cburch.logisim.std.wiring.Pin$PinState");
    Field intendedF = pinStateC.getDeclaredField("intendedValue"); intendedF.setAccessible(true);
    Class<?> pokerC = Class.forName("com.cburch.logisim.std.wiring.Pin$PinPoker");
    Constructor<?> pc = pokerC.getDeclaredConstructor(); pc.setAccessible(true);
    Method handle = pokerC.getDeclaredMethod("handleBitPress", InstanceState.class, int.class, com.cburch.logisim.circuit.RadixOption.class, java.awt.Component.class, char.class);
    handle.setAccessible(true);
    Method getBit = pokerC.getDeclaredMethod("getBit", InstanceState.class, java.awt.event.MouseEvent.class);
    getBit.setAccessible(true);
    String[] radixes = {"2", "8", "10signed", "10unsigned", "16", "float"};
    String[] behaviors = {"simple", "tristate", "pullup", "pulldown"};
    String[] facings = {"east", "west", "north", "south"};
    String chars = "0123456789abcdefABCDEFxXzg";
    StringBuilder out = new StringBuilder();
    for (int n = 0; n < 400; n++) {
      int w = 1 + r.nextInt(20);
      if (r.nextInt(5) == 0) w = 1 + r.nextInt(64);
      String radix = radixes[r.nextInt(6)], beh = behaviors[r.nextInt(4)], face = facings[r.nextInt(4)];
      boolean newp = r.nextBoolean();
      String xml = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?>\n<project source=\"5.1.0dev\" version=\"1.0\">\n  <lib desc=\"#Wiring\" name=\"0\"/>\n  <main name=\"main\"/>\n  <circuit name=\"main\">\n"
        + "    <comp lib=\"0\" loc=\"(200,200)\" name=\"Pin\">\n      <a name=\"width\" val=\"" + w + "\"/>\n      <a name=\"radix\" val=\"" + radix + "\"/>\n      <a name=\"behavior\" val=\"" + beh + "\"/>\n      <a name=\"facing\" val=\"" + face + "\"/>\n"
        + (newp ? "      <a name=\"appearance\" val=\"NewPins\"/>\n" : "") + "    </comp>\n  </circuit>\n</project>\n";
      Path f = dir.resolve("p" + n + ".circ");
      Files.writeString(f, xml);
      Project proj = new Project(LogisimFile.load(f.toFile(), new Loader(null)));
      Circuit circ = proj.getLogisimFile().getMainCircuit();
      CircuitState state = CircuitState.createRootState(proj, circ, Thread.currentThread());
      Component pin = circ.getNonWires().iterator().next();
      InstanceState ist = state.getInstanceState(pin);
      Object poker = pc.newInstance();
      int realW = pin.getEnd(0).getWidth().getWidth();
      com.cburch.logisim.circuit.RadixOption rx = ist.getAttributeValue(com.cburch.logisim.circuit.RadixOption.ATTRIBUTE);
      com.cburch.logisim.data.Bounds bds = pin.getBounds();
      for (int step = 0; step < 12; step++) {
        Object ps = getState.invoke(null, ist);
        Value[] bits = new Value[realW];
        for (int i = 0; i < realW; i++) { int q = r.nextInt(10); bits[i] = q < 4 ? Value.TRUE : q < 8 ? Value.FALSE : q < 9 ? Value.UNKNOWN : Value.ERROR; }
        Value cur = Value.create(bits);
        intendedF.set(ps, cur);
        // bit lookup from random click
        int cx = bds.getX() - 5 + r.nextInt(bds.getWidth() + 10), cy = bds.getY() - 5 + r.nextInt(bds.getHeight() + 10);
        java.awt.event.MouseEvent me = new java.awt.event.MouseEvent(new javax.swing.JPanel(), 0, 0L, 0, cx, cy, 1, false);
        int bit = (Integer) getBit.invoke(poker, ist, me);
        out.append("bit|p").append(n).append('|').append(cx - bds.getX()).append('|').append(cy - bds.getY()).append('|').append(bit).append('\n');
        // key / toggle at a valid bit
        int b = bit >= 0 ? bit : r.nextInt(realW);
        char ch = r.nextInt(3) == 0 ? (char) 0 : chars.charAt(r.nextInt(chars.length()));
        boolean ok = (Boolean) handle.invoke(poker, ist, b, rx, null, ch);
        Value res = ((Value) intendedF.get(ps));
        out.append("press|p").append(n).append('|').append(ser(cur)).append('|').append(b).append('|').append((int) ch).append('|').append(ok).append('|').append(ser(res)).append('\n');
      }
    }
    Files.writeString(dir.resolve("poke.txt"), out.toString());
    System.exit(0);
  }
}
