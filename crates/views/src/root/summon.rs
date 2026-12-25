//! Shows the player for a request from outside the app, such as a tap on the home screen widget.

use gpui::{App, Bounds, Pixels, Size, point, size};
use router::{Destination, navigate};

use super::Root;

impl Root {
    /// Opens the player with no entrance. The page it covers was not on screen when the request
    /// came, so the player must not fade in over it, nor its cover fly up from the player bar.
    /// The cover comes out of the home screen widget instead when `widget` says how tall that is
    /// over its width.
    pub fn summon_player(widget: Option<f32>, cx: &mut App) {
        navigate(Destination::Fullscreen, cx);
        // The root hears of the move, and starts the entrance, once this update ends.
        cx.defer(move |cx| {
            for window in cx.windows() {
                let Some(window) = window.downcast::<Self>() else {
                    continue;
                };
                window
                    .update(cx, |root, window, cx| {
                        root.shell_zoom = None;
                        let cover = widget.map(|tall| widget_cover(tall, window.viewport_size()));
                        root.shells
                            .fullscreen
                            .update(cx, |player, cx| player.summon(cover, cx));
                        cx.notify();
                    })
                    .ok();
            }
        });
    }
}

/// Where a widget `tall` times as high as it is wide has its cover, in the window that a launcher
/// grows out of it. The launcher starts with the window as wide as the widget and shows as much of
/// its top as the widget is high, and the cover fills the widget from its middle.
fn widget_cover(tall: f32, window: Size<Pixels>) -> Bounds<Pixels> {
    let side = window.width * tall.max(1.);
    Bounds::centered_at(
        point(window.width / 2., window.width * tall / 2.),
        size(side, side),
    )
}

#[cfg(test)]
mod tests {
    use gpui::px;

    use super::*;

    #[test]
    fn the_cover_fills_the_widget_from_its_middle() {
        let window = size(px(360.), px(800.));
        let high = widget_cover(1.25, window);
        assert_eq!(high.origin, point(px(-45.), px(0.)));
        assert_eq!(high.size, size(px(450.), px(450.)));
        let wide = widget_cover(0.5, window);
        assert_eq!(wide.origin, point(px(0.), px(-90.)));
        assert_eq!(wide.size, size(px(360.), px(360.)));
    }
}
