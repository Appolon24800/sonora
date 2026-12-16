# Lane a3-window: window and app lifecycle

**Nothing here has run on a device or emulator, and the Kotlin has not been compiled.** The Rust
backend is covered by fake-host tests. The JNI exports are type-checked and linted, but never loaded.

## What works in fake-host tests

- One GPUI window per process. It opens on the first surface, and a second window is refused.
- A service-only start opens no window and keeps running.
- A first surface that arrives late opens the window once.
- A surface that arrives before launch, or before `on_reopen` registers, still opens the window. The
  callback runs in a later `gpui-main` task, because GPUI holds its app borrowed while registering.
- A surface destroyed before the callback registers opens nothing.
- Activity recreation keeps the same window and does not fire reopen again.
- A window the app closed reopens on the next surface.
- Rotation, split-screen and foldable sizes update the window's size and scale. An empty surface size
  keeps the last size.
- Insets convert to logical pixels and follow a density change. Dark mode reaches the window.
- Lifecycle phases drive window activity and visibility, and repeated phases are ignored.
- Desktop window methods are safe no-ops, and prompts fall back to GPUI's in-window prompt.
- The back handler runs only while enabled. With no handler, the host is told to stop intercepting
  back, and a recreated Activity is told the current choice again.
- After the app quits, a host blocked on `SurfaceDestroyed` is released and sends report failure.

## What is written but unverified

- `SonoraActivity`, `ActivityBridge`, `InsetsHost` and `SonoraApplication`: edge-to-edge, cutouts,
  lifecycle reporting, split-screen focus, inset animation, configuration reporting and predictive back.
- The JNI exports in `crates/android_host/src/lifecycle.rs`, including that their symbols survive into
  `libsonora.so` and match the Kotlin declarations.
- `window::active` has no test, because a test cannot construct a window handle without a full open.

## What does not work yet

Each item has a request file in `docs/android/requests/`.

- **No surface on a device.** `SurfaceHost` has to attach to `SonoraActivity.surfaceParent`, so the
  window cannot open on a device until then (`a3-window-surface-seams.md`).
- **Nothing is drawn.** `draw` is a no-op and the atlas is a `HeadlessAtlas` until a2-surface connects
  the renderer (`a3-window-surface-seams.md`).
- **`cx.on_app_lifecycle` never fires and `cx.active_window()` is `None`.** The brief keeps those
  `platform.rs` methods out of this lane (`a3-window-platform-hooks.md`).
- **The app cannot handle back.** `Port::send` drops `SetBackEnabled` (`a3-window-host-commands.md`),
  and GPUI's `Window` has no back API (`a3-window-back-api.md`). The system handles back until then.
- **Input and keyboard are not connected.** The seams for a4-input and a5-ime exist in `window.rs`.

Also not done: the Activity does not forward `VIEW` intents as `HostEvent::OpenUrls`, so deep links
and opened files do nothing yet. Configuration changes missing from the manifest's `configChanges`,
such as `colorMode` or `mcc`, still recreate the Activity, which the window survives.

## Changes outside the lane's usual paths

`platform.rs` changed in two places, under the brief's exception: `on_reopen` stores the callback, and
`run` wraps the host's events in `window::watch_surfaces`. The wrap is what `on_reopen` needs, because
`route` sends surface events only to a2-surface and neither `route` nor `surface.rs` may change here.
The relay forwards every event unchanged and in order. It relies on the loop draining host events
before each main-thread task, which a1-loop must keep.

## How it was verified

Every cargo command ran through the shared lock, with `RUSTFLAGS=""`, `RUSTC_WRAPPER=` and
`CARGO_BUILD_JOBS=2`.

| Check | Result |
| --- | --- |
| `cargo test --locked -p gpui_android --features fake-host` | 18 passed |
| `cargo check --locked -p gpui_android`, both Android targets | passed |
| `cargo clippy --locked -p gpui_android --no-deps --all-targets -- -D warnings`, both Android targets | passed |
| The same clippy with `--features fake-host` on x86 Linux | passed |
| `python3 scripts/android.py check`, both Android targets | passed |
| `cargo clippy --locked -p android_host --no-deps --target aarch64-linux-android -- -D warnings` | passed |
| `cargo fmt --check` on `gpui_android` and `android_host` | passed |
| `lane-check.py a3-window` | passed |

Clippy uses `--no-deps` because `-D warnings` otherwise stops on an existing
`missing_const_for_thread_local` lint at `crates/gpui/src/window.rs:355`, outside this lane.

Not run: Gradle, an emulator, adb, or a desktop-wide build and test.

## What needs a device

- Launch, rotation, split-screen, a foldable, and Activity recreation with "Don't keep activities".
- A start from the playback service, followed by opening the app.
- Edge-to-edge drawing under bars and cutouts, on API 29 and on 35.
- Inset animation with the soft keyboard.
- Predictive back on API 33 and later, and `onBackPressed` below it.
