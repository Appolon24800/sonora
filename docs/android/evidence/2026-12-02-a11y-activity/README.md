# Debug APK and API 36 boot check

Ubuntu VM, 2026-12-02 at 05:55 CET. The existing Sonora debug APK had SHA-256
`fcef2cad4c484df97bc99b67ed67b83743e231ac8e775cd1424f1f6e35a28ff7`.
This check predates the accessibility adapter change.

- Android SDK 36.0.0 `apksigner verify --verbose` returned `Verifies` with one v2 signer.
- `zipalign -c -P 16 4` exited 0.
- `aapt dump badging` reported package `app.sonora`, minimum API 29, target API 36,
  and both `arm64-v8a` and `x86_64`.
- `unzip -l 'lib/*'` showed `libsonora.so` and `libc++_shared.so` for both ABIs.

## Device

`device_list` showed the local Device hub at 0.26.1 and `sonora_api36` powered off.
Both `device_open` attempts for host `local` and AVD `sonora_api36` returned
`The emulator process for "sonora_api36" exited with code 1 before coming online.`

Opening `/dev/kvm` read-write returned `PermissionError: [Errno 13] Permission denied`.
`getfacl -cp /dev/kvm` showed only the owner, group, mask and other entries.
The SDK's `emulator -accel-check` also reported `This user doesn't have permissions to use KVM (/dev/kvm).`
The Sonora view, playback, TalkBack and frame timing remain unverified on this AVD.

## Native ELF alignment

A later package at the same path had SHA-256
`0c0cc738e479f250e08bf5061c7024b8b578384b550477ebd86b2435f6560675`.
Reading the ELF headers from the four ZIP entries confirmed AArch64 machine ID 183 and
x86-64 machine ID 62. Each of the four `PT_LOAD` segments per library had a 16,384-byte
alignment and matching file and virtual offsets modulo 16,384.
