# Request: add the rustls-platform-verifier Android component

**From:** `r1-bootstrap`. **Needs a change in:** `android/settings.gradle.kts`,
`android/app/build.gradle.kts` and `android/gradle/libs.versions.toml`, which this lane does not own.

## Why

reqwest 0.13 verifies certificates through `rustls-platform-verifier`, which on Android calls the
Kotlin class `org.rustls.platformverifier.CertificateVerifier`. The bootstrap now initializes the
Rust side, but the Gradle project does not include that class. From reading the crate's source, the
class lookup fails and the verifier returns an error, so **every HTTPS request made through reqwest
0.13 will fail until this is added**. This has not been run.

librespot's and the websocket clients' roots do not depend on this request. They read the bundle
the bootstrap exports.

## What to add

1. In `android/settings.gradle.kts`, because the project sets `FAIL_ON_PROJECT_REPOS`, add this
   repository to `dependencyResolutionManagement`:

   ```kotlin
   maven {
       url = uri("https://github.com/rustls/rustls-platform-verifier/raw/maven-archive/android-release-support/maven/")
   }
   ```

2. Depend on the component at the version of `rustls-platform-verifier-android` in `Cargo.lock`,
   currently `0.2.0`. The crate's README shows a `ValueSource` that reads the version from the
   lockfile, which keeps the two from drifting. A mismatched version can crash at runtime.

3. If R8 or ProGuard is ever enabled, keep the classes, since only JNI reaches them:

   ```text
   -keep, includedescriptorclasses class org.rustls.platformverifier.** { *; }
   ```

## Check before merging

The crate's README names the Maven group as `rustls` in the dependency line and as `org.rustls` in
its version-resolution snippet. Confirm the real group against the Maven archive, because the
resolution rule silently does nothing if it names the wrong one.

## Until then

There is no local workaround inside this lane's paths. Replacing the verifier would mean changing
every reqwest client in `music` and `state`.

**Status:** resolved by integration.
