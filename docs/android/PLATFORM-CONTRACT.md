# Platform contract between Sonora and gpui-mobile

Two headings. The platform lane writes only "Provided by platform"; the application lane writes only
"Needed by application". Each entry: name, signature, semantics, status (`proposed`, `available`,
`used`). See `/home/appolon/android-port/SONORA-MOBILE.md`.

`available` means the code is on `Appolon24800/gpui-mobile` `sonora/android` and passes
`cargo check --target x86_64-linux-android` (and `aarch64-linux-android`). Whether it was also
observed running is in `SONORA-STATUS.md` in that repository, with the evidence under
`docs/android/evidence/` there. On 2026-12-01 none of the hooks ran on a device: the emulator
could not start (no KVM access for `appolon`).

`example/minimal` in that repository is the smallest app on these hooks (lifecycle, memory,
back, insets, keyboard, labelled buttons, one log line per frame). Its debug APK for
`x86_64` was built and never run; the steps are in `docs/android/evidence/2026-12-01-builds.txt`.

## Provided by platform

Baseline: gpui-mobile `sonora/android` at `d15749b`, which type-checks against the gpui rev Sonora
pins (`d5f5fe3f`). Every hook below is reached through `gpui_mobile` (`gpui_mobile::android::...`);
the gpui crate is the one Sonora pins, so `gpui::AppLifecyclePhase` and friends are the same types.

### Entry points of the host-driven path

gpui-mobile has two Android entry points. Sonora uses the host-driven one: a Kotlin `Activity` with
a `SurfaceView` feeds a process-lived render thread that owns GPUI. All functions run on the Java UI
thread unless stated, and never touch GPUI state there.

| Name | Signature | Semantics | Status |
| --- | --- | --- | --- |
| register activity | `jni::set_host_activity(env: &mut jni::Env, activity: &JObject) -> Result<(), String>` | Call from a JNI entry point in `Activity.onCreate`, every time (a recreated Activity is a new object). Records the JVM and the live Activity for IME, insets and a11y calls. No-op under `android-activity`. | available |
| start | `host::start(assets: impl AssetSource, launch: impl FnOnce(&mut App) + Send + 'static)` | Spawns the render thread once. `launch` runs on it when the first surface exists, with the `App` of an `Application::run_embedded`. `host::start_with_assets` is the same function. | available |
| surface in | `host::surface_created(window: ndk::native_window::NativeWindow, scale: f32)` | Call from `surfaceCreated` and `surfaceChanged`. `scale` is density (physical px per logical px). A repeat of the surface already held is a resize. | available |
| surface out | `host::surface_destroyed()` | Call from `surfaceDestroyed`. Blocks at most 2 s until the render thread released the surface. The renderer and its atlas stay alive for the next surface. | available |
| resume / pause | `host::resumed()`, `host::paused()` | Map to `AppLifecyclePhase::Active` and `Inactive`, and toggle window activity. | available |
| touch | `host::motion_event(action: u32, action_index: usize, pointers: &[Pointer]) -> bool` | `action` is `getActionMasked()`. Returns `false` when the touch lands on a platform view. | available |
| key | `host::key(key_code: i32, action: i32, meta_state: i32)` | `action` 0 is down, 1 is up. | available |
| IME edit | `host::ime_event(session: u64, kind: i32, text: String, start: usize, end: usize)` | Queues an edit from a host `InputConnection`; applied on the next frame. `kind`: 0 composing, 1 commit, 2 delete-surrounding, 3 delete in code points, 4 done. | available |
| lifecycle phase | `host::lifecycle(phase: gpui::AppLifecyclePhase)` | Report every `Activity` phase: `onStart` → `Foreground`, `onResume` → `Active`, `onPause` → `Inactive`, `onStop` → `Background`, `onDestroy` → `Disconnected`. A repeat of the current phase does nothing. Drives `cx.on_app_lifecycle`. | available |
| memory warning | `host::trim_memory(level: u32)` | `onTrimMemory(level)`. Fires `cx.on_memory_warning` when `level >= 10` (`TRIM_MEMORY_RUNNING_LOW`, which includes every later level). | available |
| system back | `host::back()` | The user performed the system back action (`OnBackInvokedCallback`, `onBackPressed`). See "System back". | available |
| insets changed | `host::insets_changed()` | Call from `onApplyWindowInsets` on the content view. The platform reads the root insets itself (system bars, cutout, IME) and fires `on_insets_changed` when they changed. Also run on surface in and on resume. | available |

### System back

