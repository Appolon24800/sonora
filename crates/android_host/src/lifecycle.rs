//! Activity lifecycle events. Kotlin calls these exports on Android's UI thread. They pass
//! events and window state to GPUI without waiting for it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use gpui_mobile::android::host;
use gpui_mobile::android::jni as gpui_jni;
use gpui_mobile::android::platform::AndroidPlatform;
use gpui_mobile::android::window::WindowAppearance;
use jni::{
    EnvUnowned, JavaVM,
    errors::{Error, LogErrorAndDefault},
    jni_sig, jni_str,
    objects::{JClass, JObject, JString},
    refs::Global,
    sys::{jboolean, jint},
};

/// What the system back gesture does. The application installs it, since only the application
/// knows what is open. Without one, back leaves for the background.
static BACK: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

/// How native threads reach `ActivityBridge`. Looking the class up from GPUI's thread would use
/// the system class loader, which cannot see app classes, so it is kept from `nativeAttach`.
static BRIDGE: OnceLock<Bridge> = OnceLock::new();

/// The VM and a lasting reference to `ActivityBridge`.
struct Bridge {
    vm: JavaVM,
    class: Global<JClass<'static>>,
}

/// The last edges Kotlin reported, which arrive before the first surface opens a window.
static BARS: Mutex<Option<(i32, i32, i32, i32)>> = Mutex::new(None);

/// Sends an intent to the application's link channel, from either Android or GPUI's thread.
type OpenUrlsHandler = Box<dyn Fn(Vec<String>) + Send + Sync>;

/// Holds intents received while the worker is preparing the process or GPUI has no window.
struct OpenUrls {
    pending: Vec<String>,
    handler: Option<OpenUrlsHandler>,
}

static OPEN_URLS: Mutex<OpenUrls> = Mutex::new(OpenUrls {
    pending: Vec::new(),
    handler: None,
});

/// Android sends the initial appearance while the Activity is creating its surface.
static DARK: AtomicBool = AtomicBool::new(false);

/// Installs what the system back gesture does. Call once, from the application's launch.
pub fn on_back(handler: impl Fn() + Send + Sync + 'static) {
    if BACK.set(Box::new(handler)).is_err() {
        log::warn!("lifecycle: the back handler was already installed");
    }
}

/// Delivers startup intents and registers a sender for later intents. The sender runs while
/// the intent queue is locked, so it only forwards to the application's link channel.
pub fn on_open_urls(handler: impl Fn(Vec<String>) + Send + Sync + 'static) {
    let mut urls = OPEN_URLS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if !urls.pending.is_empty() {
        handler(std::mem::take(&mut urls.pending));
    }
    urls.handler = Some(Box::new(handler));
}

/// Moves the app to the background, as the Home button does, without ending the Activity.
pub fn leave() {
    let Some(bridge) = BRIDGE.get() else {
        return log::warn!("lifecycle: cannot leave before the activity bridge attached");
    };
    let left = bridge.vm.attach_current_thread(|env| -> Result<(), Error> {
        env.call_static_method(&bridge.class, jni_str!("leave"), jni_sig!("()V"), &[])?;
        Ok(())
    });
    if let Err(error) = left {
        log::error!("lifecycle: cannot leave for the background: {error}");
    }
}

/// Runs `work` on GPUI's thread, the only one that may touch the window.
fn on_gpui(work: impl FnOnce(&AndroidPlatform) + Send + 'static) {
    let Some(platform) = gpui_jni::platform() else {
        return;
    };
    platform
        .foreground_executor()
        .dispatch_on_main_thread(move || work(platform.as_ref()));
}

/// Called from `Activity.onCreate`, every time, to keep the Activity for GPUI's JNI calls.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sonora_host_SonoraActivity_nativeAttach<'caller>(
    mut env: EnvUnowned<'caller>,
    activity: JObject<'caller>,
) {
    env.with_env(|env| -> Result<(), Error> {
        if let Err(error) = gpui_jni::set_host_activity(env, &activity) {
            log::error!("lifecycle: cannot keep the activity: {error}");
        }
        if BRIDGE.get().is_none() {
            let class = env.find_class(jni_str!("app/sonora/host/ActivityBridge"))?;
            let bridge = Bridge {
                vm: env.get_java_vm()?,
                class: env.new_global_ref(&class)?,
            };
            BRIDGE.set(bridge).ok();
        }
        Ok(())
    })
    .resolve::<LogErrorAndDefault>();
}

/// The Activity came back to the foreground.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sonora_host_SonoraActivity_nativeResume<'caller>(
    _env: EnvUnowned<'caller>,
    _this: JObject<'caller>,
) {
    host::resumed();
}

/// The Activity is no longer in the foreground.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sonora_host_SonoraActivity_nativePause<'caller>(
    _env: EnvUnowned<'caller>,
    _this: JObject<'caller>,
) {
    host::paused();
}

/// The user performed the system back action.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sonora_host_SonoraActivity_nativeBack<'caller>(
    _env: EnvUnowned<'caller>,
    _this: JObject<'caller>,
) {
    match BACK.get() {
        Some(back) => back(),
        None => leave(),
    }
}

/// The Activity was asked to open a link or file.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sonora_host_SonoraActivity_nativeOpenUrl<'caller>(
    mut env: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    url: JString<'caller>,
) {
    env.with_env(|env| -> Result<(), Error> {
        let url = url.try_to_string(env)?;
        let mut urls = OPEN_URLS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        match &urls.handler {
            Some(handler) => handler(vec![url]),
            None => urls.pending.push(url),
        }
        Ok(())
    })
    .resolve::<LogErrorAndDefault>();
}

/// The system switched between light and dark.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sonora_host_SonoraActivity_nativeAppearance<'caller>(
    _env: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    dark: jboolean,
) {
    DARK.store(dark, Ordering::Relaxed);
    apply_appearance();
}

/// Applies the latest system appearance once the window exists.
pub fn apply_appearance() {
    on_gpui(|platform| {
        if let Some(window) = platform.primary_window() {
            let appearance = match DARK.load(Ordering::Relaxed) {
                true => WindowAppearance::Dark,
                false => WindowAppearance::Light,
            };
            window.set_appearance(appearance);
        }
    });
}

/// The system bars, cutout, gesture area or keyboard cover this much of the window, in physical
/// pixels. The keyboard counts, so the page keeps what it shows above it.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sonora_host_InsetsHost_nativeInsets<'caller>(
    _env: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    left: jint,
    top: jint,
    right: jint,
    bottom: jint,
) {
    *BARS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) =
        Some((left, top, right, bottom));
    apply_insets();
}

/// Hands the window the edges Kotlin last reported. Android dispatches insets while the Activity
/// lays out, before its surface exists, so the application calls this again once the window does.
pub fn apply_insets() {
    let bars = *BARS.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    on_gpui(move |platform| {
        if let (Some(window), Some(bars)) = (platform.primary_window(), bars) {
            let size = window.physical_size();
            window.update_safe_area((0, 0, size.width.0, size.height.0), Some(bars));
        }
    });
}
