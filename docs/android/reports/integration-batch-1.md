# Integration of batch 1: a1-loop, a2-surface, a3-window, r1-bootstrap

**Nothing here has run on a device or emulator, and the Kotlin and Gradle files have not been
compiled.** The Rust is type-checked and linted for both Android targets. Behavior claims below come
from the x86 fake-host tests, which use a scripted GPU and a hand-ticked frame clock.

Work is uncommitted, in this Sonora worktree and in `~/android-port/gpui/integration`.

## What is wired

- **Loop and frames.** `gpui-main` prepares its `ALooper` when the platform is built and parks in
  `ALooper_pollOnce` with no loop borrow held, so `AChoreographer` callbacks can run whole GPUI
  frames. A1's looper already did this, and A2's `Looper::default()` test rig is unchanged.
- **Window to renderer.** Every method in A2's table is connected: frame callback, scheduling, waker,
  draw, atlas, GPU specs, subpixel, transparency and idle GPU release.
- **Surface to window.** The window now subscribes to `surface` directly, and **A3's event relay is
  gone**. Reopen fires at `SurfaceNotice::Ready`, the first point where the renderer's atlas exists.
  `window::open` requires an attached surface for the same reason.
- **Activity.** `SonoraActivity` creates a full-size `SurfaceView` and calls `SurfaceHost.attach`.
- **Platform hooks.** `cx.on_app_lifecycle` observers fire and `cx.active_window()` works.
- **Host commands.** `Port::send` delivers `SetBackEnabled` to the Activity. Other commands are still
  logged and dropped until their lanes land.
- **HTTPS component.** Gradle resolves `org.rustls:rustls-platform-verifier`, with its version read
  from `Cargo.lock`. The group was confirmed against the Maven archive: `org/rustls/...` has a 0.2.0
  POM and AAR, and the `rustls/...` path named in the crate's README does not exist.
- **VIEW intents.** The Activity forwards a link or file through `HostEvent::OpenUrls`. It skips a
  replay from Recents and a recreated Activity's old intent.

## Fixes found while wiring

- **A closed last window quit the app.** Sonora's `on_window_closed` and GPUI's default quit mode both
  quit, which would end playback on Android. Android now uses `QuitMode::Explicit` and stays alive
  with no window. Both changes are compile-time gated, so desktop logic is unchanged.
- **A3's window tests could pass without finishing.** `run_app` did not check that its script ended,
  so `a_closed_window_reopens_on_the_next_surface` stopped at that quit and still passed. `run_app`
  now fails if the app quits early.
- **A stale frame callback could return.** A window closed during its own frame would have had its
  callback put back. `frame::clear_callback` and a generation check prevent this.
- **`--all-targets` failed on Android.** A2's test modules needed `FakeHost` without being gated on
  `fake-host`. They now match the other modules.

## Decisions to review

- **`window_handle` stays unavailable**, although `a3-window-surface-seams.md` suggested borrowing the
  surface. Android can destroy a surface on any loop turn, so a borrowed handle could not stay valid
  for its promised lifetime. Nothing on Android calls it, and the renderer holds the surface itself.
- **`HostEvent::OpenUrls` stops at `services::on_open_urls`**, which a6-services still has to connect.
  The Activity is exported, so any app can send it a URL. a6-services must validate `file:` and
  `content:` URLs before acting on them.

## Contract and manifest changes

- No public contract signature changed. `contract.rs`, `fake.rs` and `gpui_android/src/lib.rs` are
  byte-identical to the foundation.
- `lanes.toml`, both `Cargo.lock` files and both workspace dependency lists are unchanged, apart from
  the setup step that points Sonora's `Cargo.toml` at the integration fork.
- One JNI export was added: `ActivityBridge.nativeOpenUrl`.
- `window::watch_surfaces`, which is crate-private, now takes only the backend.

## What remains open

- `a3-window-back-api.md`: `Window` has no public back API, so the app cannot handle back yet.
- `f0-gpui-long-press.md`: elements have no long-press listener.
- Input, IME, services, text fallback and accessibility belong to later lanes. Touch does nothing at
  Gate 1.

## How it was verified

Every cargo command ran in the foreground under the shared lock, with `CARGO_BUILD_JOBS=2`.

| Command | Result |
| --- | --- |
| `cargo test --locked -p gpui_android --features fake-host` | 96 passed |
| `cargo clippy --locked -p gpui_android --target <both Android targets> --all-targets --no-deps -- -D warnings` | Clean |
| `cargo clippy --locked -p gpui_android --features fake-host --all-targets --no-deps -- -D warnings` | Clean |
| `cargo fmt -p gpui_android --check` | Clean |
| `python3 scripts/android.py check`, both Android targets | Passed |
| `cargo clippy --locked -p android_host -p sonora --target <both Android targets> --no-deps -- -D warnings` | Clean |
| `cargo fmt -p android_host -p sonora --check` | Clean |
| Kotlin `external fun` names against Rust JNI exports | All 10 match by name, signatures not checked |

A throwaway test also drove the whole path through a real GPUI app on the fake host, then was removed
because this repo adds tests only on request. It covered: reopen at `Ready`, first frame reaching the
renderer, an idle window posting no vsync, invalidation drawing one frame, lifecycle observers,
`active_window`, rotation, surface loss, a new surface keeping the window, and a window closing
during its own frame.

**Not run:** Gradle, Kotlin compilation, an APK link, an emulator, adb, desktop `cargo check` or
desktop tests. Desktop `sonora` cannot build on this VM because `alsa-sys` needs a missing library.

## Checklist for the first APK and emulator run

1. **Install what the build needs.** This VM has no `gradle` and `android/` has no `gradlew`, so
   generate the wrapper with Gradle 8.9. `compileSdk` is 35, but only `android-36` and `android-37.0`
   platforms are installed, so install `platforms;android-35` or let AGP fetch it.
2. **Point Cargo at the fork you want to build.** The integration path in `Cargo.toml` must not be
   committed. Commit the fork first, then move the `gpui` and `gpui_platform` revisions.
3. **Build the library:** `python3 scripts/android.py build --target x86_64-linux-android --rust-only`.
   This is the first real link. Confirm `libsonora.so` exports all 10 `Java_app_sonora_host_*` symbols.
4. **Build the APK** with `python3 scripts/android.py build --target x86_64-linux-android`. Expect
   possible Kotlin or Gradle errors, especially in the `RustlsVersion` block.
5. **Start the API 35 emulator with a hardware GPU.** A2's device recovery rejects software adapters.
6. **Install and launch** with `python3 scripts/android.py run --target x86_64-linux-android`, with
   `adb logcat` filtered to `sonora`, `surface:`, `frame:` and `android:`.
7. **Check startup:** no `UnsatisfiedLinkError`, `gpui-main` starts, and `state.sqlite` opens under
   `files/data/sonora`.
8. **Check first pixels:** `surface:` shows no attach error, and Sonora's root view appears edge to
   edge. This is the first half of Gate 1.
9. **Check rotation:** the window keeps its state, resizes and redraws.
10. **Check background and return:** Home, then reopen. `surfaceDestroyed` must not hang, and no second
    window may open.
11. **Check Activity recreation** with "Don't keep activities" on.
12. **Check idle:** with the screen off, `gpui-main` should post no frame callbacks.
13. **Check HTTPS** through reqwest and through librespot or a websocket client.
14. **Repeat steps 6 to 13 on an arm64 phone** before calling Gate 1 passed.
