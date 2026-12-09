//! Touch and hardware key events from Kotlin, which calls these on Android's UI thread.

use gpui_mobile::android::host::{self, Pointer};
use std::cell::RefCell;

use jni::{
    EnvUnowned, JValue,
    errors::{Error, LogErrorAndDefault},
    jni_sig, jni_str,
    objects::{JObject, JString},
    sys::{jboolean, jint, jlong},
};

/// `MotionEvent.ACTION_DOWN`: the first finger of a new gesture.
const ACTION_DOWN: u32 = 0;
/// `MotionEvent.ACTION_UP`: the last finger lifted.
const ACTION_UP: u32 = 1;
/// `MotionEvent.ACTION_CANCEL`: the gesture was taken away.
const ACTION_CANCEL: u32 = 3;
/// `MotionEvent.ACTION_POINTER_UP`: one finger lifted while others stay down.
const ACTION_POINTER_UP: u32 = 6;

thread_local! {
    /// The fingers of the gesture in progress, as last reported, on Android's UI thread.
    static LIVE: RefCell<Vec<Pointer>> = const { RefCell::new(Vec::new()) };
}

/// Called from `Activity.onTouchEvent`. Returns whether GPUI took the event.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sonora_host_SonoraActivity_nativeMotion<'caller>(
    mut env: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    event: JObject<'caller>,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, Error> {
        let action = env
            .call_method(&event, jni_str!("getActionMasked"), jni_sig!("()I"), &[])?
            .i()?;
        let index = env
            .call_method(&event, jni_str!("getActionIndex"), jni_sig!("()I"), &[])?
            .i()?;
        let count = env
            .call_method(&event, jni_str!("getPointerCount"), jni_sig!("()I"), &[])?
            .i()?;
        let mut pointers = Vec::with_capacity(count.max(0) as usize);
        for at in 0..count {
            let at = [JValue::Int(at)];
            let coordinate = |env: &mut jni::Env, name: &jni::strings::JNIStr| {
                env.call_method(&event, name, jni_sig!("(I)F"), &at)?.f()
            };
            pointers.push(Pointer {
                id: env
                    .call_method(&event, jni_str!("getPointerId"), jni_sig!("(I)I"), &at)?
                    .i()?,
                x: coordinate(env, jni_str!("getX"))?,
                y: coordinate(env, jni_str!("getY"))?,
            });
        }
        let (action, index) = (action.max(0) as u32, index.max(0) as usize);
        close_stolen_gesture(action);
        track_live(action, index, &pointers);
        Ok(host::motion_event(action, index, &pointers))
    })
    .resolve::<LogErrorAndDefault>()
}

/// Cancels a gesture that never ended before a new one begins. When the system back swipe takes
/// over a touch the app has already seen go down, Android sends the app no `ACTION_CANCEL`, and
/// GPUI would wait on that finger forever and ignore every later tap.
fn close_stolen_gesture(action: u32) {
    if action != ACTION_DOWN {
        return;
    }
    let stale = LIVE.with_borrow_mut(std::mem::take);
    if !stale.is_empty() {
        host::motion_event(ACTION_CANCEL, 0, &stale);
    }
}

/// Remembers which fingers are down after `action`, for [`close_stolen_gesture`].
fn track_live(action: u32, index: usize, pointers: &[Pointer]) {
    LIVE.with_borrow_mut(|live| match action {
        ACTION_UP | ACTION_CANCEL => live.clear(),
        ACTION_POINTER_UP => {
            live.clear();
            live.extend(
                pointers
                    .iter()
                    .enumerate()
                    .filter(|(at, _)| *at != index)
                    .map(|(_, pointer)| *pointer),
            );
        }
        _ => {
            live.clear();
            live.extend_from_slice(pointers);
        }
    });
}

/// Called from `Activity.dispatchKeyEvent`, for every key but Back, which goes to `nativeBack`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sonora_host_SonoraActivity_nativeKey<'caller>(
    _env: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    code: jint,
    action: jint,
    meta: jint,
) {
    // A key press is as likely as a touch to start an animation. See `gpui::wake_gpu`.
    if action == 0 {
        gpui::wake_gpu();
    }
    host::key(code, action, meta);
}

/// Called from the Activity's input connection, with text offsets in UTF-16 code units.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sonora_host_SonoraActivity_nativeIme<'caller>(
    mut env: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    session: jlong,
    kind: jint,
    text: JString<'caller>,
    start: jint,
    end: jint,
) {
    env.with_env(|env| -> Result<(), Error> {
        let text = text.try_to_string(env)?;
        host::ime_event(
            session.max(0) as u64,
            kind,
            text,
            start.max(0) as usize,
            end.max(0) as usize,
        );
        Ok(())
    })
    .resolve::<LogErrorAndDefault>();
}
