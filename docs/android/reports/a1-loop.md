# a1-loop: main loop and executors

Fork copy: `~/android-port/gpui/a1-loop`. Changed files, all uncommitted:
`crates/gpui_android/src/dispatcher.rs`, `crates/gpui_android/src/looper.rs` and the new
`crates/gpui_android/src/looper/poller.rs`. No contract file or signature changed.

## What works

These behaviors are proven by tests on x86 Linux, using the `poll(2)` backend in place of `ALooper`.

- **Idle:** the main, worker and timer threads do not wake during a 500 ms idle window, even with a
  timer pending an hour away.
- **Wakes:** tasks and host events from other threads wake a sleeping loop, a wake sent before the
  loop starts is kept, and 10,000 tasks from 4 threads all run, in order per sender.
- **Ordering:** pops follow GPUI's 60/30/10 weights across the priorities that have work, order
  within a priority is kept, and high priority work overtakes a low backlog.
- **Host events:** a `SurfaceDestroyed` waits behind one running task at most.
- **Delayed tasks:** timers run in deadline order and never early, a sooner timer interrupts a long
  sleep, equal deadlines keep their order, and `Duration::MAX` does not panic.
- **Shutdown under load:** the loop exits while producers flood it, every worker and timer thread
  ends, accepted background tasks finish, sends after shutdown do not panic, and a host blocked on
  a surface ack is released.

## Behavior other lanes should know

- `Looper::default()` prepares the calling thread's `ALooper`, so `AChoreographer` can attach during
  launch. `AndroidPlatform` must therefore be built on `gpui-main`, as its docs already say.
- The loop serves the `ALooper` after every task, so a busy queue cannot starve frame callbacks.
- Anything added to this `ALooper` must use a callback. The loop ignores a plain `ident` result.
- When `looper::run` returns, the worker pool and timer thread stop. Work queued after that never
  runs. A pending timer would otherwise keep them alive, because it holds the dispatcher.
- Tasks still queued for `gpui-main` at shutdown are leaked on purpose. Dropping one makes whatever
  awaits it panic with "Task polled after completion".

## Fixed from the F0 baseline

- The priority picker gave Low too large a share when Medium was empty. It now matches GPUI.
- Queued main tasks were dropped at shutdown, which could panic their awaiters.
- A very large delay could overflow `Instant`.

## What does not work or was not run

- **Nothing has run on Android.** The `ALooper` code is only type-checked and linted.
- `cargo check --workspace` on desktop and `scripts/android.py test` were not run. Only
  `gpui_android` changed, and the machine was under memory and disk pressure.
- Clippy reports one warning outside this lane, at `crates/gpui/src/window.rs:355`. That file is
  unchanged, so `-D warnings` fails on it. `gpui_android` itself has no warnings.

## How it was verified

Every cargo command ran under the shared lock from the brief, with the NDK environment from
`scripts/android.py` for Android targets.

- `cargo test --locked -p gpui_android --features fake-host`: 23 passed. The final binary also
  passed 10 repeat runs in parallel and 1 run on a single test thread.
- `cargo check --locked -p gpui_android` for `aarch64-linux-android` and `x86_64-linux-android`.
- `cargo clippy --locked -p gpui_android --all-targets`, with and without `fake-host`, for both
  Android targets: no `gpui_android` warnings.
- `cargo fmt -p gpui_android -- --check`.
- `lane-check.py a1-loop <worktree> <fork copy>`.

## What needs a device

- `ALooper_prepare`, `addFd`, `pollOnce` and `removeFd`, including the wake callback.
- That the idle process really sleeps with the screen off, measured on a device during playback.
- Whether an app may use `SCHED_FIFO`, and whether the fallback to nice -19 is granted. The x86 test
  only proves realtime work still runs. It does not prove that the priority was raised.
- How timers behave across device suspend and Doze.
- Frame callbacks sharing the looper with the wake fd, once a2-surface lands.
- Worker count and scheduling on big.LITTLE CPUs.
