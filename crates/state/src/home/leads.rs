//! The shelves every home page opens with: what was played lately, the new releases and the
//! editors' picks. This follows `logic::home` of sonora-core, which takes its place once the fork
//! moves to that repository.

use std::collections::HashSet;

use music::{Album, GenreItem, GenreSection, SectionLink, Track};

use super::{ADDED_LIMIT, RELEASES_TITLE};

/// The Fluent key over the shelf of what was played lately. A provider that puts it over a shelf of
/// its own vouches that the shelf holds what Sonora played too.
const PLAYED_TITLE: &str = "home-recently-played";

/// The Fluent key over the newest releases a provider has, whoever they are by.
const NEWEST_TITLE: &str = "home-newest-releases";

/// What services call a shelf of what was played lately. Sonora reads every feed in English.
const PLAYED_NAMES: [&str; 3] = [
    "recently played",
    "continue streaming",
    "continue listening",
];
/// What services call a shelf of new releases.
const RELEASES_NAMES: [&str; 3] = ["new releases", "new releases for you", "newest releases"];

/// The shelves every home page opens with, in this order.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lead {
    Played,
    Releases,
    Picks,
}

impl Lead {
    /// Which of them `section` is, whether Sonora made it or the provider did.
    fn of(section: &GenreSection) -> Option<Self> {
        match (&section.more, section.title.as_str()) {
            (Some(SectionLink::Releases), _) | (_, NEWEST_TITLE) => return Some(Self::Releases),
            (Some(SectionLink::Picks), _) => return Some(Self::Picks),
            (_, PLAYED_TITLE) => return Some(Self::Played),
            _ => {}
        }
        let name = section.title.trim().to_lowercase();
        if PLAYED_NAMES.contains(&name.as_str()) {
            return Some(Self::Played);
        }
        RELEASES_NAMES
            .contains(&name.as_str())
            .then_some(Self::Releases)
    }

    /// Takes the provider's shelves of this kind off `page` and answers with the one shelf that
    /// stands for them: `added`, unless the provider's own is known to say more, or whatever the
    /// provider had when there is nothing to add.
    fn taken(
        self,
        page: &mut Vec<GenreSection>,
        added: Option<GenreSection>,
    ) -> Option<GenreSection> {
        let own = page
            .extract_if(.., |section| Self::of(section) == Some(self))
            .reduce(|first, _| first);
        match own {
            Some(own) if own.more.is_some() || own.title == PLAYED_TITLE => Some(own),
            own => added.or(own),
        }
    }
}

/// The shelf of what `plays` came from, the newest play first: each album once, and the song itself
/// where it names no album. `None` when nothing was played.
pub(super) fn played_shelf(plays: &[Track]) -> Option<GenreSection> {
    let mut albums = HashSet::new();
    let mut songs = HashSet::new();
    let items: Vec<GenreItem> = plays
        .iter()
        .filter_map(|track| match record_of(track) {
            Some(album) => albums
                .insert(album.id.clone())
                .then_some(GenreItem::Album(album)),
            None => songs
                .insert(track.id.clone()?)
                .then(|| GenreItem::Track(track.clone())),
        })
        .take(ADDED_LIMIT)
        .collect();

    (!items.is_empty()).then(|| GenreSection {
        title: PLAYED_TITLE.to_owned(),
        items,
        more: None,
    })
}

/// The release `track` is on, as far as the track tells. `None` when it names none.
pub(super) fn record_of(track: &Track) -> Option<Album> {
    let id = track.album_id.clone()?;
    if track.album.trim().is_empty() {
        return None;
    }
    let credited = !track.album_artist.is_empty() && track.album_artist != track.artists;
    Some(Album {
        id,
        name: track.album.to_string(),
        artists: match credited {
            true => track.album_artist.to_string(),
            false => track.artists.to_string(),
        },
        artist_refs: match credited {
            true => Vec::new(),
            false => track.artist_refs.to_vec(),
        },
        cover: track.cover.as_deref().map(str::to_owned),
        year: track.release_date.map_or(0, |date| date.year() as i32),
        release_date: track.release_date,
        ..Album::default()
    })
}

