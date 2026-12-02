//! The system media session: what the native player publishes goes to Kotlin's `MediaHost`, and
//! the notification's buttons, headset buttons and audio focus come back as [`MediaCommand`].

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use host::{MediaCommand, MediaState, NowPlaying};
use jni::{JValue, jni_sig, jni_str, objects::JObject};

use crate::bootstrap::with_env;

const STARTUP_COMMANDS: usize = 32;

type Handler = Box<dyn Fn(MediaCommand) + Send + Sync>;

/// Media buttons can arrive before GPUI has restored playback and installed its sender.
enum Commands {
    Starting(VecDeque<MediaCommand>),
    Ready(Handler),
}

static COMMANDS: Mutex<Commands> = Mutex::new(Commands::Starting(VecDeque::new()));

/// The media session, through Kotlin's `MediaHost`.
struct Media;

/// The media session, which `state` publishes to.
pub(super) fn host() -> Arc<dyn host::MediaHost> {
    Arc::new(Media)
}

impl host::MediaHost for Media {
    fn publish(&self, now_playing: NowPlaying) {
        let published = with_env(|env| {
            let class = crate::bootstrap::app_class(env, jni_str!("app.sonora.host.MediaHost"))?;
            let title = env.new_string(now_playing.title)?;
            let artists = env.new_string(now_playing.artists.join(", "))?;
            let album = env.new_string(now_playing.album.unwrap_or_default())?;
            let artwork: JObject = match now_playing.artwork_url {
                Some(url) => env.new_string(strip_scheme(&url))?.into(),
                None => JObject::null(),
            };
            let duration = i64::try_from(now_playing.duration.unwrap_or_default().as_millis())
                .unwrap_or(i64::MAX);
            env.call_static_method(
                &class,
                jni_str!("publish"),
                jni_sig!(
                    "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;J)V"
                ),
                &[
                    JValue::Object(&title),
                    JValue::Object(&artists),
                    JValue::Object(&album),
                    JValue::Object(&artwork),
                    JValue::Long(duration),
                ],
            )?
            .v()?;
            Ok(())
        });
        if let Err(error) = published {
            log::warn!("media: cannot publish the track: {error:#}");
        }
    }

    fn playback(&self, state: MediaState) {
        let published = with_env(|env| {
            let class = crate::bootstrap::app_class(env, jni_str!("app.sonora.host.MediaHost"))?;
            let position = i64::try_from(state.position.as_millis()).unwrap_or(i64::MAX);
            env.call_static_method(
                &class,
                jni_str!("playback"),
                jni_sig!("(ZJZZZ)V"),
                &[
                    JValue::Bool(state.playing),
                    JValue::Long(position),
                    JValue::Bool(state.can_next),
                    JValue::Bool(state.can_previous),
                    JValue::Bool(state.can_seek),
                ],
            )?
            .v()?;
            Ok(())
        });
        if let Err(error) = published {
            log::warn!("media: cannot publish playback: {error:#}");
        }
    }

    fn stop(&self) {
        if let Err(error) = with_env(|env| {
            let class = crate::bootstrap::app_class(env, jni_str!("app.sonora.host.MediaHost"))?;
            env.call_static_method(&class, jni_str!("stop"), jni_sig!("()V"), &[])?
                .v()?;
            Ok(())
        }) {
            log::warn!("media: cannot stop the session: {error:#}");
        }
    }

    fn on_command(&self, handler: Handler) {
        let mut commands = COMMANDS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Commands::Starting(pending) = &mut *commands else {
            return log::warn!("media: the command handler was already installed");
        };
        // The handler only sends to the GPUI task. Keep the lock so a new press cannot overtake
        // an earlier one while the queue drains.
        pending.drain(..).for_each(&handler);
        *commands = Commands::Ready(handler);
    }
}

/// A command from Kotlin's media session, notification or audio focus.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_sonora_host_NativeBridge_nativeMedia<'caller>(
    mut env: jni::EnvUnowned<'caller>,
    _class: jni::objects::JClass<'caller>,
    action: jni::objects::JString<'caller>,
    value: i64,
) {
    env.with_env(|env| -> jni::errors::Result<()> {
        let action = action.try_to_string(env)?;
        let command = match action.as_str() {
            "play" => MediaCommand::Play,
            "pause" => MediaCommand::Pause,
            "toggle" => MediaCommand::Toggle,
            "next" => MediaCommand::Next,
            "previous" => MediaCommand::Previous,
            "seek" => MediaCommand::Seek(std::time::Duration::from_millis(value.max(0) as u64)),
            "focus-lost" => MediaCommand::FocusLost,
            "focus-gain" => MediaCommand::FocusReturned,
            "noisy" => MediaCommand::Noisy,
            other => {
                log::warn!("media: unknown action {other}");
                return Ok(());
            }
        };
        forward(command);
        Ok(())
    })
    .resolve::<jni::errors::LogErrorAndDefault>();
}

/// Hands a command to the installed sender, or keeps it until the saved session is ready.
fn forward(command: MediaCommand) {
    let mut commands = COMMANDS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match &mut *commands {
        Commands::Ready(handler) => handler(command),
        Commands::Starting(pending) => {
            if matches!(command, MediaCommand::Play | MediaCommand::Pause)
                && matches!(
                    pending.back(),
                    Some(MediaCommand::Play | MediaCommand::Pause)
                )
            {
                pending.pop_back();
            }
            if pending.len() == STARTUP_COMMANDS {
                pending.pop_front();
            }
            pending.push_back(command);
        }
    }
}

/// The path of a `file://` url, and anything else as it is.
fn strip_scheme(url: &str) -> &str {
    url.strip_prefix("file://").unwrap_or(url)
}
