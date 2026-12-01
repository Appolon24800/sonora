//! Early process setup, before any other thread starts.

mod jvm;
mod paths;
mod roots;

use std::ffi::{OsStr, c_void};
use std::fmt::Arguments;
use std::path::Path;
use std::sync::LazyLock;

use android_logger::{AndroidLogger, Config};
use jni::errors::Result;
use jni::objects::JObject;
use jni::{Env, EnvUnowned, JValue, jni_sig, jni_str};
use log::{Level, LevelFilter, Log as _, Record};

use paths::Folders;
use roots::Trust;

const TAG: &str = "sonora";
/// Local references one startup step may hold before its frame is released.
const STEP_FRAME: usize = 16;

/// Writes to logcat until `sonora::logging` installs the app's logger on `gpui-main`. It is not the
/// global logger, because `log` allows only one and that one has to be the app's redacting logger.
static EARLY: LazyLock<AndroidLogger> = LazyLock::new(|| {
    AndroidLogger::new(
        Config::default()
            .with_tag(TAG)
            .with_max_level(LevelFilter::Info),
    )
});

/// Prepares the process. Runs on the thread that called `nativeStart`, before `gpui-main` exists.
/// A step that fails is logged and the rest still run, so one failure cannot take down the others.
///
/// # Safety
/// `env` and `context` must be the live JNI environment and application context of that call.
pub(crate) unsafe fn prepare(env: *mut c_void, context: *mut c_void) {
    catch_panics();
    // SAFETY: the caller passes the live environment of this native call.
    let mut unowned = unsafe { EnvUnowned::from_raw(env.cast()) };
    // A panic is logged by the hook above and stops here instead of unwinding into the JVM.
    let _ = unowned
        .with_env(|env| -> Result<()> {
            let raw = context.cast();
            // SAFETY: `context` is a live local reference for the length of this native call.
            let context = unsafe { JObject::from_raw(env, raw) };

            let folders = step(env, "cannot read the app folders", |env| {
                jvm::private_folders(env, &context)
            })
            .map(|(files, cache)| Folders::inside(&files, &cache));
            if let Some(folders) = &folders {
                use_folders(folders);
            }
            trust_system_roots(env, folders.as_ref());

            step(env, "cannot initialize ndk_context", |env| {
                let vm = env.get_java_vm()?;
                // The context stays valid for the life of the process, so this reference is
                // never released.
                let global = env.new_global_ref(&context)?.into_raw();
                // SAFETY: `Once` in `start` makes this the only call, and both pointers stay valid
                // until the process ends.
                unsafe {
                    ndk_context::initialize_android_context(vm.get_raw().cast(), global.cast())
                };
                Ok(())
            });
            step(env, "cannot initialize the certificate verifier", |env| {
                // SAFETY: the same live local reference as above.
                let context = unsafe { JObject::from_raw(env, raw) };
                rustls_platform_verifier::android::init_with_env(env, context)
            });
            step(env, "cannot reach the media host", |env| {
                // SAFETY: the same live local reference as above.
                let context = unsafe { JObject::from_raw(env, raw) };
                env.call_static_method(
                    jni_str!("app/sonora/host/MediaHost"),
                    jni_str!("attach"),
                    jni_sig!("(Landroid/content/Context;)V"),
                    &[JValue::Object(&context)],
                )?;
                Ok(())
            });
            Ok(())
        })
        .into_outcome();
}

/// Sends a panic to logcat for as long as the app's logger is not installed. Android discards
/// stderr, so Rust's default hook would lose it.
fn catch_panics() {
    std::panic::set_hook(Box::new(|panic| {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("unnamed");
        let backtrace = std::backtrace::Backtrace::force_capture();
        early(
            Level::Error,
            format_args!("panic: {panic} on the {name} thread\n{backtrace}"),
        );
    }));
}

/// Points `HOME`, `XDG_*` and `TMPDIR` at the app's folders.
fn use_folders(folders: &Folders) {
    if let Err(error) = folders.create() {
        early(
            Level::Error,
            format_args!("android: cannot create the app folders: {error}"),
        );
    }
    for (name, path) in folders.variables() {
        set(name, Some(path));
    }
}

/// Exports Android's trusted roots for the clients that read them from the environment, falling
/// back to the newest certificate folder when the export fails.
fn trust_system_roots(env: &mut Env, folders: Option<&Folders>) {
    let bundle = folders.and_then(|folders| {
        let der = step(env, "cannot read AndroidCAStore", jvm::system_roots)?;
        if der.is_empty() {
            early(
                Level::Warn,
                format_args!("android: AndroidCAStore is empty"),
            );
            return None;
        }
        let path = folders.root_bundle();
        let text = roots::bundle(der.iter().map(Vec::as_slice));
        match roots::write(&path, &text) {
            Ok(()) => Some(path),
            Err(error) => {
                early(
                    Level::Warn,
                    format_args!("android: cannot write the system roots: {error}"),
                );
                None
            }
        }
    });

    let stores = roots::STORES.map(Path::new);
    let trust = Trust::choose(bundle, &stores);
    if trust == Trust::Missing {
        early(
            Level::Error,
            format_args!("android: no certificate store was found"),
        );
    }
    for (name, path) in trust.variables() {
        set(name, path);
    }
}

/// Runs one JNI step in its own frame. On failure it logs `what` and clears any Java exception,
/// which would otherwise be rethrown from `Application.onCreate`.
fn step<T>(env: &mut Env, what: &str, run: impl FnOnce(&mut Env) -> Result<T>) -> Option<T> {
    let result = env.with_local_frame(STEP_FRAME, run);
    if env.exception_check() {
        env.exception_describe();
        env.exception_clear();
    }
    match result {
        Ok(value) => Some(value),
        Err(error) => {
            early(Level::Error, format_args!("android: {what}: {error}"));
            None
        }
    }
}

/// Sets or clears one environment variable.
fn set(name: &str, value: Option<&Path>) {
    // SAFETY: this runs inside `Once` in `start`, before Sonora starts any thread. The JVM's own
    // threads are already running, so a native `getenv` on one of them at this moment would race.
    unsafe {
        match value {
            Some(value) => std::env::set_var(name, OsStr::new(value)),
            None => std::env::remove_var(name),
        }
    }
}

/// Writes one line to logcat without going through the global logger.
fn early(level: Level, message: Arguments) {
    EARLY.log(
        &Record::builder()
            .args(message)
            .level(level)
            .target(TAG)
            .module_path_static(Some(module_path!()))
            .build(),
    );
}
