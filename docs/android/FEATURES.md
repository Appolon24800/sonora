# Desktop and Android feature comparison

This source review compares the shared Sonora code with the Android host at `11fbb4b4`.
It records which paths exist and which need a device check. The API 35 run reached native
surface presentation and opened AAudio. [Integration evidence](evidence/2026-12-02-integration/README.md)

| Desktop feature | Android code and gaps |
| --- | --- |
| Home, Search, History, Songs, Albums, Artists and Playlists | The same destinations, views and provider state compile into the Android app. Scroll, long press, row selection and back through these pages still need device checks. |
| Album, artist, song, genre, playlist and user details | The same details and actions compile. Confirm touch opens each detail from search and library, and confirm the page restores its position on back. |
| Streaming accounts | Android registers YouTube Music, Spotify, Apple Music, Subsonic, Jellyfin, Plex, Deezer and Tidal through the same provider crates. No provider sign-in has been verified on the integrated APK. The Subsonic fixture covers credentials, browse, playback and lyrics without a real account. |
| Browser sign-in and deep links | Android opens external browser links through an intent and queues inbound intents during startup. The embedded sign-in window and the webview used by the YouTube PO-token flow report unsupported on Android. Check each provider's remaining sign-in options. |
| Protected playback | The Android host reports no Widevine capability. The Android branch does not ship a CDM. |
| Local songs, folder rescans and playlist import | Android registers the local provider. GPUI file prompts now call the system document picker through the Sonora host. The helper copies files to the app cache and keeps their display names. Folder grants, resolving a playlist's relative entries against its source folder, and saving files to a shared destination need separate Android support. |
| Online playback, offline cache, equalizer, gapless and volume | Android uses the shared engine and sound crates with cpal's AAudio output. AAudio opened a stream on API 35. Audio from a song, device routing and the playback options still need device checks. The desktop output picker is disabled on Android. |
| Queue, player bar, fullscreen, lyrics and station actions | Android compiles the shared controls and state. Check opening and dismissing queue and lyrics, scrolling timed lyrics, reorder, and switching between layouts at phone width. |
| System media controls, notification and screen-off playback | The Android service publishes a media session and holds a wake lock during foreground playback. Notification controls and screen-off playback are unverified. The service currently abandons the focus request and clears its resume flag on pause, including when a transient focus loss triggers that pause. Check resume after an interruption and the behavior when Android denies focus. |
| Settings, themes, language, downloads and integrations | Shared settings are present. Android capabilities disable desktop window controls, the tray, updater controls, external processes, Discord IPC, the desktop output picker and revealing files. Changes to scale and locale while the Activity is open still need checks. Test download and restore, scrobbling and session actions with a provider. |
| Copy, paste and keyboard | GPUI uses an app-local clipboard on Android. The Kotlin host forwards composition and basic edits. It does not implement gpui-mobile's keyboard options or focused-document callbacks. Test selection, paste from another app and a composing keyboard. |
| Screen readers, system back and resized windows | The gpui-mobile branch has a TalkBack bridge behind its `a11y` feature, which is currently off in Sonora. Android back closes overlays and goes back through the shared route history. The Kotlin host always registers its back callback, so it does not use gpui-mobile's state-dependent predictive back hook. Test the screen reader tree, orientation and safe areas on a device. |
| Home-screen media widget | The Android manifest registers the media service and receiver. It declares no home-screen widget. |

The provider list is in [Sonora's entry point](../../crates/sonora/src/lib.rs). Routes and
settings come from [Router](../../crates/router/src/lib.rs). Android capabilities and
services are in [android_host](../../crates/android_host/src/services.rs). The
[platform contract](PLATFORM-CONTRACT.md) tracks the remaining Android platform work.
