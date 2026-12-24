//! Process transport for the FreeJ2ME Libretro Java frontend.

use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufReader, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub const WIDTH: u32 = 240;
pub const HEIGHT: u32 = 320;

const REFERENCE_LENGTH: u64 = 271_319;
const REFERENCE_DIGEST: [u8; 32] = [
    0x98, 0xf6, 0xaf, 0x1d, 0xd2, 0x66, 0xde, 0xc0, 0x81, 0xfe, 0x74, 0x4f, 0x0f, 0x42, 0x98, 0xe0,
    0x12, 0x5e, 0x7f, 0xf3, 0xbe, 0xb5, 0xb0, 0x97, 0x0f, 0xf0, 0x9f, 0x48, 0x35, 0x0b, 0xa7, 0xf4,
];
const CONTROL_LIMIT: usize = 8;
const FRAME_BYTES: usize = (WIDTH * HEIGHT * 3) as usize;
const MAX_FRONTEND_LOG_BYTES: usize = 64 * 1024;
const START_TIMEOUT: Duration = Duration::from_secs(45);
const FIRST_FRAME_TIMEOUT: Duration = Duration::from_secs(20);
const FRAME_TIMEOUT: Duration = Duration::from_secs(5);
const INPUT_TIMEOUT: Duration = Duration::from_secs(2);
const EXIT_TIMEOUT: Duration = Duration::from_millis(500);
const CHECK_INTERVAL: Duration = Duration::from_millis(50);
const TAP_DURATION: Duration = Duration::from_millis(45);
const DESTROYED_NOTICE: &[u8] = b"MIDlet sent Destroyed Notification";

#[derive(Debug, PartialEq, Eq)]
pub struct Frame {
    /// Full 240 × 320 frame in row-major RGB888.
    pub rgb: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    LeftSoft,
    RightSoft,
    Digit(u8),
    Star,
    Pound,
}

