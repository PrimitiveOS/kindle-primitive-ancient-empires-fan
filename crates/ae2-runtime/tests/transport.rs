use ae2_runtime::{verify_reference_midlet, Event, Key, Runtime, HEIGHT, WIDTH};
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, Instant};

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);
const FIXTURE: &str = r#"#!/bin/sh
set -eu
test "$1" = '-Djava.awt.headless=true'
workspace=$(pwd -P)
test "$2" = "-Duser.home=$workspace"
test "$3" = "-Djava.io.tmpdir=$workspace"
test "$HOME" = "$workspace"
test "$TMPDIR" = "$workspace"
shift 3
test "$1" = '-Xmx64m'
test "$2" = '-jar'
test -f "$3"
test "$4 $5 $6 $7 $8 $9" = '240 320 0 0 30 0'
printf 'frontend diagnostics\n+READY\n'
while :; do
    set -- $(dd bs=1 count=5 2>/dev/null | od -An -tu1)
    test "$#" -eq 5 || exit 0
    value=$((($2 << 24) + ($3 << 16) + ($4 << 8) + $5))
    case "$1" in
        11) test "$(dd bs=1 count="$value" 2>/dev/null)" = './' ;;
        10)
            midlet=$(dd bs=1 count="$value" 2>/dev/null)
            test "$midlet" = 'game file.jar'
            test -f "$midlet"
            ;;
        0|1)
            printf '%s %s\n' "$1" "$value" >> input.log
            if test "$1 $value" = '1 119' && test -f quit-notice; then
                cat quit-notice
                exit 0
            fi
            ;;
        15)
            printf 'frame\n' >> input.log
            if test -f bad-frame; then
                printf '\376\000\357\001\100\000'
            else
                printf 'frame diagnostics\n\376\000\360\001\100\000'
                dd if=/dev/zero bs=768 count=300 2>/dev/null
            fi
            ;;
        *) exit 2 ;;
    esac
done
"#;

struct TestDirectory(PathBuf);

impl TestDirectory {
    fn new() -> Self {
        let id = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let directory =
            std::env::temp_dir().join(format!("ae2-runtime-test-{}-{id}", std::process::id()));
        fs::create_dir(&directory).unwrap();
        Self(directory)
    }

    fn fixture(&self, source: &str) -> (PathBuf, PathBuf, PathBuf, PathBuf) {
        let java = self.0.join("java with spaces");
        let emulator = self.0.join("emulator with spaces.jar");
        let workspace = self.0.join("workspace with spaces");
        let midlet = workspace.join("game file.jar");
        fs::create_dir(&workspace).unwrap();
        fs::write(&java, source).unwrap();
        fs::set_permissions(&java, fs::Permissions::from_mode(0o700)).unwrap();
        fs::write(&emulator, []).unwrap();
        fs::write(&midlet, []).unwrap();
        (java, emulator, workspace, midlet)
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn next_event(runtime: &Runtime) -> Event {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        if let Some(event) = runtime.try_event() {
            return event;
        }
        thread::sleep(Duration::from_millis(5));
    }
    panic!("emulator transport timed out");
}

fn load_fixture(directory: &TestDirectory) -> (Runtime, PathBuf) {
    let (java, emulator, workspace, midlet) = directory.fixture(FIXTURE);
    let runtime = Runtime::start(&java, &emulator, &workspace, &midlet).unwrap();
    assert_eq!(next_event(&runtime), Event::Ready);
    (runtime, workspace)
}

#[test]
fn round_trips_key_packets_and_coalesces_frames() {
    let directory = TestDirectory::new();
    let (runtime, workspace) = load_fixture(&directory);
    assert_eq!(
        runtime.tap(Key::Digit(10)).unwrap_err().kind(),
        io::ErrorKind::InvalidInput
    );
    runtime.tap(Key::RightSoft).unwrap();
    for _ in 0..30 {
        runtime.request_frame().unwrap();
    }
    let Event::Frame(frame) = next_event(&runtime) else {
        panic!("expected a complete frame");
    };
    assert_eq!(frame.rgb.len(), (WIDTH * HEIGHT * 3) as usize);
    assert!(frame.rgb.iter().all(|&byte| byte == 0));
    assert_eq!(
        fs::read_to_string(workspace.join("input.log")).unwrap(),
        "1 119\n0 119\nframe\n"
    );
    runtime.request_frame().unwrap();
    assert!(matches!(next_event(&runtime), Event::Frame(_)));
}

#[test]
fn rejects_invalid_frame_geometry_and_reports_a_terminal_fault() {
    let directory = TestDirectory::new();
    let (runtime, workspace) = load_fixture(&directory);
    fs::write(workspace.join("bad-frame"), []).unwrap();
    runtime.request_frame().unwrap();
    let Event::Fault(fault) = next_event(&runtime) else {
        panic!("expected a terminal fault");
    };
    assert!(fault.contains("unexpected FreeJ2ME frame 239 × 320"));
    assert!(runtime.try_event().is_none());
    assert_eq!(
        runtime.tap(Key::Up).unwrap_err().kind(),
        io::ErrorKind::BrokenPipe
    );
}

#[test]
fn distinguishes_an_explicit_quit_from_other_successful_exits() {
    for (notice, is_clean) in [
        ("MIDlet sent Destroyed Notification\n", true),
        ("Couldn't load jar...\n", false),
        ("Warning: MIDlet sent Destroyed Notification\n", false),
    ] {
        let directory = TestDirectory::new();
        let (runtime, workspace) = load_fixture(&directory);
        fs::write(workspace.join("quit-notice"), notice).unwrap();
        runtime.tap(Key::RightSoft).unwrap();
        let event = next_event(&runtime);
        if is_clean {
            assert_eq!(event, Event::Closed);
        } else {
            assert!(matches!(event, Event::Fault(_)), "{event:?}");
        }
    }
}

#[test]
fn holds_the_workspace_lock_until_the_blocked_runtime_is_dropped() {
    let directory = TestDirectory::new();
    let (java, emulator, workspace, midlet) = directory.fixture("#!/bin/sh\nexec sleep 300\n");
    let runtime = Runtime::start(&java, &emulator, &workspace, &midlet).unwrap();
    let error = Runtime::start(&java, &emulator, &workspace, &midlet)
        .err()
        .unwrap();
    assert_eq!(error.kind(), io::ErrorKind::WouldBlock);

    let start = Instant::now();
    drop(runtime);
    assert!(start.elapsed() < Duration::from_secs(2));
    let restarted = Runtime::start(&java, &emulator, &workspace, &midlet).unwrap();
    drop(restarted);
}

#[test]
fn rejects_mismatched_midlets_before_launch() {
    let directory = TestDirectory::new();
    let midlet = directory.0.join("game.jar");
    fs::write(&midlet, []).unwrap();
    assert_eq!(
        verify_reference_midlet(Path::new(&midlet))
            .unwrap_err()
            .kind(),
        io::ErrorKind::InvalidData
    );
    let file = fs::OpenOptions::new().write(true).open(&midlet).unwrap();
    file.set_len(271_319).unwrap();
    assert_eq!(
        verify_reference_midlet(&midlet).unwrap_err().kind(),
        io::ErrorKind::InvalidData
    );
}
