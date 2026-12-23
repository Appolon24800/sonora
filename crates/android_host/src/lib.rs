//! The JNI side of the Android app. This is the only crate that talks to Kotlin, apart from a
//! library a provider brings with its own JNI.
//!
//! gpui-mobile owns GPUI's thread and the window. Kotlin's `SonoraActivity` hands it the surface,
//! input and lifecycle through the functions in `surface`, `input` and `lifecycle`, and this crate
//! exports what Kotlin calls. The application crate names its entry with [`entry!`].
#![cfg(target_os = "android")]

mod back;
mod bootstrap;
mod fonts;
mod input;
mod keystore;
mod lifecycle;
mod media;
mod picker;
mod player;
mod services;
mod surface;

use std::ffi::c_void;
use std::sync::Once;

use gpui::{App, AssetSource};
use gpui_mobile::android::host;
use jni::{EnvUnowned, objects::JObject, refs::Global};

pub use back::{Back, on_back};
pub use fonts::fall_back_to_system_fonts;
pub use host::on_surface_ready;
pub use lifecycle::{apply_appearance, leave, on_open_urls};
pub use player::on_open_player;

/// What initializes the application on GPUI's thread, before it needs a surface.
pub type Launch = Box<dyn FnOnce(&mut App) + Send>;

static STARTED: Once = Once::new();

/// Exports the JNI function `NativeBridge.nativeStart`, which prepares the process and starts
/// GPUI's thread. `launch` is a function returning what runs there before a surface exists, and
/// `assets` is the application's asset source. The `sonora` library names both, so that this
/// crate never depends on the app.
#[macro_export]
macro_rules! entry {
    ($assets:path, $launch:path) => {
        /// Called by Kotlin from `Application.onCreate`.
        ///
        /// # Safety
        /// Only the JVM calls this, with a live environment and application context.
        #[unsafe(no_mangle)]
        pub unsafe extern "system" fn Java_app_sonora_host_NativeBridge_nativeStart(
            env: *mut ::std::ffi::c_void,
            _class: *mut ::std::ffi::c_void,
            context: *mut ::std::ffi::c_void,
        ) {
            // SAFETY: the JVM passes a live environment and context for the length of this call.
            unsafe { $crate::start(env, context, $assets, $launch) };
        }
    };
}

/// The entry `android-activity` links against and would call from `ANativeActivity_onCreate`. This
/// app is host-driven and never loads through a `NativeActivity`, but the symbol has to exist for
/// the library to load at all, so it does nothing.
#[unsafe(no_mangle)]
extern "C" fn android_main(_app: *mut c_void) {}

/// Prepares the process on a worker thread before starting GPUI. The host queues surface and
/// lifecycle events that arrive during preparation.
/// # Safety
/// `env` and `context` must be the live JNI environment and application context of this call.
pub unsafe fn start(
    env: *mut c_void,
    context: *mut c_void,
    assets: impl AssetSource,
    launch: fn() -> Launch,
) {
    STARTED.call_once(|| {
        // SAFETY: the caller passes the live JNI references for this call.
        let kept = unsafe { keep(env.cast(), context.cast()) };
        let (vm, context) = match kept {
            Ok(kept) => kept,
            Err(error) => {
                bootstrap::early(
                    log::Level::Error,
                    format_args!("android: cannot keep the application context: {error}"),
                );
                return;
            }
        };
        if let Err(error) = std::thread::Builder::new()
            .name("sonora-prepare".into())
            .spawn(move || {
                bootstrap::prepare(vm, context);
                lifecycle::prepare_gpu_after(lifecycle::ENVIRONMENT);
                services::install();
                host::start_before_surface_with_assets(assets, launch());
            })
        {
            bootstrap::early(
                log::Level::Error,
                format_args!("android: cannot start the preparing thread: {error}"),
            );
        }
    });
}

/// Keeps the VM and a global reference to the context for the thread that prepares the process.
///
/// # Safety
/// `env` and `context` must be the live JNI environment and context of the current native call.
unsafe fn keep(
    env: *mut jni::sys::JNIEnv,
    context: jni::sys::jobject,
) -> Result<(jni::JavaVM, Global<JObject<'static>>), String> {
    use jni::errors::LogErrorAndDefault;
    let mut kept = None;
    // SAFETY: the caller passes the live environment of this native call.
    let mut unowned = unsafe { EnvUnowned::from_raw(env) };
    unowned
        .with_env(|env| -> jni::errors::Result<()> {
            // SAFETY: `context` is a live local reference for the length of this native call.
            let context = unsafe { JObject::from_raw(env, context) };
            kept = Some((env.get_java_vm()?, env.new_global_ref(&context)?));
            Ok(())
        })
        .resolve::<LogErrorAndDefault>();
    kept.ok_or_else(|| "the JNI call failed".to_owned())
}
