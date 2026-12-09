import com.cburch.logisim.gui.hex.HexFile;
import com.cburch.logisim.std.memory.MemContents;
import java.io.File;
import java.lang.reflect.Method;
import java.nio.file.*;
import java.util.*;

/** Memory image goldens: every HexFile format written and read back by the ORIGINAL code. */
public class GoldenHex {
  static final String[] FORMATS = {
    "v3.0 hex words addressed", "v3.0 hex words plain", "v3.0 hex bytes addressed big-endian",
    "v3.0 hex bytes addressed little-endian", "v3.0 hex bytes plain big-endian",
    "v3.0 hex bytes plain little-endian", "v2.0 raw (run-length-endcoded hex words)",
    "Binary data big-endian", "Binary data little-endian", "ASCII bytes, with escapes, big-endian",
    "ASCII bytes, with escapes, little-endian"};

  static String hex(byte[] b) { StringBuilder s = new StringBuilder(); for (byte x : b) s.append(String.format("%02x", x)); return s.toString(); }

  public static void main(String[] a) throws Exception {
    Random r = new Random(8080);
    StringBuilder out = new StringBuilder();
    Path tmp = Paths.get(a[0]).resolve("tmp.bin");
    Files.createDirectories(tmp.getParent());
    Method openDesc = HexFile.class.getDeclaredMethod("open", MemContents.class, File.class, String.class);
    openDesc.setAccessible(true);
    for (int n = 0; n < 160; n++) {
      int addr = 2 + r.nextInt(8);
      int width = r.nextInt(5) == 0 ? 1 + r.nextInt(64) : 1 + r.nextInt(24);
      MemContents m = MemContents.create(addr, width, false);
      long mask = width >= 64 ? -1L : (1L << width) - 1;
      int len = 1 << addr;
      int fill = r.nextInt(4);
      for (int i = 0; i < len; i++) {
        long v;
        if (fill == 0) v = 0; else if (fill == 1) v = (i % 5 == 0) ? r.nextLong() & mask : 0; else if (fill == 2) v = 0x55 & mask; else v = r.nextLong() & mask;
        if (v != 0) m.set(i, v);
      }
      for (String desc : FORMATS) {
        File f = tmp.toFile();
        HexFile.save(f, m, desc);
        byte[] bytes = Files.readAllBytes(tmp);
        MemContents back = MemContents.create(addr, width, false);
        boolean ok;
        try {
          if (desc.startsWith("Binary") || desc.startsWith("ASCII")) ok = (Boolean) openDesc.invoke(null, back, f, desc);
          else ok = HexFile.open(back, f);
        } catch (Exception e) { out.append("hex|").append(n).append("|").append(desc).append("|err\n"); continue; }
        StringBuilder c = new StringBuilder();
        for (int i = 0; i < len; i++) { if (i > 0) c.append(','); c.append(Long.toHexString(back.get(i))); }
        out.append("hex|").append(n).append("|").append(desc).append("|").append(addr).append("|").append(width).append("|").append(hex(bytes)).append("|").append(c).append("\n");
        if (n == 0) {} 
      }
      StringBuilder orig = new StringBuilder();
      for (int i = 0; i < len; i++) { if (i > 0) orig.append(','); orig.append(Long.toHexString(m.get(i))); }
      out.append("orig|").append(n).append("|").append(addr).append("|").append(width).append("|").append(orig).append("\n");
    }
    Files.deleteIfExists(tmp);
    Files.writeString(Paths.get(a[0]).resolve("hex.txt"), out.toString());
    System.exit(0);
  }
}
