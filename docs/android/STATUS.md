# Sonora on mobile: status

Updated 2026-12-03.

The December 3 audit covers Gboard input, padding and playback on the Android 15 emulator.
It also records the Settings scroll measurements from the ARM64 release on a Galaxy S21.
[Results and screenshots](evidence/2026-12-03-phone-audit/README.md)

## Done

- Branch `android/mobile` carries the application side onto `upstream/main` `4159e754`: `crates/host`
  (capabilities, `open_url`, media, credentials seams), `crates/android_host` on gpui-mobile's
  host-driven entry point, the Kotlin host under `android/` (plain `Activity` with a `SurfaceView`,
  input proxy, insets, Keystore, `PlaybackService` with `MediaSessionCompat`, notification, audio
  focus and wake lock), `scripts/android.py`, `scripts/android-testserver.py` (a made-up Subsonic
  server), and `open::` replaced by `host::open_url` everywhere.
- `sonora/src/main.rs` is a binary over `sonora::run()` in `sonora/src/lib.rs`; on Android
  `NativeBridge.nativeStart` starts GPUI's thread through `android_host::entry!`.
- Sonora uses gpui-mobile `7960682` from `sonora/android`, default features off. `a9c9dc5c` adds the
  host hooks: `host::set_insets` with the keyboard apart from the system bars, `host::lifecycle`
  and `host::trim_memory` from the Activity and Application, the focused document, selection and
  keyboard options for the IME (`gpuiConfigureIme`, `gpuiPublishImeState`), and masked text for
  password fields. Typed text reached the Subsonic form on the emulator.
  [Host input checks](evidence/2026-12-02-host-input.md)
- `state/src/remote` publishes to the Android media session through `host::MediaHost` and answers
  focus loss, focus return and headphone loss; the vault's master key is sealed with AES-GCM under
  an Android Keystore key through `host::Credentials`.
- `views::Root` pads its page by `window.insets()`; the title bar hides Sonora's window controls
  when `host::capabilities().window_controls` is false. Contract entries under "Needed by
  application" in [PLATFORM-CONTRACT.md](PLATFORM-CONTRACT.md).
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

## Open issues

- On the Galaxy S21, the user reported that the Navidrome password field refused typing and
  that typing dots in the server address duplicated text. The emulator's Gboard fixture run
  passed. The S21 keyboard and the sequence of composition and commit calls still need to be
  reproduced with a fixture address and password.

## Next

1. Touch targets on a phone: list rows are about 30 dp and the transport and bar buttons about
   32 dp across. Read the minimum hit size from `Room` and the metrics; hide the dev badge of the
   title bar over the fullscreen player.
2. Adopt gpui-mobile `3212347` (`host::start_before_surface`, `host::on_surface_ready`, the bridge
   across Activity recreation) and start playback from the widget after process death, the
   "`start` before a surface" entry of the contract.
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

## Blockers

- **A GPUI debug build cannot render on `sonora_api36`.** The API 36 image's Vulkan driver
  (`vulkan.ranchu.so`) takes `SIGSEGV` inside `vkSetDebugUtilsObjectNameEXT`, which `wgpu-hal`
  calls for every object once `InstanceFlags::DEBUG` is set, as it is in any debug build. The
  process dies 3.4 s after start, before the first window. Use `sonora_core` (API 35); a fix needs
  `gpui_wgpu` to read `InstanceFlags::from_env_or_default()` (then `WGPU_DEBUG=0` on Android) or a
  release build. [Crash analysis](evidence/2026-12-02-api36-vulkan-crash.md)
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

- The updated gpui-mobile host waits for each surface release and uses the new density after
  recreation. The minimal example's host Activity can now find its native library. Verify a fresh
  host launch, then repeat recreation, cold-start and frame pacing checks after Sonora updates
  its platform pin. See [platform status](https://github.com/Appolon24800/gpui-mobile/blob/sonora/android/SONORA-STATUS.md).
- API 36 runtime, ARM64 cold start and Songs scrolling on a physical device. The ARM64 release
  ran on a Galaxy S21 and Settings scrolling was measured there.
- Headphone and media buttons, permanent audio focus loss, and the pause when Android denies
  focus. A composing keyboard, the return key's submit action, keyboard insets and the clipboard in
  both directions.
- The home-screen widget in the launcher and after process death. Document selection, cancellation
  and import through Android's system picker. Local folder access and document export still need
  an Android implementation.
- The screen reader tree, memory warnings and the lifecycle phases beyond the app surviving them:
  none of the three produced a visible effect on the emulator.
