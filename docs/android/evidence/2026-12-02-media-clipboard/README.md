# Android build and device checks

The Ubuntu VM built `libsonora.so` for `aarch64-linux-android` and
`x86_64-linux-android` with Rust 1.100.0 and NDK 28.2.13676358. The build used
`python3 scripts/android.py build` with four Cargo jobs and the shared
`SONORA_BUILD_LOCK`. Sonora `7f96b4c9` includes the media changes from
`e6e784fc` and uses gpui-mobile `0326f87`.

The platform passed `cargo check --locked --target aarch64-linux-android --target
x86_64-linux-android` with its default features and with `--features a11y`.
Sonora passed the Linux `cargo check --workspace --locked` with the extracted
SDK described in the [earlier integration evidence](../2026-12-02-integration/README.md).
The targeted Cargo lockfile update also resolved six Windows-only dependency
entries to the existing `windows-sys` 0.52.0 package. No Windows build was run.

The shared checkout had concurrent Android host changes. The first snapshot at
`7f96b4c9` included the widget receiver in the manifest before its resources
landed. Gradle reported that `xml/media_widget` was missing. The next widget
commit, `4695ac29`, supplied the resources and Kotlin code.

The checkpoint APK uses the Android files at `4695ac29` and the two native
libraries built with `e6e784fc` and the same gpui-mobile lockfile pin. Those
libraries predate the system roots cache and safe-area layout changes.
The launcher XML came from `python3 scripts/generate-icons.py --android-only`.
The final Gradle invocation used `--no-daemon`,
`-Pkotlin.compiler.execution.strategy=in-process` and `-Pkotlin.incremental=false`
after the incremental Kotlin compiler failed to restore a cached class.
[Package checks](package.txt)

## API 36 device

The T3 device list found `sonora_api36` on the local host with no device
session open. `device_open` returned:

> The emulator process for "sonora_api36" exited with code 1 before coming online.

The SDK's `emulator -accel-check` reported missing permissions for `/dev/kvm`.
At 05:55 CET on December 2, opening `/dev/kvm` with `O_RDWR` still returned
`PermissionError: [Errno 13] Permission denied`. The device belongs to
`root:kvm` with group read and write permissions. The current process lacks
the `kvm` supplementary group and the ACL has no entry for `appolon`.

The updated APK needs checks of clipboard copy and paste against another app,
launcher theming, media notification controls and metadata, focus interruptions,
playback with the screen off, and startup and rendering performance.
