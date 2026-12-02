# Android document picker package check

On 2026-12-02, the Ubuntu VM built a debug APK with the Kotlin document picker and the existing
ARM64 and x86_64 native binaries. The build used a separate copy of the Android project because
other runs were editing the checkout. Gradle ran `--max-workers=2 --no-daemon assembleDebug`, and
the final build completed in 36 seconds.

- `aapt2 dump xmltree app-debug.apk --file AndroidManifest.xml` listed
  `dev.gpui.mobile.GpuiPathPicker` with `android:exported=false`.
- `javap -s` showed the public static method
  `openFiles(android.app.Activity, boolean)` with the descriptor
  `(Landroid/app/Activity;Z)[Ljava/lang/String;` expected by gpui-mobile.
  `dexdump` found the class and method in the APK.
- The package contained `libsonora.so` and `libc++_shared.so` under both `arm64-v8a` and
  `x86_64`. Android SDK 36.0.0 `apksigner verify --verbose` verified the APK v2 signature.
  `zipalign -c -P 16 4` passed. The APK SHA-256 was
  `37271448daf565d8619bb0a53a0cf35d260c177bbd96bff4ba14840631f03050`.

T3 `device_open` reported that `sonora_api36` exited with code 1 before coming online. A
read-write open of `/dev/kvm` returned permission denied, and the Android SDK's
`emulator -accel-check` reported missing KVM permissions. No device ran this package.

On device, test the Equalizer APO import and playlist artwork actions with a file whose name
contains non-ASCII characters. Cancel the picker and confirm the same action can open it again.
Use a local and a cloud document provider to check the file remains available when the picker closes.
