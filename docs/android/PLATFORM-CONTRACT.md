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

Baseline: gpui-mobile `sonora/android` at `6cfc2b5`, which builds against the gpui rev Sonora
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
| surface in | `host::surface_created(window: ndk::native_window::NativeWindow, scale: f32)` | Call from `surfaceCreated` and `surfaceChanged`. `scale` is density (physical px per logical px). A repeat of the surface already held updates its size and density. | available |
| surface out | `host::surface_destroyed()` | Call from `surfaceDestroyed`. Waits up to 2 s for the render thread to acknowledge this request after processing any earlier surface callbacks. The renderer and its atlas stay alive for the next surface. | available |
| start before a surface | `host::start_before_surface_with_assets(assets: impl AssetSource, launch: impl FnOnce(&mut App) + Send + 'static)` | For a process the system starts with no Activity (media button, widget, job). Same as `start`, but `launch` runs on the render thread at once. `cx.open_window` answers `Err` until a surface exists. The first start call sets both the asset source and launch callback. | available |
| surface ready | `host::on_surface_ready(f: impl FnOnce(&mut App) + Send + 'static)` | Queues `f` to run once on GPUI's thread as soon as the first surface opened the native window, outside any window update: the app opens its window there. A call made after the window exists runs `f` at the next loop iteration. | available |
| resume / pause | `host::resumed()`, `host::paused()` | Map to `AppLifecyclePhase::Active` and `Inactive`, and toggle window activity. | available |
| touch | `host::motion_event(action: u32, action_index: usize, pointers: &[Pointer]) -> bool` | `action` is `getActionMasked()`. Returns `false` when the touch lands on a platform view. | available |
| key | `host::key(key_code: i32, action: i32, meta_state: i32)` | `action` 0 is down, 1 is up. | available |
| IME edit | `host::ime_event(session: u64, kind: i32, text: String, start: usize, end: usize)` | Queues an edit from a host `InputConnection` for the next frame. Kinds are 0 composing, 1 commit, 2 delete-surrounding, 3 delete in code points, 4 dismiss, 5 set selection and 6 submit. | available |
| lifecycle phase | `host::lifecycle(phase: gpui::AppLifecyclePhase)` | Report every `Activity` phase: `onStart` → `Foreground`, `onResume` → `Active`, `onPause` → `Inactive`, `onStop` → `Background`, `onDestroy` → `Disconnected`. A repeat of the current phase does nothing. Drives `cx.on_app_lifecycle`. | available |
| memory warning | `host::trim_memory(level: u32)` | Forwards `onTrimMemory(level)` to `cx.on_memory_warning` at levels of 10 and above, excluding `TRIM_MEMORY_UI_HIDDEN` (20). | available |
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
| lifecycle | `cx.on_app_lifecycle(\|phase, cx\| ...) -> Subscription` (gpui `App` API) | gpui-mobile implements `Platform::on_app_lifecycle` from the host's `host::lifecycle`, `resumed` and `paused`, and on the `android-activity` path from `Start`, `Resume`, `Pause`, `Stop` and `Destroy`. Callbacks run on the GPUI thread outside any window update. A phase the host reported before GPUI registered its callback, as `Foreground` and `Active` before the first surface, is delivered once GPUI registers. Keep the `Subscription`. | available |
| memory | `cx.on_memory_warning(\|cx\| ...) -> Subscription` (gpui `App` API) | From `host::trim_memory` and, on the `android-activity` path, from `MainEvent::LowMemory`. | available |

### Insets

| Name | Signature | Semantics | Status |
| --- | --- | --- | --- |
| read | `window.insets() -> gpui::WindowInsets` | `safe_area` is the larger, per edge, of what the content rect leaves free and the system bars plus cutout (`getInsets(systemBars() \| displayCutout())` on API 30+, so the keyboard never raises it). `ime` is the keyboard (`WindowInsets.Type.ime()` on API 30+; before that the keyboard is part of the system window insets, so it lands in `safe_area.bottom`). Both in logical px. | available |
| change | `window.on_insets_changed(\|insets\| ...)` (gpui `Window` API, `PlatformWindow::on_insets_changed`) | Fires when `safe_area` or `ime` changes, with the new value. Exact at rest. | available |
| host report | `host::set_insets(safe_area, ime)` | Each parameter is `(left, top, right, bottom)` in physical pixels. The render thread applies the latest report, including when a surface first attaches. | available |
| visible viewport | `window.visual_viewport_bounds()` | Full window, shrunk by the `ime` edges while the keyboard shows. Not shrunk when the window itself resized for the keyboard (`adjustResize`): open, see "Unverified". | available |
| keyboard height | `gpui_mobile::keyboard_height() -> f32` | Logical px of the keyboard's bottom edge; `0.0` when hidden. Set whenever the `ime` inset changes. | available |

