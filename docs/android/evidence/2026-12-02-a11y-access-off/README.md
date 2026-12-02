# The screen reader bridge panics once Android's accessibility is off again

Ubuntu VM, 2026-12-02 08:04 CET, AVD `sonora_core` (API 35). Sonora `5eb0bcc9` plus the
lifecycle and keyboard changes, with gpui-mobile `7960682` and its `a11y` feature on, launched
with `agent-device open app.sonora`. [logcat excerpt](accesskit-access-off-panic.txt)

## What happened

The process died 3.5 s after launch with a panic on the UI thread:

```
E sonora: panic: panicked at .../accesskit_android-0.7.5/src/event.rs:64:6:
E sonora: called `Result::unwrap()` on an `Err` value: JavaException on the unnamed thread
F libc: Fatal signal 6 (SIGABRT)
```

Line 64 is the `unwrap` of `ViewParent.requestSendAccessibilityEvent`, the call every queued
AccessKit event ends with. With accessibility off, `ViewRootImpl.requestSendAccessibilityEvent`
throws `java.lang.IllegalStateException: Accessibility off. Did you forget to check that?` from
`AccessibilityManager.sendAccessibilityEvent`. A diagnostic in the Activity made the same call
and caught the same exception, for the decor view and for a content view.

## Why the bridge was active with no reader

The device has no screen reader on: `settings get secure accessibility_enabled` is `0` and
`enabled_accessibility_services` is `null`. The device tool's snapshot helper runs through
`am instrument` (`ActivityManager: Force stopping com.callstack.agentdevice.snapshothelper …:
start instr`, one second later `finished inst`). UiAutomation turns accessibility on for the
length of the instrumentation; Android then queries the decor view's delegate, AccessKit builds
the tree, and the next GPUI frame queues a `WINDOW_CONTENT_CHANGED` event. The runnable that
raises it runs after the helper disconnected, so the manager is off again and the raise throws.
The same happens on a device when a reader is switched off while the app runs.

## Consequence

`crates/android_host` keeps the `a11y` feature off until the platform lane guards the bridge:
skip `update_if_active` while `AccessibilityManager.isEnabled()` is false, and re-create the
adapter when a reader comes back. The raise happens on the UI thread inside AccessKit's own
`post`, so a check in gpui-mobile before `update_if_active` leaves a small window; an
`AccessibilityStateChangeListener` that drops the adapter when accessibility turns off closes
it. Every `agent-device open` and `snapshot` on this emulator reproduces the crash.