impl Key {
    fn code(self) -> io::Result<u32> {
        Ok(match self {
            Self::Up => 273,
            Self::Down => 274,
            Self::Left => 276,
            Self::Right => 275,
            Self::Confirm => 13,
            Self::LeftSoft => u32::from(b'q'),
            Self::RightSoft => u32::from(b'w'),
            Self::Digit(value @ 0..=9) => u32::from(b'0' + value),
            Self::Digit(_) => {
                return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid digit"))
            }
            Self::Star => u32::from(b'*'),
            Self::Pound => u32::from(b'#'),
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    /// The frontend announced readiness and the transport sent the save and MIDlet paths.
    /// The first Frame confirms the MIDlet can produce a frame.
    Ready,
    Frame(Frame),
    /// The MIDlet explicitly requested exit and the Java process exited successfully.
    Closed,
    Fault(String),
}

enum Control {
    Tap(u32),
    Frame,
}

pub struct Runtime {
    controls: SyncSender<Control>,
    events: Receiver<Event>,
    frame_pending: AtomicBool,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

/// Check the exact original English 240 × 320 MIDlet distributed as AE2-en.jar.
pub fn verify_reference_midlet(path: &Path) -> io::Result<()> {
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() || metadata.len() != REFERENCE_LENGTH {
        return Err(invalid_midlet());
    }

    let mut reader = File::open(path)?.take(REFERENCE_LENGTH + 1);
    let mut hasher = Sha256::new();
    let mut total = 0;
    let mut buffer = [0; 8192];
    loop {
        let len = reader.read(&mut buffer)?;
        if len == 0 {
            break;
        }
        total += len as u64;
        hasher.update(&buffer[..len]);
    }
    if total != REFERENCE_LENGTH || hasher.finalize()[..] != REFERENCE_DIGEST {
        return Err(invalid_midlet());
    }
    Ok(())
}

fn invalid_midlet() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "expected the original English 240 × 320 Ancient Empires II 1.0.2 JAR (AE2-en.jar)",
    )
}

impl Runtime {
    /// Launch the emulator in an exclusive working directory for its configuration and saves.
    /// Resolve the supplied MIDlet independently of edition verification so that the same
    /// transport can also be exercised with test MIDlets.
    pub fn start(
        java: &Path,
        emulator: &Path,
        workspace: &Path,
        midlet: &Path,
    ) -> io::Result<Self> {
        let java = if java.is_absolute() || java.components().count() > 1 {
            java.canonicalize()?
        } else {
            java.to_path_buf()
        };
        let emulator = regular_file(emulator)?;
        let midlet = regular_file(midlet)?;
        fs::create_dir_all(workspace)?;
        let workspace = workspace.canonicalize()?;
        let midlet_path = frontend_path(&workspace, &midlet)?;
        let lock = lock_workspace(&workspace)?;
        let mut java_home = OsString::from("-Duser.home=");
        java_home.push(&workspace);
        let mut java_temp = OsString::from("-Djava.io.tmpdir=");
        java_temp.push(&workspace);

        let child = Command::new(java)
            .arg("-Djava.awt.headless=true")
            .arg(java_home)
            .arg(java_temp)
            .arg("-Xmx64m")
            .arg("-jar")
            .arg(emulator)
            .args(["240", "320", "0", "0", "30", "0"])
            .env("HOME", &workspace)
            .env("TMPDIR", &workspace)
            .current_dir(workspace)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()?;
        let mut child = ChildProcess(child);
        let stdin = child.0.stdin.take().expect("configured child stdin");
        let stdout = child.0.stdout.take().expect("configured child stdout");
        nonblocking(stdin.as_raw_fd())?;
        nonblocking(stdout.as_raw_fd())?;

        let (controls_tx, controls_rx) = mpsc::sync_channel(CONTROL_LIMIT);
        let (events_tx, events_rx) = mpsc::sync_channel(3);
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);
        let worker = thread::Builder::new()
            .name("freej2me-transport".into())
            .spawn(move || {
                let mut pipes = Pipes {
                    stdin,
                    stdout: BufReader::new(stdout),
                    stop: &worker_stop,
                    log_cursor: 0,
                    destroyed_notice: false,
                };
                let result = run_session(
                    &mut child.0,
                    &mut pipes,
                    &controls_rx,
                    &events_tx,
                    &midlet_path,
                );
                let terminal_event = result.err().map(|error| {
                    if matches!(
                        error.kind(),
                        io::ErrorKind::BrokenPipe | io::ErrorKind::UnexpectedEof
                    ) && pipes.clean_midlet_exit(&mut child.0)
                    {
                        Event::Closed
                    } else {
                        Event::Fault(error.to_string())
                    }
                });
                drop(pipes);
                drop(child);
                drop(lock);
                if let Some(event) = terminal_event {
                    if !worker_stop.load(Ordering::Relaxed) {
                        let _ = events_tx.try_send(event);
                    }
                }
            })?;

        Ok(Self {
            controls: controls_tx,
            events: events_rx,
            frame_pending: AtomicBool::new(false),
            stop,
            worker: Some(worker),
        })
    }

    /// Queue a complete key press and release.
    pub fn tap(&self, key: Key) -> io::Result<()> {
        self.enqueue(Control::Tap(key.code()?))
    }

    /// Queue a frame if one is not already pending. Repeated requests coalesce
    /// until the prior Frame or terminal event is consumed.
    pub fn request_frame(&self) -> io::Result<()> {
        if self.frame_pending.swap(true, Ordering::AcqRel) {
            return Ok(());
        }
        let result = self.enqueue(Control::Frame);
        if result.is_err() {
            self.frame_pending.store(false, Ordering::Release);
        }
        result
    }

    /// Return the next event without blocking.
    pub fn try_event(&self) -> Option<Event> {
        let event = self.events.try_recv().ok()?;
        if matches!(event, Event::Frame(_) | Event::Closed | Event::Fault(_)) {
            self.frame_pending.store(false, Ordering::Release);
        }
        Some(event)
    }

    fn enqueue(&self, control: Control) -> io::Result<()> {
        self.controls
            .try_send(control)
            .map_err(|error| match error {
                TrySendError::Full(_) => {
                    io::Error::new(io::ErrorKind::WouldBlock, "emulator input queue is full")
                }
                TrySendError::Disconnected(_) => {
                    io::Error::new(io::ErrorKind::BrokenPipe, "emulator stopped")
                }
            })
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

struct ChildProcess(Child);

impl Drop for ChildProcess {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn regular_file(path: &Path) -> io::Result<PathBuf> {
    let path = path.canonicalize()?;
    if !path.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("not a file: {}", path.display()),
        ));
    }
    Ok(path)
}

fn frontend_path(workspace: &Path, midlet: &Path) -> io::Result<Vec<u8>> {
    let relative = midlet.strip_prefix(workspace).unwrap_or(midlet);
    // The frontend consumes each path byte as one Java character.
    relative
        .to_str()
        .and_then(|path| path.chars().map(|c| u8::try_from(u32::from(c)).ok()).collect())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "FreeJ2ME cannot read this MIDlet path. Use an ASCII filename within the working directory.",
            )
        })
}

