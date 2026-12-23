//! The shelves Sonora draws from what the listener has and plays, so that Home has something to
//! show whatever the provider sends. Nothing here asks the network.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use i18n::t;
use music::{Album, GenreItem, GenreSection, ItemId, ReleaseType, SavedArtist, Track};
use serde::{Deserialize, Serialize};

use super::ADDED_LIMIT;
use super::leads::{played_shelf, record_of};
use crate::library::Stock;

const DAY: i64 = 24 * 60 * 60;
/// How long it takes for a play to count half as much towards an artist.
const HALF_LIFE: f32 = 30.;
/// How many days an album stays out of the shelves of other albums once it was played, and how
/// long one has to rest before it counts as not played in a while.
const REST: i64 = 21;
/// How often an album has to have been played to be missed.
const MISSED_PLAYS: usize = 3;
/// The Fluent key over the shelf of albums not played in a while.
const REDISCOVER_TITLE: &str = "home-rediscover";
/// How many of the most played artists may have a shelf of their albums.
const FAVORED: usize = 12;
/// How many of them have one at a time.
const ARTIST_SHELVES: usize = 3;
/// The fewest cards worth a shelf.
const FEWEST: usize = 3;

/// What a shelf is about. Its text is resolved when the page is put together.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Heading {
    Artists,
    MoreBy(String),
    Favorites,
    Playlists,
    Collection,
}

impl Heading {
    fn title(&self) -> String {
        let key = match self {
            Self::MoreBy(artist) => return t!("album-more-by", artist = artist.as_str()).into(),
            Self::Artists => "home-artists",
            Self::Favorites => "home-favorite-albums",
            Self::Playlists => "nav-playlists",
            Self::Collection => "home-collection-albums",
        };
        key.to_owned()
    }
}

/// A shelf made from the library or the history.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Own {
    heading: Heading,
    items: Vec<GenreItem>,
}

impl Own {
    /// The shelf, unless it has too few cards to be worth one.
    fn new(heading: Heading, items: Vec<GenreItem>) -> Option<Self> {
        (items.len() >= FEWEST).then_some(Self { heading, items })
    }

    fn section(&self) -> GenreSection {
        GenreSection {
            title: self.heading.title(),
            items: self.items.clone(),
            more: None,
        }
    }
}

/// The shelves the history alone fills, which lead the page.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(super) struct Heard {
    pub(super) played: Option<GenreSection>,
    /// Albums played often, but not in the last [`REST`] days.
    pub(super) rediscover: Option<GenreSection>,
}

impl Heard {
    /// The same `seed` gives the same shelves.
    pub(super) fn of(plays: &[Track], now: i64, seed: u64) -> Self {
        Self {
            played: played_shelf(plays),
            rediscover: rediscover(plays, now, seed),
        }
    }

    /// The shelves there are.
    pub(super) fn shelves(&self) -> impl Iterator<Item = &GenreSection> {
        self.played.iter().chain(&self.rediscover)
    }
}

/// Some of the albums played often but not lately, at random.
fn rediscover(plays: &[Track], now: i64, seed: u64) -> Option<GenreSection> {
    let mut albums: HashMap<&ItemId, (usize, i64, &Track)> = HashMap::new();
    for play in plays {
        if let Some(id) = &play.album_id {
            // A provider that does not date its plays lists only the latest.
            let at = play.added_at.unwrap_or(now);
            let (count, last, _) = albums.entry(id).or_insert((0, at, play));
            *count += 1;
            *last = at.max(*last);
        }
    }
    let rested = now - REST * DAY;
    let mut missed: Vec<_> = albums
        .into_iter()
        .filter(|(_, (count, last, _))| *count >= MISSED_PLAYS && *last <= rested)
        .collect();
    missed.sort_by_key(|(id, _)| id.as_str());
    fastrand::Rng::with_seed(seed).shuffle(&mut missed);
    let items: Vec<GenreItem> = missed
        .into_iter()
        .filter_map(|(_, (_, _, play))| record_of(play))
        .take(ADDED_LIMIT)
        .map(GenreItem::Album)
        .collect();
    (items.len() >= FEWEST).then(|| GenreSection {
        title: REDISCOVER_TITLE.to_owned(),
        items,
        more: None,
    })
}

/// Where the shelf of albums to rediscover is on `page`.
pub(super) fn rediscover_place(page: &[GenreSection]) -> Option<usize> {
    page.iter()
        .position(|section| section.title == REDISCOVER_TITLE)
}

