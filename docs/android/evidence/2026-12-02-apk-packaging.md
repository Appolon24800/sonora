# Android debug APK packaging

Checked on the Ubuntu VM on 2026-12-02 with the Gradle 8.9 wrapper and Android SDK build tools
36.0.0. The debug APK from the integration run contained both `lib/arm64-v8a/libsonora.so`
and `lib/x86_64/libsonora.so`, plus the C++ runtime for each. `apksigner verify --verbose`
and `zipalign -c -P 16 4` passed. The native ELF load segments had 16 KiB alignment.

## Replacing a native library

Copied the two sets of libraries into a separate checkout and ran `./gradlew --no-daemon
--max-workers=2 :app:assembleDebug` from `android/`. The first package was 258,882,481 bytes.
Added a 64 MiB `.sonora_packaging_probe` section to the staged x86_64 library with the NDK's
`llvm-objcopy --add-section` and rebuilt. The incremental package grew to 459,439,449 bytes.

Ran `./gradlew --no-daemon --max-workers=2 :app:packageDebug --rerun :app:assembleDebug`
with the same libraries. Gradle reran the packaging task and reused its other outputs. The
result was 325,991,433 bytes, 133,448,016 bytes smaller than the incremental package. Every
ZIP entry had the same uncompressed size and CRC in both packages. The rebuilt package passed
the signature and alignment checks.
