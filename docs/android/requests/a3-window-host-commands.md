# `Port::send` has to deliver `SetBackEnabled`

**From:** a3-window. **For:** the integrator (`crates/android_host/src/lib.rs`).

`Port::send` drops every command, so the Activity never learns that the app wants to handle back.
Until this changes, the system handles back and the app is never asked.

**Needed:** at the start of `Port::send`:

```rust
if crate::lifecycle::on_command(&command) {
    return;
}
```

Then remove the `dead_code` allowance on `lifecycle::on_command`.

**Status:** resolved by integration.