### Configuration changes

For a host that handles a configuration change without recreating its Activity. One that recreates it needs nothing here: a new surface arrives with its density, and the app reads dark mode, font scale and locale itself at launch.

| Name | Signature | Semantics | Status |
| --- | --- | --- | --- |
| configuration change | `host::configuration_changed(Configuration { dark, density, font_scale, locale })`, every field an `Option` | Call on the Java UI thread from `onConfigurationChanged`. `dark` reaches `Window::on_appearance_changed`. `density` (physical px per logical px) becomes the window's scale factor, and GPUI lays the window out again as for a resize. `font_scale` is kept for `gpui_mobile::font_scale()` and `locale` (a language tag such as `en-US`) for `gpui_mobile::locale()` and a keyboard layout change; both come with one forced frame, so views that read them in `render` pick the change up. The example's `GpuiHostActivity.onConfigurationChanged` is the reference. | available |

### Soft keyboard

| Name | Signature | Semantics | Status |
| --- | --- | --- | --- |
| show / hide | `gpui_mobile::show_keyboard()`, `gpui_mobile::hide_keyboard()`, and `window.request_virtual_keyboard()`, `window.dismiss_virtual_keyboard()` | Show calls `gpuiShowKeyboard(int kind, long session)` on the Activity; hide calls `gpuiHideKeyboard(long session)`. Requires an Activity with those methods (`GpuiInputActivity` in the example is the reference). | available |
| focus | automatic | `PlatformWindow::text_input_state_changed` shows the keyboard when a GPUI text input gains focus and hides it when focus is lost. | available |
| keyboard options | `gpuiConfigureIme(int autocorrect, int autocapitalize, int suggestions, int action)` on the Activity | Called when the focused input's `TextInputConfiguration` changes (`PlatformWindow::set_text_input_configuration`). `autocapitalize`: 0 none, 1 words, 2 sentences, 3 characters. `action`: 0 unspecified, 1 enter, 2 done, 3 go, 4 next, 5 previous, 6 search, 7 send. `GpuiInputActivity` maps them onto the editor's input type and IME options; an Activity without the method keeps its defaults. | available |
| document access | `gpuiPublishImeState(String text, int selStart, int selEnd, int composingStart, int composingEnd)` on the Activity | After drawing, the platform reads the focused document through the input handler and publishes changes. Offsets are in UTF-16 units. Both composing offsets are -1 when no composition is active. The platform publishes the document again when the keyboard opens a new connection. | available |

### Accessibility

| Name | Signature | Semantics | Status |
| --- | --- | --- | --- |
| tree | `PlatformWindow::a11y_init(A11yCallbacks)`, `a11y_tree_update(accesskit::TreeUpdate)`, `a11y_update_window_bounds()` | gpui calls these itself at window creation and after every frame while a screen reader is active. gpui-mobile (Cargo feature `a11y`, off by default and pending in Sonora) bridges them to Android through `accesskit_android` 0.7 with its embedded delegate, injected into the Activity's decor view. Node bounds are already physical px in GPUI's tree, and the delegate adds the decor view's screen position. Nodes need `.id()` and `.role()` and an `aria_label`. The bridge lives as long as the GPUI window and follows a recreated Activity: a new decor view gets a new delegate, GPUI is told the reader deactivated, and the reader's next query activates the new one. No deactivation signal from Android: after a reader turns off, updates are ignored until a query comes. | available |

### Clipboard

| Name | Signature | Semantics | Status |
| --- | --- | --- | --- |
| Android clipboard | `Platform::read_from_clipboard`, `Platform::write_to_clipboard` | Reads and writes text through Android's `ClipboardManager` when an Activity is registered. Without an Activity, GPUI uses its in-memory clipboard. The optional clipboard package shares the same system implementation. | used |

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

