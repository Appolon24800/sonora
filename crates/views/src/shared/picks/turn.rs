use std::ops::Range;
use std::time::Instant;

use gpui::{
    App, Context, Pixels, ScrollEvent, ScrollHandle, ScrollSource, TouchPhase, Window, point, px,
};
use ui::{FLICK, Springs, Sprung, Trail};

/// How close, in pixels, the deck has to be to a page to rest on it.
const REST: f32 = 0.5;

/// The page a deck shows under a finger. The deck follows the finger, and once it lifts settles on
/// a whole page, one further at most for a flick. The fling the platform sends after that moves
/// nothing.
#[derive(Default)]
pub(super) struct Turn {
    /// The page the deck rests on or settles towards.
    page: usize,
    drag: Option<Drag>,
    /// The way to `page` after a drag, in the scroll's own offset.
    settle: Option<Sprung>,
    /// Whether a wheel or a touchpad moved the deck last, which leaves it where they put it.
    loose: bool,
}

/// A finger on the deck.
struct Drag {
    moved: f32,
    trail: Trail,
}

impl Turn {
    /// Puts the deck where it belongs while no finger holds it, a step nearer to its page when it
    /// is on its way there. `pitch` is how far apart its `pages` start. Answers which page the
    /// deck stands at, in between two of them while it moves.
    pub(super) fn place(
        &mut self,
        scroll: &ScrollHandle,
        pitch: Pixels,
        pages: usize,
        window: &Window,
        cx: &App,
    ) -> f32 {
        self.page = self.page.min(pages.saturating_sub(1));
        if self.drag.is_none() && !self.loose {
            let rest = -f32::from(pitch) * self.page as f32;
            let at = match self.settle.as_mut() {
                Some(settle) => settle.follow(rest, Springs::SWAP_IN, REST, window, cx),
                None => rest,
            };
            if at == rest {
                self.settle = None;
            }
            scroll.set_offset(point(px(at), scroll.offset().y));
        }
        standing(scroll, pitch, pages)
    }

    /// Follows a scroll the deck's scroller has already moved by.
    pub(super) fn scrolled(
        &mut self,
        event: &ScrollEvent,
        scroll: &ScrollHandle,
        pitch: Pixels,
        pages: usize,
        cx: &mut Context<Self>,
    ) {
        let delta = event.delta.pixel_delta(px(1.), Default::default());
        if event.source == ScrollSource::Pointer {
            if delta.x != Pixels::ZERO {
                self.loose = true;
                self.settle = None;
            }
            return;
        }
        let now = Instant::now();
        if event.touch_phase == TouchPhase::Started {
            if self.loose {
                self.page = standing(scroll, pitch, pages).round() as usize;
                self.loose = false;
            }
            self.settle = None;
            self.drag = Some(Drag {
                moved: 0.,
                trail: Trail::default(),
            });
        }
        let Some(drag) = self.drag.as_mut() else {
            // The finger has let go, so this is its fling.
            let at = match &self.settle {
                Some(settle) => settle.position(),
                None => -f32::from(pitch) * self.page as f32,
            };
            scroll.set_offset(point(px(at), scroll.offset().y));
            return;
        };

        // A finger that stops the deck on its way may go on to scroll the page instead, and the
        // deck can move out from under it before it lifts.
        let lifted = matches!(event.touch_phase, TouchPhase::Ended | TouchPhase::Cancelled)
            || delta.y != Pixels::ZERO;
        if !lifted {
            drag.moved += f32::from(delta.x);
            drag.trail.push(now, drag.moved);
            return;
        }

        let speed = match event.touch_phase {
            TouchPhase::Ended => drag.trail.speed(now),
            _ => 0.,
        };
        self.drag = None;
        self.page = landing(self.page, standing(scroll, pitch, pages), speed, pages);
        let mut settle = Sprung::at(f32::from(scroll.offset().x));
        let rest = -f32::from(pitch) * self.page as f32;
        settle.fling(speed, rest, Springs::SWAP_IN);
        self.settle = Some(settle);
        cx.notify();
    }
}

/// The pages worth building while the deck stands at `at`: those in view and one on either side,
/// whose covers load before it comes in. The others stand empty, since a deck lists far more rows
/// than a phone shows and a row out of sight to the side cannot replay as the page scrolls.
pub(super) fn near(at: f32, pages: usize) -> Range<usize> {
    let first = at.floor() as usize;
    let last = at.ceil() as usize;
    first.saturating_sub(1)..(last + 2).min(pages)
}

/// Which page the scroll stands at, held between the first and the last.
fn standing(scroll: &ScrollHandle, pitch: Pixels, pages: usize) -> f32 {
    let last = pages.saturating_sub(1) as f32;
    (-scroll.offset().x / pitch).clamp(0., last)
}

/// The page a finger leaves the deck on when it lifts at `at` with `speed`, having set out from
/// `from`. A flick turns one page its way, or takes back a page the drag had begun to turn.
/// Without one the nearest page wins.
fn landing(from: usize, at: f32, speed: f32, pages: usize) -> usize {
    let start = from as f32;
    let page = match speed {
        speed if speed <= -FLICK && at >= start => from + 1,
        speed if speed >= FLICK && at <= start => from.saturating_sub(1),
        speed if speed.abs() >= FLICK => from,
        _ => at.round() as usize,
    };
    page.min(pages.saturating_sub(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_drag_settles_on_the_nearest_page() {
        assert_eq!(landing(1, 1.4, 0., 4), 1);
        assert_eq!(landing(1, 1.6, 0., 4), 2);
        assert_eq!(landing(1, 0.4, 0., 4), 0);
    }

    #[test]
    fn a_flick_turns_one_page_and_stops_at_the_ends() {
        assert_eq!(landing(1, 1.1, -FLICK, 4), 2);
        assert_eq!(landing(1, 1.1, -FLICK * 40., 4), 2, "however fast");
        assert_eq!(landing(1, 0.9, FLICK, 4), 0);
        assert_eq!(landing(3, 3., -FLICK, 4), 3);
        assert_eq!(landing(0, 0., FLICK, 4), 0);
    }

    #[test]
    fn a_flick_back_undoes_the_drag_before_it() {
        assert_eq!(landing(1, 1.7, FLICK, 4), 1);
        assert_eq!(landing(1, 0.3, -FLICK, 4), 1);
    }

    #[test]
    fn a_deck_builds_the_pages_near_the_view() {
        assert_eq!(near(0., 6), 0..2);
        assert_eq!(near(0.5, 6), 0..3);
        assert_eq!(near(3., 6), 2..5);
        assert_eq!(near(5., 6), 4..6);
    }
}
