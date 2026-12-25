//! The system's back action and the gesture that leads to it. Kotlin calls these exports on
//! Android's UI thread.

use std::{sync::OnceLock, time::Instant};

use jni::{
    EnvUnowned, JValue,
    errors::Error,
    jni_sig, jni_str,
    objects::{JClass, JObject},
    sys::{jboolean, jfloat, jint, jlong},
};

use gpui_mobile::android::refresh_instant;

use crate::lifecycle::{BRIDGE, leave};

/// What the system reports of its back action. A press of a back button is `Invoked` alone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Back {
    /// A finger came in from the left or `right` edge, `y` physical pixels down the window.
    Started { right: bool, y: f32 },
    /// The finger is `progress` of the way, from 0 to 1, at `time`, a refresh of the display.
    Moved {
        progress: f32,
        y: f32,
        time: Instant,
    },
    /// The finger went back to the edge, so nothing happens.
    Cancelled,
    /// The user goes back.
    Invoked,
}

/// What the system back action does. The application installs it, since only the application
/// knows what is open. Without one, back leaves for the background.
static BACK: OnceLock<Box<dyn Fn(Back) + Send + Sync>> = OnceLock::new();

/// Installs what the system back action does. Call once, from the application's launch.
pub fn on_back(handler: impl Fn(Back) + Send + Sync + 'static) {
    if BACK.set(Box::new(handler)).is_err() {
        log::warn!("back: the handler was already installed");
    }
}

/// Tells Android whether back has something to do in the app.
pub(crate) fn hold(held: bool) {
    let Some(bridge) = BRIDGE.get() else {
        return;
    };
    let told = bridge.vm.attach_current_thread(|env| -> Result<(), Error> {
        env.call_static_method(
            &bridge.class,
            jni_str!("holdBack"),
            jni_sig!("(Z)V"),
            &[JValue::Bool(held)],
        )?;
        Ok(())
    });
    if let Err(error) = told {
        log::error!("back: cannot tell the system who takes it: {error}");
    }
}

/// The user performed the system back action.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sonora_host_SonoraActivity_nativeBack<'caller>(
    _env: EnvUnowned<'caller>,
    _this: JObject<'caller>,
) {
    // Going back starts a page's slide out, whose first frame would otherwise wait on the GPU
    // waking from its sleep.
    gpui::wake_gpu();
    match BACK.get() {
        Some(back) => back(Back::Invoked),
        None => leave(),
    }
}

/// A step of the gesture that leads to the back action.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sonora_host_BackHost_nativeBackGesture<'caller>(
    _env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    step: jint,
    right: jboolean,
    progress: jfloat,
    y: jfloat,
    millis: jlong,
) {
    let step = match step {
        0 => {
            gpui::wake_gpu();
            // The system took the finger over, and does not always say so to the app.
            crate::input::cancel_touches();
            Back::Started { right, y }
        }
        1 => Back::Moved {
            progress,
            y,
            time: refresh_instant(millis),
        },
        2 => Back::Cancelled,
        _ => return,
    };
    if let Some(back) = BACK.get() {
        back(step);
    }
}
