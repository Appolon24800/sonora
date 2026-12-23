//! Touch and hardware key events from Kotlin, which calls these on Android's UI thread.

use gpui_mobile::android::{
    event_instant,
    host::{self, Pointer},
};
use std::{cell::RefCell, time::Instant};

use jni::{
    Env, EnvUnowned, bind_java_type,
    errors::{Error, LogErrorAndDefault},
    objects::{JObject, JString},
    sys::{jboolean, jint, jlong},
};

/// `MotionEvent.ACTION_DOWN`: the first finger of a new gesture.
const ACTION_DOWN: u32 = 0;
/// `MotionEvent.ACTION_UP`: the last finger lifted.
const ACTION_UP: u32 = 1;
/// `MotionEvent.ACTION_CANCEL`: the gesture was taken away.
const ACTION_CANCEL: u32 = 3;
const ACTION_POINTER_DOWN: u32 = 5;
/// `MotionEvent.ACTION_POINTER_UP`: one finger lifted while others stay down.
const ACTION_POINTER_UP: u32 = 6;

thread_local! {
    /// The fingers of the gesture in progress, as last reported, on Android's UI thread.
    static LIVE: RefCell<Vec<Pointer>> = const { RefCell::new(Vec::new()) };
}

bind_java_type! {
    /// Caches the Android framework method IDs used on every touch event.
    pub MotionEvent => android.view.MotionEvent,
    methods {
        fn get_action_masked() -> jint,
        fn get_action_index() -> jint,
        fn get_pointer_count() -> jint,
        fn get_pointer_id(index: jint) -> jint,
        fn get_x(index: jint) -> jfloat,
        fn get_y(index: jint) -> jfloat,
    },
}

/// Called from `Activity.dispatchTouchEvent` with the time of the event in nanoseconds. Returns
/// whether GPUI took the event.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sonora_host_SonoraActivity_nativeMotion<'caller>(
    mut env: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    event: MotionEvent<'caller>,
    nanos: jlong,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, Error> {
        let time = event_instant(nanos);
        let action = event.get_action_masked(env)?.max(0) as u32;
        let count = event.get_pointer_count(env)?;
        if action == ACTION_DOWN {
            cancel_touches();
        }
        if count == 1 {
            let pointer = pointer_at(&event, env, 0)?;
            track_live(action, 0, &[pointer]);
            return Ok(host::motion_event(action, 0, &[pointer], time));
        }

        let index = event.get_action_index(env)?.max(0) as usize;
        let pointers = (0..count)
            .map(|index| pointer_at(&event, env, index))
            .collect::<Result<Vec<_>, _>>()?;
        if action == ACTION_POINTER_DOWN
            && let Some(pointer) = pointers.get(index)
            && LIVE.with_borrow(|live| live.iter().any(|old| old.id == pointer.id))
        {
            cancel_touches();
        }
        track_live(action, index, &pointers);
        Ok(host::motion_event(action, index, &pointers, time))
    })
    .resolve::<LogErrorAndDefault>()
}

/// Cancels a gesture that never ended before a new one begins. When the system back swipe takes
/// over a touch the app has already seen go down, Android sends the app no `ACTION_CANCEL`, and
/// GPUI would wait on that finger forever and ignore every later tap.
pub(crate) fn cancel_touches() {
    let stale = LIVE.with_borrow_mut(std::mem::take);
    if !stale.is_empty() {
        host::motion_event(ACTION_CANCEL, 0, &stale, Instant::now());
    }
}

/// Android can take focus without delivering the last touch event.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sonora_host_SonoraActivity_nativeCancelTouches<'caller>(
    _env: EnvUnowned<'caller>,
    _this: JObject<'caller>,
) {
    cancel_touches();
}

/// Remembers which fingers are down after `action`, for [`cancel_touches`].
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

/// Reads one pointer's ID and physical coordinates at its index in the event.
fn pointer_at(event: &MotionEvent<'_>, env: &Env<'_>, index: jint) -> Result<Pointer, Error> {
    Ok(Pointer {
        id: event.get_pointer_id(env, index)?,
        x: event.get_x(env, index)?,
        y: event.get_y(env, index)?,
    })
}
