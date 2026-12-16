# R1 · Process bootstrap

Nothing in this lane has run on a device or emulator. The database opening, a real HTTPS request
and a panic reaching logcat are all **unverified on Android**.

## What was built

- `android_host::bootstrap::prepare` runs before `gpui-main` starts. It installs an early logcat
  panic hook, sets the folders, exports the trusted roots, then initializes `ndk_context` and
  `rustls-platform-verifier`. A failed step is logged, its Java exception is cleared, and the other
  steps still run.
- `HOME`, `XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_STATE_HOME` and `XDG_RUNTIME_DIR` point inside
  `Context.getFilesDir`. `XDG_CACHE_HOME` and `TMPDIR` point at `Context.getCacheDir`. Without
  `TMPDIR`, Rust's temp folder would be `/data/local/tmp`, which an app cannot write to.
- Trust has two paths, because Sonora's TLS clients load roots in two ways:
  - reqwest 0.13 asks Android's trust manager through `rustls-platform-verifier`.
  - librespot and the websocket clients use `rustls-native-certs`. Startup exports the `system:`
    entries of `AndroidCAStore` to a private PEM file and sets `SSL_CERT_FILE`. If the export fails,
    it uses `/apex/com.android.conscrypt/cacerts`, and only then `/system/etc/security/cacerts`. The
    two folders are never merged, so a root removed from the updatable store cannot return.
- `sonora::logging` writes to logcat on Android through the existing redaction and disk log. Long
  messages are split without breaking a character, and panics always carry a backtrace.
- `crates/sonora/src/http.rs` and `crates/storage` needed no change.

## What does not work yet

- **HTTPS through reqwest 0.13 is blocked** until Gradle includes the verifier's Kotlin component.
  See `docs/android/requests/r1-bootstrap-platform-verifier-aar.md`. Most of Sonora's HTTP uses this
  client.
- Log lines written with `log::` between `prepare` and `logging::init` are dropped, including the
  `cannot start gpui-main` error in `android_host/src/lib.rs`, which this lane does not own.
- A panic before `logging::init` reaches logcat unredacted, because `android_host` cannot depend on
  `music::redact`.

## Risks to check on a device

- The KeyStore export runs synchronously inside `Application.onCreate`. Its cost is unmeasured.
- Roots are exported once per process, so a change to the store applies at the next start.
- The JVM's threads already exist when the environment is set. A native `getenv` on one of them at
  that moment would race.
- reqwest 0.12 is compiled with webpki roots as well as native roots. It comes in through `oauth2`
  and `librespot-oauth`. No Sonora crate names `librespot_oauth`, but any future use would also
  trust the compiled-in Mozilla roots.

## How it was verified

| Check | Result |
| --- | --- |
| `python3 scripts/android.py check`, both Android targets | passed |
| `cargo clippy -p android_host -p sonora`, both Android targets | passed, no warnings |
| `cargo fmt --check -p android_host -p sonora` | passed |
| `lane-check.py r1-bootstrap` | passed |
| 15 x86 tests in a scratch harness | passed |
| `cargo clippy --all-targets` on that harness | passed, no warnings |
| Desktop `cargo check -p sonora` | **could not run**, `alsa-sys` needs a missing system library |
| `scripts/android.py test r1-bootstrap` | **not run**, it needs the same desktop build |
| Kotlin and Gradle | **not compiled**, as the brief requires |

`android_host` compiles only for Android, and desktop `sonora` cannot be built here. The harness
therefore compiled the real `logging.rs`, `paths.rs` and `roots.rs` against stub `state` and `music`
crates. Beyond the unit tests, it checked on x86 Linux that:

- every root in `/etc/ssl/certs` survives the PEM export and the real `rustls-native-certs` parser
- the fallback reads a simulated folder of Android-style files, which is not a real device store
- the variables move every `dirs` lookup and `std::env::temp_dir`
- the real `storage::Database::standard()` opens at the expected path

The desktop branch of `logging.rs` type-checks in that harness. Desktop behavior was not run. From
the diff, desktop keeps the same logger type, `Backtrace::capture` and default panic hook.

## What needs a device

1. Add the Gradle component from the request, then confirm an HTTPS request succeeds through
   reqwest 0.13 and through librespot or a websocket client.
2. Confirm `state.sqlite` opens under `files/data/sonora`.
3. Trigger a panic before and after `logging::init`, and confirm each reaches logcat once.
4. On Android 14 or later, confirm the export matches the updatable store, and that a root disabled
   in Settings is left out.
5. Measure the time `prepare` adds to `Application.onCreate`.
