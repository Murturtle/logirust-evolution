import com.cburch.logisim.data.*;
import com.cburch.logisim.file.*;
import com.cburch.logisim.instance.*;
import com.cburch.logisim.std.arith.floating.FPArithmeticLibrary;
import com.cburch.logisim.tools.AddTool;
import java.io.File;
import java.lang.reflect.Proxy;
import java.util.*;

/**
 * Floating-point library goldens from the ORIGINAL code.
 * `GoldenFp`: "name|attr=v;..|port:input ..|port:bits:delay .." for random inputs.
 * `GoldenFp file.circ`: "factory|location|bounds|end:width .." of every component.
 */
public class GoldenFp {
  static final Random R = new Random(20261211);

  public static void main(String[] a) throws Exception {
    if (a.length > 0) {
      final var c = LogisimFile.load(new File(a[0]), new Loader(null)).getMainCircuit();
      final var out = new ArrayList<String>();
      for (final var k : c.getNonWires()) {
        final var s = new StringBuilder(k.getFactory().getName() + "|" + k.getLocation() + "|" + k.getBounds() + "|");
        for (final var e : k.getEnds()) s.append(e.getLocation()).append(':').append(e.getWidth().getWidth()).append(' ');
        out.add(s.toString().trim());
      }
      Collections.sort(out);
      out.forEach(System.out::println);
    } else {
      for (final var t : new FPArithmeticLibrary().getTools()) vectors(((AddTool) t).getFactory());
    }
    System.exit(0);
  }

  @SuppressWarnings("unchecked")
  static void vectors(com.cburch.logisim.comp.ComponentFactory cf) {
    final var f = (InstanceFactory) cf;
    final var base = f.createAttributeSet();
    // every combination of the option attributes
    List<Map<String, String>> combos = new ArrayList<>();
    combos.add(new LinkedHashMap<>());
    for (final var at : base.getAttributes()) {
      final var n = at.getName();
      final String[] vals = switch (n) {
        case "fpwidth", "fpwidthin", "fpwidthout" -> new String[] {"8", "16", "32", "64"};
        case "width" -> new String[] {"1", "8", "32", "64"};
        case "multiplyMode" -> new String[] {"multiply", "fusedMultiplyAdd"};
        case "type" -> new String[] {"trig", "arc", "hyp"};
        case "mode" -> switch (f.getName()) {
          case "FPExponentiator" -> new String[] {"arb", "exp", "expm1"};
          case "FPLogarithm" -> new String[] {"logxy", "log", "log10", "log1p"};
          case "IntToFP" -> new String[] {"twosComplement", "unsigned"};
          default -> new String[] {"ceil", "floor", "round", "rint", "truncate"};
        };
        case "value" -> new String[] {"0.0", "-0.0", "1.5", "-3.25E10", "NaN", "Infinity", "1.0E-40", "3.141592653589793"};
        default -> throw new IllegalStateException(n);
      };
      final var next = new ArrayList<Map<String, String>>();
      for (final var m : combos)
        for (final var v : vals) {
          final var c = new LinkedHashMap<>(m);
          c.put(n, v);
          next.add(c);
        }
      combos = next;
    }
    for (final var combo : combos) {
      final var attrs = f.createAttributeSet();
      for (final var e : combo.entrySet()) {
        final var at = (Attribute<Object>) attrs.getAttribute(e.getKey());
        attrs.setValue(at, at.parse(e.getValue()));
      }
      final int n = f.getName().equals("FPConstant") ? 1 : Math.max(6, 160 / Math.max(1, combos.size() / 4));
      for (int i = 0; i < n; i++) run(f, attrs, combo);
    }
  }

  static Value input(int w, boolean fp) {
    final int pick = R.nextInt(20);
    if (pick == 0) return Value.createUnknown(BitWidth.create(w));
    if (pick == 1) return Value.createError(BitWidth.create(w));
    if (fp && pick < 10 && w >= 8) {
      final double[] s = {0.0, -0.0, 1.0, -1.0, 0.5, -2.5, 3.5, 100.0, Double.POSITIVE_INFINITY, Double.NEGATIVE_INFINITY, Double.NaN, 1.0e-7, 7.0, 4503599627370497.0, 1.0e300};
      return Value.createKnown(BitWidth.create(w), R.nextBoolean() ? s[R.nextInt(s.length)] : (R.nextDouble() - 0.5) * 20);
    }
    return Value.createKnown(w, R.nextLong());
  }

  static void run(InstanceFactory f, AttributeSet attrs, Map<String, String> combo) {
    final var in = new TreeMap<Integer, Value>();
    final var out = new TreeMap<Integer, String>();
    final var state = (InstanceState) Proxy.newProxyInstance(
        InstanceState.class.getClassLoader(), new Class<?>[] {InstanceState.class}, (p, m, args) -> switch (m.getName()) {
          case "getAttributeValue" -> attrs.getValue((Attribute<?>) args[0]);
          case "getAttributeSet" -> attrs;
          case "getPortValue" -> in.computeIfAbsent((Integer) args[0], i -> {
            final var n = f.getName();
            String w = combo.get("fpwidth");
            if (n.equals("FPToFP")) w = combo.get("fpwidthin");
            if (n.equals("IntToFP")) w = combo.get("width");
            return input(Integer.parseInt(w), !n.equals("IntToFP"));
          });
          case "setPort" -> {
            out.put((Integer) args[0], args[1].toString().replace(" ", "") + ":" + args[2]);
            yield null;
          }
          default -> throw new IllegalStateException(m.getName());
        });
    f.propagate(state);
    final var s = new StringBuilder(f.getName() + "|");
    combo.forEach((k, v) -> s.append(k).append('=').append(v).append(';'));
    s.append('|');
    in.forEach((i, v) -> s.append(i).append(':').append(v.getWidth()).append(':').append(
        v.isFullyDefined() ? Long.toHexString(v.toLongValue()) : v.isErrorValue() ? "err" : "unk").append(' '));
    s.append('|');
    out.forEach((i, v) -> s.append(i).append(':').append(v).append(' '));
    System.out.println(s);
  }
}
