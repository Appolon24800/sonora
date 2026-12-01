//! The `SurfaceView` and its native window. Every function here runs on Android's UI thread.

use std::ffi::c_void;

use gpui_mobile::android::host;
use ndk::native_window::NativeWindow;

/// Called from `SurfaceHolder.Callback.surfaceCreated` and `surfaceChanged`, with the view's
/// density. gpui-mobile treats a repeat of the surface it holds as a resize.
///
/// # Safety
/// Only the JVM calls this, with a live environment and `android.view.Surface`.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn Java_app_sonora_host_SurfaceHost_nativeSurfaceCreated(
    env: *mut c_void,
    _class: *mut c_void,
    surface: *mut c_void,
    scale: f32,
) {
    // SAFETY: the JVM passes a live environment and surface for the length of this call.
    let Some(window) = (unsafe { NativeWindow::from_surface(env.cast(), surface.cast()) }) else {
        return log::error!("surface: the view's surface has no native window");
    };
    host::surface_created(window, scale);
}

/// Called from `SurfaceHolder.Callback.surfaceDestroyed`. Blocks until GPUI has released the
/// surface, because Android frees it as soon as this returns.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sonora_host_SurfaceHost_nativeSurfaceDestroyed(
    _env: *mut c_void,
    _class: *mut c_void,
) {
    host::surface_destroyed();
}
