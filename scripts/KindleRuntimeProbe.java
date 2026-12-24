import java.awt.Color;
import java.awt.Font;
import java.awt.FontMetrics;
import java.awt.Graphics2D;
import java.awt.GraphicsEnvironment;
import java.awt.image.BufferedImage;
import java.security.MessageDigest;
import java.util.Locale;

/** Tests headless Java 8 text rendering without loading FreeJ2ME or the game. */
public final class KindleRuntimeProbe {
    private static final int WIDTH = 240;
    private static final int HEIGHT = 320;
    private static final int TEXT_X = 16;
    private static final String SAMPLE = "Sample ABC xyz 0123456789";

    private KindleRuntimeProbe() {}

    public static void main(String[] args) throws Exception {
        System.out.printf(
            Locale.ROOT,
            "java=%s vendor=%s os=%s os_version=%s arch=%s locale=%s headless=%s%n",
            System.getProperty("java.version"),
            System.getProperty("java.vendor"),
            System.getProperty("os.name"),
            System.getProperty("os.version"),
            System.getProperty("os.arch"),
            Locale.getDefault().toLanguageTag(),
            GraphicsEnvironment.isHeadless()
        );
        if (!GraphicsEnvironment.isHeadless()) {
            throw new IllegalStateException("Run with -Djava.awt.headless=true");
        }

        BufferedImage image = new BufferedImage(WIDTH, HEIGHT, BufferedImage.TYPE_INT_ARGB);
        Graphics2D graphics = image.createGraphics();
        try {
            graphics.setColor(Color.WHITE);
            graphics.fillRect(0, 0, WIDTH, HEIGHT);
            graphics.setColor(Color.BLACK);
            drawLine(image, graphics, Font.SANS_SERIF, 40);
            drawLine(image, graphics, Font.MONOSPACED, 80);
        } finally {
            graphics.dispose();
        }

        MessageDigest sha256 = MessageDigest.getInstance("SHA-256");
        for (int pixel : image.getRGB(0, 0, WIDTH, HEIGHT, null, 0, WIDTH)) {
            sha256.update((byte) (pixel >>> 16));
            sha256.update((byte) (pixel >>> 8));
            sha256.update((byte) pixel);
        }
        StringBuilder fingerprint = new StringBuilder(64);
        for (byte value : sha256.digest()) {
            fingerprint.append(String.format(Locale.ROOT, "%02x", value & 0xff));
        }
        System.out.printf(Locale.ROOT, "raster=%dx%d rgb_sha256=%s%n", WIDTH, HEIGHT, fingerprint);
    }

    private static void drawLine(BufferedImage image, Graphics2D graphics, String name, int baseline) {
        Font font = new Font(name, Font.PLAIN, 14);
        graphics.setFont(font);
        FontMetrics metrics = graphics.getFontMetrics();
        int advance = metrics.stringWidth(SAMPLE);
        int ascent = metrics.getAscent();
        int descent = metrics.getDescent();
        if (font.canDisplayUpTo(SAMPLE) != -1 || advance <= 0 || TEXT_X + advance > WIDTH
                || ascent <= 0 || baseline - ascent < 0 || baseline + descent >= HEIGHT) {
            throw new IllegalStateException("Invalid text metrics or missing glyphs for " + name);
        }
        graphics.drawString(SAMPLE, TEXT_X, baseline);

        int inkPixels = 0;
        for (int y = baseline - ascent; y <= baseline + descent; y++) {
            for (int x = 0; x < WIDTH; x++) {
                if ((image.getRGB(x, y) & 0xffffff) != 0xffffff) {
                    inkPixels++;
                }
            }
        }
        if (inkPixels == 0) {
            throw new IllegalStateException("Blank text raster for " + name);
        }
        System.out.printf(
            Locale.ROOT,
            "logical=%s family=%s font=%s ps_name=%s advance=%d ascent=%d descent=%d ink_pixels=%d%n",
            name, font.getFamily(Locale.ROOT), font.getFontName(Locale.ROOT), font.getPSName(),
            advance, ascent, descent, inkPixels
        );
    }
}
