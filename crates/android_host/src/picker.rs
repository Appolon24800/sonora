//! The system's folder picker and save dialog, through Kotlin's `PickerHost`.

use std::io;
use std::path::PathBuf;
use std::sync::Mutex;

use anyhow::{Result, anyhow};
use host::{DocumentAnswer, FolderAnswer, FolderRefusal};
use jni::{
    EnvUnowned, JValue,
    errors::LogErrorAndDefault,
    jni_sig, jni_str,
    objects::{JClass, JString},
};

use crate::bootstrap::{app_class, with_env};

/// Who waits for the folder. A new request replaces one whose picker went away without an answer.
static ASKING: Mutex<Option<FolderAnswer>> = Mutex::new(None);

/// Who waits for the file a save dialog makes, on the same terms.
static SAVING: Mutex<Option<DocumentAnswer>> = Mutex::new(None);

/// Opens the picker over the app and returns at once. The answer arrives in `nativeFolder`.
pub(crate) fn pick_folder(answer: FolderAnswer) {
    asking().replace(answer);
    let opened = with_env(|env| {
        let class = app_class(env, jni_str!("app.sonora.host.PickerHost"))?;
        env.call_static_method(&class, jni_str!("pickFolder"), jni_sig!("()V"), &[])?
            .v()
    });
    if let Err(error) = opened {
        reply(Err(error.into()));
    }
}

/// What came of the picker and the permission prompt behind it, on Android's UI thread. `detail`
/// is the path of a chosen folder, or what went wrong.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sonora_host_PickerHost_nativeFolder<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    outcome: JString<'caller>,
    detail: JString<'caller>,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        let detail = detail.try_to_string(env)?;
        reply(match outcome.try_to_string(env)?.as_str() {
            "chosen" => Ok(Some(PathBuf::from(detail))),
            "cancelled" => Ok(None),
            "denied" => Err(FolderRefusal::Denied.into()),
            "unreachable" => Err(FolderRefusal::Unreachable.into()),
            _ => Err(anyhow!(detail)),
        });
        Ok(())
    })
    .resolve::<LogErrorAndDefault>();
}

/// Opens the save dialog for a file named `name` and returns at once. The answer arrives in
/// `nativeDocument`.
pub(crate) fn pick_document(name: &str, answer: DocumentAnswer) {
    saving().replace(answer);
    let opened = with_env(|env| {
        let class = app_class(env, jni_str!("app.sonora.host.PickerHost"))?;
        let name = env.new_string(name)?;
        env.call_static_method(
            &class,
            jni_str!("pickDocument"),
            jni_sig!("(Ljava/lang/String;)V"),
            &[JValue::from(&name)],
        )?
        .v()
    });
    if let Err(error) = opened {
        saved(Err(error.into()));
    }
}

/// Writes a file the save dialog made. A cloud drive can take a while, so call it off GPUI's
/// thread.
pub(crate) fn write_document(document: &str, data: &[u8]) -> io::Result<()> {
    let failure = with_env(|env| {
        let class = app_class(env, jni_str!("app.sonora.host.PickerHost"))?;
        let document = env.new_string(document)?;
        let data = env.byte_array_from_slice(data)?;
        let failure = env
            .call_static_method(
                &class,
                jni_str!("writeDocument"),
                jni_sig!("(Ljava/lang/String;[B)Ljava/lang/String;"),
                &[JValue::from(&document), JValue::from(&data)],
            )?
            .l()?;
        env.cast_local::<JString>(failure)?.try_to_string(env)
    })
    .map_err(io::Error::other)?;
    match failure.is_empty() {
        true => Ok(()),
        false => Err(io::Error::other(failure)),
    }
}

/// What came of the save dialog, on Android's UI thread. `detail` is the address of the file, or
/// what went wrong.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sonora_host_PickerHost_nativeDocument<'caller>(
    mut env: EnvUnowned<'caller>,
    _class: JClass<'caller>,
    outcome: JString<'caller>,
    detail: JString<'caller>,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        let detail = detail.try_to_string(env)?;
        saved(match outcome.try_to_string(env)?.as_str() {
            "chosen" => Ok(Some(PathBuf::from(detail))),
            "cancelled" => Ok(None),
            _ => Err(anyhow!(detail)),
        });
        Ok(())
    })
    .resolve::<LogErrorAndDefault>();
}

fn saved(document: Result<Option<PathBuf>>) {
    let waiting = saving().take();
    if let Some(answer) = waiting {
        answer.send(document).ok();
    }
}

fn saving() -> std::sync::MutexGuard<'static, Option<DocumentAnswer>> {
    SAVING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Hands the answer to whoever waits for it. Nobody does once Android has killed the process
/// behind the picker and started it again.
fn reply(folder: Result<Option<PathBuf>>) {
    let waiting = asking().take();
    if let Some(answer) = waiting {
        answer
            .send(folder.map(|path| path.map(|path| vec![path])))
            .ok();
    }
}

fn asking() -> std::sync::MutexGuard<'static, Option<FolderAnswer>> {
    ASKING
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
