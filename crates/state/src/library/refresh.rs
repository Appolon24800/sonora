//! Refreshing one page from what the library holds for it, rather than the whole library.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use gpui::Context;
use music::{Catalog, Shape, TrackId};

use super::{Landed, Library, LibraryPart, Shelf};

/// A page that shows a part of the library, for [`Library::refresh_shown`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refreshed {
    Album,
    Playlist,
    Folder,
}

/// What a refresh reads of a shelf.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Reads {
    /// The playlists and their folders.
    playlists: bool,
    /// The shelf's own songs: the liked ones, or those in a library the listener fills.
    songs: bool,
    /// The favorites a catalog shelf keeps beside its lists.
    starred: bool,
}

impl Refreshed {
    /// What the page shows of a shelf of `shape`, or `None` when that is nearly all of it. An
    /// album page has hearts on the album and its songs, a playlist page has its own row and
    /// hearts on its songs, and a folder page has playlists alone.
    fn reads(self, shape: Shape) -> Option<Reads> {
        let fixed = shape == Shape::Catalog(Catalog::Fixed);
        match self {
            Self::Album => fixed.then_some(Reads {
                starred: true,
                ..Reads::default()
            }),
            Self::Playlist => Some(Reads {
                playlists: true,
                songs: !fixed,
                starred: shape.is_catalog(),
            }),
            Self::Folder => Some(Reads {
                playlists: true,
                ..Reads::default()
            }),
        }
    }
}

impl Library {
    /// Reads again what `page` shows of `shelf`, and the rows stay on screen meanwhile. It is a
    /// whole [`Library::refresh`] when the page shows nearly everything, while the shelf is
    /// loading, after a part of it failed, and on the local shelf, which asks no provider.
    pub fn refresh_shown(&mut self, shelf: Shelf, page: Refreshed, cx: &mut Context<Self>) {
        let held = self.held(shelf);
        let settled = !shelf.local()
            && !held.loading()
            && held.awaited.is_empty()
            && held.ready().is_some_and(|ready| ready.problems.is_empty());
        let Some(reads) = page.reads(held.shape).filter(|_| settled) else {
            self.refresh(shelf, cx);
            return;
        };
        self.sync_pin_targets(cx);
        if reads.playlists {
            self.relist(HashMap::new(), cx);
        }
        self.refresh_hearts(shelf, reads, cx);
    }

    /// Reads the songs and favorites `reads` names as a load does, without the other parts.
    fn refresh_hearts(&mut self, shelf: Shelf, reads: Reads, cx: &mut Context<Self>) {
        let Some(client) = self.session.read(cx).client_of(shelf) else {
            return;
        };
        let mut tasks = Vec::new();
        if reads.songs {
            let client = client.clone();
            let catalog = self.held(shelf).shape.is_catalog();
            tasks.push(self.stream(
                shelf,
                LibraryPart::Tracks,
                async move {
                    match catalog {
                        true => client.all_tracks_paged().await,
                        false => client.saved_tracks_paged().await,
                    }
                },
                Landed::Tracks,
                cx,
            ));
        }
        if reads.starred {
            let (tracks, albums) = (client.clone(), client.clone());
            tasks.extend([
                self.io.load(
                    async move { tracks.saved_tracks().await },
                    move |this, loaded, cx| this.land_starred(shelf, Landed::Tracks(loaded), cx),
                    cx,
                ),
                self.io.load(
                    async move { albums.saved_albums().await },
                    move |this, loaded, cx| this.land_starred(shelf, Landed::Albums(loaded), cx),
                    cx,
                ),
                self.io.load(
                    async move { client.saved_artists().await },
                    move |this, loaded, cx| this.land_starred(shelf, Landed::Artists(loaded), cx),
                    cx,
                ),
            ]);
        }
        if tasks.is_empty() {
            return;
        }

        // a change whose request is still out may be missed by these reads, as in a load
        let asked: HashSet<TrackId> = self.pending.keys().cloned().collect();
        let held = self.held_mut(shelf);
        held.edits.retain(|(id, _)| asked.contains(id));
        held.starring = reads.starred;
        if reads.songs {
            held.awaited.push(LibraryPart::Tracks);
            held.stale.insert(LibraryPart::Tracks);
        }
        held.started = Some(Instant::now());
        held.tasks = tasks;
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pull on a page never reads the lists of albums and artists, which none of them shows,
    /// and still reads whatever says which of its songs are liked.
    #[test]
    fn a_page_reads_only_what_it_shows() {
        let fixed = Shape::Catalog(Catalog::Fixed);
        let editable = Shape::Catalog(Catalog::Editable);
        let reads = |playlists, songs, starred| {
            Some(Reads {
                playlists,
                songs,
                starred,
            })
        };
        assert_eq!(Refreshed::Playlist.reads(fixed), reads(true, false, true));
        assert_eq!(Refreshed::Playlist.reads(editable), reads(true, true, true));
        assert_eq!(
            Refreshed::Playlist.reads(Shape::Saved),
            reads(true, true, false)
        );
        assert_eq!(Refreshed::Album.reads(fixed), reads(false, false, true));
        assert_eq!(Refreshed::Album.reads(editable), None);
        assert_eq!(Refreshed::Album.reads(Shape::Saved), None);
        for shape in [fixed, editable, Shape::Saved] {
            assert_eq!(Refreshed::Folder.reads(shape), reads(true, false, false));
        }
    }
}
