use std::ffi::c_void;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Result, anyhow};
use gpui::App;
use host::{MediaCommand, MediaState, NowPlaying};
use music::Track;
use tokio::sync::mpsc;

use super::Command;
use crate::{PlaybackState, Repeat};

/// The system media session, its notification and headset buttons, through the host. The host
/// has no shuffle, repeat or volume to set.
pub struct Controls {
    media: Arc<dyn host::MediaHost>,
    /// Whether the last state published had a track, so the end of a queue can end the session.
    active: bool,
}

impl Controls {
    pub fn new(
        _hwnd: Option<*mut c_void>,
        commands: mpsc::UnboundedSender<Command>,
        _cx: &mut App,
    ) -> Result<Self> {
        let media = host::media().ok_or_else(|| anyhow!("the platform has no media session"))?;
        media.on_command(Box::new(move |command| {
            let command = match command {
                MediaCommand::Play => Command::Play,
                MediaCommand::Pause => Command::Pause,
                MediaCommand::Toggle => Command::Toggle,
                MediaCommand::Next => Command::Next,
                MediaCommand::Previous => Command::Previous,
                MediaCommand::Seek(at) => Command::Seek(at),
                MediaCommand::FocusLost => Command::FocusLost,
                MediaCommand::FocusReturned => Command::FocusReturned,
                MediaCommand::Noisy => Command::Noisy,
            };
            commands.send(command).ok();
        }));
        Ok(Self {
            media,
            active: false,
        })
    }

    /// Publishes `track` with `cover`, a `file://` path or a url.
    pub fn describe(&mut self, track: Option<&Track>, cover: Option<&str>, _cx: &App) {
        self.media.publish(match track {
            Some(track) => NowPlaying {
                title: track.name.clone(),
                artists: vec![track.artists.to_string()],
                album: Some(track.album.to_string()),
                artwork_url: cover.map(str::to_owned),
                duration: Some(track.duration),
            },
            None => NowPlaying::default(),
        });
    }

    /// Playing keeps the foreground service up, a pause leaves a notification the listener can
    /// dismiss, and nothing playing ends the session.
    pub fn set_playback(&mut self, state: &PlaybackState, at: Duration) {
        let playing = matches!(state, PlaybackState::Playing | PlaybackState::Loading);
        let ended = matches!(state, PlaybackState::Idle | PlaybackState::Failed(_));
        match (self.active, ended) {
            (true, true) => {
                self.active = false;
                self.media.stop();
            }
            (false, true) => {}
            _ => {
                self.active = true;
                self.media.playback(MediaState {
                    playing,
                    position: at,
                    can_next: true,
                    can_previous: true,
                    can_seek: true,
                });
            }
        }
    }

    pub fn seeked(&mut self, _at: Duration) {}

    pub fn set_volume(&mut self, _level: f64) {}

    pub fn set_shuffle(&mut self, _on: bool) {}

    pub fn set_repeat(&mut self, _repeat: Repeat) {}
}
