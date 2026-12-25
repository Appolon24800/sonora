use std::collections::{HashMap, HashSet, VecDeque, hash_map::Entry};
use std::mem::DropGuard;
use std::time::{Duration, Instant};

use gpui::{App, Context, Entity, Task};
use logic::search::{
    Catalog, Hit, Kind, SearchRows, hit_name, linked_hit, pictured, rank_kept, salvaged, same_hit,
};
use music::features::Stations;
use music::link::{self, Linked};
use music::{Album, Found, ItemId, Playlist, RadioStation, Track, TrackId};
use tokio::task::AbortHandle;

use crate::{Io, Library, Network, RadioStations, Session, SessionEvent, Shelf, Sonora, join};

const DEBOUNCE: Duration = Duration::from_millis(250);
/// How long after its suggestions landed a submitted query is shown from them. Past this it is
/// searched for again.
const SUGGESTED: Duration = Duration::from_secs(60);
/// How many artists' portraits are remembered between searches.
const KEPT_PORTRAITS: usize = 512;

/// The search history, which keeps what the listener chose out of a search.
pub trait Picked: Sized {
    /// Files the hit at the top of the search history of the provider it belongs to. A hit
    /// without an id is not kept.
    fn remember(&self, cx: &mut App);
    /// Drops the hit from the search history.
    fn forget(&self, cx: &mut App);
    /// What the listener chose out of searches on the providers signed in now, newest first.
    fn recent(cx: &App) -> Vec<Self>;
}

impl Picked for Hit {
    fn remember(&self, cx: &mut App) {
        let sonora = Sonora::global(cx);
        let session = sonora.session.read(cx);
        let slug = match self {
            Hit::Song(track) => track.id.as_ref().and_then(|id| session.track_slug(id)),
            Hit::Artist(artist) => artist.id.as_ref().and_then(|id| session.slug_for(id)),
            Hit::Album(album) => session.slug_for(&album.id),
            Hit::Playlist(list) => session.slug_for(&list.id),
            Hit::Station(station) => session.slug_for(&station.id),
            Hit::Radio(_) => None,
        };
        let Some(slug) = slug else {
            return;
        };
        let hit = self.clone();
        sonora
            .settings
            .clone()
            .update(cx, |settings, cx| settings.remember_pick(slug, hit, cx));
    }

    fn forget(&self, cx: &mut App) {
        let key = self.key();
        Sonora::global(cx)
            .settings
            .clone()
            .update(cx, |settings, cx| settings.forget_pick(&key, cx));
    }

    fn recent(cx: &App) -> Vec<Hit> {
        let sonora = Sonora::global(cx);
        let slugs = sonora.session.read(cx).active_slugs();
        sonora.settings.read(cx).picks(&slugs)
    }
}

/// The portrait URLs and known misses for recent searches, in insertion order.
#[derive(Default)]
struct Portraits {
    urls: HashMap<String, String>,
    oldest_first: VecDeque<String>,
    /// The artists whose lookup is still running.
    asked: HashSet<ItemId>,
}

impl Portraits {
    /// Updates a portrait in place or evicts the oldest entry to make room for a new one.
    fn remember(&mut self, id: String, url: String) {
        match self.urls.entry(id) {
            Entry::Occupied(mut entry) => {
                entry.insert(url);
            }
            Entry::Vacant(entry) => {
                self.oldest_first.push_back(entry.key().clone());
                entry.insert(url);
                if self.oldest_first.len() > KEPT_PORTRAITS
                    && let Some(oldest) = self.oldest_first.pop_front()
                {
                    self.urls.remove(&oldest);
                }
            }
        }
    }

