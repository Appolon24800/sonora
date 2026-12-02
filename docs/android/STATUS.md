# Sonora on mobile: status

Updated 2026-12-02 01:15 CET by the 22:20 Lane A run, on handing the checkout to the 01:00 Lane A
run, which was still editing `crates/android_host` and `android/` at that moment.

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
- gpui-mobile `sonora/android` is a git dependency with default features off. No `[patch]`.
- `state/src/remote` publishes to the Android media session through `host::MediaHost` and answers
  focus loss, focus return and headphone loss; the vault's master key is sealed with AES-GCM under
  an Android Keystore key through `host::Credentials`.
- `views::Root` pads its page by `window.insets()`; `views::system_back` closes what Escape
  closes, steps back through history, and at the root moves the task to the background; the
  title bar hides Sonora's window controls when `host::capabilities().window_controls` is false.
- Contract entries under "Needed by application" in [PLATFORM-CONTRACT.md](PLATFORM-CONTRACT.md).
- Observed: `cargo check -p sonora` clean for `x86_64-linux-android`; `cargo clippy -p sonora
  --all-targets` for that target clean after one `redundant_clone` fix; `cargo clippy -p host -p
  i18n --all-targets` clean on the host; the APK builds and installs; the process starts, GPUI's
  thread comes up, fonts load, the window opens and wgpu finds its adapter. See
  [evidence/2026-12-02-first-launch](evidence/2026-12-02-first-launch/README.md).

## In progress

- The 01:00 Lane A run: keeping the application context for the process (`ndk_context` holds it;
  dropping it aborts with a JNI error), loading app classes through the application's class
  loader, attaching the media host from `SonoraApplication`, and a newer gpui-mobile rev.

## Next

1. Launch again on the emulator and capture the first frame of the real root view.
2. Sign in against `scripts/android-testserver.py` (account `tester`/`tester`, server
   `http://10.0.2.2:4567` from the emulator; the debug manifest allows cleartext).
3. Playback, notification controls, screen-off and the queue and lyrics pages; record evidence.
4. `python3 scripts/android.py check` for `aarch64-linux-android` (x86_64 passes).
5. Touch targets, the keyboard, settings rows hidden through `host::capabilities()`.

## Blockers

- **The desktop check cannot run on this VM.** There is no `pkg-config`, no ALSA, fontconfig or
  Wayland development files and no nix, and no system package may be installed, so `cargo check
  --workspace` fails in the `alsa-sys` build script before reaching any Sonora crate. The desktop
  path of the split (`sonora/src/lib.rs`) is reviewed by reading only.
- **The old Android work's playback and shell sources are gone from this machine.** The commits the
  evidence reports cite (`ec48531c` to `281a6d6e`, `8cf30c9e`, `43551207`) exist in no repository
  or worktree here (checked with `git cat-file -t`, `git fsck --unreachable` and a grep for
  `AAudio`, `MediaSession`, `KeyGenParameterSpec` over every Kotlin and Rust file). The worktree the
  brief names holds the batch-1 stubs only. Everything the reports proved after batch 1 was
  rewritten from the reports.
- **No KVM for the `appolon` user.** `device_open` fails to boot an AVD; the emulator the device
  hub started at 01:00 works. A manual `-accel off` emulator takes 24 minutes to boot and crashed in
  SwiftShader.
- **Two Lane A sessions shared this checkout from 01:00 to 01:15 CET.** The later one merged
  `origin/android/mobile` into the branch (`e73e1e3b`) and continues on the uncommitted fixes.

## Unverified

- No frame seen on screen yet; touch, scrolling, navigation, sign-in, playback, the notification,
  screen-off, the queue and lyrics pages, the keyboard and safe areas have not been observed.
- aarch64-linux-android has not been checked or built.
- The Kotlin host compiled with Gradle (`compileDebugKotlin`, `assembleDebug` pass) but only
  `SonoraApplication`, `NativeBridge` and the Activity's `onCreate` path ran on the device.
- The desktop build, tests and clippy of the whole workspace (see Blockers).
