use std::f32::consts::TAU;
use std::time::{Duration, Instant};

use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    App, Bounds, Context, Entity, Global, Hsla, PathBuilder, Pixels, Point, SpringConfig,
    TouchPhase, Window, canvas, div, point, px, size,
};

use crate::motion::{self, Sprung, spring};
use crate::theme::ActiveTheme as _;

// The sizes and timings below are those of Android's own refresh control, which Chrome uses.

/// How wide the disk is.
const DISK: Pixels = px(40.);
/// How far the disk travels from out of sight to where a release reloads the page.
const TRAVEL: f32 = 64.;
/// How much of the finger's movement the disk follows.
const DRAG: f32 = 0.5;
/// The arc's radius, measured to the middle of its stroke.
const RADIUS: f32 = 7.5;
const STROKE: f32 = 2.5;
/// The arrowhead's width across the arc and its length along it.
const ARROW: (f32, f32) = (10., 5.);
/// How much of a turn the arc covers at its longest and at its shortest.
const LONGEST: f32 = 0.8;
const SHORTEST: f32 = 0.01;
/// How long the arc takes to grow and shrink once while the page loads.
const CYCLE: Duration = Duration::from_millis(1332);
/// How far the whole arc turns during one cycle, in turns.
const CYCLE_TURN: f32 = 0.6;
/// The least time the disk stays, so a page that reloads at once does not flash it.
const LINGER: Duration = Duration::from_millis(500);
/// How the disk moves to its resting place after a release, and how it shrinks away.
const SETTLE: SpringConfig = spring(0.24, 0.);
const VANISH: SpringConfig = spring(0.18, 0.);
/// How close to its end, in pixels and as a scale, a motion counts as landed.
const OFFSET_REST: f32 = 0.25;
const SCALE_REST: f32 = 0.01;

/// Answers whether the page a pull reloaded is still loading.
pub type RefreshBusy = Box<dyn Fn(&App) -> bool>;

/// How far a finger has to pull past the top before letting go reloads the page.
pub(crate) const PULL: Pixels = px(TRAVEL / DRAG);

/// The disk a pull at the top of a page brings down. Every page shares one, and the shell draws
/// it over the page, so it stays while a page swaps its content for a loading state.
pub struct PullRefresh {
    swipe: TopSwipe,
    phase: Phase,
    /// How far down the disk stands, in pixels from out of sight.
    offset: Sprung,
    scale: Sprung,
    /// Room above the page that a cutout or the status icons take.
    lead: Pixels,
}

#[derive(Default)]
enum Phase {
    #[default]
    Idle,
    /// Under a finger, or on its way back up after a pull that stopped short.
    Pulled(Arc),
    /// Spinning since `since`, carrying on from the arc the finger left.
    Loading {
        busy: RefreshBusy,
        since: Instant,
        from: Arc,
    },
    /// Shrinking away with the arc it last showed.
    Leaving(Arc),
}

/// What the disk shows: an arc from `start` to `end` and its arrowhead, in turns.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Arc {
    start: f32,
    end: f32,
    rotation: f32,
    arrow: f32,
    alpha: f32,
}

struct Shared(Entity<PullRefresh>);

impl Global for Shared {}

impl PullRefresh {
    /// The disk every page shares.
    pub fn entity(cx: &mut App) -> Entity<Self> {
        if let Some(shared) = cx.try_global::<Shared>() {
            return shared.0.clone();
        }
        let entity = cx.new(|_| Self {
            swipe: TopSwipe::default(),
            phase: Phase::default(),
            offset: Sprung::at(0.),
            scale: Sprung::at(1.),
            lead: Pixels::ZERO,
        });
        cx.set_global(Shared(entity.clone()));
        entity
    }

    /// Lets the disk go when the page it belongs to leaves the screen.
    pub fn dismiss(cx: &mut App) {
        let Some(shared) = cx.try_global::<Shared>() else {
            return;
        };
        shared.0.clone().update(cx, |this, cx| {
            this.swipe = TopSwipe::Idle;
            if !matches!(this.phase, Phase::Idle) {
                this.leave();
                cx.notify();
            }
        });
    }

    /// Keeps the resting disk below whatever covers the top of the page.
    pub fn set_lead(&mut self, lead: Pixels) {
        self.lead = lead;
    }

