import java.awt.image.BufferedImage;
import java.io.File;
import javax.imageio.ImageIO;

/** ImgDiff a.png b.png out.png: counts differing pixels and writes a visual diff. */
public class ImgDiff {
  public static void main(String[] a) throws Exception {
    BufferedImage x = ImageIO.read(new File(a[0])), y = ImageIO.read(new File(a[1]));
    if (x.getWidth() != y.getWidth() || x.getHeight() != y.getHeight()) {
      System.out.println("SIZE " + x.getWidth() + "x" + x.getHeight() + " vs " + y.getWidth() + "x" + y.getHeight());
      System.exit(2);
    }
    int w = x.getWidth(), h = x.getHeight(), diff = 0, ink = 0;
    BufferedImage out = new BufferedImage(w, h, BufferedImage.TYPE_INT_RGB);
    for (int j = 0; j < h; j++) for (int i = 0; i < w; i++) {
      int p = x.getRGB(i, j) & 0xFFFFFF, q = y.getRGB(i, j) & 0xFFFFFF;
      int dr = Math.abs((p >> 16) - (q >> 16)), dg = Math.abs(((p >> 8) & 255) - ((q >> 8) & 255)), db = Math.abs((p & 255) - (q & 255));
      boolean inkP = p != 0xFFFFFF, inkQ = q != 0xFFFFFF;
      if (inkP || inkQ) ink++;
      if (dr + dg + db > 96) { diff++; out.setRGB(i, j, inkP && !inkQ ? 0xFF0000 : !inkP && inkQ ? 0x0000FF : 0xFF00FF); }
      else out.setRGB(i, j, inkP ? 0x808080 : 0xFFFFFF);
    }
    ImageIO.write(out, "PNG", new File(a[2]));
    System.out.println("differing=" + diff + " of ink=" + ink + " (" + (ink == 0 ? 0 : 100.0 * diff / ink) + "%) size=" + w + "x" + h);
    System.exit(0);
  }
}
