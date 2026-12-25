//! The player of a phone on its side. The cover stands on the left with the title and the artist
//! under it, and never moves. The pill picks what stands to its right: the controls, the lyrics or
//! the queue. The pill has a lane of its own along the right edge, so it never stands over the
//! lyrics or the queue.

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Div, Edges, FontWeight, Pixels, SharedString, TextRun, Window, div,
    phi, px, relative,
};
use ui::{ActiveTheme as _, Flight, Text, Veiled as _, snapped};

use super::{
    COLUMN_GAP, COVER_MAX_REST, COVER_MIN, Chrome, DOCK, FullscreenView, META_GAP, PAGE_SIDE,
    ROW_GAP, SINK, ambient, lifted,
};

/// The room over the cover and under the artist, in rems.
pub(super) const HEAD: f32 = 1.;
/// How wide the lane with the pill is, which is what the pill takes, and the least room at each
/// side of it.
const LANE: Pixels = px(46.);
const LANE_GAP: Pixels = px(10.);
/// How many lines a title takes before it is cut, and how tall each is in text heights.
const TITLE_LINES: usize = 2;
const TITLE_LEADING: f32 = 1.3;
/// The room the heart and the explicit mark take at each side of a title, in rems.
const TITLE_SIDE: f32 = 4.75;
/// How much of its lines a wrapped title fills at most, since each breaks between words.
const TITLE_FILL: f32 = 0.85;

/// How wide the cover's column and what stands beside it are, how wide the cover is, and the room at
/// the sides of the two.
#[derive(Clone, Copy)]
pub(super) struct Halves {
    pub left: Pixels,
    pub half: Pixels,
    pub cover: Pixels,
    pub right: Pixels,
}

impl Halves {
    pub(super) fn of(window: &Window, cx: &App) -> Self {
        Self::share(
            window.viewport_size().width,
            Chrome::viewport(window).height,
            caption(window, cx),
            window.insets().effective(),
            window.rem_size(),
        )
    }

    /// Shares out a window `width` wide, and `height` tall between its insets, evenly between the
    /// cover's column and its neighbour. The cover takes the height its `caption` leaves. It stands
    /// as far from its edge whichever side the cutout is on.
    fn share(
        width: Pixels,
        height: Pixels,
        caption: Pixels,
        edges: Edges<Pixels>,
        rem: Pixels,
    ) -> Self {
        let left = edges.left.max(edges.right) + rem * PAGE_SIDE;
        let right = left.max(edges.right + LANE + LANE_GAP * 2.);
        let half = ((width - left - right - rem * ROW_GAP) / 2.).max(Pixels::ZERO);
        let cover = (height - rem * (HEAD * 2.) - caption)
            .min(half)
            .min(px(COVER_MAX_REST))
            .max(px(COVER_MIN));
        Self {
            left,
            half,
            cover,
            right,
        }
    }
}

/// The height kept for the title, which has room for the longest one, so the cover stays put from
/// one song to the next.
fn title_room(cx: &App) -> Pixels {
    cx.theme().text(Text::Large) * (TITLE_LEADING * TITLE_LINES as f32)
}

/// The height kept under the cover for the title and the artist.
pub(super) fn caption(window: &Window, cx: &App) -> Pixels {
    let rem = window.rem_size();
    let artist = phi().to_pixels(cx.theme().text(Text::Body).into(), rem);
    (rem * (COLUMN_GAP + META_GAP) + title_room(cx) + artist).ceil()
}

/// The size `title` is set in: as large as one line allows, then as two lines allow.
pub(super) fn fitted(title: &SharedString, window: &Window, cx: &App) -> Text {
    let theme = cx.theme();
    let mut font = window.text_style().font();
    font.weight = FontWeight::SEMIBOLD;
    let run = TextRun {
        len: title.len(),
        font,
        color: theme.foreground,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let size = theme.text(Text::Title);
    let width = window
        .text_system()
        .shape_line(title.clone(), size, &[run], None)
        .width;
    let line = Halves::of(window, cx).half - window.rem_size() * (TITLE_SIDE * 2.);
    let large = width * (theme.text(Text::Large) / size);
    if width <= line {
        Text::Title
    } else if large <= line * (TITLE_LINES as f32 * TITLE_FILL) {
        Text::Large
    } else {
        Text::Heading
    }
}

/// Lets a long title take a second line, centred under the cover.
pub(super) fn wrapped<E: Styled>(title: E) -> E {
    title
        .line_clamp(TITLE_LINES)
        .line_height(relative(TITLE_LEADING))
        .text_center()
}

impl FullscreenView {
    /// The cover's column: `artwork` with the title and the artist under it. A pull takes both down
    /// by `pull`. Height the two do not need, on a tablet or under a title of one line, goes half
    /// over the cover.
    pub(super) fn cover_beside(
        &self,
        artwork: AnyElement,
        hide: f32,
        pull: Pixels,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let halves = Halves::of(window, cx);
        let taken = halves.cover + caption(window, cx) + window.rem_size() * (HEAD * 2.);
        let line = cx.theme().text(Text::Title) * TITLE_LEADING;
        let spare =
            (Chrome::viewport(window).height - taken).max(Pixels::ZERO) + title_room(cx) - line;
        div()
            .relative()
            .top(snapped(spare / 2., window) + pull)
            .flex()
            .flex_col()
            .flex_none()
            .items_center()
            .w(halves.half)
            .h_full()
            .gap_5()
            .child(artwork)
            .child(lifted(
                Flight::new("fullscreen-meta", self.meta(hide, Pixels::ZERO, window, cx))
                    .unscaled()
                    .follows(false),
                self.on_show,
            ))
    }

    /// The seek bar and the transport to the right of the cover, `deck` wide at most.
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
            .child(self.dock(reserve, hide, false, deck, window, cx))
            .entering(switching)
    }

    /// The pill halfway down the right edge and the buttons of the bar's end slot at its foot, in
    /// the middle of the room between the edge and what stands beside the cover.
    pub(super) fn lane(
        &self,
        hide: f32,
        idle: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> [Div; 2] {
        let edge = window.insets().effective().right;
        let inset = edge + (Halves::of(window, cx).right - edge - LANE) / 2.;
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
        Halves::share(px(width), px(height), px(80.), edges, px(16.))
    }

    #[test]
    fn the_cover_takes_the_height_its_caption_leaves_until_it_fills_its_half() {
        assert_eq!(share(900., 360., 0., 0.).cover, px(248.));
        let tall = share(800., 700., 0., 0.);
        assert_eq!(tall.cover, tall.half);
    }

    #[test]
    fn turning_the_phone_over_leaves_the_cover_in_place_and_the_lane_clear() {
        let (over, under) = (share(800., 360., 24., 0.), share(800., 360., 0., 24.));
        assert_eq!((over.left, over.cover), (under.left, under.cover));
        for (halves, edge) in [(over, 0.), (under, 24.)] {
            assert!(halves.right >= px(edge) + LANE + LANE_GAP * 2.);
            let all = halves.left + halves.half * 2. + px(32.) + halves.right;
            assert_eq!(all, px(800.));
        }
    }
}
