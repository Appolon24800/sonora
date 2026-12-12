use std::time::Instant;

use gpui::prelude::*;
use gpui::{
    App, Context, GestureTuning, HitboxBehavior, Pixels, Point, TouchDragEvent, TouchPhase, Window,
    canvas, px,
};
use input::ToggleFullscreen;
use ui::{FLICK, Springs, Sprung, Trail};

use super::{Chrome, FullscreenView, SPRING_REST, open_album};

/// How much of the screen a slow pull must cross before releasing closes the player.
const REACH: f32 = 0.12;
/// A flick must travel at least twice as far as a tap can stray.
const FLICK_SLOP: f32 = 2.;

/// The drag over the artwork and the spring that returns it after a short pull.
#[derive(Default)]
pub(super) struct Dismiss {
    drag: Option<Drag>,
    travel: Option<Sprung>,
}

/// A touch can open the album until it moves past the tap tolerance.
struct Drag {
    start: Point<Pixels>,
    from: f32,
    down: bool,
    trail: Trail,
}

impl Dismiss {
    /// Ease the cover into the space above the controls. Keep the release position while the
    /// existing cover flight takes it back to the mini player.
    pub(super) fn offset(
        &mut self,
        room: Pixels,
        shown: bool,
        window: &Window,
        cx: &App,
    ) -> Pixels {
        let Some(travel) = self.travel.as_mut() else {
            return Pixels::ZERO;
        };
        let distance = match shown && self.drag.is_none() {
            true => travel.follow(0., Springs::SWAP_IN, SPRING_REST, window, cx),
            false => travel.position(),
        };
        if distance <= 0. || cx.reduce_motion() {
            self.travel = None;
            return Pixels::ZERO;
        }
        room * (px(distance) / (room + px(distance)))
    }
}

impl FullscreenView {
    /// On a phone the space around the cover is empty. On wider layouts it also holds links
    /// and controls, so only the cover itself starts a pull there. A direct drag keeps a flick
    /// from scrolling the workspace after the player closes.
    pub(super) fn dismiss_zone(
        &self,
        narrow: bool,
        bottom: Pixels,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let cover = self.cover_bounds.clone();
        let handle = cx.listener(Self::pull);
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, window, _| {
                window.on_mouse_event(move |event: &TouchDragEvent, phase, window, cx| {
                    if !phase.bubble() {
                        return;
                    }
                    let start = event.start_position;
                    if event.phase == TouchPhase::Started
                        && (window.default_prevented()
                            || (!narrow && !cover.get().contains(&start))
                            || !hitbox.is_hovered_at(start, window))
                    {
                        return;
                    }
                    handle(event, window, cx);
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .right_0()
        .bottom(bottom)
    }

    /// Decide the direction once, then let the finger pull back or flick up to cancel.
    fn pull(&mut self, event: &TouchDragEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.on_show {
            return;
        }
        let now = Instant::now();
        if event.phase == TouchPhase::Started {
            window.prevent_default();
            let mut trail = Trail::default();
            trail.push(now, 0.);
            self.dismiss.drag = Some(Drag {
                start: event.start_position,
                from: self.dismiss.travel.as_ref().map_or(0., Sprung::position),
                down: false,
                trail,
            });
        }
        let Some(drag) = &mut self.dismiss.drag else {
            return;
        };
        if drag.start != event.start_position {
            return;
        }
        cx.stop_propagation();
        let delta = event.position - drag.start;
        let slop = GestureTuning::default().touch_slop;
        if !drag.down && delta.magnitude() > f64::from(slop) {
            if delta.y <= delta.x.abs() {
                self.dismiss.drag = None;
                cx.notify();
                return;
            }
            drag.down = true;
        }
        match event.phase {
            TouchPhase::Started => return,
            TouchPhase::Moved => {
                drag.trail.push(now, f32::from(delta.y));
                if !drag.down || cx.reduce_motion() {
                    return;
                }
                let travel = (drag.from + f32::from(delta.y - slop)).max(0.);
                self.dismiss.travel = Some(Sprung::at(travel));
                cx.notify();
                return;
            }
            TouchPhase::Ended if !drag.down => {
                let cover = self.cover_bounds.get();
                if cover.contains(&drag.start)
                    && cover.contains(&event.position)
                    && let Some(track) = self.playback.read(cx).shown_track(cx)
                    && let Some(album) = track.album_id
                {
                    open_album(&album.text(), cx);
                }
            }
            TouchPhase::Ended => {
                let speed = drag.trail.speed(now);
                if dismisses(delta, speed, Chrome::viewport(window).height) {
                    window.dispatch_action(Box::new(ToggleFullscreen), cx);
                } else if let Some(travel) = self.dismiss.travel.as_mut() {
                    travel.fling(speed, 0., Springs::SWAP_IN);
                }
            }
            TouchPhase::Cancelled => {}
        }
        self.dismiss.drag = None;
        cx.notify();
    }
}

/// A slow pull settles by distance. A flick commits in its release direction.
fn dismisses(delta: Point<Pixels>, speed: f32, height: Pixels) -> bool {
    if delta.y <= delta.x.abs() || speed <= -FLICK {
        return false;
    }
    let flick = delta.y >= GestureTuning::default().touch_slop * FLICK_SLOP && speed >= FLICK;
    flick || delta.y >= height * REACH
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::point;

    #[test]
    fn a_pull_can_turn_back_even_after_crossing_the_threshold() {
        let height = px(800.);
        let down = |y, speed| dismisses(point(px(0.), px(y)), speed, height);
        assert!(!down(95., 0.));
        assert!(down(96., 0.));
        assert!(!down(120., -FLICK));
        assert!(!dismisses(point(px(160.), px(120.)), FLICK, height));
    }

    #[test]
    fn a_short_flick_needs_both_distance_and_speed() {
        let down = |y, speed| dismisses(point(px(0.), px(y)), speed, px(800.));
        assert!(!down(12., FLICK));
        assert!(!down(24., 0.));
        assert!(down(24., FLICK));
    }
}
