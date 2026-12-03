//! Touch and hardware key events from Kotlin, which calls these on Android's UI thread.

use gpui_mobile::android::host::{self, Pointer};
use jni::{
    Env, EnvUnowned, bind_java_type,
    errors::{Error, LogErrorAndDefault},
    objects::{JObject, JString},
    sys::{jboolean, jint, jlong},
};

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

/// Called from `Activity.onTouchEvent`. Returns whether GPUI took the event.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sonora_host_SonoraActivity_nativeMotion<'caller>(
    mut env: EnvUnowned<'caller>,
    _this: JObject<'caller>,
    event: MotionEvent<'caller>,
) -> jboolean {
    env.with_env(|env| -> Result<jboolean, Error> {
        let action = event.get_action_masked(env)?.max(0) as u32;
        let count = event.get_pointer_count(env)?;
        if count == 1 {
            let pointer = pointer_at(&event, env, 0)?;
            return Ok(host::motion_event(action, 0, &[pointer]));
        }

        let index = event.get_action_index(env)?.max(0) as usize;
        let pointers = (0..count)
            .map(|index| pointer_at(&event, env, index))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(host::motion_event(action, index, &pointers))
    })
    .resolve::<LogErrorAndDefault>()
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
