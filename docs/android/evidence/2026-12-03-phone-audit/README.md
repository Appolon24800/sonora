# Sonora phone audit

Android 15, `sonora_core` x86-64 emulator, 1080 × 2400 pixels, 420 dpi, 60 Hz. The
audit checkout starts at `android/mobile` commit `e645eccb` and uses gpui-mobile
`d2ba62f`. Playback and sign-in used the local Subsonic fixture.

## Device checks

| Check | Result |
| --- | --- |
| Home and player bar | The compact player shows the track, artist, Play or Pause, Next and fullscreen on one row. The artwork starts 42 physical pixels from the left edge, equivalent to 16 dp at this density. The bar ends above the system gesture indicator. [Before](home-before.png), [after](home-playing.png) |
| Sign-in fields | Empty submission marked all three required fields and focused the server address. The Gboard keys entered the URL, username and password. Backspace and replacement worked in the username. The password stayed masked. Gboard's Done key submitted the form, and the fixture accepted the sign-in. The form and button fit above Gboard. [Screenshot](subsonic-gboard.png) |
| Settings search and text editing | Gboard typed a query. Touch and hold selected the word. Copy, clear and paste restored the query. A tap reopened Gboard after dismissal, and a suggestion navigated to the Equalizer. [Screenshot](hold-to-edit.png) |
| Songs filter | Gboard typed `clo`. The field showed all three characters, and the 512-track fixture narrowed to 128 tracks titled Closing. The debug badge left room for the field and the filter and sort controls. [Screenshot](library-filter.png) |
| Equalizer inputs | Replaced the default profile name and saved it. Entered a negative decimal gain with Gboard. The displayed value remained at -1.5 dB after leaving the field. [Screenshot](equalizer-gain.png) |
| Session code | Filled six digits. The seventh digit left the existing code intact. Backspace removed the last digit, and another digit took its place. Cancel closed the dialog. [Screenshot](session-code.png) |
| Playback | A tap on a Home recommendation started fixture playback. Fullscreen showed the queue and a tap moved the scrubber to 1:01. Android reported an active Sonora media session. System Back returned to the workspace. [Screenshot](fullscreen-queue.png) |
| Landscape | The emulator produced a 2400 × 1080 capture. Its rotation command reported "unconfirmed," but the screenshot dimensions and layout both changed. With Gboard open, the previous build's player bar overlapped Search. The updated layout gives that space to the full input row and the first suggestion. [Before](landscape-search-before.png), [after](landscape-search-after.png) |
| Unicode search | The test keyboard sent a music emoji and two CJK characters in one edit. Search showed the CJK characters and its caret followed the full edit. The music emoji displayed a missing-glyph box in this build. [Screenshot](search-unicode.png) |

T3 reported "Android snapshot helper returned insufficient foreground app content" twice. It
advised screenshot capture, so the Sonora checks used coordinate taps and screenshots in the
same device session.

## Input coverage and desktop parity

The source audit covered shared single-line fields, numeric fields and the session code
widget. The emulator verified the representative fields above. These flows still need
their own device runs:

- Jellyfin Quick Connect, manually pasted Apple Music, Deezer and YouTube Music tokens, and
  authenticated sessions with real services.
- Powerbar, language and typeface search, integrations, custom device names and
  session server addresses, and playlist names and smart playlist rules.
- Remaining equalizer values and local tag editing. The Subsonic fixture supports browsing
  existing playlists and playback. It does not provide writable local files or a writable
  Navidrome smart playlist.

Persistent music folder access, document export, relative M3U paths, TalkBack, embedded sign-in
and protected playback still have Android platform gaps. See the [feature comparison](../../FEATURES.md).

## Build and performance checks

The x86-64 debug APK built and installed over the existing fixture installation. APK signature
verification, 16 KiB package alignment, the ARM64 compile check, and the Linux workspace check
passed. The first ARM64 benchmark build ran out of memory on the VM. The ARM64 release built and
installed on a Galaxy S21.

Five process-cold launches on the debug emulator took 1545.8, 1664.7, 1563.0, 1597.7 and
1561.5 ms to the first presented GPUI buffer. The median was 1563.0 ms. The timer starts at
Android's launch request and uses the first actual present timestamp from the new SurfaceView.
Android's initial splash and its separate Activity display metric are excluded.
Measurements used the build immediately before the debug badge spacing adjustment.

A pan and its scrolling tail on the 512-track Songs list presented 42 frames at 22.16 FPS,
with a 48.84 ms median and a 54.54 ms p95 frame interval. A one-minute observation after the
scroll had nine presents in a single 0.32 s burst with playback paused. The emulator renders
in software. These numbers describe the debug emulator run and do not establish phone speed.

## Galaxy S21 release

The S21 ran the standard `app.sonora` ARM64 release at 120 Hz during both Settings scroll
captures. Perfetto counted queued frames during touch input. After clipping Settings below
its header and removing the live blur and fade, the rate rose from 36.5 to 114.1 frames per
second. Median Vulkan submission time fell from 13.02 ms to 0.30 ms. The latest
SurfaceFlinger history showed an 8.34 ms median between presented frames during motion.
Songs scrolling was not retested on the S21.

The user reported that the S21 could not enter a Navidrome password and duplicated text
after dots in the server URL. These reports remain open. The proxy in
[`SonoraActivity.kt`](../../../../android/app/src/main/kotlin/app/sonora/host/SonoraActivity.kt)
applies composition to a separate buffer while answering cursor queries from GPUI's most
recent snapshot. The Settings account prompt uses shared
[`Credentials`](../../../../crates/views/src/shared/popups/credentials.rs) fields.