- Signature: `host::start_before_surface_with_assets(assets, launch)` and
  `host::on_surface_ready(open_android_window)`.
- Semantics: Sonora initializes its state and restores the session before an Activity exists.
  The first surface opens the shared Sonora window. Media and Keystore calls use the process
  JVM because GPUI's JNI accessor gets its JVM from the Activity.
- Status: `used`. The app and widget still need a device check together after process death.

### Insets

- Signature: `host::set_insets(safe_area, ime)`. Sonora reports each set of physical edges from
  `WindowInsetsCompat`, including animation progress. GPUI lays out the page with both insets.
- Status: `used`. The root pads the page for the keyboard alone. The title bar's ground runs
  into the cutout's room and the player bar's over the system bar's, each keeping its controls
  clear, and the rest of the page keeps clear of every inset. Checked on a phone with a cutout
  on API 35
  ([evidence](evidence/2026-12-09-edge-to-edge-bars/README.md)); keyboard open and close still
  need a check on API 29.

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

- Signature: `host::trim_memory(level)` delivered to `App::on_memory_warning`.
- Status: `used`. The Android application forwards `onTrimMemory` and the Activity forwards
  its lifecycle phases through `host::lifecycle`, `host::resumed` and `host::paused`.

### Credential store

- Signature: `Platform::read_credentials`, `write_credentials`, `delete_credentials` backed by
  Android Keystore.
- Semantics: `AndroidCredentialStore` is an in-memory `HashMap`, so `state::vault` loses its
  master key on every restart. Sonora seals credentials itself through `host` and a Kotlin
  Keystore helper, and `vault.rs` reads a `host::credentials()` first.
- Status: `proposed`. Workaround in use: the `host` seam.

### Accessibility

- Signature: a tree bridge to TalkBack, as `accesskit_android` gives, that survives Android
  switching accessibility off and on again while the app runs.
- Semantics: with the `a11y` feature on, Sonora panics 3.5 s after launch on an emulator with no
  reader. The device tool's snapshot runs through UiAutomation, which turns accessibility on for
  its instrumentation and queries the decor view's delegate; AccessKit then queues a
  `WINDOW_CONTENT_CHANGED` event whose `QueuedEvents::raise` unwraps
  `ViewParent.requestSendAccessibilityEvent`, and that throws `IllegalStateException:
  Accessibility off` once the instrumentation has ended. The same happens on a device when a
  reader is switched off. The bridge must skip `update_if_active` while
  `AccessibilityManager.isEnabled()` is false and re-create the adapter when a reader returns;
  since the raise runs on the UI thread inside AccessKit's own `post`, an
  `AccessibilityStateChangeListener` that drops the adapter on "off" is needed to close the race.
- Status: `proposed`. Workaround: `android_host` keeps the `a11y` feature off.
  [Evidence](evidence/2026-12-02-a11y-access-off/README.md)

### Renderer flags for a debug build

- Signature: a way to leave `InstanceFlags::DEBUG` out of the wgpu instance on Android, for
  example `InstanceFlags::from_env_or_default()` in `gpui_wgpu` (then `WGPU_DEBUG=0` set before
  the renderer starts) or a flag gpui-mobile hands to the renderer.
- Semantics: `DEBUG` enables `VK_EXT_debug_utils`, and `wgpu-hal` then names every object it
  creates. The API 36 emulator image's Vulkan driver takes `SIGSEGV` inside
  `vkSetDebugUtilsObjectNameEXT`, so every GPUI debug build dies before its first window there.
  API 35 and devices are fine, and a release build does not set the flag.
- Status: `proposed`. Workaround: device checks on `sonora_core` (API 35).
  [Evidence](evidence/2026-12-02-api36-vulkan-crash.md)

### Open links

- Semantics: `AndroidPlatform::open_url` logs.
- Status: `open_url` worked around through `host::open_url` with an `ACTION_VIEW` intent.

### Soft keyboard

- Semantics: The Activity passes the focused document and UTF-16 selection to its
  `InputConnection`. Sonora's masked fields publish substitute characters that preserve Unicode
  boundaries. The keyboard's return action dispatches a GPUI Enter key so shared forms can submit.
- Status: `used`. Composing across Activity recreation, native selection handles and
  reconversion of already committed text still need device work.
