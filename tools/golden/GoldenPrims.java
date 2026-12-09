import java.awt.*;
import java.awt.geom.GeneralPath;
import java.awt.image.BufferedImage;
import java.io.File;
import javax.imageio.ImageIO;

/** Java2D primitive scene (no antialiasing, like the Logisim canvas): mirrored in Rust. */
public class GoldenPrims {
  public static void main(String[] a) throws Exception {
    BufferedImage img = new BufferedImage(440, 270, BufferedImage.TYPE_INT_RGB);
    Graphics2D g = (Graphics2D) img.getGraphics();
    g.setColor(Color.WHITE);
    g.fillRect(0, 0, 440, 270);
    g.setColor(Color.BLACK);
    for (int w = 1; w <= 4; w++) {
      int y0 = 15 + (w - 1) * 62;
      g.setStroke(new BasicStroke(w));
      g.drawLine(10, y0, 40, y0);
      g.drawLine(50, y0, 50, y0 + 20);
      g.drawLine(60, y0, 90, y0 + 25);
      g.drawRect(100, y0, 30, 20);
      g.drawOval(140, y0, 30, 20);
      g.fillOval(180, y0, 20, 20);
      g.drawArc(210, y0, 30, 30, -90, 180);
      g.drawPolyline(new int[]{250, 270, 290}, new int[]{y0, y0 + 20, y0}, 3);
      g.drawPolygon(new int[]{300, 320, 340}, new int[]{y0, y0 + 20, y0}, 3);
      GeneralPath p = new GeneralPath();
      p.moveTo(350, y0);
      p.quadTo(370, y0 + 30, 390, y0);
      g.draw(p);
      g.fillRect(400, y0, 20, 20);
    }
    ImageIO.write(img, "PNG", new File(a[0]));
    System.exit(0);
  }
}
