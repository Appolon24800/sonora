# The Sonora root view and the shared views on the API 35 emulator

Ubuntu VM, 2026-12-02 07:55 to 08:45 CET. AVD `sonora_core` (Google APIs x86_64, API 35,
1080 × 2400 at 420 dpi, 60 Hz, software rendering through lavapipe), driven with the T3 Code
device tools (`agent-device` 0.21.41; `adb` for `dumpsys`, `logcat`, and `input keyevent 223`
and `224` to sleep and wake the screen, which the device tool cannot do on a phone). The APK is
the x86_64 debug build of `5eb0bcc9` plus this session's changes, with gpui-mobile `7960682`
and the `a11y` feature off. The fixture is
`python3 scripts/android-testserver.py 4567 --albums 128`, reached from the emulator as
`http://10.0.2.2:4567`.

The screenshots come from the builds of this session in turn: the last one, SHA-256
`03024fd84d72e5d973f416f6067095b67c9dbc757a87c42d8953c75f8ee70df8`, carries the two back fixes;
the earlier ones differ only by those fixes.

Every screenshot is `agent-device screenshot` at 1080 × 2400, stored here at half size.
The coordinates below are in the 1080 × 2400 capture.

## What was observed

| Check | How | Result |
| --- | --- | --- |
| Root view | `open app.sonora` | [Home](01-home-root.jpg): title bar clear of the status bar, "Quick picks" and shelves with covers from the network, player bar above the gesture bar. First frame 1.7 s after the launch request. |
| Sidebar | tap (70, 181) | [Drawer over the page](02-sidebar-navigation-drawer.jpg): Home, Search, Recents, Library and Pinned. A tap on an item navigates and closes it. |
| Streaming services | account icon (1012, 181), "Manage accounts" (800, 452) | [Settings page](03-streaming-services.jpg) at phone width; rows for YouTube Music, Spotify, Apple Music, Subsonic, Jellyfin and more. |
| Sign-in form | "Sign in" on the Subsonic row (940, 1710) | [Dialog](04-subsonic-sign-in-form.jpg); tapping a field focuses it, `agent-device type` fills server, username and password through the IME ([filled](04-subsonic-sign-in-filled.jpg)). |
| Sign in | "Sign in" (540, 1702) | [Subsonic in use](05-subsonic-in-use.jpg). The fixture logged `ping` with the token form, then library, playlists and starred requests: [requests](fixture-requests.txt). |
| Library | sidebar, Songs | [512 songs](06-songs-512.jpg) with the duration header pinned; two flings reached [row 157](06-songs-scrolled-to-157.jpg). |
| Play a song | double tap on row 157 (540, 470) | [Playing](07-playing-row-157.jpg): the row shows the note, the bar shows cover, pause and 0:10 / 1:30. The fixture got `stream`, a `scrobble` with `submission=false`, `getLyricsBySongId` and the next track's `stream`. AudioFlinger: an active AAudio track of `app.sonora`, 0 underruns: [audio](system-audio.txt). |
| Media session and notification | `dumpsys media_session`, `dumpsys notification` | Session `Sonora` active and `PLAYING`, metadata "Opening, Aurora Lights, Fixture Album 0040", actions 823; a foreground service notification of category transport with 3 actions: [session](system-media-session.txt), [notification](system-notification-service.txt). |
| System media controls | pan from the top edge, taps on the card | [Media card](08-system-media-controls.jpg) with the cover's colour. Pause gave `PAUSED`, play gave `PLAYING`, next moved to the third track with its scrobble. |
| Screen off | `input keyevent 223`, 97 s, `input keyevent 224` | Asleep with the AAudio track active; the track advanced on its own from `s-39-2` to `s-39-3` with its scrobble and the next `stream`; the session stayed `PLAYING`. On wake Sonora was in front, showing the new track in the list and the bar. |
| Album page | tap on "First Light" (240, 1580) | [Detail](13-album-detail.jpg) with header, tracks and related albums; back returned to Home. |
| Landscape | `adb emu rotate`, as the device tool's orientation request stayed unconfirmed | [Home](14-landscape-home.jpg) with the sidebar beside the page and the player bar in one row, clear of the status bar. |
| Fullscreen player | bar button (992, 2272) | [Lyrics](09-fullscreen-lyrics.jpg) from Subsonic with the past line dimmed; the layout switcher opened the [queue](10-fullscreen-queue.jpg): now playing, "Up next", Reset and Clear. |
| System back | `agent-device back` | From fullscreen back to [Songs](11-back-from-fullscreen-returns-to-songs.jpg), from Songs to Home, and from Home to the launcher with the process alive. A menu, a dialog, a bottom sheet and the [sidebar](12-back-closes-sidebar.jpg) close first. Before this session the press [crashed](../2026-12-02-system-back/README.md). |
| Credential persistence | `open app.sonora --relaunch` | A new process signed in with the stored token without a form, fetched the library and restored the queue, paused at its position. |

## What is wrong on a phone

- A song plays on a **double tap**: the table emits `DoubleClicked` on `click_count >= 2`
  (`crates/ui/src/table/mod.rs`) and a tap only selects it.
- A row keeps the hover highlight where a fling lifted.
- List rows are about 30 dp tall and the transport and bar buttons about 32 dp across.
- The dev badge (`android/mobile`) of the title bar also shows over the fullscreen player.