    /// The artists of `hits` with no picture that nobody has asked for yet, counted as asked for
    /// from here on.
    fn wanted<'a>(&mut self, hits: impl Iterator<Item = &'a Hit>) -> Vec<ItemId> {
        hits.filter_map(|hit| match hit {
            Hit::Artist(artist) if artist.cover.is_none() => artist.id.clone(),
            _ => None,
        })
        .filter(|id| !self.urls.contains_key(id.as_str()) && self.asked.insert(id.clone()))
        .collect()
    }

    /// Files the answer to a lookup for `asked`, and an artist without a picture as a miss. A
    /// failed lookup leaves its artists to be asked for again.
    fn answer(&mut self, asked: &[ItemId], found: Option<HashMap<String, String>>) {
        for id in asked {
            self.asked.remove(id);
        }
        let Some(mut found) = found else {
            return;
        };
        for id in asked {
            let url = found.remove(id.as_str());
            if url.is_some() || !self.urls.contains_key(id.as_str()) {
                self.remember(id.to_string(), url.unwrap_or_default());
            }
        }
    }

    fn clear(&mut self) {
        self.urls.clear();
        self.oldest_first.clear();
        self.asked.clear();
    }
}

/// A search against the provider and the library, ranked into hits as the answers land. The
/// search page holds two: one for the results of a submitted query and one that suggests hits
/// while the query is typed.
pub struct Search {
    query: String,
    served: Option<String>,
    /// When the provider answered the last request in full, `None` until it has.
    answered: Option<Instant>,
    /// The typed query or the linked item's name used to rank matching results.
    matching: String,
    /// The resolved item kept ahead of ordinary matches for the same name.
    linked: Option<Hit>,
    catalog: Catalog,
    portraits: Portraits,
    hits: Vec<Hit>,
    preview_hits: Option<Vec<Hit>>,
    /// Whether this search suggests hits while a query is typed: it asks the provider's quick
    /// search and ranks each kind in as it lands. The search page's own search asks for the whole
    /// answer, keeps its hits until all of it is in and shows the early kinds in its columns alone.
    suggesting: bool,
    loading: bool,
    error: Option<String>,
    session: Entity<Session>,
    library: Entity<Library>,
    stations: Entity<RadioStations>,
    io: Io,
    task: Option<Task<()>>,
    /// The portrait lookups still running, each for artists no other asks for.
    faces: HashMap<usize, Task<()>>,
    next_face: usize,
}

impl Search {
    pub fn new(
        session: Entity<Session>,
        library: Entity<Library>,
        stations: Entity<RadioStations>,
        io: Io,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.subscribe(&session, |this, _, event, cx| match event {
            SessionEvent::SignedOut => {
                this.forget_results();
                cx.notify();
            }
            SessionEvent::SignedIn => {
                let pending = this.query.clone();
                this.query.clear();
                this.ask(&pending, cx);
            }
            SessionEvent::LocalChanged if this.session.read(cx).local_only() => {
                let pending = this.query.clone();
                this.forget_results();
                this.ask(&pending, cx);
            }
            SessionEvent::Reconnected | SessionEvent::WentOffline | SessionEvent::LocalChanged => {}
        })
        .detach();

        cx.observe(&library, |this, _, cx| this.rank(cx)).detach();
        cx.observe(&stations, |this, _, cx| this.rank(cx)).detach();

        Self {
            query: String::new(),
            served: None,
            answered: None,
            matching: String::new(),
            linked: None,
            catalog: Catalog::default(),
            portraits: Portraits::default(),
            hits: Vec::new(),
            preview_hits: None,
            suggesting: true,
            loading: false,
            error: None,
            session,
            library,
            stations,
            io,
            task: None,
            faces: HashMap::new(),
            next_face: 0,
        }
    }

