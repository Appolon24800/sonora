# Platform contract between Sonora and gpui-mobile

Two headings. The platform lane writes only "Provided by platform"; the application lane writes only
"Needed by application". Each entry: name, signature, semantics, status (`proposed`, `available`,
`used`). See `/home/appolon/android-port/SONORA-MOBILE.md`.

## Provided by platform

_None yet._ Baseline: gpui-mobile `sonora/android` at `d7f6c4b`, which type-checks against the gpui
rev Sonora pins.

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
