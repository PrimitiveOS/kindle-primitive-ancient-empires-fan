import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;
import javax.microedition.lcdui.Canvas;
import javax.microedition.lcdui.Display;
import javax.microedition.lcdui.Graphics;
import javax.microedition.midlet.MIDlet;
import javax.microedition.midlet.MIDletStateChangeException;
import javax.microedition.rms.RecordStore;
import javax.microedition.rms.RecordStoreException;

public final class RuntimeProbe extends MIDlet {
    private static final int RECORD_ID = 1;
    private RecordStore records;
    private ProbeCanvas canvas;
    private int count;

    protected void startApp() throws MIDletStateChangeException {
        if (canvas == null) {
            try {
                records = RecordStore.openRecordStore("counter", true);
                if (records.getNumRecords() == 0) {
                    byte[] initial = new byte[4];
                    records.addRecord(initial, 0, initial.length);
                }
                byte[] saved = records.getRecord(RECORD_ID);
                count = new DataInputStream(new ByteArrayInputStream(saved)).readInt();
            } catch (IOException | RecordStoreException error) {
                throw new MIDletStateChangeException(error.toString());
            }
            canvas = new ProbeCanvas();
        }
        Display.getDisplay(this).setCurrent(canvas);
    }

    protected void pauseApp() {}

    protected void destroyApp(boolean unconditional) throws MIDletStateChangeException {
        try {
            records.closeRecordStore();
        } catch (Exception error) {
            throw new MIDletStateChangeException(error.toString());
        }
    }

    private void increment() throws IOException, RecordStoreException {
        ByteArrayOutputStream bytes = new ByteArrayOutputStream(4);
        new DataOutputStream(bytes).writeInt(count + 1);
        byte[] next = bytes.toByteArray();
        records.setRecord(RECORD_ID, next, 0, next.length);
        count++;
    }

    private final class ProbeCanvas extends Canvas {
        private static final int LEFT_SOFT = -6;
        private static final int RIGHT_SOFT = -7;
        private static final int NO_KEY = Integer.MIN_VALUE;
        private int pressed = NO_KEY;
        private int background = 0x204080;
        private String status = "Ready";

        protected void paint(Graphics graphics) {
            graphics.setColor(background);
            graphics.fillRect(0, 0, getWidth(), getHeight());
            graphics.setColor(0xffffff);
            int anchor = Graphics.TOP | Graphics.LEFT;
            graphics.drawString("Java ME runtime probe", 12, 18, anchor);
            graphics.drawString(status, 12, 50, anchor);
            graphics.drawString("Saved count " + count, 12, 88, anchor);
            graphics.drawString("Confirm adds one. 0 exits.", 12, 145, anchor);
            graphics.setColor(0xc0ff80);
            graphics.fillRect(12, 115, Math.min(count, 20) * 10, 8);
        }

        public void keyPressed(int keyCode) {
            pressed = keyCode;
            show(0x704000, "Pressed " + keyLabel(keyCode));
        }

        public void keyReleased(int keyCode) {
            boolean paired = pressed == keyCode;
            pressed = NO_KEY;
            if (!paired) {
                show(0x802020, "Unpaired key release");
                return;
            }
            try {
                if (keyCode == KEY_NUM0) {
                    RuntimeProbe.this.destroyApp(true);
                    RuntimeProbe.this.notifyDestroyed();
                } else if (keyCode == LEFT_SOFT) {
                    show(0x803020, "Left soft released");
                } else if (keyCode == RIGHT_SOFT) {
                    show(0x503080, "Right soft released");
                } else if (getGameAction(keyCode) == FIRE) {
                    increment();
                    show(0x205020, "Confirm released");
                } else {
                    show(0x304050, "Released " + keyLabel(keyCode));
                }
            } catch (IOException | RecordStoreException | MIDletStateChangeException error) {
                show(0x802020, "Storage error");
            }
        }

        private String keyLabel(int keyCode) {
            if (keyCode == LEFT_SOFT) {
                return "left soft";
            }
            if (keyCode == RIGHT_SOFT) {
                return "right soft";
            }
            return getKeyName(keyCode);
        }

        private void show(int color, String message) {
            background = color;
            status = message;
            repaint();
        }
    }
}
