//! Shows the player for a request from outside the app, such as a tap on the home screen widget.

use gpui::App;
use host::TappedWidget;
use router::{Destination, navigate};

use super::Root;

impl Root {
    /// Opens the player with no entrance. The page it covers was not on screen when the request
    /// came, so the player must not fade in over it, nor its cover fly up from the player bar.
    /// The cover comes out of the home screen `widget` instead when that was tapped.
    pub fn summon_player(widget: Option<TappedWidget>, cx: &mut App) {
        navigate(Destination::Fullscreen, cx);
        // The root hears of the move, and starts the entrance, once this update ends.
        cx.defer(move |cx| {
            for window in cx.windows() {
                let Some(window) = window.downcast::<Self>() else {
                    continue;
                };
                window
                    .update(cx, |root, _, cx| {
                        root.shell_zoom = None;
                        root.shells
                            .fullscreen
                            .update(cx, |player, cx| player.summon(widget, cx));
                        cx.notify();
                    })
                    .ok();
            }
        });
    }
}
