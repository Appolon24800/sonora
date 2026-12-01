//! The JNI side of the Android app. This is the only crate that talks to Kotlin, apart from a
//! library a provider brings with its own JNI.
//!
//! gpui-mobile owns GPUI's thread and the window. Kotlin's `SonoraActivity` hands it the surface,
//! input and lifecycle through the functions in `surface`, `input` and `lifecycle`, and this crate
//! exports what Kotlin calls. The application crate names its entry with [`entry!`].
#![cfg(target_os = "android")]

mod bootstrap;
mod input;
mod keystore;
mod lifecycle;
mod media;
mod services;
mod surface;

use std::ffi::c_void;
use std::sync::Once;

use gpui::{App, AssetSource};
use gpui_mobile::android::host;

pub use lifecycle::{apply_insets, leave, on_back, on_open_urls};

/// What runs the application on GPUI's thread, once the first surface exists.
pub type Launch = Box<dyn FnOnce(&mut App) + Send>;

static STARTED: Once = Once::new();

/// Exports the JNI function `NativeBridge.nativeStart`, which prepares the process and starts
/// GPUI's thread. `launch` is a function returning what runs there once a surface exists, and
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

/// Prepares the process, then starts GPUI's thread, which runs `launch` once a surface exists.
/// Runs once per process, so a recreated Activity changes nothing.
///
/// # Safety
/// `env` and `context` must be the live JNI environment and application context of this call.
pub unsafe fn start(
    env: *mut c_void,
    context: *mut c_void,
    assets: impl AssetSource,
    launch: fn() -> Launch,
) {
    STARTED.call_once(|| {
        // SAFETY: the caller upholds this for the length of the call.
        unsafe { bootstrap::prepare(env, context) };
        services::install();
        host::start_with_assets(assets, launch());
    });
}
