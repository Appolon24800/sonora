//! Where a listener can play from, as the title bar's account menu and the sidebar's account
//! category both list them, and what picking one does.

use gpui::{App, Entity, SharedString};
use i18n::t;
use router::{Destination, Screen, SettingsPage, navigate};
use state::{ProviderInfo, Session, Sonora};

use super::{account_label, provider_logo};

/// One place to play from, as a row or a menu item names it.
#[derive(Clone, PartialEq)]
pub(crate) struct Account {
    pub slug: &'static str,
    pub label: SharedString,
    pub icon: &'static str,
    pub active: bool,
}

/// Every account the session holds, each named with its server where it has one, in the
/// session's order. A guest session is among them by its own name.
pub(crate) fn accounts(session: &Session) -> Vec<Account> {
    session
        .sources()
        .filter_map(|source| match source {
            state::Source::Account(info) => stored(info),
            state::Source::Offline { .. } => None,
        })
        .collect()
}

fn stored(info: ProviderInfo) -> Option<Account> {
    if !info.stored && !info.guest {
        return None;
    }
    let label = match info.guest {
        true => t!("login-guest-title"),
        false => match account_label(&info) {
            Some(server) => {
                t!(
                    "account-service-server",
                    service = info.name,
                    server = &server
                )
            }
            None => SharedString::from(info.name),
        },
    };
    Some(Account {
        slug: info.slug,
        label,
        icon: match info.guest {
            true => "icons/hat-glasses.svg",
            false => provider_logo(info.slug),
        },
        active: info.active,
    })
}

/// The music folders, once they can play without asking for a folder first, and whether they
/// are what plays now.
pub(crate) fn offline(session: &Session) -> Option<bool> {
    session
        .sources()
        .find_map(|source| match source {
            state::Source::Offline { active, .. } => Some(active),
            state::Source::Account(_) => None,
        })
        .filter(|&active| active || !session.local_paths().is_empty())
}

/// Switches to the account `slug`, and opens the page the listener starts on once it takes.
pub(crate) fn switch(session: &Entity<Session>, slug: &'static str, cx: &mut App) {
    let before = session.read(cx).provider_slug();
    session.update(cx, |session, cx| session.switch(slug, cx));
    if session.read(cx).provider_slug() != before {
        open_startup(cx);
    }
}

/// Plays from the music folders. With none chosen, the picker asks for one first.
pub(crate) fn go_offline(session: &Entity<Session>, cx: &mut App) {
    if session.read(cx).local_only() {
        return;
    }
    match session.read(cx).local_paths().is_empty() {
        true => super::local::choose_offline_folder(open_startup, cx),
        false => {
            session.update(cx, |session, cx| session.use_local(cx));
            open_startup(cx);
        }
    }
}

/// Opens the screen chosen as the startup page in Settings, where a newly switched account lands.
pub(crate) fn open_startup(cx: &mut App) {
    let startup = Sonora::global(cx).settings.read(cx).startup().to_owned();
    let screen = Screen::from_id(&startup).unwrap_or(Screen::Home);
    navigate(screen.destination(), cx);
}

/// Opens the settings page where accounts are added and removed.
pub(crate) fn manage(cx: &mut App) {
    navigate(Destination::Settings(SettingsPage::Accounts), cx);
}
