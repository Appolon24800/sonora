# Android host input and lifecycle

Ubuntu VM, 2026-12-02. gpui-mobile commit `6cfc2b5`.

## Build checks

- `./gradlew --max-workers=2 --no-daemon :app:compileDebugKotlin` passed after the host added
  keyboard options, surrounding text, selection, submission, separated insets and lifecycle
  callbacks. The final Kotlin check took 44 seconds.
- The gpui-mobile ARM64 check with `a11y` passed for the insets and memory changes before the
  keyboard edits. The x86_64 check stopped during dependency compilation after several minutes
  without output. Its compiler threads were waiting in `folio_wait_bit_common` or
  `wait_on_buffer`, and the VM reported over 80% full I/O pressure over the previous minute.
  The full command and result are in `target/gpui-mobile/android-host-check.log` under the
  Android port directory.

## Earlier APK

The debug APK from 01:54 CET had SHA-256
`fcef2cad4c484df97bc99b67ed67b83743e231ac8e775cd1424f1f6e35a28ff7`.
It contained `libsonora.so` and `libc++_shared.so` for `arm64-v8a` and `x86_64`.
`apksigner verify --verbose` confirmed a v2 signature. `zipalign -c -P 16 4` passed, and
`readelf -Wl` reported `0x4000` alignment for every load segment in all four libraries.

## Device checks

At 05:55 CET, T3 `device_open` on `sonora_api36` reported that the emulator exited with code 1
before coming online. A read-write open of `/dev/kvm` returned permission denied. The SDK
acceleration check returned 11 and reported the same permission error. Group 991 was absent
from the running session and `getfacl /dev/kvm` showed no `appolon` entry. `sudo -n true`
reported that interactive authentication was required.

Once the emulator boots, test a composing keyboard in search and a sign-in form. Check
supplementary Unicode characters, selection, backspace, return-key submission and dismissal.
Repeat with TalkBack, rotate with the keyboard open, and verify that the keyboard and
system-bar insets report distinct values. Repeat the keyboard check on API 29.

## Device check, 08:10 CET

On `sonora_core` (API 35) with the x86_64 debug APK of this host: `agent-device type` filled the
server, username and password fields of the Subsonic form through the IME (the device tool's
`com.callstack.agentdevice.imehelper`), the password masked, and the page kept clear of the status
bar and the gesture bar. Lifecycle, memory and the separated keyboard insets produced no visible
effect to observe; none crashed. The `a11y` feature this run switched on was turned back off
after it panicked: [a11y-access-off](2026-12-02-a11y-access-off/README.md).
