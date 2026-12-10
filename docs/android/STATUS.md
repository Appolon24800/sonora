# Sonora on mobile: status

Updated 2026-12-10.

The Galaxy S21 has the optimized ARM64 Sonora Benchmark. The player bar reaches the screen's
edges around the camera cutout and the gesture bar, checked on the phone in both orientations
and with the keyboard open. On a touch layout there is no title bar: a drag towards the right
opens the sidebar, a tap or a drag up on the mini player opens the player, and a drag sideways
changes the song, all checked on the phone. The phone mini-player remains one row, with 16 dp of
horizontal padding on the S21. Verified both changes on the phone. The Navidrome
endpoint responds, but the device snapshot helper could not fill Sonora's login
form.

## Done

- Branch `android/mobile` carries the application side onto `upstream/main` `4159e754`: `crates/host`
  (capabilities, `open_url`, media, credentials seams), `crates/android_host` on gpui-mobile's
  host-driven entry point, the Kotlin host under `android/` (plain `Activity` with a `SurfaceView`,
  input proxy, insets, Keystore, `PlaybackService` with `MediaSessionCompat`, notification, audio
  focus and wake lock), `scripts/android.py`, `scripts/android-testserver.py` (a made-up Subsonic
  server), and `open::` replaced by `host::open_url` everywhere.
- `sonora/src/main.rs` is a binary over `sonora::run()` in `sonora/src/lib.rs`; on Android
  `NativeBridge.nativeStart` starts GPUI's thread through `android_host::entry!`.
- Sonora pins gpui-mobile, GPUI and wgpu to commits on Appolon's forks. `a9c9dc5c` adds the
  host hooks: `host::set_insets` with the keyboard apart from the system bars, `host::lifecycle`
  and `host::trim_memory` from the Activity and Application, the focused document, selection and
  keyboard options for the IME (`gpuiConfigureIme`, `gpuiPublishImeState`), and masked text for
  password fields. Typed text reached the Subsonic form on the emulator.
  [Host input checks](evidence/2026-12-02-host-input.md)
- `state/src/remote` publishes to the Android media session through `host::MediaHost` and answers
  focus loss, focus return and headphone loss; the vault's master key is sealed with AES-GCM under
  an Android Keystore key through `host::Credentials`.
- `views::Root` pads its page for the keyboard alone. The title bar's ground runs into the
  cutout's room and the player bar's over the system bar's, each keeping its controls clear, and
  the rest of the page keeps clear of every inset
  ([evidence](evidence/2026-12-09-edge-to-edge-bars/README.md)). The title bar hides Sonora's
  window controls when `host::capabilities().window_controls` is false. Contract entries under
  "Needed by application" in [PLATFORM-CONTRACT.md](PLATFORM-CONTRACT.md).
- A touch layout has no title bar. A drag towards the right over a page pulls the sidebar out,
  which slides on a spring, settles the way a flick goes and otherwise past halfway, and keeps
  the speed of the finger. A flick on the open sidebar closes it
  ([evidence](evidence/2026-12-10-flick-gestures/README.md)). A page's tools stand in
  a strip at the top right. The mini player opens on a tap on the song or a drag up, and a drag
  left or right sends the song off that side before the song changes and the next or previous
  one comes in from the other side. Every layout has an Account and settings category in the
  sidebar, and `Chrome::crown` says how much room the title bar takes where there is one
  ([evidence](evidence/2026-12-10-touch-navigation/README.md)). On the S21 the song change and
  the drawer's slide have a median frame gap of 8 ms. Home under a finger draws 95 to 97 frames
  a second, with a 95th percentile gap of 14 to 17 ms, so it does not hold 120 fps.
