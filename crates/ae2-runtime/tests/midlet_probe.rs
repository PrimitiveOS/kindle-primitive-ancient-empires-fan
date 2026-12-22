use ae2_runtime::{Event, Frame, Key, Runtime, HEIGHT, WIDTH};
use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

const READY: [u8; 3] = [0x20, 0x40, 0x80];
const LEFT_RELEASED: [u8; 3] = [0x80, 0x30, 0x20];
const RIGHT_RELEASED: [u8; 3] = [0x50, 0x30, 0x80];
const CONFIRM_RELEASED: [u8; 3] = [0x20, 0x50, 0x20];
const COUNTER_BAR: [u8; 3] = [0xc0, 0xff, 0x80];
const STEP_TIMEOUT: Duration = Duration::from_secs(50);

struct Workspace(PathBuf);

impl Workspace {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("ae2-midlet-probe-{}", std::process::id()));
        fs::create_dir(&path).expect("create a fresh probe workspace");
        Self(path)
    }
}

impl Drop for Workspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn path_from_env(variable: &str) -> PathBuf {
    std::env::var_os(variable)
        .map(PathBuf::from)
        .unwrap_or_else(|| panic!("set {variable} to run the Java ME probe"))
}

fn pixel(frame: &Frame, x: u32, y: u32) -> [u8; 3] {
    assert!(x < WIDTH && y < HEIGHT);
    let offset = ((y * WIDTH + x) * 3) as usize;
    frame.rgb[offset..offset + 3].try_into().unwrap()
}

fn wait_for_screen(runtime: &Runtime, status: [u8; 3]) -> Frame {
    let deadline = Instant::now() + STEP_TIMEOUT;
    let mut latest = None;
    while Instant::now() < deadline {
        match runtime.try_event() {
            Some(Event::Fault(error)) => panic!("Java ME probe failed: {error}"),
            Some(Event::Closed) => panic!("Java ME probe closed before presenting a frame"),
            Some(Event::Frame(frame)) => {
                let current = pixel(&frame, 0, 0);
                if current == status {
                    return frame;
                }
                latest = Some(current);
            }
            Some(Event::Ready) | None => (),
        }
        runtime.request_frame().expect("request a probe frame");
        thread::sleep(Duration::from_millis(60));
    }
    panic!("expected probe status color {status:02x?}, saw {latest:02x?}");
}

fn close(runtime: Runtime) {
    runtime.tap(Key::Digit(0)).expect("send probe exit key");
    let deadline = Instant::now() + STEP_TIMEOUT;
    while Instant::now() < deadline {
        match runtime.try_event() {
            Some(Event::Closed) => return,
            Some(Event::Fault(error)) => panic!("Java ME probe exit failed: {error}"),
            _ => thread::sleep(Duration::from_millis(60)),
        }
    }
    panic!("the probe did not notify the runtime of a clean exit");
}

#[test]
#[ignore = "requires Java, the pinned FreeJ2ME frontend and the neutral probe MIDlet"]
fn java_me_probe_captures_keys_and_persists_records() {
    let java = path_from_env("AE2_TEST_JAVA");
    let emulator = path_from_env("AE2_TEST_FREEJ2ME");
    let midlet = path_from_env("AE2_TEST_PROBE_JAR");
    let workspace = Workspace::new();
    let start = || Runtime::start(&java, &emulator, &workspace.0, &midlet).expect("launch probe");

    let runtime = start();
    let initial = wait_for_screen(&runtime, READY);
    assert_ne!(pixel(&initial, 12, 115), COUNTER_BAR);
    println!("fresh MIDlet frame is 240 × 320 and RMS counter is empty");

    runtime.tap(Key::LeftSoft).expect("send left soft key");
    wait_for_screen(&runtime, LEFT_RELEASED);
    runtime.tap(Key::RightSoft).expect("send right soft key");
    wait_for_screen(&runtime, RIGHT_RELEASED);
    println!("both soft keys completed their distinct press and release callbacks");

    runtime.tap(Key::Confirm).expect("send confirm key");
    let after_confirm = wait_for_screen(&runtime, CONFIRM_RELEASED);
    assert_eq!(pixel(&after_confirm, 12, 115), COUNTER_BAR);
    assert_ne!(pixel(&after_confirm, 22, 115), COUNTER_BAR);
    close(runtime);

    let reopened = start();
    let restored = wait_for_screen(&reopened, READY);
    assert_eq!(pixel(&restored, 12, 115), COUNTER_BAR);
    assert_ne!(pixel(&restored, 22, 115), COUNTER_BAR);
    close(reopened);
    println!("confirm saved exactly one count, which survived a clean exit and relaunch");
}
