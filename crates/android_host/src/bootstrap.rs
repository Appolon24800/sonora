//! Early process setup, before any other thread starts.

mod jvm;
mod paths;
mod roots;

use std::ffi::OsStr;
use std::fmt::Arguments;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, OnceLock};

use android_logger::{AndroidLogger, Config};
use jni::Env;
use jni::JavaVM;
use jni::errors::Result;
use jni::objects::{JClass, JObject};
use jni::refs::{Global, LoaderContext};
use jni::strings::JNIStr;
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

/// The application context outlives each Activity. The NDK stores its raw JNI reference.
static CONTEXT: OnceLock<(JavaVM, Global<JObject<'static>>)> = OnceLock::new();

/// Prepares the process before GPUI starts. Reading the system certificates runs on a worker so
/// Android can finish creating the application on its main thread.
pub(crate) fn prepare(vm: JavaVM, context: Global<JObject<'static>>) {
    catch_panics();
    let (vm, context) = CONTEXT.get_or_init(|| (vm, context));
    let context = context.as_ref();
    // SAFETY: `Once` in `start` makes this the only call. CONTEXT retains the global reference
    // and Android retains the JVM until the process exits.
    unsafe {
        ndk_context::initialize_android_context(vm.get_raw().cast(), context.as_raw().cast());
    }
    let prepared = vm.attach_current_thread(|env| -> Result<()> {
        let folders = step(env, "cannot read the app folders", |env| {
            jvm::private_folders(env, context)
        })
        .map(|(files, cache)| Folders::inside(&files, &cache));
        if let Some(folders) = &folders {
            use_folders(folders);
        }
        match folders.as_ref().map(Folders::root_bundle) {
            Some(bundle) if bundle.is_file() => {
                trust(&Trust::Bundle(bundle.clone()));
                refresh_system_roots(bundle);
            }
            _ => trust_system_roots(env, folders.as_ref()),
        }
        step(env, "cannot initialize the certificate verifier", |env| {
            let context = env.new_local_ref(context)?;
            rustls_platform_verifier::android::init_with_env(env, context)
        });
        Ok(())
    });
    if let Err(error) = prepared {
        early(
            Level::Error,
            format_args!("android: cannot attach the preparing thread: {error}"),
        );
    }
}

/// Loads an app class from a native thread, where JNI's `FindClass` uses the system class loader.
pub(crate) fn app_class<'local>(env: &mut Env<'local>, name: &JNIStr) -> Result<JClass<'local>> {
    let (_, context) = CONTEXT
        .get()
        .ok_or(jni::errors::Error::NullPtr("the application context"))?;
    LoaderContext::FromObject(context.as_ref()).load_class(env, name, true)
}

/// Calls app code through the process JVM, including when Android started us without an Activity.
pub(crate) fn with_env<T>(run: impl FnOnce(&mut Env) -> Result<T>) -> Result<T> {
    let (vm, _) = CONTEXT
        .get()
        .ok_or(jni::errors::Error::NullPtr("the application context"))?;
    vm.attach_current_thread(run)
}

/// The screen's shorter side in dp and Android's UI mode, or `None` when they cannot be read.
pub(crate) fn screen() -> Option<(i32, i32)> {
    let (_, context) = CONTEXT.get()?;
    with_env(|env| {
        Ok(step(env, "cannot read the screen configuration", |env| {
            jvm::screen(env, context.as_ref())
        }))
    })
    .ok()
    .flatten()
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
    let bundle = folders.and_then(|folders| export_system_roots(env, &folders.root_bundle()));
    let stores = roots::STORES.map(Path::new);
    let found = Trust::choose(bundle, &stores);
    if found == Trust::Missing {
        early(
            Level::Error,
            format_args!("android: no certificate store was found"),
        );
    }
    trust(&found);
}

/// Exports the trusted roots again behind an app that starts with those of its last launch.
/// Reading them takes a phone a tenth of a second, and no client asks for them that early. The
/// file is replaced in one step, so a client that reads it finds the old roots or the new.
fn refresh_system_roots(bundle: PathBuf) {
    let spawned = std::thread::Builder::new()
        .name("sonora-roots".into())
        .spawn(move || {
            with_env(|env| Ok(export_system_roots(env, &bundle).is_some())).ok();
        });
    if let Err(error) = spawned {
        early(
            Level::Warn,
            format_args!("android: cannot start the thread for the system roots: {error}"),
        );
    }
}

/// Writes the certificates `AndroidCAStore` trusts to `path` and returns it, or `None` when they
/// cannot be read or written, which is logged.
fn export_system_roots(env: &mut Env, path: &Path) -> Option<PathBuf> {
    let der = step(env, "cannot read AndroidCAStore", jvm::system_roots)?;
    if der.is_empty() {
        early(
            Level::Warn,
            format_args!("android: AndroidCAStore is empty"),
        );
        return None;
    }
    let text = roots::bundle(der.iter().map(Vec::as_slice));
    match roots::write(path, &text) {
        Ok(()) => Some(path.to_owned()),
        Err(error) => {
            early(
                Level::Warn,
                format_args!("android: cannot write the system roots: {error}"),
            );
            None
        }
    }
}

/// Points the clients that read their roots from the environment at `trust`.
fn trust(trust: &Trust) {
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
pub(crate) fn early(level: Level, message: Arguments) {
    EARLY.log(
        &Record::builder()
            .args(message)
            .level(level)
            .target(TAG)
            .module_path_static(Some(module_path!()))
            .build(),
    );
}
