# GPUI needs a public way to handle system back

**From:** a3-window. **For:** a9-core (`crates/gpui`) and u3-shell.

`PlatformWindow::set_back_handler` and `set_back_enabled` work on Android, but nothing in GPUI calls
them and `Window` exposes neither. App code cannot take part in back navigation yet.

**Needed:** `Window` methods that forward to both, for example `on_system_back(callback)` and
`set_system_back_enabled(bool)`. The shell should enable back while navigation history or an overlay
can be dismissed, and disable it otherwise so Android can preview leaving the app.
