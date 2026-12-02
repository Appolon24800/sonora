# First launch on the emulator, 2026-12-02 00:00 to 01:10 CET

Session of the 22:20 Lane A run. Observed on the x86_64 AVD `sonora_core` (Android 15, API 35,
Pixel 7 profile, 1080 x 2400 at 420 dpi). The brief names an API 36 emulator; the only phone
image installed is API 35, and `android-36` holds a Wear OS image alone.

Each step ran from a debug APK built with `cargo rustc -p sonora --lib --crate-type cdylib` for
`x86_64-linux-android`, copied into `android/app/src/main/jniLibs/x86_64`, and
`./gradlew assembleDebug`. Installs went through `adb install -r` and launches through the device
tool's `agent-device open app.sonora`. Logs come from `adb logcat -d`.

## What happened, in order

| Step | Build | Result | File |
| --- | --- | --- | --- |
| 1 | `aba44f15` minus the library entry symbol | The process dies in `Application.onCreate`: `UnsatisfiedLinkError: cannot locate symbol "android_main"`. `android-activity` is linked through gpui-mobile and expects the app to define it. | `01-load-failure-logcat.txt` |
| 2 | with a dummy `android_main` | The library loads, then `ANR in app.sonora: failed to complete startup`: process preparation ran on the UI thread inside `Application.onCreate`. | `03-anr-before-worker-thread-logcat.txt` |
| 3 | preparation moved to a worker thread | The process starts within budget. GPUI's thread comes up, loads the system fonts, opens the window (`AndroidWindow::new 1080x2400 scale=2.6`) and wgpu lists its adapters (`llvmpipe`, Vulkan). Then the process aborts: `JNI ERROR (app bug): jobject is an invalid global reference ... in call to GetObjectClass`, because the global reference handed to `ndk_context` was dropped when preparation ended. One step also logged `cannot reach the media host: failed to resolve Java class 'app/sonora/host/MediaHost'`: a native thread's `find_class` uses the system loader. | `02-jni-abort-logcat.txt` |

No frame was observed on screen in this session: each run stopped at one of the three failures
above. The three causes are understood and the 01:10 Lane A run is fixing them in
`crates/android_host` (keep the context reference for the process, load app classes through the
application's class loader, attach the media host from Kotlin).

## Other observations

- **Checks that passed**, on the tree of `aba44f15` plus the first fixes: `cargo check -p sonora`
  for `x86_64-linux-android` with no warning (`05-cargo-check-x86_64-android.txt` is that
  clean run), and `cargo clippy -p sonora --all-targets` for the
  same target with one `redundant_clone` in `sonora/src/lib.rs`, since fixed
  (`06-cargo-clippy-x86_64-android.txt`). `cargo clippy -p host -p i18n --all-targets` on the
  host is clean.
- **The desktop check cannot run on this VM.** `cargo check --workspace` for the host fails in
  the `alsa-sys` build script: there is no `pkg-config`, no ALSA, fontconfig or Wayland
  development files, and no nix (`07-desktop-check-blocked.txt`). No system package may be
  installed here, so the desktop path of `sonora/src/lib.rs` is reviewed by reading only.
- **bindgen for `rquickjs-sys`** (pulled by a provider): the NDK's `limits.h` includes the next
  `limits.h` on the search path, and bindgen adds the host's `/usr/include`, so the chain ends in
  glibc's headers. `BINDGEN_EXTRA_CLANG_ARGS_x86_64_linux_android` (lowercase, bindgen is
  case-sensitive) must hold `-nostdinc --target=x86_64-linux-android29 -isystem <ndk clang
  include> -isystem <sysroot>/usr/include/x86_64-linux-android -isystem <sysroot>/usr/include`.
  The build script caches its result, so `cargo clean -p rquickjs-sys` is needed after changing
  it. `scripts/android.py` sets this.
- **The emulator.** The `appolon` user is not in the `kvm` group and has no passwordless sudo, so
  `device_open` cannot boot an AVD. A manual emulator with `-accel off` boots in about 24
  minutes and segfaulted in SwiftShader right after our wgpu created its Vulkan device
  (`04-manual-emulator-swiftshader-crash.txt`), a host-side crash, not the app's. The emulator
  the device hub started at 01:00 booted in 3 minutes and ran steps 2 and 3 above.
- **A second Lane A session is active in this checkout since 01:00 CET.** It merged
  `origin/android/mobile` at 01:02 and edits `crates/android_host` and the Kotlin host. This
  session stopped editing source at 01:10 to avoid conflicting with it.