    /// Takes one step of a touch and answers whether it belongs to the pull rather than to the
    /// page, and whether it asks for a reload.
    pub(crate) fn step(
        &mut self,
        phase: TouchPhase,
        delta: Point<Pixels>,
        offset: Pixels,
        gutter: bool,
        cx: &mut Context<Self>,
    ) -> (bool, bool) {
        let before = self.swipe.distance();
        let (consume, fire) = self.swipe.step(phase, delta, offset, gutter, PULL);
        if matches!(self.phase, Phase::Loading { .. }) {
            return (consume, false);
        }
        match self.swipe {
            TopSwipe::Pull { distance, .. } if distance != before => {
                let (offset, arc) = pulled(distance / px(1.));
                self.offset.jump(offset);
                self.scale.jump(1.);
                self.phase = Phase::Pulled(arc);
                cx.notify();
            }
            // A finger that lifted or went back up lets the disk return.
            TopSwipe::Pull { .. } => {}
            _ if matches!(self.phase, Phase::Pulled(_)) => cx.notify(),
            _ => {}
        }
        (consume, fire)
    }

    /// Spins for as long as `busy` says, or lets the disk go when there is nothing to wait for.
    pub(crate) fn load(&mut self, busy: Option<RefreshBusy>, cx: &mut Context<Self>) {
        match (busy, &self.phase) {
            (Some(busy), Phase::Pulled(from)) => {
                self.phase = Phase::Loading {
                    busy,
                    since: Instant::now(),
                    from: *from,
                };
            }
            _ => self.leave(),
        }
        cx.notify();
    }

    fn leave(&mut self) {
        self.phase = match std::mem::take(&mut self.phase) {
            Phase::Loading { since, from, .. } => Phase::Leaving(spun(from, since.elapsed())),
            Phase::Pulled(arc) => Phase::Leaving(arc),
            phase => phase,
        };
    }

    /// Steps the motion and answers what to draw: how far down, how large and which arc.
    fn advance(&mut self, window: &Window, cx: &App) -> Option<(f32, f32, Arc)> {
        if let Phase::Loading { busy, since, .. } = &self.phase
            && since.elapsed() >= LINGER
            && !busy(cx)
        {
            self.leave();
        }
        let arc = match &self.phase {
            Phase::Idle => return None,
            Phase::Pulled(arc) => {
                if !matches!(self.swipe, TopSwipe::Pull { .. })
                    && self.offset.follow(0., SETTLE, OFFSET_REST, window, cx) <= 0.
                {
                    self.phase = Phase::Idle;
                    return None;
                }
                *arc
            }
            Phase::Loading { since, from, .. } => {
                self.offset.follow(TRAVEL, SETTLE, OFFSET_REST, window, cx);
                // The next frame also finds out whether the page has loaded.
                window.request_animation_frame();
                match motion::animates(cx) {
                    true => spun(*from, since.elapsed()),
                    false => *from,
                }
            }
            Phase::Leaving(arc) => {
                let arc = *arc;
                if self.scale.follow(0., VANISH, SCALE_REST, window, cx) <= 0. {
                    self.phase = Phase::Idle;
                    return None;
                }
                arc
            }
        };
        Some((self.offset.position(), self.scale.position().min(1.), arc))
    }
}

impl Render for PullRefresh {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.theme();
        let shown = self.advance(window, cx);
        div()
            .size_full()
            .overflow_hidden()
            .when_some(shown, |this, (offset, scale, arc)| {
                let color = theme.foreground.opacity(arc.alpha);
                // The disk slides in from the page's edge and rests clear of the lead.
                let lead = self.lead * (offset / TRAVEL).min(1.);
                let side = DISK * scale;
                this.child(
                    div()
                        .absolute()
                        .top(px(offset) + lead - DISK + (DISK - side) / 2.)
                        .w_full()
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .id("pull-refresh")
                                .role(Role::Status)
                                .aria_label(i18n::t!("app-refresh"))
                                .size(side)
                                .rounded_full()
                                .bg(theme.popover)
                                .border_1()
                                .border_color(theme.border)
                                .shadow_md()
                                .child(
                                    canvas(
                                        |_, _, _| {},
                                        move |bounds, (), window, _| {
                                            paint(arc, scale, color, bounds, window)
                                        },
                                    )
                                    .size_full(),
                                ),
                        ),
                )
            })
    }
}

/// Where the disk stands and what it shows once a finger has pulled `distance` pixels. Past the
/// trigger the disk resists and its arrow keeps turning.
fn pulled(distance: f32) -> (f32, Arc) {
    let over = distance.max(0.) * DRAG;
    let share = (over / TRAVEL).min(1.);
    let grown = ((share - 0.4) * 5. / 3.).max(0.);
    let extra = ((over - TRAVEL).max(0.) / TRAVEL).min(2.) / 4.;
    let tension = (extra - extra * extra) * 2.;
    let arc = Arc {
        start: 0.,
        end: grown * LONGEST,
        rotation: (-0.25 + 0.4 * grown + 2. * tension) * 0.5,
        arrow: grown,
        alpha: match share >= 1. {
            true => 1.,
            false => 0.3 + 0.4 * share,
        },
    };
    (TRAVEL * (share + 2. * tension), arc)
}

