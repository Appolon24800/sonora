# Integration on the Ubuntu VM

Sonora `bfb2dcbc` uses gpui-mobile `9768b56` against GPUI `d5f5fe3f`. The
x86_64 Rust library and Gradle debug APK built. Linux `cargo check --workspace --locked`
passed. [Build output](builds.txt)

The VM had no system `pkg-config` or ALSA development files. The check used Ubuntu
development packages downloaded with `apt-get download` and extracted with
`dpkg-deb --extract` into `/home/appolon/android-port/target/desktop-sdk`. Nothing
was installed with dpkg. To repeat the host check with that directory in place:

```sh
sdk=/home/appolon/android-port/target/desktop-sdk
export PKG_CONFIG="$sdk/usr/bin/pkgconf"
export PKG_CONFIG_PATH="$sdk/usr/lib/x86_64-linux-gnu/pkgconfig:$sdk/usr/share/pkgconfig"
export PKG_CONFIG_SYSROOT_DIR="$sdk"
export LD_LIBRARY_PATH="$sdk/usr/lib/x86_64-linux-gnu"
export OPENSSL_INCLUDE_DIR=/usr/include OPENSSL_LIB_DIR=/usr/lib/x86_64-linux-gnu
export LIBCLANG_PATH="$HOME/Android/Sdk/ndk/28.2.13676358/toolchains/llvm/prebuilt/linux-x86_64/lib"
export PATH="$PATH:$HOME/Android/Sdk/cmake/3.22.1/bin"
export RUSTFLAGS="" RUSTC_WRAPPER= CARGO_BUILD_JOBS=4
export CARGO_TARGET_DIR=/home/appolon/android-port/target/sonora
flock -w 900 /home/appolon/android-port/.link.lock timeout 3000 ionice -c 3 nice -n 10 \
    cargo +1.100.0 check --workspace --locked
```

## API 35 launch

The T3 device command installed the x86_64 debug APK and ran `open app.sonora --relaunch`
on `sonora_core`. Run the device command from the workspace that opened the device and
pass the APK's absolute path. The earlier lane released its device session before this run.

Android reported the Activity displayed after 664 ms. AAudio opened and started an output
stream about 36 seconds after the launch. The app stayed resumed and SurfaceFlinger recorded
presented buffers on its GPUI SurfaceView. Android's Activity display time does not measure
the first GPUI frame. The SurfaceFlinger history does not identify what was on screen or prove
that a song played. [Launch and surface output](api35-native-surface.txt)

The Device panel screenshot returned `The device hub could not complete the request` twice.
The snapshot helper returned `adb timed out after 30000ms`. The API 35 run has no visual
confirmation or interaction evidence. The T3 device tool shut down this emulator before
switching to API 36.

## Subsonic fixture

A Python HTTP client checked the fixture on an ephemeral loopback port. Both
`/rest/ping` and `/rest/ping.view` returned a successful response with the test account.
The wrong password returned Subsonic error 40. An unsupported request returned a failed
response. The playlist contained four entries, and the plain and structured lyrics
endpoints returned the two fixture lines. This tested the fixture over HTTP without Sonora.

## API 36 boot

The Android SDK installed its Google APIs x86_64 API 36 image, revision 7.
`avdmanager create avd` created `sonora_api36` with the Pixel 7 profile. Only
this emulator was requested after shutting down API 35. The T3 hub's boot attempt
exited with code 1. The emulator's `-accel-check` and an independent read-write
open both reported that the current process lost access to `/dev/kvm`.
[KVM diagnostics](api36-kvm.txt)
