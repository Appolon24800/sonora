# Lane a2-surface: surface, renderer and frame pacing

Nothing in this lane has run on a device or emulator. The real GPU and vsync code is type-checked
only, and the Kotlin is uncompiled.

## What works in fake-host tests

All 55 `gpui_android` tests pass on x86 Linux against `FakeHost` and a scripted GPU driver.

| From | Event | Result |
| --- | --- | --- |
| Absent | Created | Pending, GPU untouched |
| Absent | Changed | Ignored |
| Absent | Destroyed | Acknowledged |
| Pending | Created | Old surface dropped, new one held |
| Pending | Usable size | Attached and Ready, or kept for retry if attach fails |
| Pending | Zero size | Stays Pending, GPU untouched |
| Pending | Destroyed | Released, then acknowledged |
| Ready | Created | Detached, released, new one Pending |
| Ready | New size | Resized, one presented frame |
| Ready | New density | Listener told, no reconfigure |
| Ready | Same size | Nothing |
| Ready | Zero size | Detached, back to Pending |
| Ready | Destroyed | Detached, released, acknowledged, then listener told |
| Ready, attach failed | New size | Used by the retry |
| Ready, attach failed | Vsync | Retries with backoff |
| Ready, attach failed | Destroyed | Released, then acknowledged |
| Ready | Device lost | Recovers with backoff, then forces a full render |
| No surface | Device lost | GPU untouched, recovers on the next surface |

The tests also cover:

- With no surface, `draw` never reaches the driver and no vsync is posted.
- Demand raised with no surface or no window is kept until one exists.
- Requests coalesce into one posted vsync, and the loop stops when demand stops.
- A failed present retries on vsync, then backs off.
- A dead backend unblocks a host waiting on `SurfaceDestroyed`.
- 100 fake background and foreground cycles release every surface. This is not the device test.

## Built but never run

- `renderer/gpu.rs`: `WgpuRenderer` creation, surface replace, resize and device recovery.
- `frame/choreographer.rs`: `AChoreographer` one-shot callbacks.
- `crates/android_host/src/surface.rs`: JNI callbacks. Each surface gets a token, so a late
  `surfaceDestroyed` from a replaced Activity cannot destroy its successor's surface.
- `SurfaceHost.kt`: uncompiled.

## What does not work yet

- No frame can reach a device until A1 gives `gpui-main` an `ALooper`. See
  `requests/a2-surface-looper-for-choreographer.md`.
- No window uses these seams until A3 wires them. See `requests/a2-surface-window-seams.md`.

## Known limits

- `cx.on_next_frame` callbacks wait while there is no surface, so background work must not rely on
  them.
- `WgpuRenderer::recover` sleeps 350 ms on `gpui-main`. A `surfaceDestroyed` arriving during
  recovery waits for it, on Android's UI thread.
- Device recovery rejects software adapters, so it may never succeed on an emulator using a
  software GPU.
- Subpixel text is off on Android, because phone panels rotate and often have no RGB stripe.
- Mailbox is requested with a Fifo fallback. Its latency and power cost are unmeasured.

## How it was verified

Run with `CARGO_BUILD_JOBS=2` through the shared lock.

| Command | Result |
| --- | --- |
| `cargo test --locked -p gpui_android --features fake-host` | 55 passed |
| `cargo clippy --locked --no-deps -p gpui_android --target <both Android targets> -- -D warnings` | Clean |
| `cargo clippy --locked --no-deps -p gpui_android --features fake-host --all-targets -- -D warnings` | Clean |
| `python3 scripts/android.py check` | Passed for both Android targets |
| `cargo clippy --locked --no-deps -p android_host --target <both Android targets> -- -D warnings` | Clean |
| `cargo check --locked -p android_host` on desktop | Passed, the crate is empty there |
| `cargo fmt -p gpui_android --check`, `rustfmt --check` on `android_host/src/surface.rs` | Clean |
| `lane-check.py a2-surface` | Passed |

`--no-deps` is needed because clippy with `-D warnings` otherwise stops on an existing
`thread_local` lint at `crates/gpui/src/window.rs:355`, outside this lane.

A desktop-wide `cargo check --workspace` was not run.

## What needs a device

- The 100-cycle background and foreground test on a real surface.
- Blur, backdrop and OpenGL ES rendering paths.
- Real device-loss recovery, surface replacement and rotation.
- Vsync pacing, including that an idle app posts no callbacks.
- The Kotlin host, JNI symbol export and `surfaceDestroyed` blocking.
