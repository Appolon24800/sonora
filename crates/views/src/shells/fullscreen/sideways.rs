//! The player of a phone on its side. The cover stands on the left, as tall as the screen allows,
//! and never moves. The pill picks what stands to its right: the controls, the lyrics or the
//! queue. The pill and the leave button have a lane of their own along the right edge, so they
//! never stand over the lyrics or the queue.

use gpui::prelude::*;
use gpui::{Context, Div, Edges, Pixels, Window, div, px, relative};
use ui::{ActiveTheme as _, Flight, Text, Veiled as _};

use super::{
    COVER_MAX_REST, COVER_MIN, Chrome, DOCK, FullscreenView, PAGE_SIDE, ROW_GAP, SINK, ambient,
    lifted,
};

/// The room over and under the cover, in rems.
pub(super) const HEAD: f32 = 1.;
/// How wide the lane with the pill is, which is what the pill takes, and the least room at each
/// side of it.
const LANE: Pixels = px(46.);
const LANE_GAP: Pixels = px(10.);
/// How many letters a title has before it goes a size down, how many lines it takes before it is
/// cut, and how tall each is in text heights.
const TITLE_LONG: usize = 32;
const TITLE_LINES: usize = 3;
const TITLE_LEADING: f32 = 1.3;

/// How wide the cover and what stands beside it are, and the room at the sides of the two.
#[derive(Clone, Copy)]
pub(super) struct Halves {
    pub left: Pixels,
    pub cover: Pixels,
    pub beside: Pixels,
    pub right: Pixels,
}

impl Halves {
    pub(super) fn of(window: &Window) -> Self {
        Self::share(
            window.viewport_size().width,
            Chrome::viewport(window).height,
            window.insets().effective(),
            window.rem_size(),
        )
    }

    /// Shares out a window `width` wide, and `height` tall between its insets. The cover takes the
    /// height, and never more than half of a page with the same room at both sides. It stands
    /// as far from its edge whichever side the cutout is on. The lane takes what it needs beyond
    /// the right one's room from its neighbour.
    fn share(width: Pixels, height: Pixels, edges: Edges<Pixels>, rem: Pixels) -> Self {
        let left = edges.left.max(edges.right) + rem * PAGE_SIDE;
        let right = left.max(edges.right + LANE + LANE_GAP * 2.);
        let gap = rem * ROW_GAP;
        let cover = (height - rem * (HEAD * 2.))
            .min((width - left * 2. - gap) / 2.)
            .min(px(COVER_MAX_REST))
            .max(px(COVER_MIN));
        Self {
            left,
            cover,
            beside: (width - left - cover - gap - right).max(Pixels::ZERO),
            right,
        }
    }
}

/// The size `title` is set in and how many lines it may take. Past two lines or so it goes a size
/// down, which fits one line more in the same height.
pub(super) fn fitted(title: &str) -> (Text, usize) {
    match title.chars().count() > TITLE_LONG {
        true => (Text::Large, TITLE_LINES + 1),
        false => (Text::Title, TITLE_LINES),
    }
}

/// Lets a long title take a few `lines`, centred, where the player has more height than width.
pub(super) fn wrapped<E: Styled>(title: E, lines: usize) -> E {
    title
        .line_clamp(lines)
        .line_height(relative(TITLE_LEADING))
        .text_center()
}

impl FullscreenView {
    /// The title, the seek bar and the transport to the right of the cover, `deck` wide at most.
    /// They fade in by `switching` as the pill brings them back.
    pub(super) fn controls_beside(
        &self,
        hide: f32,
        switching: f32,
        deck: Pixels,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let reserve = cx.theme().metrics.player_bar * DOCK;
        div()
            .flex()
            .flex_col()
            .flex_1()
            .h_full()
            .min_w_0()
            .items_center()
            .justify_center()
            .gap_5()
            .child(lifted(
                Flight::new("fullscreen-meta", self.meta(hide, Pixels::ZERO, cx))
                    .unscaled()
                    .follows(false),
                self.on_show,
            ))
            .child(self.dock(reserve, hide, false, deck, window, cx))
            .entering(switching)
    }

    /// The pill halfway down the right edge and the leave button at its foot, in the middle of the
    /// room between the edge and what stands beside the cover.
    pub(super) fn lane(
        &self,
        hide: f32,
        idle: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> [Div; 2] {
        let edge = window.insets().effective().right;
        let inset = edge + (Halves::of(window).right - edge - LANE) / 2.;
        let place = || {
            div()
                .absolute()
                .right(inset)
                .w(LANE)
                .flex()
                .justify_center()
        };
        let head = window.rem_size() * HEAD;
        [
            place()
                .top_0()
                .bottom_0()
                .items_center()
                .when(hide < 1., |this| {
                    this.child(
                        div()
                            .occlude()
                            .relative()
                            .left(px(SINK) * hide)
                            .opacity(1. - hide)
                            .child(self.pill(false, true, cx)),
                    )
                }),
            place()
                .bottom(Chrome::foot(window) + head)
                .child(self.leave(idle, ambient::shown(cx), false, window, cx)),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn share(width: f32, height: f32, left: f32, right: f32) -> Halves {
        let edges = Edges {
            left: px(left),
            right: px(right),
            ..Edges::default()
        };
        Halves::share(px(width), px(height), edges, px(16.))
    }

    #[test]
    fn the_cover_fills_the_height_until_it_takes_half_the_page() {
        assert_eq!(share(900., 300., 0., 0.).cover, px(268.));
        assert_eq!(share(800., 411., 0., 0.).cover, px(352.));
    }

    #[test]
    fn turning_the_phone_over_leaves_the_cover_in_place_and_the_lane_clear() {
        let (over, under) = (share(800., 360., 24., 0.), share(800., 360., 0., 24.));
        assert_eq!((over.left, over.cover), (under.left, under.cover));
        for (halves, edge) in [(over, 0.), (under, 24.)] {
            assert!(halves.right >= px(edge) + LANE + LANE_GAP * 2.);
            let all = halves.left + halves.cover + px(32.) + halves.beside + halves.right;
            assert_eq!(all, px(800.));
        }
    }
}
