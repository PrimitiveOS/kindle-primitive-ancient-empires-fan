use std::error::Error;
use std::fs::File;
use std::io::{self, BufRead, BufWriter, Write};
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use ae2_runtime::{verify_reference_midlet, Event, Frame, Key, Runtime, HEIGHT, WIDTH};
use sha2::{Digest, Sha256};

fn next_event(runtime: &Runtime) -> io::Result<Event> {
    let deadline = Instant::now() + Duration::from_secs(50);
    while Instant::now() < deadline {
        match runtime.try_event() {
            Some(Event::Fault(error)) => return Err(io::Error::other(error)),
            Some(event) => return Ok(event),
            None => thread::sleep(Duration::from_millis(10)),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::TimedOut,
        "the emulator did not deliver an event",
    ))
}

fn key(name: &str) -> Result<Key, String> {
    let button = match name {
        "up" => Key::Up,
        "down" => Key::Down,
        "left" => Key::Left,
        "right" => Key::Right,
        "confirm" => Key::Confirm,
        "left-soft" => Key::LeftSoft,
        "right-soft" => Key::RightSoft,
        "*" => Key::Star,
        "#" => Key::Pound,
        _ => match name.as_bytes() {
            [digit @ b'0'..=b'9'] => Key::Digit(digit - b'0'),
            _ => return Err(format!("Unknown keypad key: {name}")),
        },
    };
    Ok(button)
}

fn frame(runtime: &Runtime) -> io::Result<Option<Frame>> {
    let event = match runtime.request_frame() {
        Ok(()) => next_event(runtime)?,
        Err(error) => runtime.try_event().ok_or(error)?,
    };
    match event {
        Event::Frame(frame) => Ok(Some(frame)),
        Event::Closed => Ok(None),
        Event::Fault(error) => Err(io::Error::other(error)),
        Event::Ready => Err(io::Error::other("expected a guest frame")),
    }
}

fn wait_for_game_input(runtime: &Runtime) -> io::Result<bool> {
    let deadline = Instant::now() + Duration::from_secs(35);
    while Instant::now() < deadline {
        let Some(current) = frame(runtime)? else {
            return Ok(false);
        };
        let (pixels, _) = current.rgb.as_chunks::<3>();
        // The reference release cannot safely handle input on its initial monochrome loading screen.
        if pixels
            .iter()
            .any(|[red, green, blue]| red != green || green != blue)
        {
            return Ok(true);
        }
        thread::sleep(Duration::from_millis(125));
    }
    Err(io::Error::new(
        io::ErrorKind::TimedOut,
        "the game stayed on its loading screen",
    ))
}

fn capture(frame: Frame, path: &str) -> io::Result<()> {
    let mut output = BufWriter::new(File::create(path)?);
    write!(output, "P6\n{WIDTH} {HEIGHT}\n255\n")?;
    output.write_all(&frame.rgb)?;
    output.flush()?;
    let digest: String = Sha256::digest(&frame.rgb)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    println!("{digest}  {path}");
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let paths = std::env::args_os()
        .skip(1)
        .map(PathBuf::from)
        .collect::<Vec<_>>();
    let [java, emulator, game, state] = paths.as_slice() else {
        return Err("Usage: ae2-reference JAVA EMULATOR_JAR GAME_JAR STATE_DIRECTORY".into());
    };
    verify_reference_midlet(game)?;
    let runtime = Runtime::start(java, emulator, state, game)?;
    if !matches!(next_event(&runtime)?, Event::Ready) {
        return Err("expected the emulator startup event".into());
    }
    println!("Ready. Commands: wait MILLISECONDS, tap KEY, capture PATH, quit.");
    let mut accepts_keys = false;
    for line in io::stdin().lock().lines() {
        let line = line?;
        let (verb, argument) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
        match verb {
            "" | "#" => continue,
            "wait" => thread::sleep(Duration::from_millis(argument.trim().parse()?)),
            "tap" => {
                if !accepts_keys {
                    if !wait_for_game_input(&runtime)? {
                        break;
                    }
                    accepts_keys = true;
                }
                runtime.tap(key(argument.trim())?)?;
                println!("Queued key {}", argument.trim());
            }
            "capture" => {
                let Some(current) = frame(&runtime)? else {
                    break;
                };
                capture(current, argument.trim())?;
            }
            "quit" => break,
            _ => return Err(format!("Unknown reference command: {verb}").into()),
        }
    }
    Ok(())
}