| Name | Signature | Semantics | Status |
| --- | --- | --- | --- |
| handler | `android::back::set_handler(handler: Option<Box<dyn FnMut()>>)` | The closure to run when the user goes back and the app can go back. Called on the GPUI thread, outside any window update; it gets no `App`, so capture an `AsyncApp` (`cx.to_async()`) and call `update` on it. `None` removes it. `PlatformWindow::set_back_handler` feeds the same slot. | available |
| can go back | `android::back::set_enabled(enabled: bool)`, `android::back::is_enabled() -> bool` | Whether the app would handle back right now (navigation depth > 0). Also forwarded to `gpuiSetBackEnabled(boolean)` on the Activity when it has that method; `GpuiInputActivity` registers its `OnBackInvokedCallback` only while the app handles back. `PlatformWindow::set_back_enabled` feeds the same flag. | available |
| dispatch rule | | A back press with a handler and `enabled` calls the handler and is consumed. Otherwise the key becomes an `escape` keystroke for GPUI, as before, and an `escape` GPUI does not consume reaches the Activity, which leaves the app. When the Activity reaches `Foreground`, the last `enabled` is sent to it again. | available |

### Lifecycle and memory

| Name | Signature | Semantics | Status |
| --- | --- | --- | --- |
| lifecycle | `cx.on_app_lifecycle(\|phase, cx\| ...) -> Subscription` (gpui `App` API) | gpui-mobile implements `Platform::on_app_lifecycle` from the host's `host::lifecycle`, `resumed` and `paused`, and on the `android-activity` path from `Start`, `Resume`, `Pause`, `Stop` and `Destroy`. Callbacks run on the GPUI thread outside any window update. Keep the `Subscription`. | available |
| memory | `cx.on_memory_warning(\|cx\| ...) -> Subscription` (gpui `App` API) | From `host::trim_memory` and, on the `android-activity` path, from `MainEvent::LowMemory`. | available |

### Insets

| Name | Signature | Semantics | Status |
| --- | --- | --- | --- |
| read | `window.insets() -> gpui::WindowInsets` | `safe_area` is the larger, per edge, of what the content rect leaves free and the system bars plus cutout. `ime` is the keyboard (`WindowInsets.Type.ime()` on API 30+; before that the keyboard is part of the system window insets, so it lands in `safe_area.bottom`). Both in logical px. | available |
| change | `window.on_insets_changed(\|insets\| ...)` (gpui `Window` API, `PlatformWindow::on_insets_changed`) | Fires when `safe_area` or `ime` changes, with the new value. Exact at rest. | available |
| visible viewport | `window.visual_viewport_bounds()` | Full window, shrunk by the `ime` edges while the keyboard shows. Not shrunk when the window itself resized for the keyboard (`adjustResize`): open, see "Unverified". | available |
| keyboard height | `gpui_mobile::keyboard_height() -> f32` | Logical px of the keyboard's bottom edge; `0.0` when hidden. Set whenever the `ime` inset changes. | available |

### Soft keyboard

| Name | Signature | Semantics | Status |
| --- | --- | --- | --- |
| show / hide | `gpui_mobile::show_keyboard()`, `gpui_mobile::hide_keyboard()`, and `window.request_virtual_keyboard()`, `window.dismiss_virtual_keyboard()` | Show calls `gpuiShowKeyboard(int kind, long session)` on the Activity; hide calls `gpuiHideKeyboard(long session)`. Requires an Activity with those methods (`GpuiInputActivity` in the example is the reference). | available |
| focus | automatic | `PlatformWindow::text_input_state_changed` shows the keyboard when a GPUI text input gains focus and hides it when focus is lost. | available |
| keyboard options | `gpuiConfigureIme(int autocorrect, int autocapitalize, int suggestions, int action)` on the Activity | Called when the focused input's `TextInputConfiguration` changes (`PlatformWindow::set_text_input_configuration`). `autocapitalize`: 0 none, 1 words, 2 sentences, 3 characters. `action`: 0 unspecified, 1 enter, 2 done, 3 go, 4 next, 5 previous, 6 search, 7 send. `GpuiInputActivity` maps them onto the editor's input type and IME options; an Activity without the method keeps its defaults. | available |
| document access | `gpuiPublishImeState(String text, int selStart, int selEnd, int composingStart, int composingEnd)` on the Activity | After every frame while a text input is focused, the platform reads the document from GPUI's input handler (`text_for_range(0..)`, `selected_text_range`, `marked_text_range`) and calls this when it changed. Offsets are UTF-16 units in `text`, the whole document. `GpuiInputActivity`'s `InputConnection` answers `getTextBeforeCursor`, `getTextAfterCursor` and `getSelectedText`, the initial selection and the caps mode from it, so keyboards get the context they need for suggestions and composing. | available |

### Accessibility

| Name | Signature | Semantics | Status |
| --- | --- | --- | --- |
| tree | `PlatformWindow::a11y_init(A11yCallbacks)`, `a11y_tree_update(accesskit::TreeUpdate)`, `a11y_update_window_bounds()` | gpui calls these itself at window creation and after every frame while a screen reader is active. gpui-mobile (Cargo feature `a11y`, off by default; Sonora enables it) bridges them to Android through `accesskit_android` 0.7 with its embedded delegate, injected into the Activity's decor view. Node bounds are already physical px in GPUI's tree, and the delegate adds the decor view's screen position. Nodes need `.id()` and `.role()` and an `aria_label`. No deactivation signal: after a reader turns off, updates are ignored. | available |

### Surface loss and recreation

