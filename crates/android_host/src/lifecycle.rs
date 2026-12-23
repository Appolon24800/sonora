//! Activity lifecycle events. Kotlin calls these exports on Android's UI thread. They pass
//! events and window state to GPUI without waiting for it.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};

use gpui::AppLifecyclePhase;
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

/// How native threads reach `ActivityBridge`. Looking the class up from GPUI's thread would use
/// the system class loader, which cannot see app classes, so it is kept from `nativeAttach`.
pub(crate) static BRIDGE: OnceLock<Bridge> = OnceLock::new();

/// The VM and a lasting reference to `ActivityBridge`.
pub(crate) struct Bridge {
    pub(crate) vm: JavaVM,
    pub(crate) class: Global<JClass<'static>>,
}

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

/// Keeps the top inset stable while scrolling a page that can show system icons.
pub(crate) fn status_bar(mode: ::host::StatusBar) {
    use ::host::StatusBar;
    use jni::JValue;

    let Some(bridge) = BRIDGE.get() else {
        return;
    };
    let result = bridge.vm.attach_current_thread(|env| -> Result<(), Error> {
        env.call_static_method(
            &bridge.class,
            jni_str!("statusBar"),
            jni_sig!("(ZZZ)V"),
            &[
                JValue::Bool(mode != StatusBar::Hidden),
                JValue::Bool(matches!(mode, StatusBar::Visible { .. })),
                JValue::Bool(mode == StatusBar::Visible { dark_icons: true }),
            ],
        )?;
        Ok(())
    });
    if let Err(error) = result {
        log::error!("lifecycle: cannot update status bar: {error}");
    }
}

/// Hides or shows the gesture bar, on the Activity on screen.
pub(crate) fn hide_gesture_bar(hidden: bool) {
    let Some(bridge) = BRIDGE.get() else {
        return;
    };
    let result = bridge.vm.attach_current_thread(|env| -> Result<(), Error> {
        env.call_static_method(
            &bridge.class,
            jni_str!("hideGestureBar"),
            jni_sig!("(Z)V"),
            &[jni::JValue::Bool(hidden)],
        )?;
        Ok(())
    });
    if let Err(error) = result {
        log::error!("lifecycle: cannot update the gesture bar: {error}");
    }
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

/// What [`prepare_gpu_after`] waits for: an Activity, since a process Android started for the
/// widget or a media button may never draw, and the environment, which the graphics drivers read.
const ACTIVITY: u8 = 1;
pub(crate) const ENVIRONMENT: u8 = 2;

/// Notes that one of the two is there, and has the GPU set up while the app launches once both
/// are.
pub(crate) fn prepare_gpu_after(ready: u8) {
    static READY: AtomicU8 = AtomicU8::new(0);
    if READY.fetch_or(ready, Ordering::AcqRel) | ready == ACTIVITY | ENVIRONMENT {
        host::prepare_gpu();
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
    prepare_gpu_after(ACTIVITY);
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

/// Reports Activity start, stop and destruction to GPUI's lifecycle observers.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sonora_host_SonoraActivity_nativeLifecycle<'caller>(
    _env: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    phase: jint,
) {
    let phase = match phase {
        0 => AppLifecyclePhase::Foreground,
        1 => AppLifecyclePhase::Background,
        2 => AppLifecyclePhase::Disconnected,
        _ => return,
    };
    host::lifecycle(phase);
}

/// Passes Android's process memory pressure level to GPUI.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sonora_host_NativeBridge_nativeTrimMemory<'caller>(
    _env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    level: jint,
) {
    host::trim_memory(level.max(0) as u32);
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

/// Reports additive sources of obstruction as separate sets of physical edges. GPUI resolves
/// their overlap when it lays out the page.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sonora_host_InsetsHost_nativeInsets<'caller>(
    _env: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    safe_left: jint,
    safe_top: jint,
    safe_right: jint,
    safe_bottom: jint,
    ime_left: jint,
    ime_top: jint,
    ime_right: jint,
    ime_bottom: jint,
    cutout_left: jint,
    cutout_right: jint,
    corner_radius: jint,
) {
    ::host::set_top_cutout(cutout_left..cutout_right);
    ::host::set_window_corner_radius(corner_radius);
    host::set_insets(
        (safe_left, safe_top, safe_right, safe_bottom),
        (ime_left, ime_top, ime_right, ime_bottom),
    );
}
