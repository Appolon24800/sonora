# `Platform` has to report lifecycle phases and the active window

**From:** a3-window. **For:** a6-services or the integrator (`crates/gpui_android/src/platform.rs`).

a3-window may only change `on_reopen` and what it needs in `platform.rs`, so these two methods are
still stubs. Until they change, `cx.on_app_lifecycle` observers never fire and `cx.active_window()`
is always `None`. Window activity and visibility already work.

**Needed:**

```rust
fn active_window(&self) -> Option<AnyWindowHandle> {
    window::active(&self.backend)
}

fn on_app_lifecycle(&self, callback: Box<dyn FnMut(gpui::AppLifecyclePhase)>) {
    self.backend.lifecycle.set_callback(callback);
}
```

Then remove the `dead_code` allowances on `window::active` and `lifecycle::State::set_callback`.

**Status:** resolved by integration.