| Name | Signature | Semantics | Status |
| --- | --- | --- | --- |
| surface swap | `host::surface_destroyed()` then `host::surface_created(..)` | The `AndroidWindow` keeps its renderer (atlas included) while the surface is gone; the next surface re-attaches to it (`WgpuRenderer::replace_surface` or `recover`). One forced full repaint follows, then demand pacing resumes. GPUI's scene cache and texture ids stay valid. | available |
| activity recreation | `set_host_activity` again, then the surface calls | The render thread, the platform and the GPUI `App` survive. The keyboard request is replayed if one was showing. | available |

### Performance

| Name | Signature | Semantics | Status |
| --- | --- | --- | --- |
| frame pacing | internal | One frame per `AChoreographer` vsync that GPUI asked for; demand folds into a posted callback; no wake-up while idle beyond delayed tasks (at most one per second). | available |
| high refresh | internal | `ANativeWindow_setFrameRate(120)` on API 30+, by `dlsym` so older devices still load. | available |

## Needed by application

Baseline reviewed: gpui-mobile `sonora/android` at `d15749b`, through its host-driven entry point
(`gpui_mobile::android::host`), which runs GPUI on a thread that outlives every Activity. Sonora
uses that path because `android-activity` spawns a new native thread per Activity and a recreated
Activity shows a black screen (`host.rs` says so), which a music player in the background meets
whenever the system reclaims its Activity.

### `start` before a surface

- Signature: `host::start_with_assets(assets, launch)` keeps its shape; `launch` runs on GPUI's
  thread as soon as `start` is called, with no window, and the first surface only opens one.
- Semantics: today `launch` waits for the first surface, so a process that the system starts for
  a media button, with no Activity, never builds the app. Sonora needs its state, session restore
  and playback to exist from process start. `cx.open_window` would answer `Err` until a surface
  exists, which Sonora already tolerates.
- Status: `proposed`. Workaround: none; a media button with no Activity does nothing.

### Insets

- Signature: `host::insets_changed(safe_area: Edges, ime: Edges)`, physical pixels, both from
  `WindowInsetsCompat`, with `ime` apart so the page can keep its bottom bar under the keyboard.
- Semantics: forwards to `AndroidWindow::update_safe_area` on GPUI's thread, which fires
  `Window::on_insets_changed`. Today Sonora's `InsetsHost` calls it through
  `jni::platform().primary_window()`, and merges the keyboard into the bottom edge, so GPUI sees
  one safe area and a page cannot tell the keyboard from the navigation bar.
- Status: `proposed`. Workaround in use: the direct call above.

### Configuration changes

- Signature: `host::configuration_changed(dark: bool, density: f32, font_scale: f32, locale: String)`.
- Semantics: `dark` reaches `Window::on_appearance_changed`; the rest lets the text system and
  the layout re-measure. Today Sonora calls `AndroidWindow::set_appearance` itself for dark mode,
  and density, font scale and locale changes do nothing until the Activity is recreated.
- Status: `proposed`. Workaround in use: `set_appearance` for dark mode only.

### System back state

- Signature: `host::set_back_enabled(bool)`, read by the Kotlin side to register its
  `OnBackInvokedCallback` only while the app has something to close or any history.
- Semantics: with the callback unregistered at the root, Android animates the gesture as leaving
  the app. Today Sonora registers the callback for the Activity's whole life and moves the task
  to the background itself when back reaches the root, so the gesture shows no preview.
- Status: `proposed`. Workaround in use: always registered, `moveTaskToBack` at the root.

### Memory warnings

- Signature: `host::low_memory()` delivered to `App::on_memory_warning`.
- Semantics: the host path has no `MainEvent::LowMemory`, so Sonora's caches are never asked to
  shrink. The `android-activity` path logs it and does nothing either.
- Status: `proposed`. Workaround: none.

### Credential store

- Signature: `Platform::read_credentials`, `write_credentials`, `delete_credentials` backed by
  Android Keystore.
- Semantics: `AndroidCredentialStore` is an in-memory `HashMap`, so `state::vault` loses its
  master key on every restart. Sonora seals credentials itself through `host` and a Kotlin
  Keystore helper, and `vault.rs` reads a `host::credentials()` first.
- Status: `proposed`. Workaround in use: the `host` seam.

### Accessibility

- Signature: a tree bridge to TalkBack, as `accesskit_android` would give.
- Status: `proposed`. Workaround: none; the app is invisible to screen readers.

### Open links and clipboard

- Semantics: `AndroidPlatform::open_url` logs, and the clipboard is a process-local string.
- Status: `open_url` worked around through `host::open_url` with an `ACTION_VIEW` intent.
  Clipboard: `proposed`, no workaround.

### Soft keyboard

- Semantics: Sonora ships the `InputProxy` from the example's `GpuiInputActivity` on a plain
  Activity, and routes its `nativeIme` through `host::ime_event`. Rich text input (surrounding
  text, selection handles, composing across activities) stays as the README lists it: not done.
- Status: `used` as is.
