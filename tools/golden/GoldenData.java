import com.cburch.logisim.data.*;
import java.util.*;

/** Emits golden vectors from the ORIGINAL Java classes: tag|inputs...|expected. */
public class GoldenData {
  static final Value[] S = {Value.FALSE, Value.TRUE, Value.UNKNOWN, Value.ERROR};
  static final char[] C = {'0', '1', 'u', 'e'};
  static StringBuilder out = new StringBuilder();
  static sun.misc.Unsafe UNSAFE;
  static {
    try {
      var f = sun.misc.Unsafe.class.getDeclaredField("theUnsafe");
      f.setAccessible(true);
      UNSAFE = (sun.misc.Unsafe) f.get(null);
    } catch (Exception e) { throw new RuntimeException(e); }
  }

  static String ser(Value v) {
    if (v == null) return "null";
    StringBuilder b = new StringBuilder().append(v.getWidth()).append(':');
    for (int i = v.getWidth() - 1; i >= 0; i--) {
      Value x = v.get(i);
      b.append(x == Value.TRUE ? '1' : x == Value.FALSE ? '0' : x == Value.UNKNOWN ? 'u' : 'e');
    }
    return b.toString();
  }

  static Value randValue(Random r, int w) {
    Value[] bits = new Value[w];
    for (int i = 0; i < w; i++) bits[i] = S[r.nextInt(4)];
    return Value.create(bits);
  }

  static void emit(String... p) {
    out.append(String.join("|", p)).append('\n');
  }

  interface Op { String run() throws Throwable; }
  static String guard(Op op) {
    try { return op.run(); } catch (Throwable t) { return "EXC:" + t.getClass().getSimpleName() + ":" + t.getMessage(); }
  }
  static String esc(String s) { return s == null ? "null" : s.replace("\\", "\\\\").replace("\n", "\\n").replace("|", "\\p"); }

  static String bnd(Bounds b) {
    return b.getX() + "," + b.getY() + "," + b.getWidth() + "," + b.getHeight() + "," + (b == Bounds.EMPTY_BOUNDS ? 1 : 0);
  }
  static String loc(Location l) { return l.x + "," + l.y; }

