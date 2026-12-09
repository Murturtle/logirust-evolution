import java.awt.image.BufferedImage;
import java.io.File;
import javax.imageio.ImageIO;

/** PrimReport a.png b.png: per-primitive diff counts for the GoldenPrims scene. */
public class PrimReport {
  public static void main(String[] a) throws Exception {
    BufferedImage x = ImageIO.read(new File(a[0])), y = ImageIO.read(new File(a[1]));
    String[] names = {"hline", "vline", "diag", "rect", "oval", "fillOval", "arc", "polyline", "polygon", "quad", "fillRect"};
    int[][] cols = {{5, 45}, {45, 55}, {55, 95}, {95, 135}, {135, 175}, {175, 205}, {205, 245}, {245, 295}, {295, 345}, {345, 395}, {395, 425}};
    System.out.printf("%-9s %8s %8s %8s %8s%n", "", "w=1", "w=2", "w=3", "w=4");
    for (int c = 0; c < cols.length; c++) {
      StringBuilder sb = new StringBuilder(String.format("%-9s", names[c]));
      for (int w = 1; w <= 4; w++) {
        int y0 = 15 + (w - 1) * 62 - 6;
        int d = 0, ink = 0;
        for (int j = y0; j < y0 + 56; j++) for (int i = cols[c][0]; i < cols[c][1]; i++) {
          int p = x.getRGB(i, j) & 0xFFFFFF, q = y.getRGB(i, j) & 0xFFFFFF;
          if (p != 0xFFFFFF || q != 0xFFFFFF) ink++;
          int dr = Math.abs((p >> 16) - (q >> 16));
          if (dr > 96) d++;
        }
        sb.append(String.format(" %3d/%-4d", d, ink));
      }
      System.out.println(sb);
    }
    System.exit(0);
  }
}
