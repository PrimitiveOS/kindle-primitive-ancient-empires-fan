use ae2_runtime::{Key, HEIGHT, WIDTH};
use primitive_ui::{screen_rect, Rect};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Action {
    Key(Key),
    ToggleKeypad,
    Capture,
}

#[derive(Clone, Copy)]
pub(crate) struct Button {
    pub rect: Rect,
    pub label: &'static str,
    pub action: Action,
}

pub(crate) struct Layout {
    pub width: i32,
    pub guest: Rect,
    pub scale: usize,
    pub status: Rect,
    directions: [Button; 5],
    digits: [Button; 12],
    soft_keys: [Button; 2],
    toggle: Rect,
    capture: Button,
}

impl Layout {
    pub fn new(width: u32, height: u32) -> Self {
        let width = width as i32;
        let px = |size| screen_rect(width, 0, 0, size, 0).w;
        let margin = px(40);
        let gap = px(10);
        let key_height = px(100);
        let key_width = px(170);
        let key_step = key_height + gap;
        let guest_top = px(150);
        // Reserve room for the expanded keypad so its toggle does not move the guest image.
        let controls_height = 4 * key_height + 3 * gap + px(70);
        let guest_room = (height as i32 - guest_top - controls_height - px(32)).max(0);
        let scale = ((width - 2 * margin) / WIDTH as i32)
            .min(guest_room / HEIGHT as i32)
            .max(1);
        let guest_width = WIDTH as i32 * scale;
        let guest_height = HEIGHT as i32 * scale;
        let guest = Rect::new(
            (width - guest_width) / 2,
            guest_top,
            guest_width,
            guest_height,
        );
        let controls_top = guest.bottom() + px(26);
        let center_left = (width - (3 * key_width + 2 * gap)) / 2;
        let center_button = |column, row, label, key| Button {
            rect: Rect::new(
                center_left + column * (key_width + gap),
                controls_top + row * key_step,
                key_width,
                key_height,
            ),
            label,
            action: Action::Key(key),
        };
        let side_width = px(230).min(center_left - margin - gap);
        let left = Rect::new(margin, controls_top, side_width, key_height);
        let right = Rect::new(
            width - margin - side_width,
            controls_top,
            side_width,
            key_height,
        );
        let below = |rect: Rect| Rect::new(rect.x, rect.y + key_step, rect.w, rect.h);
        let numbers = [
            ("1", Key::Digit(1)),
            ("2", Key::Digit(2)),
            ("3", Key::Digit(3)),
            ("4", Key::Digit(4)),
            ("5", Key::Digit(5)),
            ("6", Key::Digit(6)),
            ("7", Key::Digit(7)),
            ("8", Key::Digit(8)),
            ("9", Key::Digit(9)),
            ("*", Key::Star),
            ("0", Key::Digit(0)),
            ("#", Key::Pound),
        ];
        Self {
            width,
            guest,
            scale: scale as usize,
            status: Rect::new(
                margin,
                controls_top + 3 * key_step + key_height + px(14),
                width - 2 * margin,
                px(46),
            ),
            directions: [
                center_button(1, 0, "Up", Key::Up),
                center_button(0, 1, "Left", Key::Left),
                center_button(1, 1, "OK", Key::Confirm),
                center_button(2, 1, "Right", Key::Right),
                center_button(1, 2, "Down", Key::Down),
            ],
            digits: std::array::from_fn(|index| {
                let (label, key) = numbers[index];
                center_button((index % 3) as i32, (index / 3) as i32, label, key)
            }),
            soft_keys: [
                Button {
                    rect: left,
                    label: "Left soft",
                    action: Action::Key(Key::LeftSoft),
                },
                Button {
                    rect: right,
                    label: "Right soft",
                    action: Action::Key(Key::RightSoft),
                },
            ],
            toggle: below(left),
            capture: Button {
                rect: below(right),
                label: "Capture",
                action: Action::Capture,
            },
        }
    }

    pub fn controls(&self, keypad: bool, capture: bool) -> impl Iterator<Item = Button> + '_ {
        let center: &[Button] = if keypad {
            &self.digits
        } else {
            &self.directions
        };
        center
            .iter()
            .copied()
            .chain(self.soft_keys)
            .chain([Button {
                rect: self.toggle,
                label: if keypad { "Directions" } else { "Keypad" },
                action: Action::ToggleKeypad,
            }])
            .chain(capture.then_some(self.capture))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guest_and_all_controls_fit_on_the_oasis() {
        let layout = Layout::new(1264, 1680);
        assert_eq!(layout.scale, 3);
        assert_eq!((layout.guest.w, layout.guest.h), (720, 960));
        for keypad in [false, true] {
            let buttons: Vec<_> = layout.controls(keypad, true).collect();
            for (index, button) in buttons.iter().enumerate() {
                let rect = button.rect;
                assert!(rect.w >= 100 && rect.h >= 100);
                assert!(rect.x >= 0 && rect.right() <= 1264);
                assert!(rect.y >= layout.guest.bottom() && rect.bottom() <= 1680);
                for other in &buttons[..index] {
                    let other = other.rect;
                    assert!(
                        rect.right() <= other.x
                            || other.right() <= rect.x
                            || rect.bottom() <= other.y
                            || other.bottom() <= rect.y
                    );
                }
            }
        }
        assert!(layout.status.bottom() <= 1680);
        for digit in 0..10 {
            assert!(layout
                .controls(true, false)
                .any(|b| b.action == Action::Key(Key::Digit(digit))));
        }
        for key in [Key::Star, Key::Pound, Key::LeftSoft, Key::RightSoft] {
            assert!(layout
                .controls(true, false)
                .any(|b| b.action == Action::Key(key)));
        }
        assert!(layout
            .controls(false, false)
            .all(|b| b.action != Action::Capture));
    }
}
