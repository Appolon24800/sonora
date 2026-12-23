//! What the home page draws its own shelves from.

use std::sync::Arc;

use gpui::App;
use music::{Album, Playlist, SavedArtist};

use crate::{Library, LibraryPart, Shelf};

/// The rows of one library shelf, shared rather than copied.
pub(crate) struct Stock {
    pub(crate) albums: Arc<Vec<Album>>,
    /// The favorite albums, where `albums` lists more than those.
    pub(crate) favorites: Arc<Vec<Album>>,
    pub(crate) artists: Arc<Vec<SavedArtist>>,
    pub(crate) playlists: Arc<Vec<Playlist>>,
}

impl Library {
    /// The albums, artists and playlists of `shelf`, once all of them are in.
    pub(crate) fn stock(&self, shelf: Shelf, cx: &App) -> Option<Stock> {
        let parts = [
            LibraryPart::Albums,
            LibraryPart::Artists,
            LibraryPart::Playlists,
        ];
        if parts.into_iter().any(|part| self.waiting(shelf, part, cx)) {
            return None;
        }
        let held = self.held(shelf);
        let ready = held.ready()?;
        Some(Stock {
            albums: ready.albums.share(),
            favorites: match held.shape.is_catalog() {
                true => held.starred.albums.share(),
                false => Arc::default(),
            },
            artists: ready.artists.share(),
            playlists: ready.playlists.share(),
        })
    }
}
