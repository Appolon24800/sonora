# Sonora on mobile: status

Updated 2026-12-02 by Lane A (application). Updated at the end of every work session.

## Done

- Branch `android/mobile` carries the application side of the port onto `upstream/main`
  `4159e754`: `crates/host` (capabilities, `open_url`, media, audio focus, files, credentials),
  `crates/android_host` rewritten against gpui-mobile's host-driven entry point
  (`gpui_mobile::android::host`), the Kotlin host under `android/` on a plain `Activity` with a
  `SurfaceView`, `scripts/android.py`, and the `open::` calls replaced by `host::open_url`.
- `sonora/src/main.rs` became a binary over `sonora::run()` in a new `sonora/src/lib.rs`; on
  Android `NativeBridge.nativeStart` starts GPUI's thread through `android_host::entry!`.
- gpui-mobile `sonora/android` `d15749b` is a git dependency, default features off. No `[patch]`.
- The vault's master key is sealed with AES-GCM under an Android Keystore key
  (`android_host::keystore`, `KeystoreHost.kt`) through a new `host::Credentials` seam.
- System back: `views::system_back` closes what Escape closes, steps back through history, and
  at the root moves the task to the background (`android_host::leave`).
- Contract entries under "Needed by application" in [PLATFORM-CONTRACT.md](PLATFORM-CONTRACT.md).
- Type-checked for `x86_64-linux-android`: `android_host` (observed `cargo check` clean on
  2026-12-02).

## In progress

- `cargo check -p sonora` for `x86_64-linux-android`: the first pass through `sound`, `state`,
  `views` and the providers on Android.

## Next

1. Fix what the Android check reports in `sound` (cpal's AAudio host), `state` (MPRIS, Discord
   IPC, updater, soloist) and `views` (settings rows), gating each on `host::capabilities()`.
2. Media session: `state/src/remote` gets an Android `Controls` over `host::MediaHost`;
   `android_host::media` and `PlaybackService.kt` (foreground service, `MediaSessionCompat`,
   notification, audio focus, wake lock).
3. Safe-area insets in `views::Root` from `window.insets()`, and touch targets.
4. `python3 scripts/android.py check` for both targets; desktop `cargo check --workspace` and
   `cargo clippy --workspace --all-targets`.
5. Build the APK, run it on the x86_64 API 36 emulator with the device tools, and record
   evidence under `docs/android/evidence/`.

## Blockers

- **The old Android work's playback and shell sources are gone from this machine.** The brief
  and `/home/appolon/android-port/evidence-*` describe AAudio output, Keystore-sealed provider
  credentials, the foreground `PlaybackService`, audio focus, touch fixes and the phone shell
  (commits `ec48531c` to `281a6d6e`, `8cf30c9e`, `43551207`), but none of those commits exist in
  `/home/appolon/sonora/.git`, any worktree under `~/.t3/worktrees/sonora/`, or
  `/home/appolon/android-port/sonora` (checked with `git cat-file -t`, `git fsck --unreachable`
  and a grep for `AAudio`, `MediaSession`, `KeyGenParameterSpec` over every Kotlin and Rust
  file under `~/android-port`, `~/sonora` and `~/.t3/worktrees`). The worktree the brief names
  holds only the batch-1 stubs (`PlaybackService.kt` is an empty `Service`, the host modules are
  one-line comments). Everything the evidence reports proved after batch 1 is being rewritten
  from the reports, not carried.

## Unverified

- Nothing has run on a device or emulator on this branch yet.
- The Kotlin host has not been compiled (no Gradle build yet).
- aarch64-linux-android has not been checked.
- The desktop build has not been checked since the split.