fn lock_workspace(workspace: &Path) -> io::Result<File> {
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(workspace.join(".freej2me.lock"))?;
    // SAFETY: The open File owns this descriptor and retains the advisory lock until dropped.
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == -1 {
        let error = io::Error::last_os_error();
        if error.kind() == io::ErrorKind::WouldBlock {
            return Err(io::Error::new(
                error.kind(),
                "the emulator workspace is already in use",
            ));
        }
        return Err(error);
    }
    Ok(file)
}

fn nonblocking(fd: RawFd) -> io::Result<()> {
    // SAFETY: Both fcntl calls use a live pipe descriptor and the matching argument type.
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if flags == -1 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } == -1 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

struct Pipes<'a> {
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    stop: &'a AtomicBool,
    log_cursor: usize,
    destroyed_notice: bool,
}

impl Pipes<'_> {
    fn write_all(&mut self, mut bytes: &[u8], budget: &mut Duration) -> io::Result<()> {
        let fd = self.stdin.as_raw_fd();
        while !bytes.is_empty() {
            let count = pipe_io(fd, libc::POLLOUT, budget, self.stop, || {
                self.stdin.write(bytes)
            })?;
            if count == 0 {
                return Err(io::ErrorKind::WriteZero.into());
            }
            bytes = &bytes[count..];
        }
        Ok(())
    }

    fn read_exact(&mut self, mut bytes: &mut [u8], budget: &mut Duration) -> io::Result<()> {
        let fd = self.stdout.get_ref().as_raw_fd();
        while !bytes.is_empty() {
            let count = pipe_io(fd, libc::POLLIN, budget, self.stop, || {
                self.stdout.read(bytes)
            })?;
            if count == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "FreeJ2ME closed its output",
                ));
            }
            bytes = &mut bytes[count..];
        }
        Ok(())
    }

    fn find_marker(&mut self, marker: &[u8], budget: &mut Duration) -> io::Result<()> {
        let mut matched = 0;
        for _ in 0..MAX_FRONTEND_LOG_BYTES {
            let mut byte = [0];
            self.read_exact(&mut byte, budget)?;
            if byte[0] == marker[matched] {
                matched += 1;
                if matched == marker.len() {
                    self.log_cursor = 0;
                    return Ok(());
                }
            } else {
                matched = usize::from(byte[0] == marker[0]);
            }
            self.observe_log_byte(byte[0]);
        }
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "FreeJ2ME did not send a protocol marker",
        ))
    }

    fn observe_log_byte(&mut self, byte: u8) {
        if byte == b'\n' {
            self.destroyed_notice |= self.log_cursor == DESTROYED_NOTICE.len();
            self.log_cursor = 0;
        } else if DESTROYED_NOTICE.get(self.log_cursor) == Some(&byte) {
            self.log_cursor += 1;
        } else {
            self.log_cursor = usize::MAX;
        }
    }

    fn clean_midlet_exit(&mut self, child: &mut Child) -> bool {
        let mut budget = EXIT_TIMEOUT;
        for _ in 0..MAX_FRONTEND_LOG_BYTES {
            if self.destroyed_notice {
                break;
            }
            let mut byte = [0];
            if self.read_exact(&mut byte, &mut budget).is_err() {
                break;
            }
            self.observe_log_byte(byte[0]);
        }
        if !self.destroyed_notice {
            return false;
        }
        while !self.stop.load(Ordering::Relaxed) {
            match child.try_wait() {
                Ok(Some(status)) => return status.success(),
                Ok(None) if !budget.is_zero() => {
                    let interval = budget.min(Duration::from_millis(5));
                    let begin = Instant::now();
                    thread::sleep(interval);
                    budget = budget.saturating_sub(begin.elapsed().min(interval));
                }
                _ => break,
            }
        }
        false
    }

    fn path_packet(&mut self, opcode: u8, path: &[u8], budget: &mut Duration) -> io::Result<()> {
        let length = u32::try_from(path.len()).map_err(|_| io::ErrorKind::InvalidInput)?;
        self.write_all(&packet(opcode, length), budget)?;
        self.write_all(path, budget)
    }

    fn read_frame(&mut self, budget: &mut Duration) -> io::Result<Frame> {
        self.find_marker(&[0xfe], budget)?;
        let mut header = [0; 5];
        self.read_exact(&mut header, budget)?;
        let width = u32::from(u16::from_be_bytes([header[0], header[1]]));
        let height = u32::from(u16::from_be_bytes([header[2], header[3]]));
        if (width, height, header[4]) != (WIDTH, HEIGHT, 0) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "unexpected FreeJ2ME frame {width} × {height}, rotation {}",
                    header[4]
                ),
            ));
        }
        let mut rgb = vec![0; FRAME_BYTES];
        self.read_exact(&mut rgb, budget)?;
        Ok(Frame { rgb })
    }
}

