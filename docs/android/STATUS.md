# Sonora on mobile: status

Updated 2026-12-02 by the integration run on the Ubuntu VM.

## Done

- Branch `android/mobile` carries the application side onto `upstream/main` `4159e754` (commits
  `0d29ba7b` to `aba44f15`): `crates/host` (capabilities, `open_url`, media, credentials seams),
  `crates/android_host` on gpui-mobile's host-driven entry point, the Kotlin host under `android/`
  (plain `Activity` with a `SurfaceView`, input proxy, insets, Keystore, `PlaybackService` with
  `MediaSessionCompat`, notification, audio focus and wake lock), `scripts/android.py`,
  `scripts/android-testserver.py` (a made-up Subsonic server), and `open::` replaced by
  `host::open_url` everywhere.
- `sonora/src/main.rs` is a binary over `sonora::run()` in `sonora/src/lib.rs`; on Android
  `NativeBridge.nativeStart` starts GPUI's thread through `android_host::entry!`.
- Sonora uses gpui-mobile `9768b56` from `sonora/android`, with default features off.
- `state/src/remote` publishes to the Android media session through `host::MediaHost` and answers
  focus loss, focus return and headphone loss; the vault's master key is sealed with AES-GCM under
  an Android Keystore key through `host::Credentials`.
- `views::Root` pads its page by `window.insets()`; `views::system_back` closes what Escape
  closes, steps back through history, and at the root moves the task to the background; the
  title bar hides Sonora's window controls when `host::capabilities().window_controls` is false.
- Contract entries under "Needed by application" in [PLATFORM-CONTRACT.md](PLATFORM-CONTRACT.md).
- The prior Lane A run built and installed the x86_64 APK. It recorded the missing
  `android_main` symbol, startup ANR and invalid JNI global reference on API 35.
  [First launch evidence](evidence/2026-12-02-first-launch/README.md)
- `bfb2dcbc` keeps the application context alive for AAudio, loads app classes with the
  application class loader and prepares the process on a worker before GPUI starts.
- Cold-start link and appearance updates wait for GPUI. The local Subsonic fixture responds
  to both ping endpoint variants and returns playlist entries and both lyrics formats.
  [Fixture HTTP checks](evidence/2026-12-02-integration/README.md#subsonic-fixture)
- The Subsonic fixture can provide a 512-track library for scrolling and pagination checks.
  [Fixture setup and HTTP results](evidence/2026-12-02-library-fixture.md)
- The x86_64 debug build and Linux `cargo check --workspace --locked` passed. On API 35,
  Sonora stayed resumed, AAudio opened a stream, and SurfaceFlinger recorded GPUI's
  SurfaceView buffers. [Integration evidence](evidence/2026-12-02-integration/README.md)


- The debug APK includes the Android document picker with the JNI method GPUI calls. The package
  contains both native libraries and passed signature and alignment checks.
  [Document picker package check](evidence/2026-12-02-document-picker.md)

## In progress

- The aarch64-linux-android debug build runs behind the VM's cargo lock. Its log is
  `/home/appolon/android-port/target/sonora/integration-arm64-build.log`.
- The API 36 Google APIs x86_64 image is installed and the `sonora_api36` Pixel 7 AVD
  exists. The T3 device hub could not boot it after KVM access reverted.

## Next

1. Finish the ARM64 build and verify both native libraries in the debug APK.
2. Restore the T3 hub's KVM access, open `sonora_api36` with the device tools, and
   capture the Sonora root view.
3. Scroll a long list and exercise navigation and back. Sign in to the local Subsonic
   fixture at `http://10.0.2.2:4567` using the fixture's test account.
4. Play a fixture song, verify queue and lyrics, and exercise the notification controls
   and playback with the screen off. Reopen Sonora to verify credential persistence.
5. Check safe areas, input and touch targets. Confirm the
   [desktop feature comparison](FEATURES.md) on the device and close verified gaps.
6. Measure cold start to the first Sonora buffer, scrolling and player animations, and
   the number of submitted buffers during a minute at idle. Record the test conditions.

## Blockers

- The API 36 boot failed before the emulator came online. The ACL on `/dev/kvm`
  lost the `appolon` entry, and the running T3 device hub lacks group 991 even though
  `getent group kvm` shows `appolon` as a member. Root can restore access to the
  running hub with `setfacl -m u:appolon:rw /dev/kvm`. A hub started from a fresh login
  with the `kvm` group would inherit access through the group.
  [KVM diagnostics](evidence/2026-12-02-integration/api36-kvm.txt)
- The API 35 screenshot tool returned `The device hub could not complete the request`
  twice. The snapshot helper returned `adb timed out after 30000ms`.
- The prior Android playback and shell commits listed in the November reports are
  absent from both repositories and the old worktrees. Lane A rebuilt those pieces
  from the reports. [Earlier handoff](evidence/2026-12-02-first-launch/README.md)

## Unverified

- Document selection, cancellation and import through Android's system picker. Local folder
  access and document export still need an Android implementation.

- Root view content, touch, scroll, back, sign-in, playback, queue, lyrics, notification
  controls, screen-off playback, screen reader tree and keyboard on the integrated APK.
- ARM64 debug build and API 36 runtime.
- Time to the first Sonora frame. The 664 ms Activity display metric on API 35 includes
  Android's startup window and precedes GPUI's initialization.
