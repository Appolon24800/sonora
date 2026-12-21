//! The system's folder picker, through Kotlin's `PickerHost`.

use std::path::PathBuf;
use std::sync::Mutex;

use anyhow::{Result, anyhow};
use host::{FolderAnswer, FolderRefusal};
use jni::{
    EnvUnowned,
    errors::LogErrorAndDefault,
    jni_sig, jni_str,
    objects::{JClass, JString},
};

use crate::bootstrap::{app_class, with_env};

/// Who waits for the folder. A new request replaces one whose picker went away without an answer.
static ASKING: Mutex<Option<FolderAnswer>> = Mutex::new(None);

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