fn pipe_io(
    fd: RawFd,
    events: libc::c_short,
    budget: &mut Duration,
    stop: &AtomicBool,
    mut operation: impl FnMut() -> io::Result<usize>,
) -> io::Result<usize> {
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "emulator stopped",
            ));
        }
        match operation() {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                if budget.is_zero() {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "FreeJ2ME pipe timed out",
                    ));
                }
                let mut descriptor = libc::pollfd {
                    fd,
                    events,
                    revents: 0,
                };
                let interval = (*budget).min(CHECK_INTERVAL);
                let wait = interval.as_millis().max(1) as libc::c_int;
                let begin = Instant::now();
                // Launcher may stop the entire app group during this poll. Charge only
                // the requested wait slice if the process resumes well after it ended.
                // SAFETY: poll sees one initialized descriptor for the duration of this call.
                let result = unsafe { libc::poll(&mut descriptor, 1, wait) };
                let error = (result == -1).then(io::Error::last_os_error);
                *budget = budget.saturating_sub(begin.elapsed().min(interval));
                if let Some(error) = error {
                    if error.kind() != io::ErrorKind::Interrupted {
                        return Err(error);
                    }
                }
            }
            result => return result,
        }
    }
}

fn packet(opcode: u8, value: u32) -> [u8; 5] {
    let [a, b, c, d] = value.to_be_bytes();
    [opcode, a, b, c, d]
}

fn run_session(
    child: &mut Child,
    pipes: &mut Pipes<'_>,
    controls: &Receiver<Control>,
    events: &SyncSender<Event>,
    midlet_path: &[u8],
) -> io::Result<()> {
    let mut budget = START_TIMEOUT;
    pipes.find_marker(b"+READY\n", &mut budget)?;
    pipes.path_packet(0x0b, b"./", &mut budget)?;
    pipes.path_packet(0x0a, midlet_path, &mut budget)?;
    publish(events, Event::Ready)?;

    let mut first_frame = true;
    while !pipes.stop.load(Ordering::Relaxed) {
        match controls.recv_timeout(CHECK_INTERVAL) {
            Ok(Control::Tap(key)) => {
                let mut budget = INPUT_TIMEOUT;
                pipes.write_all(&packet(1, key), &mut budget)?;
                thread::sleep(TAP_DURATION);
                pipes.write_all(&packet(0, key), &mut budget)?;
            }
            Ok(Control::Frame) => {
                let mut budget = if first_frame {
                    FIRST_FRAME_TIMEOUT
                } else {
                    FRAME_TIMEOUT
                };
                pipes.write_all(&packet(0x0f, 0), &mut budget)?;
                let frame = pipes.read_frame(&mut budget)?;
                publish(events, Event::Frame(frame))?;
                first_frame = false;
            }
            Err(RecvTimeoutError::Timeout) => {
                if let Some(status) = child.try_wait()? {
                    return Err(io::Error::new(
                        io::ErrorKind::BrokenPipe,
                        format!("FreeJ2ME exited with {status}"),
                    ));
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    Ok(())
}

fn publish(events: &SyncSender<Event>, event: Event) -> io::Result<()> {
    events
        .try_send(event)
        .map_err(|_| io::Error::new(io::ErrorKind::BrokenPipe, "emulator event delivery stopped"))
}
