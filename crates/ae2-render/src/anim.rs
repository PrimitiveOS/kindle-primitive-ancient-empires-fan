//! The originals' short slides: a moving unit glides to its square, and the
//! attack mark flies from the attacker to its target (CSS transitions of 0.2 s
//! with `ease-out`). On e-ink they are drawn as a few frames; a tap skips them.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// About how often a frame of a slide is drawn.
pub const FRAME: Duration = Duration::from_millis(70);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlideKind {
    /// A unit (by id) glides from `from` to where it now stands.
    Unit(u32),
    /// The attack mark flies from `from` to `to`.
    Mark,
}

#[derive(Clone, Copy, Debug)]
pub struct Slide {
    pub kind: SlideKind,
    pub from: (i32, i32),
    pub to: (i32, i32),
    start: Instant,
    duration: Duration,
}

impl Slide {
    fn end(&self) -> Instant {
        self.start + self.duration
    }
}

/// Slides play one after another, as the original chains its animations.
#[derive(Clone, Debug, Default)]
pub struct Slides {
    list: VecDeque<Slide>,
}

impl Slides {
    pub fn push(&mut self, kind: SlideKind, from: (i32, i32), to: (i32, i32), duration: Duration, now: Instant) {
        if from == to {
            return;
        }
        let start = self.list.back().map_or(now, |s| s.end().max(now));
        self.list.push_back(Slide { kind, from, to, start, duration });
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    pub fn clear(&mut self) {
        self.list.clear();
    }

    /// The slide on screen at `now` and how far it has gone (0 to 1, eased).
    pub fn current(&self, now: Instant) -> Option<(Slide, f32)> {
        let s = self.list.front()?;
        if now < s.start {
            return Some((*s, 0.0));
        }
        let t = ((now - s.start).as_secs_f32() / s.duration.as_secs_f32().max(0.001)).min(1.0);
        Some((*s, 1.0 - (1.0 - t) * (1.0 - t)))
    }

    /// Where a point of the slide is at `now`, in squares.
    pub fn position(slide: &Slide, eased: f32) -> (f32, f32) {
        let lerp = |a: i32, b: i32| a as f32 + (b - a) as f32 * eased;
        (lerp(slide.from.0, slide.to.0), lerp(slide.from.1, slide.to.1))
    }

    /// The next frame, while anything slides.
    pub fn deadline(&self, now: Instant) -> Option<Instant> {
        let s = self.list.front()?;
        Some((now + FRAME).min(s.end()).max(s.start.min(now + FRAME)))
    }

    /// Drop finished slides; true while there is something to redraw.
    pub fn tick(&mut self, now: Instant) -> bool {
        if self.list.is_empty() {
            return false;
        }
        while self.list.front().is_some_and(|s| now >= s.end()) {
            self.list.pop_front();
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slides_play_in_turn_and_end() {
        let now = Instant::now();
        let mut s = Slides::default();
        s.push(SlideKind::Unit(1), (0, 0), (3, 0), Duration::from_millis(200), now);
        s.push(SlideKind::Mark, (3, 0), (4, 0), Duration::from_millis(200), now);
        let (first, t) = s.current(now + Duration::from_millis(100)).expect("sliding");
        assert_eq!(first.kind, SlideKind::Unit(1));
        let (x, _) = Slides::position(&first, t);
        assert!(x > 1.5 && x < 3.0, "ease-out is past half way at half time: {x}");
        assert!(s.tick(now + Duration::from_millis(250)));
        assert_eq!(s.current(now + Duration::from_millis(250)).map(|c| c.0.kind), Some(SlideKind::Mark));
        s.tick(now + Duration::from_millis(500));
        assert!(s.is_empty());
        assert!(!s.tick(now + Duration::from_millis(600)));
    }
}
