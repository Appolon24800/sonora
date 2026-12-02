# System back on the emulator

Ubuntu VM, 2026-12-02, AVD `sonora_core` (API 35), x86_64 debug build driven with
`agent-device back`, which sends the system back through the Activity's `OnBackInvokedCallback`.

## The first press crashed the app

With the APK built from `5eb0bcc9`, every press threw from the back callback:
[logcat excerpt](native-back-unsatisfied-link.txt).

```
java.lang.UnsatisfiedLinkError: No implementation found for void app.sonora.host.SonoraActivity.nativeBack$app_debug()
  at app.sonora.host.ActivityBridge.back(SonoraActivity.kt:583)
```

Kotlin mangles the JVM name of an `internal` function with the module name, and `nativeBack`
was the one `internal external` function of the host. The JNI lookup then asked for
`Java_app_sonora_host_SonoraActivity_nativeBack_00024app_1debug`, which no build exports, in the
release variant as little as in the debug one. The function is `private` again, behind an
`internal fun systemBack()` that `ActivityBridge` calls.

## With the link fixed, back did nothing on a page

Fullscreen closed, but a press on Songs or Home left both as they were. `views::system_back`
dispatched an Escape and read its answer, and the answer is always `true`: the workspace binds
`escape` to `Dismiss` on every page, so the key always finds a binding although nothing closed.
History was never reached. The function now asks the page what it closes, then closes a sidebar
that covers the page, then a menu through `ui::close_menu`, and only dispatches an Escape while
the keyboard sits in a form, a search, the cover viewer or a menu, which answer it themselves.
A plain page goes to history.

## Observed after both fixes

Each press is one `agent-device back`, followed by a screenshot and `dumpsys activity` for the
resumed Activity.

| Screen before | After | Process |
| --- | --- | --- |
| fullscreen player over Songs | [Songs](../2026-12-02-root-view/11-back-from-fullscreen-returns-to-songs.jpg) | same |
| Songs | Home | same |
| Home, no history | launcher (the task moved to the back) | alive |
| account menu open | Home, menu closed | same |
| sessions menu open | Home, menu closed | same |
| sidebar over Home | [Home, sidebar closed](../2026-12-02-root-view/12-back-closes-sidebar.jpg) | same |
