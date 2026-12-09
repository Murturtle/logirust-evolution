import com.cburch.logisim.data.*;
import com.cburch.logisim.instance.StdAttr;
import com.cburch.logisim.comp.ComponentFactory;
import com.cburch.logisim.instance.InstanceFactory;
import com.cburch.logisim.std.gates.GateAttributes;
import java.lang.reflect.*;
import java.util.*;

/** Golden vectors for std.gates geometry, from the ORIGINAL classes (via reflection). */
public class GoldenGates {
  static StringBuilder out = new StringBuilder();
  static void emit(String... p) { out.append(String.join("|", p)).append('\n'); }

  static Object field(Class<?> c, String name) throws Exception {
    Field f = c.getDeclaredField(name); f.setAccessible(true); return f.get(null);
  }

  public static void main(String[] a) throws Exception {
    String pkg = "com.cburch.logisim.std.gates.";
    Class<?> ga = Class.forName(pkg + "GateAttributes");
    Class<?> abs = Class.forName(pkg + "AbstractGate");
    Class<?> painter = Class.forName(pkg + "PainterShaped");
    Method getInputOffset = abs.getDeclaredMethod("getInputOffset", ga, int.class);
    getInputOffset.setAccessible(true);
    Method lengths = painter.getDeclaredMethod("getInputLineLengths", ga, abs);
    lengths.setAccessible(true);
    Attribute<AttributeOption> attrSize = (Attribute<AttributeOption>) field(ga, "ATTR_SIZE");
    Attribute<Integer> attrInputs = (Attribute<Integer>) field(ga, "ATTR_INPUTS");
    Map<Integer, AttributeOption> sizes = new LinkedHashMap<>();
    sizes.put(30, (AttributeOption) field(ga, "SIZE_NARROW"));
    sizes.put(50, (AttributeOption) field(ga, "SIZE_MEDIUM"));
    sizes.put(70, (AttributeOption) field(ga, "SIZE_WIDE"));

    String[][] kinds = {{"And", "AndGate"}, {"Or", "OrGate"}, {"Nand", "NandGate"}, {"Nor", "NorGate"}, {"Xor", "XorGate"}, {"Xnor", "XnorGate"}};
    int[] inputCounts = {2, 3, 4, 5, 6, 7, 8, 9, 10, 16, 33, 64};
    Random r = new Random(7);
    for (String[] k : kinds) {
      Class<?> gc = Class.forName(pkg + k[1]);
      Object factory = field(gc, "FACTORY");
      ComponentFactory cf = (ComponentFactory) factory;
      for (Direction facing : Direction.cardinals) for (int size : sizes.keySet()) for (int inputs : inputCounts) {
        long[] masks = {0L, 1L, 2L, (1L << Math.min(inputs, 62)) - 1, r.nextLong() & ((1L << Math.min(inputs, 62)) - 1)};
        for (long mask : masks) {
          GateAttributes attrs = (GateAttributes) cf.createAttributeSet();
          attrs.setValue(StdAttr.FACING, facing);
          attrs.setValue(attrSize, sizes.get(size));
          attrs.setValue(attrInputs, inputs);
          for (Attribute<?> at : attrs.getAttributes()) {
            String n = at.getName();
            if (n.startsWith("negate")) {
              int idx = Integer.parseInt(n.substring(6));
              ((AttributeSet) attrs).setValue((Attribute<Boolean>) at, ((mask >> idx) & 1) == 1);
            }
          }
          Bounds b = cf.getOffsetBounds(attrs);
          StringBuilder offs = new StringBuilder();
          for (int i = 0; i < inputs; i++) {
            Location l = (Location) getInputOffset.invoke(factory, attrs, i);
            offs.append(i == 0 ? "" : ";").append(l.x).append(',').append(l.y);
          }
          int[] len = (int[]) lengths.invoke(null, attrs, factory);
          StringBuilder ls = new StringBuilder();
          for (int i = 0; i < len.length; i++) ls.append(i == 0 ? "" : ",").append(len[i]);
          emit("g.geom", k[0], facing.toString(), "" + size, "" + inputs, "" + mask,
              b.getX() + "," + b.getY() + "," + b.getWidth() + "," + b.getHeight(), offs.toString(), ls.toString());
          for (int t = 0; t < 8; t++) {
            Location probe = Location.create(r.nextInt(121) - 60, r.nextInt(121) - 60, false);
            emit("g.contains", k[0], facing.toString(), "" + size, "" + inputs, "" + mask, probe.x + "," + probe.y,
                "" + ((InstanceFactory) cf).contains(probe, attrs));
          }
        }
      }
    }
    // NOT gate bounds
    Class<?> nc = Class.forName(pkg + "NotGate");
    ComponentFactory notf = (ComponentFactory) field(nc, "FACTORY");
    Attribute<AttributeOption> nsize = (Attribute<AttributeOption>) field(nc, "ATTR_SIZE");
    AttributeOption nNarrow = (AttributeOption) field(nc, "SIZE_NARROW"), nWide = (AttributeOption) field(nc, "SIZE_WIDE");
    for (Direction facing : Direction.cardinals) for (AttributeOption o : new AttributeOption[]{nNarrow, nWide}) {
      AttributeSet attrs = notf.createAttributeSet();
      attrs.setValue(StdAttr.FACING, facing);
      attrs.setValue(nsize, o);
      Bounds b = notf.getOffsetBounds(attrs);
      emit("not.bounds", facing.toString(), "" + ((Integer) o.getValue()), b.getX() + "," + b.getY() + "," + b.getWidth() + "," + b.getHeight());
    }
    System.out.print(out);
  }
}