- The player draws in about a third of the GPU work it did and keeps every pixel. Fragment
  shaders read their record once per vertex, each layer composite runs the shader for its own
  case, a frame-level layer that does not blur is kept while what it drew is unchanged, and the
  visualizer's box stands only as tall as its wave. On the S21 the lyrics view holds 120 Hz while
  its lines are still and the artwork view holds it in a quiet passage
  ([evidence](evidence/2026-12-10-player-gpu-time/README.md)). gpui `perf/frame-reuse` is at
  `b989394` and gpui-mobile `sonora/fullscreen-renderer` at `c4e91c1`. The host paces frames
  by the refresh interval its vsync thread measures, so a frame between one and two refreshes
  long no longer waits for every other vsync
  ([evidence](evidence/2026-12-10-flick-gestures/README.md)).
- `1c83dfa9` and `4e98581d` make system back work: the Kotlin entry point links in every build
  variant, and back closes what the page closes, a covering sidebar, a menu or a form, then steps
  through history, and moves the task to the background at the root.
  [Back checks](evidence/2026-12-02-system-back/README.md)
- **The real root view ran on the API 35 emulator** (`sonora_core`, x86_64 debug APK): Home with
  covers, the sidebar drawer, settings, sign-in to the local Subsonic fixture through the IME, the
  512-track Songs page scrolled by flings, playback with an active AAudio track, the media session
  and its system media card (pause, play, next), the foreground notification, 97 s of playback with
  the screen off and the track advancing, the fullscreen player's synced lyrics and queue, an
  album page, landscape, and the stored session after a relaunch.
  [Device checks and screenshots](evidence/2026-12-02-root-view/README.md)
- Performance of the debug build on that emulator, with the method: cold start to the first GPUI
  buffer 1817 ms median over five launches, scrolling about every 50 ms, fullscreen opening and
  closing, **0 buffers in 67 s idle with playback paused** and one every 500 ms while playing.
  [Measurements](evidence/2026-12-02-api35-performance.md)
- The debug APK bundles both ARM64 and x86_64, the adaptive launcher icon, the Android system
  clipboard, the document picker entry point and a home-screen media widget.
- The x86_64 and aarch64 Android checks and the Linux `cargo check --workspace --locked` pass at
  `4e98581d`.
- `da0b8fdc` plays a table song on a tap, toggles it on a second tap, and opens the row menu
  on a hold. On API 35 a fling left playback paused with no lingering row hover. Albums,
  Artists, Playlists, Song details, Recents, fixture search and Songs scroll restoration
  worked on the same AVD. The x86_64 APK build, ARM64 check and Linux workspace check passed.
  [Touch and browsing checks](evidence/2026-12-02-touch-tables/README.md)
