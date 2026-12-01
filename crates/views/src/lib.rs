mod chrome;
mod root;
mod screens;
mod shared;
mod shells;

use gpui::{App, Keystroke};

pub use chrome::ToastStack;
#[cfg(target_os = "macos")]
pub use chrome::traffic_lights;
pub use root::Root;
use screens::artist::ArtistView;
use screens::detail::DetailView;
use screens::equalizer::EqualizerView;
use screens::genre::GenreView;
use screens::history::HistoryView;
use screens::home::HomeView;
pub use screens::library::LibraryView;
pub use screens::login::LoginView;
pub use screens::settings::SettingsView;
use screens::song::SongView;
use screens::user::UserView;
use shared::adaptive::Adaptive;
use shells::fullscreen::FullscreenView;

/// What the system back action does, in the order a phone expects: what Escape closes on the
/// page, starting with the keyboard, then a menu or dialog that holds focus, then a step back
/// through history. The answer is `false` at the root with nothing open, where the system decides.
pub fn system_back(cx: &mut App) -> bool {
    let windows = cx.windows();
    let Some(window) = windows.first() else {
        return false;
    };
    let escape = Keystroke::parse("escape").expect("escape is a keystroke");
    let dismissed = window.update(cx, |_, window, cx| {
        let closed = match window.root::<Root>().flatten() {
            Some(root) => root.update(cx, |root, cx| root.dismiss(window, cx)),
            None => false,
        };
        closed || window.dispatch_keystroke(escape.clone(), cx)
    });
    dismissed.unwrap_or(false) || back_through_history(cx)
}

/// Steps back through history when there is anywhere to go.
fn back_through_history(cx: &mut App) -> bool {
    if !router::trail(cx).read(cx).can_go_back() {
        return false;
    }
    router::back(cx);
    true
}