/// The arc `elapsed` after a release. During the first cycle it runs into its own arrowhead,
/// and from then on it grows and shrinks while the whole turns.
fn spun(from: Arc, elapsed: Duration) -> Arc {
    let cycles = elapsed.as_secs_f32() / CYCLE.as_secs_f32();
    if cycles < 1. {
        return Arc {
            start: (from.end - SHORTEST).max(0.) * cycles,
            rotation: from.rotation + (1. - from.rotation) * cycles,
            arrow: from.arrow * (1. - cycles),
            alpha: 1.,
            ..from
        };
    }
    let cycle = cycles - 1.;
    let (at, grow) = (cycle.fract(), LONGEST - SHORTEST);
    let base = from.end - SHORTEST;
    let (start, end) = match at < 0.5 {
        true => (0., SHORTEST + grow * motion::fast_out_slow_in(at * 2.)),
        false => (grow * motion::fast_out_slow_in(at * 2. - 1.), LONGEST),
    };
    Arc {
        start: base + start,
        end: base + end,
        // One cycle moves the arc's tail on by `grow`, and this makes up the rest of the turn.
        rotation: (1. - grow) * at + CYCLE_TURN * cycle,
        arrow: 0.,
        alpha: 1.,
    }
}

fn paint(arc: Arc, scale: f32, color: Hsla, bounds: Bounds<Pixels>, window: &mut Window) {
    let sweep = arc.end - arc.start;
    if sweep <= 0. {
        return;
    }
    let center = bounds.center();
    let on = |turn: f32, radius: f32| {
        let (sin, cos) = ((turn + arc.rotation) * TAU).sin_cos();
        center + point(px(cos * radius * scale), px(sin * radius * scale))
    };
    let mut line = PathBuilder::stroke(px(STROKE * scale));
    line.move_to(on(arc.start, RADIUS));
    line.arc_to(
        size(px(RADIUS * scale), px(RADIUS * scale)).into(),
        px(0.),
        sweep > 0.5,
        true,
        on(arc.end, RADIUS),
    );
    if let Ok(line) = line.build() {
        window.paint_path(line, color);
    }
    if arc.arrow <= 0. {
        return;
    }
    let (width, length) = (ARROW.0 * arc.arrow, ARROW.1 * arc.arrow);
    let (sin, cos) = ((arc.end + arc.rotation) * TAU).sin_cos();
    let along = point(px(-sin * length * scale), px(cos * length * scale));
    let mut head = PathBuilder::fill();
    head.move_to(on(arc.end, RADIUS - width / 2.));
    head.line_to(on(arc.end, RADIUS + width / 2.));
    head.line_to(on(arc.end, RADIUS) + along);
    head.close();
    if let Ok(head) = head.build() {
        window.paint_path(head, color);
    }
}

/// A touch held at the top of a scroller, including any momentum after release.
#[derive(Clone, Copy, Default)]
enum TopSwipe {
    #[default]
    Idle,
    /// Wait for a direction when the finger stops a fling, or for the top of the list.
    Tracking,
    Pull {
        distance: Pixels,
        direction: f32,
    },
    Released,
}

impl TopSwipe {
    /// How far the finger has pulled past the top.
    fn distance(self) -> Pixels {
        match self {
            Self::Pull { distance, .. } => distance.max(Pixels::ZERO),
            Self::Idle | Self::Tracking | Self::Released => Pixels::ZERO,
        }
    }

