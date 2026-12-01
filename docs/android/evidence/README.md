# Evidence

Each file or folder here records one observation: the command, the device or emulator, the
build it ran on, and what came out. A claim in `../STATUS.md` names its file. Anything without
a file here is unverified.

The emulator is the x86_64 API 36 AVD on the Ubuntu VM, driven with the T3 Code device tools;
`adb` is used for `dumpsys` and `logcat` only. The test account is the made-up Subsonic server in
`scripts/android-testserver.py`.
