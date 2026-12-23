//! What only the operating system can do on Android, behind the `host` seam.

use gpui_mobile::android::jni as gpui_jni;
use jni::{JValue, errors::Error, jni_sig, jni_str};

use crate::bootstrap::{app_class, with_env};

/// `Intent.FLAG_ACTIVITY_NEW_TASK`: the opener runs with no Activity of its own.
const NEW_TASK: i32 = 0x10000000;
/// `Configuration.UI_MODE_TYPE_MASK` and `UI_MODE_TYPE_NORMAL`: the mode of an ordinary phone
/// or tablet, rather than a car, a desk dock, a television or a watch.
const UI_MODE_TYPE: i32 = 0x0f;
const UI_MODE_NORMAL: i32 = 0x01;
/// The shorter screen side in dp from which Android lays apps out for a tablet.
const TABLET_WIDTH: i32 = 600;

/// Installs Android's services. Runs once, before anything reads them.
pub(crate) fn install() {
    host::install(host::Services {
        capabilities: Some(host::Capabilities::NONE),
        form_factor: Some(form_factor()),
        opener: Some(Box::new(open)),
        status_bar: Some(crate::lifecycle::status_bar),
        gesture_bar: Some(crate::lifecycle::hide_gesture_bar),
        back: Some(crate::back::hold),
        credentials: Some(crate::keystore::credentials()),
        media: Some(crate::media::host()),
        folder_picker: Some(crate::picker::pick_folder),
        document_picker: Some(crate::picker::pick_document),
        document_writer: Some(crate::picker::write_document),
        sharer: Some(share),
        ..host::Services::default()
    });
}

/// A phone where the screen's shorter side is phone-sized, and otherwise a device Sonora does not
/// name, such as a tablet, a Chromebook or a television.
fn form_factor() -> host::FormFactor {
    match crate::bootstrap::screen() {
        Some((width, mode))
            if mode & UI_MODE_TYPE == UI_MODE_NORMAL && (1..TABLET_WIDTH).contains(&width) =>
        {
            host::FormFactor::Phone
        }
        _ => host::FormFactor::Unknown,
    }
}

/// Puts a link on the system's share sheet. A failure is logged without the link.
fn share(link: &str) {
    let shared = with_env(|env| {
        let class = app_class(env, jni_str!("app.sonora.host.ShareHost"))?;
        let link = env.new_string(link)?;
        env.call_static_method(
            &class,
            jni_str!("shareLink"),
            jni_sig!("(Ljava/lang/String;)V"),
            &[JValue::from(&link)],
        )?
        .v()
    });
    if let Err(error) = shared {
        log::warn!("host: cannot open the share sheet: {error}");
    }
}

/// Opens a link in whatever the system uses for it. A failure is logged without the link, since
/// a sign-in link carries secrets.
fn open(url: &str) {
    let opened = gpui_jni::with_env(|env| {
        let activity = gpui_jni::activity(env)?;
        let mut open = || -> Result<(), Error> {
            let link = env.new_string(url)?;
            let uri = env
                .call_static_method(
                    jni_str!("android/net/Uri"),
                    jni_str!("parse"),
                    jni_sig!("(Ljava/lang/String;)Landroid/net/Uri;"),
                    &[JValue::from(&link)],
                )?
                .l()?;
            let view = env.new_string("android.intent.action.VIEW")?;
            let intent = env.new_object(
                jni_str!("android/content/Intent"),
                jni_sig!("(Ljava/lang/String;Landroid/net/Uri;)V"),
                &[JValue::from(&view), JValue::Object(&uri)],
            )?;
            env.call_method(
                &intent,
                jni_str!("addFlags"),
                jni_sig!("(I)V"),
                &[JValue::Int(NEW_TASK)],
            )?
            .v()?;
            env.call_method(
                &activity,
                jni_str!("startActivity"),
                jni_sig!("(Landroid/content/Intent;)V"),
                &[JValue::Object(&intent)],
            )?
            .v()?;
            Ok(())
        };
        open().map_err(|error| {
            env.exception_clear();
            error.to_string()
        })
    });
    if let Err(error) = opened {
        log::warn!("host: cannot open a link: {error}");
    }
}
