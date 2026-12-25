//! The request to show the player, which a tap on the home screen widget makes. Kotlin calls the
//! export on Android's UI thread.

use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use ::host::TappedWidget;
use jni::{EnvUnowned, objects::JObject, sys::jfloat};

/// Hands a request to the application, from either Android's or GPUI's thread, with the widget when
/// the player opens straight out of it.
type OpenPlayer = Box<dyn Fn(Option<TappedWidget>) + Send + Sync>;

/// Holds a request made before the application has a window to show the player in.
struct Requests {
    pending: bool,
    handler: Option<OpenPlayer>,
}

static REQUESTS: Mutex<Requests> = Mutex::new(Requests {
    pending: false,
    handler: None,
});

/// Installs what shows the player, in place of an earlier handler, and hands it a request that
/// came first. That one names no widget, since the splash screen has come between them. Call it
/// once the window exists. The handler runs under a lock, so it only signals.
pub fn on_open_player(handler: impl Fn(Option<TappedWidget>) + Send + Sync + 'static) {
    let mut requests = REQUESTS.lock().unwrap_or_else(PoisonError::into_inner);
    if std::mem::take(&mut requests.pending) {
        handler(None);
    }
    requests.handler = Some(Box::new(handler));
}

/// The Activity was opened to show the player.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sonora_host_SonoraActivity_nativeOpenPlayer<'caller>(
    _env: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    width: jfloat,
    shape: jfloat,
) {
    let mut requests = REQUESTS.lock().unwrap_or_else(PoisonError::into_inner);
    match &requests.handler {
        Some(handler) => handler((shape > 0.).then(|| TappedWidget {
            at: Instant::now(),
            width,
            shape,
        })),
        None => requests.pending = true,
    }
}