/// What the plays of the history say about the listener.
pub(super) struct Listening {
    /// The artists played, the most played lately first.
    artists: Vec<SavedArtist>,
    /// The albums played in the last [`REST`] days and those to rediscover, which the shelves of
    /// the library leave out.
    spent: HashSet<ItemId>,
}

impl Listening {
    pub(super) fn of(plays: &[Track], heard: &Heard, now: i64) -> Self {
        let rested = now - REST * DAY;
        let mut spent: HashSet<ItemId> = heard
            .rediscover
            .iter()
            .flat_map(|section| &section.items)
            .filter_map(id_of)
            .cloned()
            .collect();
        let mut artists: HashMap<&ItemId, (f32, &str)> = HashMap::new();
        for play in plays {
            // A provider that does not date its plays lists only the latest.
            let at = play.added_at.unwrap_or(now);
            let age = (now - at).max(0) as f32 / DAY as f32;
            let artist = play.artist_refs.first().filter(|artist| !artist.channel);
            if let Some((id, name)) = artist.and_then(|by| Some((by.id.as_ref()?, &by.name))) {
                artists.entry(id).or_insert((0., name)).0 += (-age / HALF_LIFE).exp2();
            }
            if at > rested {
                spent.extend(play.album_id.clone());
            }
        }

        let mut artists: Vec<_> = artists.into_iter().collect();
        artists.sort_by(|(left, (one, _)), (right, (other, _))| {
            let by_id = || left.as_str().cmp(right.as_str());
            other.total_cmp(one).then_with(by_id)
        });
        Self {
            artists: artists
                .into_iter()
                .take(ADDED_LIMIT)
                .map(|(id, (_, name))| SavedArtist {
                    id: id.clone(),
                    name: name.to_owned(),
                    ..SavedArtist::default()
                })
                .collect(),
            spent,
        }
    }
}

