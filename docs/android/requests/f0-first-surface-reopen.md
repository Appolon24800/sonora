# The first surface has to fire GPUI's reopen callback

**From:** F0. **For:** A3 (`window.rs`, `lifecycle.rs`) and A6 (`platform.rs`).

On Android, `sonora::run()` does not open a window at startup. It registers `app.on_reopen`, and
that callback opens the window when none exists. `AndroidPlatform::on_reopen` is currently a
documented no-op, so nothing opens the window yet.

**Needed:** store the callback in `on_reopen`, and call it on `gpui-main` when the first surface
arrives with no window open. A surface that arrives before `run()` registers the callback must
still open the window once it is registered.

Until `window::open` works it returns an error. Sonora logs that and keeps running.

**Status:** resolved by integration.