    /// Makes this the full search page's search, which asks for the whole answer and delivers
    /// early provider results to the page's columns alone.
    pub fn with_column_previews(mut self) -> Self {
        self.suggesting = false;
        self
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    /// The resolved item name used to search for matches to a pasted link.
    pub fn linked_query(&self) -> Option<&str> {
        self.linked.as_ref().map(|_| self.matching.as_str())
    }

    pub fn hits(&self) -> &[Hit] {
        &self.hits
    }

    /// Gives wide-layout columns their early results, excluding a leading hit already shown above.
    pub fn column_hits(&self) -> &[Hit] {
        let hits = self.preview_hits.as_deref().unwrap_or(&self.hits);
        if let Some((first, rest)) = hits.split_first()
            && self.best().is_some_and(|best| same_hit(first, best))
        {
            return rest;
        }
        hits
    }

    pub fn of(&self, kind: Kind) -> impl Iterator<Item = &Hit> {
        self.hits.iter().filter(move |hit| hit.kind() == kind)
    }

    pub fn best(&self) -> Option<&Hit> {
        self.hits.first()
    }

    pub fn is_loading(&self) -> bool {
        self.loading
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    fn forget_results(&mut self) {
        self.task = None;
        self.faces.clear();
        self.query.clear();
        self.served = None;
        self.matching.clear();
        self.linked = None;
        self.catalog.clear();
        self.portraits.clear();
        self.hits.clear();
        self.preview_hits = None;
        self.loading = false;
        self.error = None;
    }

    /// Asks `query` like [`ask`](Self::ask), starting from what `suggested` already found for it
    /// in full, so a submitted query shows the suggested hits at once. The provider is only
    /// asked again when its suggestions are less than its search or landed a while ago.
    pub fn ask_after(&mut self, query: &str, suggested: &Entity<Search>, cx: &mut Context<Self>) {
        let query = query.trim();
        let them = suggested.read(cx);
        let landed = them.served.as_deref() == Some(query) && them.linked.is_none();
        let answered = them.answered.filter(|at| at.elapsed() < SUGGESTED);
        if self.query != query && landed {
            self.catalog = them.catalog.clone();
            let client = self.session.read(cx).browsing_client();
            if answered.is_some() && client.is_some_and(|client| client.suggests_fully()) {
                self.task = None;
                self.loading = false;
                self.error = None;
                self.preview_hits = None;
                self.linked = None;
                self.query = query.to_owned();
                self.matching = query.to_owned();
                self.served = Some(query.to_owned());
                self.answered = answered;
                self.rank(cx);
                return;
            }
        }
        self.ask(query, cx);
    }

    /// Debounces text searches and resolves active-provider links into metadata and name searches.
    /// Changing the query cancels pending work and signing out clears the results.
    pub fn ask(&mut self, query: &str, cx: &mut Context<Self>) {
        let query = query.trim().to_owned();
        let answered = self.loading || self.served.as_deref() == Some(query.as_str());
        if query == self.query && answered {
            return;
        }
        self.query = query.clone();
        self.answered = None;
        self.preview_hits = None;
        self.matching = query.clone();
        self.linked = None;
        self.error = None;
        self.task = None;
        let linked = self.session.read(cx).read_link(&query);
        if linked.is_some() {
            self.matching.clear();
            self.catalog.clear();
            self.faces.clear();
            self.portraits.clear();
        }

        if query.is_empty() {
            self.task = None;
            self.catalog.clear();
            self.served = Some(String::new());
            self.loading = false;
            self.rank(cx);
            return;
        }

        self.rank(cx);

        let Some(client) = self.session.read(cx).browsing_client() else {
            self.loading = false;
            cx.notify();
            return;
        };
        // an offline run searches the local files, which say nothing about the network
        let local = self.session.read(cx).local_only();
        let stations = self
            .session
            .read(cx)
            .features_of(Shelf::Streaming)
            .get::<dyn Stations>();

        if let Some((slug, _)) = &linked
            && self.session.read(cx).provider_slug() != Some(*slug)
        {
            self.loading = false;
            cx.notify();
            return;
        }
        self.loading = true;
        cx.notify();

        let io = self.io.clone();
        let suggesting = self.suggesting;
        self.task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DEBOUNCE).await;

            let mut asked = query.clone();
            if let Some((slug, mut linked)) = linked {
                if linked == Linked::Short {
                    let address = query.clone();
                    let followed =
                        join(io.spawn(async move { Ok(link::follow(&address).await) })).await;
                    let resolved = this
                        .update(cx, |this, cx| {
                            let followed = followed.ok().flatten()?;
                            let session = this.session.read(cx);
                            std::iter::once(followed.address.as_str())
                                .chain(link::addresses(&followed.page))
                                .find_map(|address| {
                                    let (owner, linked) = session.read_link(address)?;
                                    (owner == slug && linked != Linked::Short).then_some(linked)
                                })
                        })
                        .ok()
                        .flatten();
                    linked = resolved.unwrap_or(Linked::Short);
                }
                let api = client.clone();
                let found = join(io.spawn(async move {
                    linked_hit(api.as_ref(), stations.as_deref(), linked).await
                }))
                .await;
                let Ok(hit) = found else {
                    this.update(cx, |this, cx| {
                        if this.query == query {
                            this.loading = false;
                            cx.notify();
                        }
                    })
                    .ok();
                    return;
                };
                asked = hit_name(&hit).to_owned();
                this.update(cx, |this, cx| {
                    if this.query == query {
                        this.matching = asked.clone();
                        this.linked = Some(hit);
                        this.rank(cx);
                    }
                })
                .ok();
            }

            let (preview, mut updates) = tokio::sync::mpsc::channel(4);
            let request = io.spawn(async move {
                match suggesting {
                    true => client.suggest(&asked, preview).await,
                    false => client.search_with_preview(&asked, preview).await,
                }
            });
            let _abort =
                DropGuard::new(request.abort_handle(), |handle: AbortHandle| handle.abort());
            let mut pending = None;
            while let Some(part) = updates.recv().await {
                let current = this.update(cx, |this, cx| {
                    if this.query != query {
                        return false;
                    }
                    // suggestions show a quick kind at once rather than wait on the slowest
                    if this.suggesting {
                        this.catalog.put(part);
                        this.rank(cx);
                        return true;
                    }
                    let pending = pending.get_or_insert_with(|| this.catalog.clone());
                    pending.put(part);
                    let mut hits = this.ranked(pending, cx);
                    if let Some(linked) = &this.linked {
                        hits.retain(|hit| !same_hit(hit, linked));
                        hits.insert(0, linked.clone());
                    }
                    this.preview_hits = Some(hits);
                    cx.notify();
                    true
                });
                if !current.unwrap_or(false) {
                    return;
                }
            }
            let found = request
                .await
                .unwrap_or_else(|error| Found::failed(error.into()));

            this.update(cx, |this, cx| {
                if this.query != query {
                    return;
                }
                this.loading = false;
                this.preview_hits = None;

                // a part that failed keeps what it showed before, so a refused request
                // never blanks the page; the query counts as served only once every part
                // answered, so asking it again fetches the rest
                let mut trouble = Vec::new();
                let Catalog {
                    tracks,
                    albums: kept_albums,
                    playlists: kept_playlists,
                    artists: kept_artists,
                    ..
                } = std::mem::take(&mut this.catalog);
                this.catalog = Catalog {
                    tracks: salvaged(found.tracks, tracks, &mut trouble),
                    albums: salvaged(found.albums, kept_albums, &mut trouble),
                    playlists: salvaged(found.playlists, kept_playlists, &mut trouble),
                    artists: salvaged(found.artists, kept_artists, &mut trouble),
                    // a kind kept from before has no place in the new ranking
                    mixed: found.mixed.filter(|_| trouble.is_empty()),
                };
                match trouble.first() {
                    Some(reason) if !local => Network::failed(reason, cx),
                    Some(_) => {}
                    None => {
                        if !local {
                            Network::reached(cx);
                        }
                        this.served = Some(query);
                        this.answered = Some(Instant::now());
                    }
                }
                trouble.dedup();
                this.error =
                    (!trouble.is_empty() && this.catalog.is_empty()).then(|| trouble.join(" · "));
                this.rank(cx);
            })
            .ok();
        }));
    }

    /// Fetches the portraits of the artist hits that have none, each from the client of the
    /// shelf its id belongs to, since a provider refuses a batch holding another's ids. An
    /// artist whose lookup is running is left to it, whatever is typed meanwhile.
    fn fetch_portraits(&mut self, cx: &mut Context<Self>) {
        let session = self.session.clone();
        for shelf in [Shelf::Streaming, Shelf::Local] {
            let Some(client) = session.read(cx).client_of(shelf) else {
                continue;
            };
            let hits = self
                .hits
                .iter()
                .filter(|hit| hit.is_local() == shelf.local());
            let wanted = self.portraits.wanted(hits);
            if wanted.is_empty() {
                continue;
            }
            let ids = wanted.iter().map(ItemId::to_string).collect();
            let asking = self
                .io
                .spawn(async move { client.artist_images(ids).await });
            let face = self.next_face;
            self.next_face += 1;
            let task = cx.spawn(async move |this, cx| {
                let found = join(asking).await.ok();
                this.update(cx, |this, cx| {
                    this.faces.remove(&face);
                    this.portraits.answer(&wanted, found);
                    // an answer for artists no longer listed leaves the page as it is
                    let gained = |hit: &Hit| match hit {
                        Hit::Artist(artist) if artist.cover.is_none() => {
                            pictured(None, artist.id.as_ref(), &this.portraits.urls).is_some()
                        }
                        _ => false,
                    };
                    if this.hits.iter().any(gained) {
                        this.rank(cx);
                    }
                })
                .ok();
            });
            self.faces.insert(face, task);
        }
    }

    fn rank(&mut self, cx: &mut Context<Self>) {
        let query = self.matching.trim();
        if query.is_empty() {
            self.hits.clear();
            cx.notify();
            return;
        }

        self.hits = self.ranked(&self.catalog, cx);
        if let Some(linked) = &self.linked {
            self.hits.retain(|hit| !same_hit(hit, linked));
            self.hits.insert(0, linked.clone());
        }
        self.fetch_portraits(cx);
        cx.notify();
    }

    /// Ranks `catalog` against the library and the radio stations. A streaming run reaches the
    /// local files too, so a local song turns up beside the provider's.
    fn ranked(&self, catalog: &Catalog, cx: &Context<Self>) -> Vec<Hit> {
        let held = self.library.read(cx);
        let local_only = self.session.read(cx).local_only();
        let shelves = match local_only {
            true => vec![held.state(Shelf::Local)],
            false => vec![held.state(Shelf::Streaming), held.state(Shelf::Local)],
        };
        let tracks: Vec<&[Track]> = shelves.iter().map(|state| state.tracks()).collect();
        let albums: Vec<&[Album]> = shelves.iter().map(|state| state.albums()).collect();
        let playlists: Vec<&[Playlist]> = shelves.iter().map(|state| state.playlists()).collect();
        let stations = self.stations.read(cx).stations();
        let stations: Vec<&RadioStation> = stations.iter().map(|listed| &listed.station).collect();
        let kept = |id: &TrackId| {
            (!local_only || Shelf::of_track(id) == Shelf::Local) && held.track_in_library(id)
        };
        let mut hits = rank_kept(
            SearchRows {
                tracks: &tracks,
                albums: &albums,
                playlists: &playlists,
            },
            &kept,
            &stations,
            catalog,
            &self.portraits.urls,
            self.matching.trim(),
        );
        // The artists of a streaming catalog come with the picture a lookup would find. Other
        // shelves can list a smaller one, or stand an album's cover in for it.
        if held.shape(Shelf::Streaming).is_catalog() {
            for hit in &mut hits {
                if let Hit::Artist(artist) = hit
                    && artist.cover.is_none()
                    && let Some(id) = artist.id.as_ref().filter(|id| !id.is_local())
                {
                    artist.cover = held.artist(id).and_then(|listed| listed.cover.clone());
                }
            }
        }
        hits
    }
}

#[cfg(test)]
mod tests {
    use logic::search::ArtistHit;

    use super::*;

    /// Typing on ranks the same artists again and again. Each is asked for once, a miss is not
    /// asked for again, and a lookup that failed is.
    #[test]
    fn a_portrait_is_asked_for_once() {
        let artist = |id: &str| {
            Hit::Artist(ArtistHit {
                name: id.to_owned(),
                id: Some(ItemId::provider(id)),
                cover: None,
                saved: 0,
            })
        };
        let hits = [artist("a"), artist("b")];
        let mut portraits = Portraits::default();

        let first = portraits.wanted(hits.iter());
        assert_eq!(first, [ItemId::provider("a"), ItemId::provider("b")]);
        assert!(portraits.wanted(hits.iter()).is_empty());

        portraits.answer(&first, None);
        assert_eq!(portraits.wanted(hits.iter()), first);

        let found = HashMap::from([("a".to_owned(), "https://a.example".to_owned())]);
        portraits.answer(&first, Some(found));
        assert!(portraits.wanted(hits.iter()).is_empty());
        assert_eq!(portraits.urls["a"], "https://a.example");
        assert_eq!(portraits.urls["b"], "");
    }
}
