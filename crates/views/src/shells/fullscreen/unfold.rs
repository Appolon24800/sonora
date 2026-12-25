//! The cover on its way out of the home screen widget. Samsung's launcher fades the widget into the
//! app's window while the window grows out of it, and does not say how far it is. So the cover
//! follows the pace that launcher is known to keep: on the screen it grows with the widget up to
//! its own size, and then keeps that size while the window grows on around it.

use std::time::{Duration, Instant};

use gpui::{Bounds, Pixels, Size, point, size};
use host::TappedWidget;

/// How much of its way the window has grown so many milliseconds after the tap, measured on a
/// Galaxy S21 with One UI 7.
const PACE: [(f32, f32); 13] = [
    (45., 0.),
    (75., 0.04),
    (95., 0.13),
    (110., 0.24),
    (125., 0.37),
    (145., 0.49),
    (170., 0.61),
    (195., 0.71),
    (220., 0.8),
    (245., 0.88),
    (270., 0.93),
    (300., 0.97),
    (350., 1.),
];

/// A cover coming out of a widget.
#[derive(Clone, Copy)]
pub(super) struct Unfold(TappedWidget);

impl Unfold {
    pub(super) fn new(widget: TappedWidget) -> Self {
        Self(widget)
    }

    /// Where the cover draws at `now` in a window `viewport` large, on its way to `home`. `None`
    /// once it is there, or when `home` leaves it no way to go.
    pub(super) fn cover(
        &self,
        home: Bounds<Pixels>,
        viewport: Size<Pixels>,
        now: Instant,
    ) -> Option<Bounds<Pixels>> {
        let grown = grown(now.saturating_duration_since(self.0.at));
        // The window starts as wide as the widget and shows as much of its top as the widget is
        // high. The widget's cover fills it from its middle.
        let start = viewport.width * self.0.shape.max(1.);
        if grown >= 1. || start <= home.size.width {
            return None;
        }
        let scale = self.0.width + (1. - self.0.width) * grown;
        let side = start.min(home.size.width / scale);
        let left = (side - home.size.width) / (start - home.size.width);
        let from = point(viewport.width / 2., viewport.width * self.0.shape / 2.);
        let to = home.center();
        Some(Bounds::centered_at(
            point(to.x + (from.x - to.x) * left, to.y + (from.y - to.y) * left),
            size(side, side),
        ))
    }
}

/// How much of its way the window has grown `after` the tap.
fn grown(after: Duration) -> f32 {
    let after = after.as_secs_f32() * 1000.;
    let next = PACE.partition_point(|(at, _)| *at <= after);
    match (next.checked_sub(1).map(|last| PACE[last]), PACE.get(next)) {
        (None, _) => 0.,
        (Some(_), None) => 1.,
        (Some((from, low)), Some((to, high))) => low + (high - low) * (after - from) / (to - from),
    }
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::*;

    /// The cover must grow on the screen without ever shrinking back.
    #[test]
    fn the_cover_only_grows_on_the_screen() {
        let viewport = size(px(360.), px(800.));
        let home = Bounds::new(point(px(25.), px(140.)), size(px(310.), px(310.)));
        let widget = TappedWidget {
            at: Instant::now(),
            width: 0.42,
            shape: 1.25,
        };
        let mut last = 0.;
        for ms in 0..400 {
            let after = Duration::from_millis(ms);
            let scale = 0.42 + 0.58 * grown(after);
            let cover = Unfold::new(widget).cover(home, viewport, widget.at + after);
            let shown = f32::from(cover.unwrap_or(home).size.width) * scale;
            assert!(shown >= last - 0.01, "{ms} ms: {shown} after {last}");
            last = shown;
        }
        assert_eq!(last, 310.);
    }

    #[test]
    fn a_cover_wider_than_the_widget_shows_stays_home() {
        let home = Bounds::new(point(px(0.), px(0.)), size(px(400.), px(400.)));
        let widget = TappedWidget {
            at: Instant::now(),
            width: 0.5,
            shape: 1.,
        };
        let cover = Unfold::new(widget).cover(home, size(px(360.), px(800.)), widget.at);
        assert!(cover.is_none());
    }
}
