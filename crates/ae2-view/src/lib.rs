//! PrimitiveOS host view for the screen and keypad supplied by the Java ME guest.

mod layout;

use std::io;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use ae2_runtime::{Event, Frame, Key, Runtime, HEIGHT, WIDTH};
use layout::{Action, Layout};
use primitive_app::{App, Change};
use primitive_ui::{back_button, header, Canvas, GrayImage, Input, Rect, BODY, CAPTION, TITLE};

const FRAME_INTERVAL: Duration = Duration::from_millis(180);
const RGB_LENGTH: usize = WIDTH as usize * HEIGHT as usize * 3;

pub struct View {
    layout: Layout,
    runtime: Option<Runtime>,
    ready: bool,
    input_ready: bool,
    next_tick: Instant,
    guest: Option<GuestImage>,
    failure: Option<String>,
    keypad: bool,
    capture_path: Option<PathBuf>,
    notice: Option<String>,
}

impl View {
    pub fn new(runtime: Runtime, width: u32, height: u32, capture_path: Option<PathBuf>) -> Self {
        let mut view = Self::empty(width, height);
        view.runtime = Some(runtime);
        view.capture_path = capture_path;
        view
    }

    pub fn unavailable(message: String, width: u32, height: u32) -> Self {
        let mut view = Self::empty(width, height);
        view.failure = Some(message);
        view
    }

    fn empty(width: u32, height: u32) -> Self {
        Self {
            layout: Layout::new(width, height),
            runtime: None,
            ready: false,
            input_ready: false,
            next_tick: Instant::now(),
            guest: None,
            failure: None,
            keypad: false,
            capture_path: None,
            notice: None,
        }
    }

    fn receive_frame(&mut self, frame: Frame) -> bool {
        if frame.rgb.len() != RGB_LENGTH {
            self.fail("The runtime returned an incomplete screen.".into());
            return true;
        }
        if self
            .guest
            .as_ref()
            .is_some_and(|guest| guest.rgb == frame.rgb)
        {
            return false;
        }

        // The original MIDlet's monochrome loader can accept a key before its menus exist.
        let controls_appeared = !self.input_ready
            && frame
                .rgb
                .as_chunks::<3>()
                .0
                .iter()
                .any(|&[red, green, blue]| red != green || green != blue);
        self.input_ready |= controls_appeared;
        let gray = to_gray(&frame.rgb);
        if let Some(guest) = &mut self.guest {
            if guest.gray == gray {
                // Keep the latest guest colors for capture even if the panel pixels are unchanged.
                guest.rgb = frame.rgb;
                return controls_appeared;
            }
        }
        let picture = scale_pixels(&gray, self.layout.scale);
        self.guest = Some(GuestImage {
            rgb: frame.rgb,
            gray,
            picture,
        });
        true
    }

    fn fail(&mut self, message: String) {
        self.runtime.take();
        self.failure = Some(message);
    }

    fn key(&mut self, key: Key) -> Change {
        let Some(runtime) = &self.runtime else {
            return Change::None;
        };
        match runtime.tap(key) {
            Ok(()) if self.notice.take().is_some() => Change::Partial,
            Ok(()) => Change::None,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                let message = "The game is busy. Tap the key again.";
                if self.notice.as_deref() == Some(message) {
                    return Change::None;
                }
                self.notice = Some(message.into());
                Change::Partial
            }
            Err(error) => {
                self.fail(format!("Could not send the key. {error}"));
                Change::Partial
            }
        }
    }

    fn capture(&mut self) -> Change {
        let (Some(path), Some(guest)) = (&self.capture_path, &self.guest) else {
            return Change::None;
        };
        let mut ppm = format!("P6\n{WIDTH} {HEIGHT}\n255\n").into_bytes();
        ppm.extend_from_slice(&guest.rgb);
        let message = match primitive_app::save(path, &ppm) {
            Ok(()) => "Guest frame saved.".into(),
            Err(error) => format!("Could not save the guest frame. {error}"),
        };
        if self.notice.as_deref() == Some(&message) {
            return Change::None;
        }
        self.notice = Some(message);
        Change::Partial
    }

    fn draw_controls(&self, canvas: &mut Canvas) {
        for button in self
            .layout
            .controls(self.keypad, self.capture_path.is_some())
        {
            canvas.button(button.rect, button.label, false, false);
        }
    }

    fn draw_message(&self, canvas: &mut Canvas, title: &str, message: &str) {
        let guest = self.layout.guest;
        let title_height = canvas.px(94);
        let top = guest.y + guest.h / 4;
        canvas.text(
            Rect::new(guest.x, top, guest.w, title_height),
            title,
            TITLE.center(),
        );
        canvas.text(
            Rect::new(
                guest.x,
                top + title_height,
                guest.w,
                guest.bottom() - top - title_height,
            ),
            message,
            BODY.center().lines(5),
        );
    }
}

