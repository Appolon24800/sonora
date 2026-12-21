use gpui::prelude::*;
use gpui::{AnyElement, App, Context, SharedString};
use host::FormFactor;
use i18n::t;
use state::{ConnectName, Sonora};
use ui::{Field, Form, MenuItem, Picker, Switch};

use super::Row;
use super::{Group, SettingsView, Slot};

const CONNECT_NAME: &str = "spotify-connect-name";

impl SettingsView {
    /// The device list group, left out while the signed-in provider has no device list: Spotify
    /// Connect, whose name rows only stand while the device is on, which it never is while
    /// Soloist plays, Jellyfin's remote control, named by the sign-in, or YouTube's Cast devices,
    /// which never list Sonora at all.
    pub(super) fn connect_groups(&self, cx: &App) -> Vec<Group> {
        if !Sonora::global(cx).devices.read(cx).supported() {
            return Vec::new();
        }
        if jellyfin(cx) {
            return vec![Group::new("settings-group-jellyfin-remote").rows([Slot::SpotifyConnect])];
        }
        if youtube(cx) {
            return vec![Group::new("settings-group-youtube-cast").rows([Slot::SpotifyConnect])];
        }

        let settings = self.settings.read(cx);
        let mut slots = vec![Slot::SpotifyConnect];
        if settings.spotify_connect() && !self.soloist_plays(cx) {
            slots.push(Slot::SpotifyConnectName);
            if settings.spotify_connect_name() == ConnectName::Custom {
                slots.push(Slot::SpotifyConnectCustom);
            }
        }
        vec![Group::new("settings-group-spotify-connect").rows(slots)]
    }

    /// The switch that lists this app on the account's devices. Soloist is the account's
    /// device while it plays, so the switch is out of use then and shows off.
    pub(super) fn spotify_connect_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let unavailable = self.soloist_plays(cx);
        let on = self.settings.read(cx).spotify_connect();

        let label = match () {
            () if jellyfin(cx) => t!("settings-jellyfin-remote"),
            () if youtube(cx) => t!("settings-youtube-cast"),
            () => t!("settings-spotify-connect"),
        };
        Row::switch(
            label,
            Switch::new("spotify-connect", on && !unavailable)
                .disabled(unavailable)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.settings
                        .update(cx, |settings, cx| settings.set_spotify_connect(!on, cx));
                })),
        )
        .taken_by_soloist(unavailable)
        .into_any_element()
    }

    pub(super) fn spotify_connect_name_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let chosen = self.settings.read(cx).spotify_connect_name();
        let device = host::form_factor();

        let picker = Picker::new(CONNECT_NAME, &self.popovers, name_label(chosen, device))
            .width(Picker::NARROW)
            .items(ConnectName::ALL.map(|name| {
                MenuItem::new(name.id(), name_label(name, device))
                    .selected(name == chosen)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings.update(cx, |settings, cx| {
                            settings.set_spotify_connect_name(name, cx)
                        });
                        cx.notify();
                    }))
            }));

        Row::picker(t!("settings-spotify-connect-name"), picker).into_any_element()
    }

    pub(super) fn spotify_connect_custom_row(&self, cx: &App) -> AnyElement {
        Row::new(
            t!("settings-spotify-connect-custom"),
            Form::new("settings-spotify-connect-form")
                .w(Picker::WIDE)
                .field(Field::new(&self.connect_name, cx)),
        )
        .into_any_element()
    }
}

/// What the picker calls `name` on `device`.
fn name_label(name: ConnectName, device: FormFactor) -> SharedString {
    let mut args = i18n::FluentArgs::new();
    args.set("device", device.id());
    i18n::lookup(name.key(), Some(&args))
}

/// Whether the signed-in provider is Jellyfin, whose device list is its remote control and
/// takes its device name from the sign-in.
pub(super) fn jellyfin(cx: &App) -> bool {
    Sonora::global(cx)
        .session
        .read(cx)
        .provider_slug()
        .is_some_and(|slug| music::credentials::kind(slug) == "jellyfin")
}

/// Whether the signed-in provider is YouTube, whose device list is the Cast devices on the
/// network that playback can be handed to.
pub(super) fn youtube(cx: &App) -> bool {
    Sonora::global(cx).session.read(cx).provider_slug() == Some("youtube")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fluent words an unknown variant for a computer without an error, so a phone would be
    /// called one unnoticed.
    #[test]
    fn names_are_worded_for_the_device() {
        let labels = |device| {
            [ConnectName::Both, ConnectName::Computer]
                .map(|name| name_label(name, device).to_string())
        };

        assert_eq!(
            labels(FormFactor::Computer),
            ["Sonora (computer name)", "Computer name"]
        );
        assert_eq!(
            labels(FormFactor::Phone),
            ["Sonora (phone name)", "Phone name"]
        );
        assert_eq!(
            labels(FormFactor::Unknown),
            ["Sonora (device name)", "Device name"]
        );
    }
}