    /// Count only movement past the top. A fling after release cannot start a second pull.
    fn step(
        &mut self,
        phase: TouchPhase,
        delta: gpui::Point<Pixels>,
        offset: Pixels,
        gutter: bool,
        threshold: Pixels,
    ) -> (bool, bool) {
        if phase == TouchPhase::Started {
            *self = Self::Tracking;
        }
        if phase == TouchPhase::Cancelled {
            *self = Self::Idle;
            return (false, false);
        }
        if matches!(self, Self::Tracking) {
            if delta.x.abs() > delta.y.abs()
                || (delta.y < Pixels::ZERO && (!gutter || offset > Pixels::ZERO))
            {
                *self = Self::Idle;
            } else if delta.y != Pixels::ZERO && delta.y.abs() >= offset {
                *self = Self::Pull {
                    distance: -offset,
                    direction: f32::from(delta.y).signum(),
                };
            }
        }
        let ended = phase == TouchPhase::Ended;
        match self {
            Self::Pull {
                distance,
                direction,
            } => {
                *distance += delta.y * *direction;
                let fire = ended && *distance >= threshold;
                if ended {
                    *self = Self::Released;
                } else if *distance < Pixels::ZERO {
                    *self = Self::Idle;
                    return (false, false);
                }
                // Let the step that crosses the top finish scrolling the list.
                (offset <= Pixels::ZERO, fire)
            }
            Self::Released => (true, false),
            Self::Idle | Self::Tracking => {
                if ended {
                    *self = Self::Idle;
                }
                (false, false)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TouchPhase::{Cancelled, Ended, Moved, Started};

    const THRESHOLD: Pixels = px(48.);

    fn drag(swipe: &mut TopSwipe, phase: TouchPhase, y: f32, offset: f32) -> (bool, bool) {
        swipe.step(
            phase,
            gpui::point(px(0.), px(y)),
            px(offset),
            false,
            THRESHOLD,
        )
    }

    #[test]
    fn only_the_pull_past_the_top_counts_and_momentum_cannot_refresh_again() {
        let mut swipe = TopSwipe::Idle;
        assert_eq!(drag(&mut swipe, Started, 60., 100.), (false, false));
        assert_eq!(drag(&mut swipe, Moved, 50., 40.), (false, false));
        assert_eq!(swipe.distance(), px(10.));
        assert_eq!(drag(&mut swipe, Moved, 50., 0.), (true, false));
        assert_eq!(drag(&mut swipe, Ended, 0., 0.), (true, true));
        assert_eq!(swipe.distance(), Pixels::ZERO);
        assert_eq!(drag(&mut swipe, Moved, 100., 0.), (true, false));
        assert_eq!(drag(&mut swipe, Ended, 0., 0.), (true, false));
    }

    #[test]
    fn pulling_past_the_trigger_still_tracks_a_pause_and_reversal() {
        let mut swipe = TopSwipe::Idle;
        let step = f32::from(THRESHOLD);
        drag(&mut swipe, Started, step, 0.);
        drag(&mut swipe, Moved, step, 0.);
        assert_eq!(swipe.distance(), THRESHOLD * 2.);
        drag(&mut swipe, Moved, 0., 0.);
        assert_eq!(swipe.distance(), THRESHOLD * 2.);
        drag(&mut swipe, Moved, -step / 2., 0.);
        assert_eq!(swipe.distance(), THRESHOLD * 1.5);
        assert!(drag(&mut swipe, Ended, 0., 0.).1);
    }

    #[test]
    fn a_reversed_or_cancelled_pull_does_not_reload() {
        let mut swipe = TopSwipe::Idle;
        drag(&mut swipe, Started, 0., 0.);
        drag(&mut swipe, Moved, 80., 0.);
        assert!(swipe.distance() > THRESHOLD);
        drag(&mut swipe, Moved, -70., 0.);
        assert!(!drag(&mut swipe, Ended, 0., 0.).1);
        drag(&mut swipe, Started, 80., 0.);
        drag(&mut swipe, Cancelled, 0., 0.);
        assert_eq!(swipe.distance(), Pixels::ZERO);
        assert_eq!(drag(&mut swipe, Ended, 0., 0.), (false, false));
    }

    #[test]
    fn horizontal_swipes_and_ordinary_upward_scrolls_belong_to_the_page() {
        let mut swipe = TopSwipe::Idle;
        let horizontal = gpui::point(px(20.), px(0.));
        assert_eq!(
            swipe.step(Started, horizontal, px(0.), true, THRESHOLD),
            (false, false)
        );
        assert_eq!(drag(&mut swipe, Moved, 80., 0.), (false, false));
        assert_eq!(drag(&mut swipe, Started, -80., 0.), (false, false));
        assert_eq!(drag(&mut swipe, Ended, 0., 0.), (false, false));
    }

    #[test]
    fn the_disk_reaches_its_resting_place_as_the_trigger_arrives() {
        assert_eq!(pulled(0.).0, 0.);
        let (offset, arc) = pulled(PULL / px(1.));
        assert_eq!(offset, TRAVEL);
        assert_eq!((arc.end, arc.alpha), (LONGEST, 1.));
        let (further, _) = pulled(PULL / px(1.) * 3.);
        assert!(further > TRAVEL && further <= TRAVEL * 2.);
    }

    #[test]
    fn the_spinning_arc_never_jumps() {
        let from = pulled(PULL / px(1.)).1;
        let ends = |millis: u64| {
            let arc = spun(from, Duration::from_millis(millis));
            (arc.start + arc.rotation, arc.end + arc.rotation)
        };
        for millis in 0..CYCLE.as_millis() as u64 * 4 {
            let (before, after) = (ends(millis), ends(millis + 1));
            for step in [after.0 - before.0, after.1 - before.1] {
                let turned = (step + 0.5).rem_euclid(1.) - 0.5;
                assert!(turned.abs() < 0.01, "jumped {turned} at {millis} ms");
            }
        }
    }
}