/// The shelves for a listener with `stock` in their library, in the order the page lists them. An
/// album is on one of them only. The same `seed` gives the same shelves.
pub(super) fn shelves(stock: &Stock, listening: &Listening, seed: u64) -> Vec<Own> {
    let mut random = fastrand::Rng::with_seed(seed);
    let mut shown = listening.spent.clone();

    let mut by_artist = by_artists(&stock.albums, listening, &mut random).into_iter();
    let mut more_by = |shown: &mut HashSet<ItemId>| {
        by_artist.find_map(|(artist, mut albums)| {
            albums.retain(|album| !shown.contains(&album.id));
            albums.truncate(ADDED_LIMIT);
            shelf(Heading::MoreBy(artist), albums, shown)
        })
    };

    let artists = Own::new(Heading::Artists, artists(stock, listening));
    let first = more_by(&mut shown);
    let favorites = sample(&stock.favorites, &shown, &mut random);
    let favorites = shelf(Heading::Favorites, favorites, &mut shown);
    let second = more_by(&mut shown);
    let third = more_by(&mut shown);
    let collection = sample(&stock.albums, &shown, &mut random);
    let collection = shelf(Heading::Collection, collection, &mut shown);

    [
        artists,
        first,
        favorites,
        second,
        Own::new(Heading::Playlists, playlists(stock)),
        third,
        collection,
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// `own` without the shelves the provider's `sections` already stand for: one of the same name, or
/// one that holds most of the same cards.
pub(super) fn missing(own: &[Own], sections: &[GenreSection]) -> Vec<GenreSection> {
    own.iter()
        .map(Own::section)
        .filter(|own| {
            !sections.iter().any(|section| {
                let there: HashSet<&ItemId> = section.items.iter().filter_map(id_of).collect();
                let shared = own.items.iter().filter_map(id_of);
                let shared = shared.filter(|id| there.contains(id)).count();
                section.title == own.title || shared * 2 > own.items.len()
            })
        })
        .collect()
}

fn id_of(item: &GenreItem) -> Option<&ItemId> {
    match item {
        GenreItem::Album(album) => Some(&album.id),
        GenreItem::Playlist(playlist) => Some(&playlist.id),
        GenreItem::Artist(artist) => Some(&artist.id),
        _ => None,
    }
}

/// A shelf of `albums`, which count as shown once it is worth having.
fn shelf(heading: Heading, albums: Vec<&Album>, shown: &mut HashSet<ItemId>) -> Option<Own> {
    let ids: Vec<ItemId> = albums.iter().map(|album| album.id.clone()).collect();
    let items = albums.into_iter().cloned().map(GenreItem::Album).collect();
    let own = Own::new(heading, items)?;
    shown.extend(ids);
    Some(own)
}

/// The most played artists as the library has them, which is with their pictures.
fn artists(stock: &Stock, listening: &Listening) -> Vec<GenreItem> {
    let played: HashSet<&ItemId> = listening.artists.iter().map(|artist| &artist.id).collect();
    let kept: HashMap<&ItemId, &SavedArtist> = stock
        .artists
        .iter()
        .filter(|artist| played.contains(&artist.id))
        .map(|artist| (&artist.id, artist))
        .collect();
    listening
        .artists
        .iter()
        .map(|artist| kept.get(&artist.id).copied().unwrap_or(artist).clone())
        .map(GenreItem::Artist)
        .collect()
}

/// The playlists, the last changed first.
fn playlists(stock: &Stock) -> Vec<GenreItem> {
    let mut playlists: Vec<_> = stock
        .playlists
        .iter()
        .filter(|playlist| !playlist.name.is_empty())
        .collect();
    playlists.sort_by_key(|playlist| Reverse(playlist.modified_at));
    playlists
        .into_iter()
        .take(ADDED_LIMIT)
        .cloned()
        .map(GenreItem::Playlist)
        .collect()
}

/// The albums of [`ARTIST_SHELVES`] of the most played artists, the newest first: the one played
/// most, then others at random.
fn by_artists<'a>(
    albums: &'a [Album],
    listening: &Listening,
    random: &mut fastrand::Rng,
) -> Vec<(String, Vec<&'a Album>)> {
    let favored = &listening.artists[..listening.artists.len().min(FAVORED)];
    let mut found: Vec<(String, Vec<&Album>)> = favored
        .iter()
        .map(|artist| (artist.name.clone(), Vec::new()))
        .collect();
    for album in albums.iter().filter(|album| browsable(album)) {
        for by in &album.artist_refs {
            let at = favored
                .iter()
                .position(|own| by.id.as_ref() == Some(&own.id));
            if let Some(at) = at {
                found[at].1.push(album);
            }
        }
    }
    found.retain(|(_, albums)| {
        let unheard = albums
            .iter()
            .filter(|album| !listening.spent.contains(&album.id));
        unheard.count() >= FEWEST
    });
    if let Some((_, others)) = found.split_first_mut() {
        random.shuffle(others);
    }
    found.truncate(ARTIST_SHELVES);
    for (_, albums) in &mut found {
        albums.sort_by_key(|album| Reverse(album.year));
        albums.dedup_by_key(|album| &album.id);
    }
    found
}

/// Some of `albums` at random, without the ones `shown` already.
fn sample<'a>(
    albums: &'a [Album],
    shown: &HashSet<ItemId>,
    random: &mut fastrand::Rng,
) -> Vec<&'a Album> {
    let rested = albums
        .iter()
        .filter(|album| browsable(album) && !shown.contains(&album.id));
    let mut picked = random.choose_multiple(rested, ADDED_LIMIT);
    random.shuffle(&mut picked);
    picked
}