  public static void main(String[] a) throws Exception {
    Random r = new Random(12345);

    // ---- Value: exhaustive small widths, random wide ----
    List<Value> vals = new ArrayList<>();
    vals.add(Value.NIL);
    for (int w = 1; w <= 3; w++) {
      int n = 1; for (int i = 0; i < w; i++) n *= 4;
      for (int k = 0; k < n; k++) {
        Value[] bits = new Value[w]; int kk = k;
        for (int i = 0; i < w; i++) { bits[i] = S[kk % 4]; kk /= 4; }
        vals.add(Value.create(bits));
      }
    }
    int[] wides = {4, 5, 7, 8, 12, 16, 31, 32, 33, 48, 63, 64};
    for (int w : wides) for (int k = 0; k < 12; k++) vals.add(randValue(r, w));

    for (Value v : vals) {
      String s = ser(v);
      emit("v.str", s, v.toString());
      emit("v.bin", s, v.toBinaryString());
      emit("v.hex", s, v.toHexString());
      emit("v.oct", s, v.toOctalString());
      emit("v.disp", s, v.toDisplayString());
      for (int rad : new int[]{2, 3, 8, 10, 16, 36, 1, 40}) emit("v.dispr", s, "" + rad, guard(() -> v.toDisplayString(rad)));
      emit("v.dec_s", s, guard(() -> v.toDecimalString(true)));
      emit("v.dec_u", s, guard(() -> v.toDecimalString(false)));
      emit("v.long", s, "" + v.toLongValue());
      emit("v.sext", s, guard(() -> "" + v.toSignExtendedLongValue()));
      emit("v.isunknown", s, "" + v.isUnknown());
      emit("v.isfull", s, "" + v.isFullyDefined());
      emit("v.iserr", s, "" + v.isErrorValue());
      emit("v.hash", s, "" + v.hashCode());
      emit("v.not", s, ser(v.not()));
      emit("v.big_u", s, guard(() -> v.toBigInteger(true).toString()));
      emit("v.big_s", s, guard(() -> v.toBigInteger(false).toString()));
      emit("v.f32", s, "" + Float.floatToRawIntBits(v.toFloatValue()));
      emit("v.f64", s, "" + Double.doubleToRawLongBits(v.toDoubleValue()));
      emit("v.fp16", s, "" + Float.floatToRawIntBits(v.toFloatValueFromFP16()));
      emit("v.fp8", s, "" + Float.floatToRawIntBits(v.toFloatValueFromFP8()));
      emit("v.floatstr", s, v.toStringFromFloatValue());
      emit("v.anyfloat", s, "" + Double.doubleToRawLongBits(v.toDoubleValueFromAnyFloat()));
      for (int i = -1; i <= v.getWidth(); i++) { final int ii = i; emit("v.get", s, "" + i, ser(v.get(ii))); }
      for (int nw : new int[]{0, 1, 2, 5, 33, 64}) for (Value o : S) {
        emit("v.extend", s, "" + nw, ser(o), guard(() -> ser(v.extendWidth(nw, o))));
      }
      for (Value bit : S) emit("v.pulleach", s, ser(bit), guard(() -> ser(v.pullEachBitTowards(bit))));
      for (int i = -1; i <= v.getWidth(); i++) for (Value bit : S) {
        final int ii = i; emit("v.set", s, "" + i, ser(bit), guard(() -> ser(v.set(ii, bit))));
      }
      emit("v.rep", s, guard(() -> ser(Value.repeat(v, 5))));
    }
    // binary ops: all pairs of the small set, plus random pairs
    List<Value> small = vals.subList(0, 1 + 4 + 16 + 64);
    List<Value[]> pairs = new ArrayList<>();
    for (Value x : small) for (Value y : small) pairs.add(new Value[]{x, y});
    for (int k = 0; k < 3000; k++) {
      int w1 = wides[r.nextInt(wides.length)], w2 = r.nextInt(4) == 0 ? wides[r.nextInt(wides.length)] : w1;
      pairs.add(new Value[]{randValue(r, w1), randValue(r, w2)});
    }
    for (Value[] p : pairs) {
      String x = ser(p[0]), y = ser(p[1]);
      emit("v.and", x, y, ser(p[0].and(p[1])));
      emit("v.or", x, y, ser(p[0].or(p[1])));
      emit("v.xor", x, y, ser(p[0].xor(p[1])));
      emit("v.combine", x, y, ser(p[0].combine(p[1])));
      emit("v.controls", x, y, ser(p[0].controls(p[1])));
      emit("v.compat", x, y, "" + p[0].compatible(p[1]));
      emit("v.pulltow", x, y, ser(p[0].pullTowardsBits(p[1])));
      emit("v.equal", x, y, "" + Value.equal(p[0], p[1]));
      emit("v.eq", x, y, "" + p[0].equals(p[1]));
    }
    // combineLikeWidths
    for (int w : new int[]{1, 2, 5, 64}) for (int k = 0; k < 40; k++) {
      int n = r.nextInt(5);
      List<Value> ds = new ArrayList<>();
      for (int i = 0; i < n; i++) ds.add(r.nextInt(5) == 0 ? null : (r.nextInt(6) == 0 ? Value.NIL : randValue(r, w)));
      // BusConnection access is package/nested; emulate via reflection-free path
      var conns = new com.cburch.logisim.circuit.CircuitWires.BusConnection[n];
      for (int i = 0; i < n; i++) { conns[i] = (com.cburch.logisim.circuit.CircuitWires.BusConnection) UNSAFE.allocateInstance(com.cburch.logisim.circuit.CircuitWires.BusConnection.class); conns[i].drivenValue = ds.get(i); }
      StringBuilder in = new StringBuilder();
      for (Value d : ds) in.append(in.length() == 0 ? "" : ",").append(d == null ? "null" : ser(d));
      emit("v.cllw", "" + w, in.toString(), guard(() -> ser(Value.combineLikeWidths(w, conns))));
    }
    // fromLogString
    String[] logs = {"0", "1", "0x0", "0xff", "0xFF", "0x1ff", "0xfx", "0b101", "0b1x1", "0b", "0x", "", "-", "-1", "-128", "-129", "127", "128", "255", "256",
        "101", "1010", "10x1", "1_0_1", "0x0000_1111", "0o17", "0o8", "0o777", "7", "x", "xx", "XX", "12ab", "0xg", "9223372036854775807", "-9223372036854775808",
        "18446744073709551615", "0xffffffffffffffff", "0xfffffffffffffffff", "0b1111111111111111111111111111111111111111111111111111111111111111", "1111", "11111", "0x1x", " 1"};
    int[] lw = {0, 1, 2, 3, 4, 5, 8, 16, 32, 63, 64};
    for (String t : logs) for (int w : lw) {
      emit("v.fromlog", "" + w, esc(t), guard(() -> ser(Value.fromLogString(BitWidth.create(w), t))));
    }
    // create-known floats
    double[] ds = {0, -0.0, 1, -1, 0.5, 0.1, 3.14159, 1e-3, 9.999e-4, 1e7, 9999999, 1.0E10, 123456789.0, 65504, 65519.9, 65520, 1e-8, 5.960464477539063e-8, 2.98e-8, 2.99e-8,
        240, 255, 256, 0.001953125, 0.0009765625, 1e300, 1e-300, 4.9e-324, 1.7976931348623157E308, Double.NaN, Double.POSITIVE_INFINITY, Double.NEGATIVE_INFINITY, 100, 1e23, 2e23, 8.41e21, 2.2250738585072014E-308, 1.0E-5, 12345.678};
    List<Double> dl = new ArrayList<>(); for (double d : ds) dl.add(d);
    for (int k = 0; k < 400; k++) dl.add(Double.longBitsToDouble(r.nextLong()));
    for (int k = 0; k < 400; k++) dl.add((r.nextDouble() - 0.5) * Math.pow(10, r.nextInt(30) - 15));
    for (double d : dl) for (int bits : new int[]{8, 16, 32, 64, 7}) {
      Value v = Value.createKnown(bits, d);
      emit("v.known", "" + Double.doubleToRawLongBits(d), "" + bits, ser(v), v.toStringFromFloatValue());
    }
    for (int k = 0; k < 256; k++) { Value v = Value.createKnown(8, (long) k); emit("v.fp8all", "" + k, "" + Float.floatToRawIntBits(v.toFloatValueFromFP8()), v.toStringFromFloatValue()); }
    for (int k = 0; k < 65536; k++) { Value v = Value.createKnown(16, (long) k); emit("v.fp16all", "" + k, "" + Float.floatToRawIntBits(v.toFloatValueFromFP16()), v.toStringFromFloatValue()); }
    for (int k = 0; k < 20000; k++) {
      int bits = r.nextInt(3) == 0 ? r.nextInt() : Float.floatToRawIntBits((float) ((r.nextDouble() - 0.5) * Math.pow(10, r.nextInt(50) - 25)));
      Value v = Value.createKnown(32, (long) bits);
      emit("v.f32str", "" + bits, v.toStringFromFloatValue(), ser(Value.createKnown(16, (double) Float.intBitsToFloat(bits))), ser(Value.createKnown(8, (double) Float.intBitsToFloat(bits))));
    }
    for (int k = 0; k < 20000; k++) {
      long bits = r.nextInt(3) == 0 ? r.nextLong() : Double.doubleToRawLongBits((r.nextDouble() - 0.5) * Math.pow(10, r.nextInt(600) - 300));
      Value v = Value.createKnown(64, bits);
      emit("v.f64str", "" + bits, v.toStringFromFloatValue());
    }

    // ---- Location ----
    int[] cs = {0, 1, 4, 5, 6, 9, 10, 14, 15, -1, -4, -5, -6, -9, -10, -11, 100, -100, 12345, -12345, 16777217, 16777218, 33554435, 2147483647, -2147483648, 1073741823};
    for (int x : cs) for (int y : cs) for (boolean s : new boolean[]{true, false}) {
      Location l = Location.create(x, y, s);
      emit("loc.create", "" + x, "" + y, "" + s, loc(l), "" + l.hashCode(), l.toString());
    }
    String[] lp = {"(10,20)", "10,20", "10 20", " ( 10 , 20 ) ", "(10,20", "10;20", "", "(", "()", "(1,2)x", "a,b", "(,)", "1,", ",1", "(-5,-7)", "99999999999,1", "+5,+6", "(7, 8)", "3  4", "\t1,2\n", "1,2,3", "0x10,1"};
    for (String t : lp) emit("loc.parse", esc(t), guard(() -> loc(Location.parse(t))));
    for (int k = 0; k < 400; k++) {
      boolean sn = r.nextBoolean();
      Location l = Location.create(r.nextInt(2001) - 1000, r.nextInt(2001) - 1000, sn);
      String ls = loc(l) + "," + (sn ? 1 : 0);
      Direction f = Direction.cardinals[r.nextInt(4)], t = Direction.cardinals[r.nextInt(4)];
      int xc = (r.nextInt(81) - 40) * 5, yc = (r.nextInt(81) - 40) * 5, d = r.nextInt(41) - 20, rt = r.nextInt(41) - 20;
      Location o = Location.create(r.nextInt(2001) - 1000, r.nextInt(2001) - 1000, true);
      emit("loc.rotate", ls, f.toString(), t.toString(), "" + xc, "" + yc, loc(l.rotate(f, t, xc, yc)));
      emit("loc.trdir", ls, t.toString(), "" + d, "" + rt, loc(l.translate(t, d, rt)), loc(l.translate(t, d)));
      emit("loc.tr", ls, "" + d, "" + rt, loc(l.translate(d, rt)));
      emit("loc.md", ls, loc(o), "" + l.manhattanDistanceTo(o), "" + l.manhattanDistanceTo(o.x, o.y), "" + l.compareTo(o), "" + l.equals(o));
    }

    // ---- Bounds ----
    List<Bounds> bl = new ArrayList<>();
    bl.add(Bounds.EMPTY_BOUNDS); bl.add(Bounds.create(0, 0, 0, 0));
    bl.add(Bounds.create(-5, -5, -10, -10)); bl.add(Bounds.create(3, 4, -2, 6));
    for (int k = 0; k < 120; k++) bl.add(Bounds.create(r.nextInt(81) - 40, r.nextInt(81) - 40, r.nextInt(41) - 3, r.nextInt(41) - 3));
    for (Bounds b : bl) {
      String bs = bnd(b);
      emit("b.basic", bs, b.toString(), "" + b.hashCode(), "" + b.getCenterX(), "" + b.getCenterY());
      emit("b.expand", bs, "3", bnd(b.expand(3)), bnd(b.expand(-2)), bnd(b.expand(0)));
      emit("b.trans", bs, bnd(b.translate(5, -7)), bnd(b.translate(0, 0)));
      for (Direction f : Direction.cardinals) for (Direction t : Direction.cardinals) {
        emit("b.rot", bs, f.toString(), t.toString(), "7", "-3", bnd(b.rotate(f, t, 7, -3)));
      }
      for (int k = 0; k < 6; k++) {
        int px = r.nextInt(101) - 50, py = r.nextInt(101) - 50, fz = r.nextInt(5), w2 = r.nextInt(30) - 3, h2 = r.nextInt(30) - 3;
        emit("b.pt", bs, "" + px, "" + py, "" + fz, "" + b.contains(px, py), "" + b.contains(px, py, fz), "" + b.borderContains(px, py, fz),
            "" + b.contains(px, py, w2, h2), "" + w2, "" + h2, bnd(b.add(px, py)), bnd(b.add(px, py, w2, h2)));
      }
      for (int k = 0; k < 6; k++) {
        Bounds o = bl.get(r.nextInt(bl.size()));
        emit("b.bin", bs, bnd(o), bnd(b.add(o)), bnd(b.intersect(o)), "" + b.contains(o), "" + b.equals(o));
      }
    }

    // ---- BitWidth / Direction ----
    String[] bws = {"1", "8", "/8", "64", "65", "0", "-1", "", "/", "//8", "abc", " 8", "8 ", "+8", "2147483648", "0x8", "/ 8"};
    for (String t : bws) emit("bw.parse", esc(t), guard(() -> "" + BitWidth.parse(t).getWidth()));
    for (int w = -1; w <= 66; w++) { final int ww = w; emit("bw.create", "" + w, guard(() -> BitWidth.create(ww).getWidth() + "," + BitWidth.create(ww).getMask())); }
    for (String t : new String[]{"east", "north", "west", "south", "East", "", "up"}) emit("dir.parse", t, guard(() -> Direction.parse(t).toString()));
    for (Direction d : Direction.cardinals) emit("dir.ops", d.toString(), d.getLeft().toString(), d.getRight().toString(), d.reverse().toString(), "" + d.toDegrees(), "" + d.toRadians(), "" + d.hashCode());

    System.out.print(out);
  }
}
