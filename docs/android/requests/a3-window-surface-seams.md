# How the surface, input and keyboard lanes connect to the window

**From:** a3-window. **For:** a2-surface, a4-input, a5-ime and the integrator.

**a2-surface, Kotlin:** `SonoraActivity.surfaceParent` is an empty `FrameLayout`. No surface exists
on a device until `SurfaceHost` adds its `SurfaceView` there. Call it from `SonoraActivity.onCreate`,
after `setContentView`, for example `SurfaceHost.attach(surfaceParent)`.

**a2-surface, Rust:** in `crates/gpui_android/src/window.rs`:

- `draw` is a no-op and `gpu_specs` returns `None`. Connect both to the renderer.
- `sprite_atlas` returns a `HeadlessAtlas`. Return the renderer's atlas.
- `window_handle` reports unavailable. Borrow the current `NativeSurface`.
- Call `window::request_frame` from the frame clock.
- `window::watch_surfaces` relays host events so the window can see surface changes, because `route`
  does not tell it. If `route` gains a direct call, the relay can go.

**a1-loop:** the reopen path relies on the loop draining host events before each main-thread task, so
a surface reaches a2-surface before the window opens on it. Keep that order.

**a4-input:** deliver events with `window::dispatch_input` and hover with `window::set_hovered`.
`mouse_position`, `modifiers` and `capslock` return defaults until connected.

**a5-ime:** the focused handler is in `backend.window.input_handler`. `update_ime_position` is a no-op.

**Status:** resolved by integration.