impl App for View {
    fn draw(&self, canvas: &mut Canvas) {
        header(canvas, "Ancient Empires II", "Done");
        if let Some(message) = &self.failure {
            self.draw_message(canvas, "Game unavailable", message);
            return;
        }
        let Some(guest) = &self.guest else {
            self.draw_message(
                canvas,
                "Opening the game",
                "The Java ME runtime is starting.",
            );
            return;
        };
        canvas.picture(self.layout.guest, guest.picture.clone());
        if !self.input_ready {
            canvas.text(
                self.layout.status,
                "The controls will appear when the game starts.",
                CAPTION.center(),
            );
            return;
        }
        self.draw_controls(canvas);
        if let Some(notice) = &self.notice {
            canvas.text(self.layout.status, notice, CAPTION.center());
        }
    }

    fn input(&mut self, input: Input) -> Change {
        if input == Input::Wake {
            self.next_tick = Instant::now();
            return Change::None;
        }
        if matches!(input, Input::Tap(x, y) if back_button(self.layout.width).contains(x, y)) {
            return Change::Exit;
        }
        if !self.input_ready || self.failure.is_some() {
            return Change::None;
        }
        let action = match input {
            Input::PageBack => Some(Action::Key(Key::Left)),
            Input::PageForward => Some(Action::Key(Key::Right)),
            Input::Tap(x, y) => self
                .layout
                .controls(self.keypad, self.capture_path.is_some())
                .find(|button| button.rect.contains(x, y))
                .map(|button| button.action),
            _ => None,
        };
        match action {
            Some(Action::Key(key)) => self.key(key),
            Some(Action::ToggleKeypad) => {
                self.keypad = !self.keypad;
                Change::Partial
            }
            Some(Action::Capture) => self.capture(),
            None => Change::None,
        }
    }

    fn deadline(&self) -> Option<Instant> {
        self.runtime.as_ref().map(|_| self.next_tick)
    }

    fn tick(&mut self, now: Instant) -> Change {
        self.next_tick = now + FRAME_INTERVAL;
        let mut changed = false;
        while let Some(event) = self.runtime.as_ref().and_then(Runtime::try_event) {
            match event {
                Event::Ready => self.ready = true,
                Event::Frame(frame) => changed |= self.receive_frame(frame),
                Event::Closed => {
                    self.runtime.take();
                    return Change::Exit;
                }
                Event::Fault(message) => {
                    self.fail(message);
                    return Change::Partial;
                }
            }
        }
        if let Some(runtime) = self.runtime.as_ref().filter(|_| self.ready) {
            if let Err(error) = runtime.request_frame() {
                if error.kind() != io::ErrorKind::WouldBlock {
                    self.fail(format!("Could not read the game screen. {error}"));
                    return Change::Partial;
                }
            }
        }
        if changed {
            Change::Partial
        } else {
            Change::None
        }
    }
}

struct GuestImage {
    rgb: Vec<u8>,
    gray: Vec<u8>,
    picture: GrayImage,
}

fn to_gray(rgb: &[u8]) -> Vec<u8> {
    // Match PrimitiveOS picture luminance. The unchanged RGB frame remains available for parity tests.
    rgb.as_chunks::<3>()
        .0
        .iter()
        .map(|&[red, green, blue]| {
            ((299 * u32::from(red) + 587 * u32::from(green) + 114 * u32::from(blue)) / 1000) as u8
        })
        .collect()
}

