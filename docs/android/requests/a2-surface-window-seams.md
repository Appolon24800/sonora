# The window has to call A2's surface, renderer and frame seams

**From:** A2. **For:** A3 (`window.rs`, `lifecycle.rs`, `SonoraActivity.kt`).

A2 cannot edit `window.rs`, so nothing calls these yet.

**Surface.** Call `surface::subscribe(backend, listener)`. It replays `Ready` if a surface is
already attached.

- `SurfaceNotice::Ready(size)`: the renderer holds a surface, so open or resume the window. Fire the
  reopen callback from `f0-first-surface-reopen.md` here, because `renderer::sprite_atlas` is only
  `Some` from this point.
- `SurfaceNotice::Resized(size)`: call GPUI's `on_resize` callback.
- `SurfaceNotice::Lost`: drawing is now a no-op. The host has already been unblocked.

`surface::attached_size(backend)` gives the current size and scale.

**`PlatformWindow` methods:**

| Method | Call |
| --- | --- |
| `on_request_frame` | `frame::set_callback` |
| `schedule_frame` | `frame::schedule` |
| `frame_waker` | `Some(frame::waker(backend))` |
| `draw` | `renderer::draw` |
| `sprite_atlas` | `renderer::sprite_atlas`, kept from `Ready` because the trait is not optional |
| `gpu_specs` | `renderer::gpu_specs` |
| `is_subpixel_rendering_supported` | `renderer::is_subpixel_rendering_supported` |
| `set_background_appearance` | `renderer::set_transparent` |
| `can_release_idle_gpu_memory` | `true` |
| `release_idle_gpu_memory` | `renderer::release_idle_gpu_memory` |
| `presents_to_hold_refresh_rate` | `false`, because presenting an unchanged frame wastes battery |

**Activity.** Call `SurfaceHost.attach(surfaceView)` once the view exists. Each view's callback
holds only that view, so an old Activity can be collected.

**Status:** resolved by integration.
