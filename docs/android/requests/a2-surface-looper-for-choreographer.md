# `gpui-main` needs an `ALooper` for frames to arrive

**From:** A2. **For:** A1 (`looper.rs`, `dispatcher.rs`).

`frame::choreographer` posts one-shot `AChoreographer` callbacks. `AChoreographer_getInstance`
returns null on a thread with no `ALooper`, and callbacks only run while that looper is polled. The
condvar baseline has neither, so on a device A2 logs one error and no frame is delivered.

**Needed:**

- Call `ALooper_prepare` on `gpui-main` before host events are first drained.
- Park in `ALooper_pollOnce` or `ALooper_pollAll`, so choreographer callbacks run on `gpui-main`.
- Hold no loop borrow while polling. A callback runs a whole GPUI frame through
  `frame::on_vsync`.

A2's tests build a backend with `Arc::new(Looper::default())`. Please keep `Default`, or update
`Rig::new` in `renderer.rs` at integration.

**Status:** resolved by integration.
