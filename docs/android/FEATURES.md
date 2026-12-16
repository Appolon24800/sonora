# Desktop and Android feature comparison

This source review compares the shared Sonora code with the host on `android` and
records which paths ran on a device. On the API 35 emulator the root view, navigation, sign-in to
the Subsonic fixture, playback, the media session, screen-off playback and system back ran.
[Device checks](evidence/2026-12-02-root-view/README.md)
[Touch and browsing checks](evidence/2026-12-02-touch-tables/README.md)

| Desktop feature | Android code and gaps |
| --- | --- |
| Home, Search, History, Songs, Albums, Artists and Playlists | The shared views worked on API 35 with the fixture. Songs lists 512 tracks. A tap plays or pauses a song, a hold opens its menu, and a fling leaves playback and row highlights alone. Back from Recents restored the Songs scroll position. |
| Album, artist, song, genre, playlist and user details | Album, artist, song and playlist details opened on API 35. Back from an album opened on Home returned to Home. Genre and user details and detail-page scroll restoration still need device checks. |
| Streaming accounts | Android registers YouTube Music, Spotify, Apple Music, Subsonic, Jellyfin, Plex, SoundCloud, Deezer and Tidal through the same provider crates. The Subsonic sign-in form filled through the IME, signed in to the fixture and stayed signed in across a relaunch, the new process using the stored token. Other providers need separate sign-in checks. |
| Browser sign-in and deep links | Android opens external browser links through an intent and queues inbound intents during startup. The embedded sign-in window and the webview used by the YouTube PO-token flow report unsupported on Android. Check each provider's remaining sign-in options. |
| Protected playback | The Android host reports no Widevine capability. The Android branch does not ship a CDM. |
| Local songs, folder rescans and playlist import | Android registers the local provider. GPUI file prompts now call the system document picker through the Sonora host. The helper copies files to the app cache and keeps their display names. Folder grants, resolving a playlist's relative entries against its source folder, and saving files to a shared destination need separate Android support. |
| Online playback, offline cache, equalizer, gapless and volume | Android uses the shared engine and sound crates with cpal's AAudio output. The fixture played on API 35 with an active AAudio track. Device routing, offline cache, equalizer and gapless still need device checks. Android disables the desktop output picker. |
| Queue, player bar, fullscreen, lyrics and station actions | The phone bar shows the track and Play. Swipe sideways to change tracks or up to open the player. The fullscreen player shows the queue with its radio entries and has the seek bar and previous-track control. System Back leaves it. Reorder, scrolling long lyrics and the right sidebar's tabs need device checks. [Phone audit](evidence/2026-12-03-phone-audit/README.md) |
| System media controls, notification and screen-off playback | On API 35, pause, play and next from the system media card reached the player. The track advanced over 97 s with the screen off. An accepted call paused the song, and the song resumed when the call ended. Permanent focus loss, denied focus and headset buttons still need device checks. |
| Settings, themes, language, downloads and integrations | Shared settings are present. Android capabilities disable desktop window controls, the tray, updater controls, external processes, Discord IPC, the desktop output picker and revealing files. Changes to scale and locale while the Activity is open still need checks. Test download and restore, scrobbling and session actions with a provider. |
| Copy, paste and keyboard | Before the keyboard host changed, Gboard filled and submitted the fixture sign-in form on API 35. A hold opens text editing commands. Copy and paste worked within the app, and Backspace corrected a session code. Cross-app clipboard use, other composing keyboards and API 29 still need device checks. [Phone audit](evidence/2026-12-03-phone-audit/README.md) |
| Screen readers, system back and resized windows | The TalkBack bridge is off: with it on, the app panics once Android switches accessibility off again after a query. The host reports the keyboard and system-bar insets separately, and the page keeps clear of the status bar, the cutout and the gesture bar. System back closes fullscreen, a menu, a sheet and the sidebar, walks the route history and moves the task to the background at the root. The Activity always registers its back callback, so it still needs state-dependent predictive back. The layout also holds in landscape, where the sidebar stands beside the page and the bar is one row. The screen reader tree and the keyboard's insets still need device checks. |
| Home-screen media widget | The resizable 2 × 2 widget shows the track and playback controls over the album cover. Tap the cover or title to open Sonora. Play is available before a session exists. Sonora can start without an Activity and queue that request while it restores the saved session. Check launcher placement and playback after process death on a device. |

The provider list is in [Sonora's entry point](../../crates/sonora/src/lib.rs). Routes and
settings come from [Router](../../crates/router/src/lib.rs). Android capabilities and
services are in [android_host](../../crates/android_host/src/services.rs). The
[platform contract](PLATFORM-CONTRACT.md) tracks the remaining Android platform work.
