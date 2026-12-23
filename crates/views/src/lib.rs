mod chrome;
mod mini_player;
mod root;
mod screens;
mod shared;
mod shells;

use gpui::{App, Keystroke, Window};

pub use chrome::ToastStack;
#[cfg(target_os = "macos")]
pub use chrome::traffic_lights;
pub use mini_player::MiniPlayer;
pub use root::Root;
use screens::artist::ArtistView;
use screens::detail::DetailView;
use screens::equalizer::EqualizerView;
use screens::folder::FolderView;
use screens::genre::GenreView;
use screens::history::HistoryView;
use screens::home::HomeView;
pub use screens::library::LibraryView;
pub use screens::login::LoginView;
use screens::releases::ReleasesView;
pub use screens::settings::SettingsView;
use screens::song::SongView;
use screens::user::UserView;
use shared::adaptive::Adaptive;
pub use shared::peel::{BackEdge, BackGesture};
use shells::fullscreen::FullscreenView;

/// What the system back action does, in the order a phone expects: what Escape closes on the
/// page, starting with the keyboard, then a sidebar that covers the page, then a menu, then a
/// form, a search or the cover viewer that holds Escape, then a step back through history. The
/// answer is `false` at the root with nothing open, where the system decides.
///
/// The Escape the workspace binds never reaches history: its `Dismiss` is matched on every page,
/// so a dispatch answers `true` even where nothing closed. Back only sends an Escape where
/// something else holds the keyboard, and goes to history from a plain page.
pub fn system_back(cx: &mut App) -> bool {
    let windows = cx.windows();
    let Some(window) = windows.first() else {
        return false;
    };
    let turned = window.update(cx, |_, window, cx| {
        let root = window.root::<Root>().flatten();
        root.is_some_and(|root| root.update(cx, |root, cx| root.commit_back(window, cx)))
    });
    if turned.unwrap_or(false) {
        return true;
    }
    let escape = Keystroke::parse("escape").expect("escape is a keystroke");
    let closed = window.update(cx, |_, window, cx| {
        // A dialog stands over everything but a menu, and may hold no key focus.
        if ui::dialog_open(cx) && !ui::menu_open(cx) {
            return window.dispatch_keystroke(escape, cx);
        }
        let page = window.root::<Root>().flatten();
        let closed = match page {
            Some(root) => {
                root.update(cx, |root, cx| root.dismiss(window, cx))
                    || root.update(cx, |root, cx| root.close_sidebar(cx))
            }
            None => false,
        };
        match closed {
            true => true,
            false if ui::menu_open(cx) => {
                ui::close_menu(window, cx);
                true
            }
            false if holds_escape(window) => window.dispatch_keystroke(escape, cx),
            false => false,
        }
    });
    closed.unwrap_or(false) || back_through_history(cx)
}

/// Previews what the system back action would do as the finger that leads to it moves.
pub fn back_gesture(gesture: BackGesture, cx: &mut App) {
    let windows = cx.windows();
    let Some(window) = windows.first() else {
        return;
    };
    window
        .update(cx, |_, window, cx| {
            if let Some(root) = window.root::<Root>().flatten() {
                root.update(cx, |root, cx| root.back_gesture(gesture, window, cx));
            }
        })
        .ok();
}

/// Whether the keyboard sits in something that answers Escape itself: a text field, a form, a
/// menu, a search or the cover viewer. A table's Escape only clears its selection, which back
/// leaves as it is.
fn holds_escape(window: &Window) -> bool {
    window.context_stack().iter().any(|context| {
        [input::WORKSPACE_CONTEXT, ui::TABLE_CONTEXT]
            .iter()
            .all(|plain| !context.contains(plain))
    })
}

/// Steps back through history when there is anywhere to go.
fn back_through_history(cx: &mut App) -> bool {
    if !router::trail(cx).read(cx).can_go_back() {
        return false;
    }
    router::back(cx);
    true
}
