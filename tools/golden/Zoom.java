import java.awt.image.BufferedImage;
import java.io.File;
import javax.imageio.ImageIO;

/** Zoom a.png b.png out.png x y w h scale: side-by-side crops (a | b), nearest-neighbour. */
public class Zoom {
  public static void main(String[] a) throws Exception {
    BufferedImage x = ImageIO.read(new File(a[0])), y = ImageIO.read(new File(a[1]));
    int cx = Integer.parseInt(a[3]), cy = Integer.parseInt(a[4]), w = Integer.parseInt(a[5]), h = Integer.parseInt(a[6]), s = Integer.parseInt(a[7]);
    BufferedImage out = new BufferedImage(2 * w * s + 8, h * s, BufferedImage.TYPE_INT_RGB);
    for (int j = 0; j < h * s; j++) for (int i = 0; i < w * s; i++) {
      int sx = cx + i / s, sy = cy + j / s;
      out.setRGB(i, j, sx < x.getWidth() && sy < x.getHeight() ? x.getRGB(sx, sy) : 0xFF00FF);
      out.setRGB(w * s + 8 + i, j, sx < y.getWidth() && sy < y.getHeight() ? y.getRGB(sx, sy) : 0xFF00FF);
    }
    ImageIO.write(out, "PNG", new File(a[2]));
    System.exit(0);
  }
}