- An accepted emulator call gave Sonora `LOSS_TRANSIENT` and paused the current song.
  Playback resumed at the paused position after the call ended.
  [Audio focus check](evidence/2026-12-02-touch-tables/README.md#final-build)
- GPUI debug builds open on the API 36 emulator. The Android renderer omits Vulkan debug
  object labels because the emulator driver crashes when it names an object.
  [Crash analysis](evidence/2026-12-02-api36-vulkan-crash.md)

## In progress

- `e645eccb` sets a 48 dp minimum for table rows and phone-width player controls and hides
  the fullscreen debug badge on touch layouts. The x86_64 APK and Linux workspace check
  passed on the prior platform pin. Touch targets still need a device check on API 35.
- `58b948fe` moves session restore and the media command handler ahead of the first surface.
  The widget keeps a Play button before the session is ready. Playback after process death from
  the widget still needs a device check.
- Platform commits `63dc10c`, `d529288` and `873a533` use Android's refresh-rate callback,
  handle deferred NativeActivity lifecycle events before sleeping, and skip frame requests
  while a surface is detached. gpui-mobile passed 46 host tests and Android compile checks.
  The Sonora APK still needs pacing measurements with the newer platform pin.

## Next

1. Verify the phone touch targets on API 35. Choose compact rows, try the outer edges of
   the transport and fullscreen buttons, open the player tabs.
2. Verify `58b948fe` in the API 35 APK. Resume a saved fixture queue from the widget after
   process death, confirm the media session plays without a Sonora Activity and then open
   the app while it is playing.
3. Check detail-page scroll restoration, queue reorder, permanent audio focus loss,
   denied focus, headphone loss, the widget in the launcher, and choosing
   and cancelling a file in the document picker.
4. Select an on-screen keyboard on `sonora_core` before opening Sonora with `--no-test-ime`.
   The flag keeps the previously selected IME. Check composition, keyboard insets, the return
   action and the clipboard in both directions. Repeat the keyboard check on API 29.
5. Repeat the measurements on the ARM64 build and on a device with a GPU; the first buffer waits
   640 ms on the first shaders and layout after the device exists, and a release build is the
   first thing to measure there.
6. Turn the `a11y` feature back on once the platform lane guards its bridge against Android
   switching accessibility off, then walk the app with TalkBack.
7. Document export and persistent music folder grants through Android's Storage Access Framework.
8. State-dependent predictive back: register the `OnBackInvokedCallback` only while the app
   handles back ("System back state" in the contract).
9. Check cold restore with offline mode enabled. The offline startup observer starts an engine
   for downloads, while the saved queue is adopted from the signed-in path.
10. Seal provider credentials with the Android Keystore. The vault key already uses it, while
    provider sign-ins still use the app's private account files.
11. Bring the rest of the player to 120 fps on the S21 at its held GPU clock: the artwork view in
    a loud passage, opening and closing the player, and the frames that move the lyrics to the
    next verse. Each takes more than one refresh of GPU and CPU time
    ([where it goes](evidence/2026-12-10-player-gpu-time/README.md#what-the-remaining-time-is)).

## Blockers

- **The screen reader bridge panics with accessibility off.** With gpui-mobile's `a11y` feature
  on, `accesskit_android` unwraps `requestSendAccessibilityEvent`, which throws
  `IllegalStateException: Accessibility off` once the device tool's snapshot has switched
  accessibility off again after querying the delegate; a reader switched off on a device does the
  same. `android_host` keeps the feature off. The fix belongs to the platform lane.
  [Crash analysis](evidence/2026-12-02-a11y-access-off/README.md)
- `agent-device` has no media button, power or working orientation command for a phone emulator:
  `tv-remote` is refused, so media buttons went untested, and the screen was put off and rotated
  with `adb shell input keyevent 223`/`224` and `adb emu rotate`.
- The snapshot helper returned insufficient foreground content in Sonora with the accessibility
  bridge off. The launcher widget picker opened, but the device tool flagged launcher input as
  leaving the Sonora session and could not open the launcher as its target.
  [Device tool results](evidence/2026-12-02-touch-tables/README.md)
- Resolved, kept for the record: the API 36 boot failed twice because `/dev/kvm` lost the
  `appolon` ACL entry. `/etc/udev/rules.d/99-kvm-appolon.rules` now gives the device to group
  `appolon`; every process of the user opens it. The API 35 screenshot tool also failed before
  this session and works now.
  [Latest KVM diagnostics](evidence/2026-12-02-media-clipboard/README.md#api-36-device)
- The prior Android playback and shell commits listed in the November reports are absent from both
  repositories and the old worktrees. Lane A rebuilt those pieces from the reports.
  [Earlier handoff](evidence/2026-12-02-first-launch/README.md)

## Unverified

- The player's frame times on the Pixel 10a, which was not attached. The S21 figures are in
  [the GPU time evidence](evidence/2026-12-10-player-gpu-time/README.md).
- The updated gpui-mobile host waits for each surface release and uses the new density after
  recreation. The minimal example's host Activity can now find its native library. Verify a fresh
  host launch, then repeat recreation, cold-start and frame pacing checks after Sonora updates
  its platform pin. See [platform status](https://github.com/Appolon24800/gpui-mobile/blob/sonora/android/SONORA-STATUS.md).
- Cold-start timings on the optimized ARM64 build.
- Headphone and media buttons, permanent audio focus loss, and the pause when Android denies
  focus. A composing keyboard, the return key's submit action, keyboard insets and the clipboard in
  both directions.
- The home-screen widget in the launcher and after process death. Document selection, cancellation
  and import through Android's system picker. Local folder access and document export still need
  an Android implementation.
- The screen reader tree, memory warnings and the lifecycle phases beyond the app surviving them:
  none of the three produced a visible effect on the emulator.