fn scale_pixels(gray: &[u8], scale: usize) -> GrayImage {
    let width = WIDTH as usize * scale;
    let height = HEIGHT as usize * scale;
    let mut pixels = vec![0; width * height];
    for (source, destination) in gray
        .as_chunks::<{ WIDTH as usize }>()
        .0
        .iter()
        .zip(pixels.chunks_exact_mut(width * scale))
    {
        for (value, repetitions) in source.iter().zip(destination.chunks_exact_mut(scale)) {
            repetitions.fill(*value);
        }
        for row in 1..scale {
            destination.copy_within(..width, row * width);
        }
    }
    GrayImage {
        width: width as u32,
        height: height as u32,
        pixels,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grayscale_pixels_are_repeated_without_interpolation() {
        let mut rgb = vec![0; RGB_LENGTH];
        rgb[..6].copy_from_slice(&[0, 0, 255, 255, 255, 255]);
        let gray = to_gray(&rgb);
        assert_eq!(&gray[..3], &[29, 255, 0]);
        let image = scale_pixels(&gray, 3);
        assert_eq!((image.width, image.height), (720, 960));
        for row in 0..3 {
            let start = row * image.width as usize;
            assert_eq!(
                &image.pixels[start..start + 9],
                &[29, 29, 29, 255, 255, 255, 0, 0, 0]
            );
        }
        assert_eq!(image.pixels[3 * image.width as usize], 0);
    }

    #[test]
    fn repeated_guest_pixels_skip_redraw_without_losing_capture_colors() {
        let mut view = View::empty(1264, 1680);
        let mut black = vec![0; RGB_LENGTH];
        black[2] = 1;
        assert!(view.receive_frame(Frame { rgb: black.clone() }));
        assert!(!view.receive_frame(Frame { rgb: black.clone() }));
        let mut equally_dark = black;
        equally_dark[0] = 1;
        assert!(!view.receive_frame(Frame {
            rgb: equally_dark.clone()
        }));
        assert_eq!(view.guest.unwrap().rgb, equally_dark);
    }

    #[test]
    fn monochrome_startup_ignores_keys_until_the_first_chromatic_frame() {
        let mut view = View::empty(1264, 1680);
        let toggle = view
            .layout
            .controls(false, false)
            .find(|button| button.action == Action::ToggleKeypad)
            .unwrap()
            .rect;
        let tap = Input::Tap(
            (toggle.x + toggle.w / 2) as f32,
            (toggle.y + toggle.h / 2) as f32,
        );
        let rgb = vec![32; RGB_LENGTH];
        assert!(view.receive_frame(Frame { rgb: rgb.clone() }));
        assert_eq!(view.input(tap), Change::None);
        assert_eq!(view.input(Input::Tap(1110.0, 90.0)), Change::Exit);
        let mut color = rgb.clone();
        color[2] = 33;
        // The first color might round to the same gray as the prior screen.
        assert!(view.receive_frame(Frame { rgb: color }));
        assert_eq!(view.input(tap), Change::Partial);
        view.receive_frame(Frame { rgb });
        assert_eq!(view.input(tap), Change::Partial);
    }

    #[test]
    fn exit_is_available_when_runtime_is_missing() {
        let mut view = View::unavailable("No runtime found".into(), 1264, 1680);
        assert!(view.deadline().is_none());
        assert_eq!(view.input(Input::Tap(1110.0, 90.0)), Change::Exit);
        assert_eq!(view.input(Input::PageBack), Change::None);
    }

    #[test]
    #[ignore = "requires the Primitive Launcher fonts in AE2_TEST_FONTS"]
    fn press_feedback_is_visible_and_confined_to_each_control() {
        let fonts = PathBuf::from(std::env::var_os("AE2_TEST_FONTS").expect("font directory"));
        let mut canvas = Canvas::new(1264, 1680, &primitive_app::font_paths(&fonts)).unwrap();
        let mut view = View::empty(1264, 1680);
        view.receive_frame(Frame {
            rgb: {
                let mut pixels = vec![90; RGB_LENGTH];
                pixels[0] = 91;
                pixels
            },
        });
        view.capture_path = Some(PathBuf::from("unused.ppm"));
        for keypad in [false, true] {
            view.keypad = keypad;
            for dark in [false, true] {
                let plain = primitive_app::frame(&view, &mut canvas, dark);
                let targets = view
                    .layout
                    .controls(keypad, true)
                    .map(|button| button.rect)
                    .chain([back_button(view.layout.width)]);
                for rect in targets {
                    assert!(
                        canvas.press_at((rect.x + rect.w / 2) as f32, (rect.y + rect.h / 2) as f32)
                    );
                    let pressed = primitive_app::frame(&view, &mut canvas, dark);
                    assert_ne!(plain, pressed);
                    let interior = ((rect.y + 20) * 1264 + rect.x + 20) as usize;
                    assert_eq!(plain[interior], 255 - pressed[interior]);
                    assert!(plain.iter().zip(&pressed).enumerate().all(
                        |(index, (normal, pressed))| {
                            normal == pressed
                                || rect.contains((index % 1264) as f32, (index / 1264) as f32)
                        }
                    ));
                    canvas.clear_press();
                }
            }
        }
    }
}
