# Sonora on Android

The `android` branch builds the same Rust views and playback engine as desktop.
The [Kotlin host](../../android/app/src/main/kotlin/app/sonora/host/) owns the
Activity, keyboard, media session and home screen widget.
[android_host](../../crates/android_host/src/) connects the host to GPUI through JNI.
[Cargo.toml](../../Cargo.toml) pins GPUI and gpui-mobile.

## Build

Use the Rust toolchain in [rust-toolchain.toml](../../rust-toolchain.toml), JDK 17,
Python 3.10 or later and the Android SDK command line tools. Set `ANDROID_HOME`
to the SDK directory. The following commands run at the repository root on Linux or macOS.

```sh
rustup target add aarch64-linux-android x86_64-linux-android
ndk=$(sed -n 's/^sonoraNdkVersion=//p' android/gradle.properties)
"$ANDROID_HOME/cmdline-tools/latest/bin/sdkmanager" "ndk;$ndk" \
    "platforms;android-36" "build-tools;34.0.0" "cmake;3.22.1"
python3 scripts/android.py check
python3 scripts/android.py build --target x86_64-linux-android
python3 scripts/android.py build --release --target aarch64-linux-android
```

Omit `--target` to build both architectures. Set `ANDROID_NDK_HOME` to override
the NDK path for Rust. The script stages native libraries under
`android/app/build/sonora/<variant>/jniLibs`. Gradle reads each variant separately.

| Build flag | APK under `android/app/build/outputs/apk/` | Use |
| --- | --- | --- |
| Default | `debug/app-debug.apk` | Development and emulator checks |
| `--release` | `release/app-release-unsigned.apk` | Sign before installation |
| `--benchmark` | `benchmark/app-benchmark.apk` | Profile the optimized build with separate app data |

Release and debug use `app.sonora`. Android requires the same signing certificate
to update an installed package. The benchmark package is `app.sonora.benchmark`.
See [performance measurements](PERFORMANCE.md) for profiling instructions.

## Device checks

- Android 16, API 36. The x86-64 debug build at `3756bf57` opened twice on
  December 16, 2026. Android reported 1.118 s and 1.402 s to display the Activity.
  The previous build timed out on a focus event once. Neither launch reproduced it.
  The test covered Home, lyrics, artwork, Back, sidebar navigation and Settings
  search with a test keyboard. It did not cover Gboard or an ARM64 phone.
- Android 15, API 35. The [Subsonic fixture](../../scripts/android-testserver.py)
  exercised sign-in, a 512-track library, playback with the screen off and session
  restore. See the [device screenshots](evidence/2026-12-02-root-view/README.md),
  [touch and audio focus checks](evidence/2026-12-02-touch-tables/README.md),
  [Back checks](evidence/2026-12-02-system-back/README.md),
  [phone input audit](evidence/2026-12-03-phone-audit/README.md) and
  [startup measurements](evidence/2026-12-02-api35-performance.md).
  The input audit predates the current keyboard host.
- Galaxy S21. Swipe right over a page to open the sidebar. Tap the mini player
  or drag it up to open the player. Swipe sideways over the mini player to
  change tracks. Pull down on artwork to close the player.
  Earlier builds reached 120 Hz on stationary lyrics. Home scrolling measured
  95 to 97 frames per second. See [touch navigation](evidence/2026-12-10-touch-navigation/README.md),
  [gesture timing](evidence/2026-12-10-flick-gestures/README.md),
  [edge insets](evidence/2026-12-09-edge-to-edge-bars/README.md) and
  [GPU measurements](evidence/2026-12-10-player-gpu-time/README.md).

## Back gesture

[BackHost](../../android/app/src/main/kotlin/app/sonora/host/BackHost.kt) takes the
system's back gesture while the app has something to go back from, and leaves it to
Android otherwise, which then previews the home screen. From Android 14 the gesture
shows where it leads:

- A page shrinks over the page before it. The page is turned back as the gesture
  starts and its last frame is painted over it. A cancelled gesture turns it forward
  again with its scroll position. See [root/back.rs](../../crates/views/src/root/back.rs).
- The player shrinks over the workspace, and the drawer slides partly shut.
- Menus, dialogs and the keyboard close without a preview.

The sizes and curves in [peel.rs](../../crates/views/src/shared/peel.rs) are the ones
Android documents. From Android 15 the window works out the progress from the touches
its views get, so the Activity hands them to Android once a gesture has begun.

Android reports the finger once a refresh, close to the moment a frame begins.
[follow.rs](../../crates/views/src/root/follow.rs) works out where the finger is in each
frame, so the page moves by even steps. The page being left is drawn once and only moved
after that, and so are the player and the workspace under it for as long as no view in
them renders (`Picture` in `peel.rs`, `LayerFilter::still` in gpui).

## Music folders

"Choose folder" opens the system's folder picker through
[PickerHost](../../android/app/src/main/kotlin/app/sonora/host/PickerHost.kt), one
folder at a time. The host turns a folder in internal storage into its path, and
the local provider scans and plays that path as it does on desktop. Android 13 and
newer ask for access to music and audio, older versions for access to storage. The
permission and the path in the settings last across restarts. The host also keeps
the read grant of the folder, which nothing uses yet.

- Folders on memory cards, on cloud drives and under the picker's Downloads
  shortcut are refused with a message. A folder inside Download can be chosen
  through internal storage.
- Android lists only the files its media index holds, so a folder with a
  `.nomedia` file looks empty.
- From Android 13, covers saved as images beside the songs stay hidden. Covers
  inside the songs work.
- Android lets the app read these files and not change them, so tag editing and
  file deletion are hidden through `host::Capabilities::edit_music_files`.
- After the user takes the permission back in Android settings, choosing a folder
  asks for it again. A rescan does not.

## Open work

- The TalkBack bridge remains off. The platform can panic when Android disables
  accessibility after a query. See the [crash analysis](evidence/2026-12-02-a11y-access-off/README.md).
  The emulator renderer also omits [Vulkan debug labels](evidence/2026-12-02-api36-vulkan-crash.md).
- Test the current keyboard with Gboard on API 29 and newer. Check composition,
  submission, selection, clipboard access, keyboard insets and focus after rotation.
  Check the outer edges of touch targets with compact rows.
- Test widget playback after process death, offline queue restore, headset buttons,
  permanent audio focus loss and denied focus. Check queue reordering and detail
  page scroll restoration.
- Verify file selection and cancellation. Document export still needs Android
  support. Provider credentials use private account files. The vault key uses the
  Android Keystore.
- Check local music folders on a device. See [music folders](#music-folders).
- Check the back gesture on Android 14, and its frame rate on hardware. Check memory
  warnings, background transitions and display density changes after recreation.
- Measure ARM64 cold starts and frame pacing on hardware, including the Pixel 10a.
  Repeat the S21 checks during track changes, moving lyrics and player transitions.

See the [desktop comparison](FEATURES.md) for provider support. The
[platform contract](PLATFORM-CONTRACT.md) and [original port plan](PLAN.md)
record the earlier design. The [evidence directory](evidence/) contains the
dated test reports and captures.