fn browsable(album: &Album) -> bool {
    matches!(
        album.release_type,
        ReleaseType::Album | ReleaseType::Ep | ReleaseType::Compilation
    )
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::sync::Arc;

    use music::{Album, ArtistRef, GenreItem, ItemId, Playlist, SavedArtist, Track, TrackId};

    use super::{DAY, Heading, Heard, Listening, Own, REST, id_of, missing, shelves};
    use crate::library::Stock;

    const NOW: i64 = 1_000 * DAY;

    fn by(artist: usize) -> ArtistRef {
        ArtistRef {
            name: format!("Artist {artist}"),
            id: Some(ItemId::provider(format!("artist-{artist}"))),
            channel: false,
        }
    }

    /// Album `index` by artist `index / 10`.
    fn album(index: usize) -> Album {
        Album {
            id: ItemId::provider(format!("album-{index}")),
            name: format!("Album {index}"),
            artist_refs: vec![by(index / 10)],
            ..Album::default()
        }
    }

    fn play(index: usize, days_ago: i64) -> Track {
        Track {
            id: Some(TrackId::from(format!("song-{index}"))),
            album: format!("Album {index}").into(),
            album_id: Some(ItemId::provider(format!("album-{index}"))),
            artist_refs: Arc::from([by(index / 10)]),
            added_at: Some(NOW - days_ago * DAY),
            ..Track::default()
        }
    }

    fn stock() -> Stock {
        Stock {
            albums: Arc::new((0..100).map(album).collect()),
            favorites: Arc::new((50..60).map(album).collect()),
            artists: Arc::new(vec![SavedArtist {
                id: ItemId::provider("artist-1"),
                name: "Artist 1".into(),
                cover: Some("portrait".into()),
                ..SavedArtist::default()
            }]),
            playlists: Arc::new(
                (0..4)
                    .map(|index| Playlist {
                        id: ItemId::provider(format!("playlist-{index}")),
                        name: format!("Playlist {index}"),
                        modified_at: Some(index),
                        ..Playlist::default()
                    })
                    .collect(),
            ),
        }
    }

    fn listening(plays: &[Track]) -> Listening {
        Listening::of(plays, &Heard::of(plays, NOW, 7), NOW)
    }

    fn headings(own: &[Own]) -> Vec<&Heading> {
        own.iter().map(|own| &own.heading).collect()
    }

    /// Plays of four artists, artist 1 the most lately, and three albums left alone for long.
    fn plays() -> Vec<Track> {
        let lately = [
            play(10, 1),
            play(11, 1),
            play(12, 2),
            play(20, 3),
            play(30, 3),
        ];
        let old = [70, 71, 72].map(|index| vec![play(index, REST + 60); 4]);
        lately
            .into_iter()
            .chain(old.into_iter().flatten())
            .collect()
    }

    #[test]
    fn the_page_is_made_from_what_the_listener_has_and_plays() {
        let own = shelves(&stock(), &listening(&plays()), 7);
        let headings = headings(&own);
        assert_eq!(headings[0], &Heading::Artists);
        assert_eq!(headings[1], &Heading::MoreBy("Artist 1".into()));
        for heading in [Heading::Favorites, Heading::Playlists, Heading::Collection] {
            assert!(headings.contains(&&heading), "{heading:?} is missing");
        }
        let GenreItem::Artist(first) = &own[0].items[0] else {
            panic!("the first shelf holds artists");
        };
        assert_eq!(first.cover.as_deref(), Some("portrait"));
        assert_eq!(own, shelves(&stock(), &listening(&plays()), 7));
    }

    #[test]
    fn an_album_is_on_one_shelf_and_not_while_it_was_just_played() {
        for seed in 0..20 {
            let own = shelves(&stock(), &listening(&plays()), seed);
            let mut seen = HashSet::new();
            for item in own.iter().flat_map(|own| &own.items) {
                assert!(seen.insert(id_of(item).unwrap()), "{item:?} is there twice");
            }
            for index in [10, 11, 12, 20, 30, 70, 71, 72] {
                assert!(!seen.contains(&ItemId::provider(format!("album-{index}"))));
            }
        }
    }

    #[test]
    fn albums_played_often_but_not_lately_are_there_to_rediscover() {
        let mut plays = plays();
        // One played as often that came back lately, and one that never was played much.
        plays.extend(vec![play(73, REST + 60); 4]);
        plays.push(play(73, 1));
        plays.push(play(74, REST + 60));
        let shelf = Heard::of(&plays, NOW, 7).rediscover.unwrap();
        let mut ids: Vec<&str> = shelf
            .items
            .iter()
            .filter_map(id_of)
            .map(ItemId::as_str)
            .collect();
        ids.sort_unstable();
        assert_eq!(ids, ["album-70", "album-71", "album-72"]);
        assert_eq!(Heard::of(&[], NOW, 7), Heard::default());
    }

    #[test]
    fn too_little_makes_no_shelf() {
        let empty = Stock {
            albums: Arc::new((0..2).map(album).collect()),
            favorites: Arc::default(),
            artists: Arc::default(),
            playlists: Arc::default(),
        };
        assert!(shelves(&empty, &listening(&[]), 7).is_empty());
    }

    #[test]
    fn a_shelf_the_provider_has_is_not_there_twice() {
        let own = shelves(&stock(), &listening(&plays()), 7);
        let count = own.len();
        assert_eq!(missing(&own, &[]).len(), count);

        let playlists = own
            .iter()
            .find(|own| own.heading == Heading::Playlists)
            .unwrap();
        let mut theirs = playlists.section();
        theirs.title = "From your library".into();
        let artists = music::GenreSection {
            title: "home-artists".into(),
            ..Default::default()
        };
        assert_eq!(missing(&own, &[theirs, artists]).len(), count - 2);
    }
}