/// The page made of `sections`, opened by what was `played` lately, the new releases and the
/// editors' picks. A shelf the provider has of one of these gives way to Sonora's, so none is
/// there twice, and leads the page itself where Sonora has none. `drawn` is the page the listener
/// looks at. A shelf already drawn there stays where it is with the cards it has, and one that only
/// arrives now goes to the end, so nothing moves under their eyes.
pub(super) fn composed(
    sections: &[GenreSection],
    played: Option<&GenreSection>,
    released: &[Album],
    editors: Option<&GenreSection>,
    drawn: Option<&[GenreSection]>,
) -> Vec<GenreSection> {
    let mut page = sections.to_vec();
    let releases = (!released.is_empty()).then(|| GenreSection {
        title: RELEASES_TITLE.to_owned(),
        items: released
            .iter()
            .take(ADDED_LIMIT)
            .cloned()
            .map(GenreItem::Album)
            .collect(),
        more: Some(SectionLink::Releases),
    });
    let leads = [
        (Lead::Played, played.cloned()),
        (Lead::Releases, releases),
        (Lead::Picks, editors.cloned()),
    ]
    .map(|(lead, added)| (lead, lead.taken(&mut page, added)));

    let Some(drawn) = drawn else {
        let leads = leads.into_iter().filter_map(|(_, shelf)| shelf);
        return leads.chain(page).collect();
    };
    let mut leads = leads.map(|(lead, shelf)| {
        let place = drawn
            .iter()
            .position(|section| Lead::of(section) == Some(lead));
        (place, shelf)
    });
    // The drawn ones go back first and from the top down, so each lands where it was.
    leads.sort_by_key(|(place, _)| place.unwrap_or(usize::MAX));
    for (place, shelf) in leads {
        match place {
            Some(at) => page.insert(at.min(page.len()), drawn[at].clone()),
            None => page.extend(shelf),
        }
    }
    page
}

#[cfg(test)]
mod tests {
    use music::{Album, GenreItem, GenreSection, ItemId, SectionLink, Track, TrackId};

    use super::super::{ADDED_LIMIT, EDITORS_TITLE, RELEASES_TITLE};
    use super::{NEWEST_TITLE, PLAYED_TITLE, composed, played_shelf};

    fn track(index: usize) -> Track {
        Track {
            id: Some(TrackId::from(format!("song-{index}"))),
            name: format!("Song {index}"),
            album: format!("Record {index}").into(),
            album_id: Some(ItemId::provider(format!("album-{index}"))),
            ..Track::default()
        }
    }

    fn shelf(title: &str, id: usize) -> GenreSection {
        GenreSection {
            title: title.to_owned(),
            items: vec![GenreItem::Track(track(id))],
            more: None,
        }
    }

    fn titles(page: &[GenreSection]) -> Vec<&str> {
        page.iter().map(|section| section.title.as_str()).collect()
    }

    #[test]
    fn what_was_played_and_what_is_new_lead_every_page_once() {
        let played = shelf(PLAYED_TITLE, 1);
        let released = [Album::default()];
        let editors = GenreSection {
            more: Some(SectionLink::Picks),
            ..shelf(EDITORS_TITLE, 1)
        };
        let feed = [
            shelf("Mixes", 2),
            shelf("Recently Played", 2),
            shelf("New releases for you", 2),
        ];
        let page = composed(&feed, Some(&played), &released, Some(&editors), None);
        assert_eq!(
            titles(&page),
            [PLAYED_TITLE, RELEASES_TITLE, EDITORS_TITLE, "Mixes"]
        );

        // With nothing to put in their place the service's own lead.
        let page = composed(&feed, None, &[], None, None);
        assert_eq!(
            titles(&page),
            ["Recently Played", "New releases for you", "Mixes"]
        );

        // A shelf the provider names by the key is its own live one.
        let own = [
            shelf("Mixes", 2),
            shelf(NEWEST_TITLE, 2),
            shelf(PLAYED_TITLE, 2),
        ];
        let page = composed(&own, Some(&played), &[], None, None);
        assert_eq!(titles(&page), [PLAYED_TITLE, NEWEST_TITLE, "Mixes"]);
        assert_eq!(page[0], own[2]);
    }

    #[test]
    fn a_drawn_page_keeps_its_shelves_in_place() {
        let feed = [shelf("Mixes", 2), shelf("New releases", 2)];
        let drawn = composed(&feed, None, &[], None, None);
        let played = shelf(PLAYED_TITLE, 1);
        let released = [Album::default()];
        let page = composed(&feed, Some(&played), &released, None, Some(&drawn));
        assert_eq!(titles(&page), ["New releases", "Mixes", PLAYED_TITLE]);
    }

    #[test]
    fn a_shelf_of_plays_holds_each_album_once() {
        let loose = Track {
            album_id: None,
            ..track(0)
        };
        let again = Track {
            id: Some(TrackId::from("another")),
            ..track(1)
        };
        let plays = [track(1), loose.clone(), again, track(2), loose.clone()];
        let shelf = played_shelf(&plays).unwrap();
        assert_eq!(shelf.items.len(), 3);
        assert_eq!(shelf.items[1], GenreItem::Track(loose));
        assert!(played_shelf(&[]).is_none());

        let many: Vec<Track> = (0..ADDED_LIMIT + 5).map(track).collect();
        assert_eq!(played_shelf(&many).unwrap().items.len(), ADDED_LIMIT);
    }
}
