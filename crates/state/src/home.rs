use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui::{App, Context, Entity, Task};
use music::features::EditorsPicks;
use music::{
    Album, GenreDetail, GenreItem, GenreSection, HomeFeed, ItemId, MusicApi, SectionLink, Track,
    TrackId,
};
use serde::{Deserialize, Serialize};

use crate::releases::account;
use crate::{
    History, HistoryState, Io, Library, LibraryPart, LibraryState, Network, Releases, Session,
    SessionEvent, Shelf, join,
};

mod leads;
mod shelves;

use leads::composed;
use shelves::{Heard, Listening, Own, missing, rediscover_place, shelves};

const GROUP_SIZE: usize = 10;
const LIMIT: usize = GROUP_SIZE * 3;
/// How long to wait before asking for the feed again after nothing of it arrived, per try;
/// a provider that answers 503 for a moment is usually back by the second one.
const RETRIES: [Duration; 3] = [
    Duration::from_secs(3),
    Duration::from_secs(10),
    Duration::from_secs(30),
];

/// How many rows Quick picks holds at most: the provider's own recent items first, then its
/// picks up to here.
const PICKS_LIMIT: usize = 30;

/// How many of the provider's recent items lead Quick picks at most, whatever the provider
/// lists.
const RECENT_LIMIT: usize = 10;

/// How many cards a shelf holds that Sonora adds to the provider's feed.
const ADDED_LIMIT: usize = 20;

/// How long the stored editors' picks stand in for the provider's own at the start of a run.
const KEEP_EDITORS: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// How old the stored feed may be to stand in for the provider's own when that cannot be had.
const KEEP_FEED: Duration = Duration::from_secs(14 * 24 * 60 * 60);
/// How long a page with nothing on it waits for the provider before the stored feed is drawn.
const PATIENCE: Duration = Duration::from_secs(8);

/// The Fluent keys the added shelves are titled with, the names of the pages they open.
const RELEASES_TITLE: &str = "nav-releases";
const EDITORS_TITLE: &str = "nav-new";

pub struct Home {
    library: Entity<Library>,
    session: Entity<Session>,
    io: Io,
    /// What the provider listed as played lately, as it came.
    recent: Rc<Vec<GenreItem>>,
    /// The tracks that follow the recent ones: the provider's Quick picks, or a mix from the
    /// library when the provider has none.
    picks: Rc<Vec<Track>>,
    /// `recent` and then `picks`, up to `PICKS_LIMIT`, which is what the page draws as Quick
    /// picks.
    quick_picks: Rc<Vec<GenreItem>>,
    picks_seed: u64,
    /// The provider's shelves, as its feed listed them.
    sections: Rc<Vec<GenreSection>>,
    /// The shelves every page opens with, then the rest of `sections`, then `own`, which is what
    /// the page draws.
    page: Rc<Vec<GenreSection>>,
    history: Entity<History>,
    /// What the history lists as played lately, and what it says was left alone since.
    heard: Heard,
    /// The shelves made from the library and the history.
    own: Vec<Own>,
    /// Whether `heard` still is what an earlier run stored.
    recalled: bool,
    /// When `own` was made in this run.
    made: Option<Made>,
    making: Option<Task<()>>,
    /// Added to the day to choose what `own` holds, so it changes daily and on a refresh.
    seed: u64,
    /// The language the headings of `own` are in on the page.
    language: i18n::Language,
    releases: Entity<Releases>,
    /// The newest releases last put on the page, to tell when the feed of them lists others.
    released: Rc<Vec<Album>>,
    /// The shelf of editors' picks: the stored one until the provider's page of them answers.
    editors: Option<GenreSection>,
    cache: storage::Cache,
    /// Reads the editors' picks.
    picking: Option<Task<()>>,
    /// Whether the last read of the editors' picks failed, so the next load reads them again.
    unpicked: bool,
    feeding: bool,
    /// Why the last fetch brought nothing, kept until a lot lands.
    error: Option<String>,
    /// How many fetches have ended with no feed at all since the last sign-in.
    failures: usize,
    /// Whether the home page is on screen. While it is, a lot may add to the page but never
    /// change what is already drawn, so nothing jumps under the user's eyes.
    visible: bool,
    /// The last lot that would have changed something on screen, kept whole for the moment
    /// the page is out of sight.
    pending: Option<HomeFeed>,
    task: Option<Task<()>>,
    naming: Option<Task<()>>,
    /// The stored feed on the page, which stays until the provider's own lands.
    snapshot: Option<Snapshot>,
    /// The stored feed as it was read, kept off the page while the provider's own may still come.
    kept: Option<Kept>,
    /// Reads the stored feed, then waits out `PATIENCE`.
    recalling: Option<Task<()>>,
    /// Whether the stored feed is this run's own, so it may be drawn at once.
    current: bool,
}

/// A stored feed and the shelves Sonora made to go with it.
struct Kept {
    key: String,
    account: String,
    feed: HomeFeed,
    own: Option<StoredOwn>,
}

/// Which stored feed is on the page: the key it is kept under and the account it was read for.
struct Snapshot {
    key: String,
    account: String,
    /// The latest lot of the provider's feed that came without shelves, which some providers
    /// send first. It replaces the stored feed once the fetch ends with no lot that has shelves.
    early: Option<HomeFeed>,
}

/// The last feed an account's provider sent, as `cache.sqlite` keeps it.
#[derive(Serialize, Deserialize)]
struct StoredFeed {
    saved: u64,
    account: String,
    feed: HomeFeed,
}

/// What the shelves Sonora makes itself were made from.
struct Made {
    day: u64,
    favorites: bool,
}

/// The shelves Sonora makes itself, as `cache.sqlite` keeps them for the first frame of the next
/// run.
#[derive(Serialize, Deserialize)]
struct StoredOwn {
    saved: u64,
    account: String,
    heard: Heard,
    own: Vec<Own>,
}

/// The shelf of editors' picks as `cache.sqlite` keeps it.
#[derive(Serialize, Deserialize)]
struct Stored {
    saved: u64,
    shelf: GenreSection,
}

impl Home {
    pub fn new(
        library: Entity<Library>,
        session: Entity<Session>,
        releases: Entity<Releases>,
        history: Entity<History>,
        io: Io,
        cx: &mut Context<Self>,
    ) -> Self {
        let picks_seed = fastrand::u64(..);

        cx.subscribe(&session, |this, _, event, cx| match event {
            SessionEvent::SignedIn => match this.keeps_snapshot(cx) {
                true => this.refetch(cx),
                false => this.reload(cx),
            },
            SessionEvent::SignedOut => {
                this.clear();
                cx.notify();
            }
            SessionEvent::LocalChanged => {
                if this.is_local(cx) {
                    this.reload(cx);
                }
            }
            SessionEvent::Reconnected | SessionEvent::WentOffline => {}
        })
        .detach();

        cx.observe(&library, |this, _, cx| {
            this.mix(cx);
            this.make(cx);
        })
        .detach();
        cx.observe(&history, |this, _, cx| {
            this.hear(cx);
            this.make(cx);
        })
        .detach();
        cx.observe(&releases, |this, releases, cx| {
            let latest = releases.read(cx).latest();
            if Rc::ptr_eq(&latest, &this.released) {
                return;
            }
            this.released = latest;
            this.compose();
            cx.notify();
        })
        .detach();
        // A restore that ends offline sends no event of its own, and Quick picks wait for it.
        cx.observe(&session, |this, _, cx| {
            this.mix(cx);
            this.make(cx);
            this.stand_in(cx);
            cx.notify();
        })
        .detach();

        let heard = Heard::of(history.read(cx).tracks(), now() as i64, today());
        let mut home = Self {
            library,
            session,
            io,
            recent: Rc::new(Vec::new()),
            picks: Rc::new(Vec::new()),
            quick_picks: Rc::new(Vec::new()),
            picks_seed,
            sections: Rc::new(Vec::new()),
            page: Rc::new(Vec::new()),
            history,
            heard,
            own: Vec::new(),
            recalled: false,
            made: None,
            making: None,
            seed: 0,
            language: i18n::language(),
            releases,
            released: Rc::new(Vec::new()),
            editors: None,
            cache: storage::Cache::standard(),
            picking: None,
            unpicked: false,
            feeding: false,
            error: None,
            failures: 0,
            visible: false,
            pending: None,
            task: None,
            naming: None,
            snapshot: None,
            kept: None,
            recalling: None,
            current: false,
        };
        home.feed(cx);
        home
    }

    /// The shelves the page draws: what was played lately, the new releases and the editors' picks,
    /// then the provider's other ones, then those made from the library and the history.
    pub fn sections(&self) -> Rc<Vec<GenreSection>> {
        self.page.clone()
    }

    pub fn is_feeding(&self) -> bool {
        self.feeding
    }

    /// Why the page is empty, when the feed failed rather than came back empty. Nothing while
    /// a fetch is in flight or the page has anything to draw, Quick picks mixed from the library
    /// included, so the failure only shows where there is nothing else.
    pub fn error(&self) -> Option<&str> {
        match self.feeding || !self.sections.is_empty() || !self.quick_picks.is_empty() {
            true => None,
            false => self.error.as_deref(),
        }
    }

    /// Asks for the feed again after a failure, with the pauses between tries started over.
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        self.failures = 0;
        self.task = None;
        self.feed(cx);
    }

    fn client(&self, cx: &App) -> Option<Arc<dyn MusicApi>> {
        self.session.read(cx).browsing_client()
    }

    fn shelf(&self, cx: &App) -> Shelf {
        self.session.read(cx).primary_shelf()
    }

    /// Where the feed of the stored streaming account is kept, known before it signs in. The
    /// slug names one account slot of a provider.
    fn feed_key(&self, cx: &App) -> Option<String> {
        let session = self.session.read(cx);
        if session.primary_shelf() != Shelf::Streaming {
            return None;
        }
        let slug = session.provider_slug()?;
        session.account(slug).filter(|(_, stored)| *stored)?;
        Some(feed_key(slug))
    }

    /// Whether the stored feed belongs to the account that just signed in, so it need not be read
    /// again, and stays where it is drawn until the provider's own feed replaces it.
    fn keeps_snapshot(&self, cx: &App) -> bool {
        let drawn = self
            .snapshot
            .as_ref()
            .map(|drawn| (&drawn.key, &drawn.account));
        let kept = self.kept.as_ref().map(|kept| (&kept.key, &kept.account));
        let signed = account(self.session.read(cx));
        drawn.or(kept).is_some_and(|(key, account)| {
            self.feed_key(cx).as_ref() == Some(key) && signed.as_ref() == Some(account)
        })
    }

    /// Asks the provider for the feed again and keeps what the page shows meanwhile.
    fn refetch(&mut self, cx: &mut Context<Self>) {
        self.task = None;
        self.feeding = false;
        self.failures = 0;
        self.feed(cx);
        cx.notify();
    }

    pub fn is_local(&self, cx: &App) -> bool {
        self.shelf(cx) == Shelf::Local
    }

    fn clear(&mut self) {
        self.task = None;
        self.naming = None;
        self.picking = None;
        self.unpicked = false;
        self.recent = Rc::new(Vec::new());
        self.picks = Rc::new(Vec::new());
        self.quick_picks = Rc::new(Vec::new());
        self.sections = Rc::new(Vec::new());
        self.page = Rc::new(Vec::new());
        self.editors = None;
        self.own = Vec::new();
        self.made = None;
        self.making = None;
        if std::mem::take(&mut self.recalled) {
            self.heard = Heard::default();
        }
        self.feeding = false;
        self.error = None;
        self.failures = 0;
        self.pending = None;
        self.snapshot = None;
        self.kept = None;
        self.recalling = None;
        self.current = false;
    }

    /// Drops the feed and asks the provider for it again, showing the loading shelves meanwhile.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.clear();
        self.feed(cx);
        cx.notify();
    }

    /// Fetches the feed again and refreshes the library it mixes Quick picks from. Local folders
    /// are rescanned first, so files added outside Sonora appear too. The feed this run already
    /// drew stays on the page until the next one lands.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.seed = fastrand::u64(..);
        let history = self.history.read(cx);
        if *history.state() != HistoryState::Loading {
            self.heard = self.listen(history);
            self.recalled = false;
        }
        let shelf = self.shelf(cx);
        self.library.update(cx, |library, cx| match shelf.local() {
            true => library.reload(shelf, cx),
            false => library.refresh(shelf, cx),
        });
        let current = !self.sections.is_empty() && self.snapshot.is_none();
        self.reload(cx);
        self.current = current;
    }

    /// Asks the provider for the feed once the account is signed in, and reads the one an earlier
    /// run stored in case the provider's cannot be had.
    pub fn feed(&mut self, cx: &mut Context<Self>) {
        if self.feeding || (!self.sections.is_empty() && self.snapshot.is_none()) {
            return;
        }
        let client = self.client(cx);
        let key = self.feed_key(cx);
        let signed = account(self.session.read(cx));
        if let Some(key) = &key {
            self.recall(key.clone(), signed.clone(), cx);
        }
        let Some(client) = client else {
            return;
        };

        self.feeding = true;
        self.error = None;
        self.pick(cx);
        self.released = self.releases.update(cx, |releases, cx| {
            releases.peek(cx);
            releases.latest()
        });
        let io = self.io.clone();
        let cache = self.cache.clone();
        self.task = Some(cx.spawn(async move |this, cx| {
            let opened = join(io.spawn(async move { client.home_paged().await })).await;
            let mut feed = match opened {
                Ok(feed) => feed,
                Err(error) => {
                    log::warn!("home: cannot load the feed: {error:#}");
                    this.update(cx, |this, cx| {
                        this.error = Some(crate::blamed(&error, cx));
                        this.fed(cx);
                    })
                    .ok();
                    return;
                }
            };

            // Every lot is the whole feed so far, so each one replaces the last on the page.
            let mut last = None;
            while let Some(lot) = feed.recv().await {
                let landed = this.update(cx, |this, cx| {
                    match lot {
                        Ok(feed) => {
                            last = Some(feed.clone());
                            this.land(feed, cx);
                        }
                        Err(error) => {
                            log::warn!("home: cannot load the feed: {error:#}");
                            this.error = Some(crate::blamed(&error, cx));
                        }
                    }
                    cx.notify();
                });
                if landed.is_err() {
                    return;
                }
            }
            this.update(cx, |this, cx| this.fed(cx)).ok();
            if let (Some(key), Some(account), Some(feed)) = (key, signed, last) {
                io.spawn_blocking(move || remember_feed(&cache, &key, account, feed))
                    .await
                    .ok();
            }
        }));
    }

    /// Reads the feed stored under `key`, unless it was read already, and draws it only when
    /// [`Self::stand_in`] finds a reason to. One drawn while the provider's own is on its way
    /// would show an earlier run's page and swap it under the listener's eyes a moment later.
    fn recall(&mut self, key: String, signed: Option<String>, cx: &mut Context<Self>) {
        if self.recalling.is_some() || self.snapshot.is_some() {
            return;
        }
        let io = self.io.clone();
        let cache = self.cache.clone();
        self.recalling = Some(cx.spawn(async move |this, cx| {
            let read = io
                .spawn_blocking(move || {
                    let (account, feed) = remembered_feed(&cache, &key, signed.as_deref())?;
                    let own = remembered_own(&cache, &own_key(&key), &account);
                    Some(Kept {
                        key,
                        account,
                        feed,
                        own,
                    })
                })
                .await;
            let Ok(Some(kept)) = read else {
                return;
            };
            let waits = this.update(cx, |this, cx| {
                this.kept = Some(kept);
                this.stand_in(cx);
                this.kept.is_some()
            });
            if !waits.unwrap_or(false) {
                return;
            }
            cx.background_executor().timer(PATIENCE).await;
            this.update(cx, |this, cx| this.draw_kept(cx)).ok();
        }));
    }

    /// Draws the stored feed when the provider's own cannot be had: the run is offline or a fetch
    /// brought nothing. After a refresh it is this run's own page, which stays up meanwhile.
    fn stand_in(&mut self, cx: &mut Context<Self>) {
        let stranded = !self.feeding
            && !self.session.read(cx).is_pending()
            && (self.failures > 0 || self.client(cx).is_none());
        if self.current || stranded {
            self.draw_kept(cx);
        }
    }

    /// Puts the stored feed on a page that has nothing on it yet.
    fn draw_kept(&mut self, cx: &mut Context<Self>) {
        if !self.sections.is_empty() || !self.recent.is_empty() {
            return;
        }
        let Some(kept) = self.kept.take() else {
            return;
        };
        if let Some(stored) = kept.own {
            self.recollect(stored);
        }
        self.take(kept.feed, cx);
        self.snapshot = Some(Snapshot {
            key: kept.key,
            account: kept.account,
            early: None,
        });
        cx.notify();
    }

    /// Takes back the shelves an earlier run made from the library and the history.
    fn recollect(&mut self, stored: StoredOwn) {
        self.own = stored.own;
        if self.heard == Heard::default() {
            self.heard = stored.heard;
            self.recalled = true;
        }
    }

    /// Puts a lot on the page. With the page in view only what is missing lands: a shelf
    /// already drawn keeps its rows even when the lot has other ones for it, Quick picks may
    /// only grow at their end, and the lot is kept whole to land once the page is out of
    /// sight. Out of sight, the lot lands as it is.
    fn land(&mut self, feed: HomeFeed, cx: &mut Context<Self>) {
        self.error = None;
        Network::reached(cx);
        // Shelves made earlier today are the ones this run would make too, so they come along.
        let kept = self.kept.take_if(|_| !feed.sections.is_empty());
        let own = kept.and_then(|kept| kept.own);
        if let Some(stored) = own.filter(|stored| day(stored.saved) == today()) {
            self.recollect(stored);
        }
        // A stored feed stands in for this one until a lot brings shelves, then goes whole.
        if let Some(snapshot) = &mut self.snapshot {
            if feed.sections.is_empty() {
                snapshot.early = Some(feed);
                return;
            }
            self.snapshot = None;
            self.pending = None;
            self.take(feed, cx);
            return;
        }
        if !self.visible {
            self.pending = None;
            self.take(feed, cx);
            return;
        }

        let mut held = false;
        let mut sections = pruned(&feed.sections);
        for section in &mut sections {
            let shown = self
                .sections
                .iter()
                .find(|shown| shown.title == section.title);
            if let Some(shown) = shown.filter(|shown| shown.items != section.items) {
                *section = shown.clone();
                held = true;
            }
        }
        let grown = feed.listen_again.starts_with(&self.recent);
        let listen_again = match grown {
            true => feed.listen_again.clone(),
            false => self.recent.as_ref().clone(),
        };
        let quick_picks = feed
            .quick_picks
            .clone()
            .filter(|picks| picks.starts_with(&self.picks));
        held |= !grown || (feed.quick_picks.is_some() && quick_picks.is_none());

        self.pending = held.then_some(feed);
        self.take(
            HomeFeed {
                listen_again,
                quick_picks,
                sections,
            },
            cx,
        );
    }

    /// Puts a lot on the page as it is.
    fn take(&mut self, feed: HomeFeed, cx: &mut Context<Self>) {
        let mut recent = feed.listen_again;
        recent.truncate(RECENT_LIMIT);
        self.recent = Rc::new(recent);
        if let Some(quick_picks) = feed.quick_picks {
            self.picks = Rc::new(quick_picks);
        }
        self.merge();
        self.sections = Rc::new(pruned(&feed.sections));
        self.compose();
        self.name_playlists(feed.sections, cx);
    }

    /// Reads the editors' picks for a shelf of them, where the provider has such a page: the
    /// ones stored by an earlier run at once, then the provider's, which take their place and
    /// are stored for the next run.
    fn pick(&mut self, cx: &mut Context<Self>) {
        if self.picking.is_some() && !self.unpicked {
            return;
        }
        let session = self.session.read(cx);
        if session.local_only() {
            return;
        }
        let picks = session
            .features_of(Shelf::Streaming)
            .get::<dyn EditorsPicks>();
        let (Some(picks), Some(slug), Some(account)) =
            (picks, session.provider_slug(), account(session))
        else {
            return;
        };
        let key = editors_key(slug, &account);
        self.unpicked = false;

        let io = self.io.clone();
        let cache = self.cache.clone();
        self.picking = Some(cx.spawn(async move |this, cx| {
            let stored = {
                let cache = cache.clone();
                let key = key.clone();
                io.spawn_blocking(move || remembered(&cache, &key)).await
            };
            if let Ok(Some(shelf)) = stored {
                let kept = this.update(cx, |this, cx| {
                    this.editors = Some(shelf);
                    this.compose();
                    cx.notify();
                });
                if kept.is_err() {
                    return;
                }
            }

            let read = join(io.spawn(async move { picks.editors_picks().await })).await;
            let shelf = match read {
                Ok(detail) => editors_shelf(detail),
                Err(error) => {
                    log::warn!("home: cannot load the editors' picks: {error:#}");
                    this.update(cx, |this, _| this.unpicked = true).ok();
                    return;
                }
            };
            if let Some(shelf) = shelf.clone() {
                io.spawn_blocking(move || remember(&cache, &key, shelf))
                    .await
                    .ok();
            }
            this.update(cx, |this, cx| {
                this.editors = shelf;
                this.compose();
                cx.notify();
            })
            .ok();
        }));
    }

    /// Rebuilds what the page draws: what was played lately, the albums to rediscover, the new
    /// releases and the editors' picks, then the provider's shelves of anything else, then those made from the library and
    /// the history. With the page in view a shelf already drawn stays where it is with the cards
    /// it has, and one that only arrives now goes to the end, so nothing moves under the
    /// listener's eyes, and one whose cards are gone stays as it was drawn. Out of sight, and while
    /// a stored feed stands in, each goes to its place at the top. While the feed is still on its
    /// way and has brought no shelf yet, the added ones wait for it rather than be pushed aside
    /// when it lands.
    fn compose(&mut self) {
        self.language = i18n::language();
        if self.sections.is_empty() && (self.feeding || self.recent.is_empty()) {
            self.page = Rc::new(Vec::new());
            return;
        }
        let held = self.visible && self.snapshot.is_none() && !self.page.is_empty();
        let mut sections = self.sections.as_ref().clone();
        sections.extend(missing(&self.own, &self.sections));

        // Albums to rediscover follow what was played lately, or stay where they are drawn.
        let mut drawn = self.page.as_ref().clone();
        let place = rediscover_place(&drawn);
        let shown = place.map(|at| (at, drawn.remove(at))).filter(|_| held);
        let mut page = composed(
            &sections,
            self.heard.played.as_ref(),
            &self.released,
            self.editors.as_ref(),
            held.then_some(drawn.as_slice()),
        );
        let last = page.len();
        let (at, shelf) = match (shown, &self.heard.rediscover) {
            (Some((at, shelf)), _) => (at, Some(shelf)),
            (None, shelf) if held => (last, shelf.clone()),
            (None, shelf) => (usize::from(self.heard.played.is_some()), shelf.clone()),
        };
        if let Some(shelf) = shelf {
            page.insert(at.min(last), shelf);
        }
        self.page = Rc::new(page);
    }

    /// The shelves `history` fills today.
    fn listen(&self, history: &History) -> Heard {
        let seed = self.seed.wrapping_add(today());
        Heard::of(history.tracks(), now() as i64, seed)
    }

    /// Takes in what the history lists as played lately and what it says was left alone since. The
    /// shelves an earlier run stored give way to them in place.
    fn hear(&mut self, cx: &mut Context<Self>) {
        let history = self.history.read(cx);
        let waiting = *history.state() == HistoryState::Loading
            || (self.snapshot.is_some() && history.tracks().is_empty());
        if waiting {
            return;
        }
        let heard = self.listen(history);
        let recalled = std::mem::take(&mut self.recalled);
        if heard == self.heard {
            return;
        }
        let before = std::mem::replace(&mut self.heard, heard);
        let drawn = self.page.clone();
        if recalled {
            for section in Rc::make_mut(&mut self.page) {
                let stood = before.shelves().any(|before| before == section);
                let live = self
                    .heard
                    .shelves()
                    .find(|live| live.title == section.title);
                if let Some(live) = live.filter(|_| stood) {
                    *section = live.clone();
                }
            }
        }
        self.compose();
        // A page in view keeps its shelf as songs change, and a notice would close its menus.
        match self.page == drawn {
            true => self.page = drawn,
            false => cx.notify(),
        }
    }

    /// Makes the shelves of the library and the history, once both and the feed are in, and again
    /// once a day and when the favorites were not in yet. A page in view keeps the ones made
    /// already.
    fn make(&mut self, cx: &mut Context<Self>) {
        let busy = self.making.is_some() || self.feeding || self.session.read(cx).is_pending();
        if busy || (self.made.is_some() && self.visible) {
            return;
        }
        let history = self.history.read(cx);
        if *history.state() == HistoryState::Loading {
            return;
        }
        let shelf = self.shelf(cx);
        let Some(stock) = self.library.read(cx).stock(shelf, cx) else {
            return;
        };
        let now = now();
        let day = today();
        let favorites = !stock.favorites.is_empty();
        let current = |made: &Made| made.day == day && (made.favorites || !favorites);
        if self.made.as_ref().is_some_and(current) {
            return;
        }

        let listening = Listening::of(history.tracks(), &self.heard, now as i64);
        let seed = self.seed.wrapping_add(day);
        let place = self.feed_key(cx).zip(account(self.session.read(cx)));
        let heard = self.heard.clone();
        let cache = self.cache.clone();
        let io = self.io.clone();
        self.making = Some(cx.spawn(async move |this, cx| {
            let made = io
                .spawn_blocking(move || {
                    let own = shelves(&stock, &listening, seed);
                    if let Some((key, account)) = place {
                        let stored = StoredOwn {
                            saved: now,
                            account,
                            heard,
                            own: own.clone(),
                        };
                        remember_own(&cache, &own_key(&key), &stored);
                    }
                    own
                })
                .await;
            this.update(cx, |this, cx| {
                this.making = None;
                this.made = Some(Made { day, favorites });
                match made {
                    Ok(own) if own != this.own => {
                        this.own = own;
                        this.compose();
                        cx.notify();
                    }
                    Ok(_) => {}
                    Err(error) => log::warn!("home: cannot make the shelves: {error:#}"),
                }
            })
            .ok();
        }));
    }

    /// Rebuilds what the page draws as Quick picks: the recent items, then the picks that are
    /// not among them already, up to `PICKS_LIMIT`.
    fn merge(&mut self) {
        let mut quick_picks = self.recent.as_ref().clone();
        let played: HashSet<&TrackId> = self
            .recent
            .iter()
            .filter_map(|item| match item {
                GenreItem::Track(track) => track.id.as_ref(),
                _ => None,
            })
            .collect();
        let room = PICKS_LIMIT.saturating_sub(quick_picks.len());
        let picks: Vec<GenreItem> = self
            .picks
            .iter()
            .filter(|track| track.id.as_ref().is_none_or(|id| !played.contains(id)))
            .take(room)
            .cloned()
            .map(GenreItem::Track)
            .collect();
        quick_picks.extend(picks);
        quick_picks.truncate(PICKS_LIMIT);
        self.quick_picks = Rc::new(quick_picks);
    }

    /// Tells the feed whether the home page is on screen. Leaving it lands whatever was held
    /// back while it was, so the page comes back changed rather than changing in view.
    pub fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.visible = visible;
        if visible {
            if self.language != i18n::language() {
                self.compose();
                cx.notify();
            }
            return;
        }
        match self.pending.take() {
            Some(pending) => self.take(pending, cx),
            None => self.compose(),
        }
        self.make(cx);
        cx.notify();
    }

    /// The end of a fetch. One that brought nothing is tried again after a `RETRIES` pause,
    /// since a provider's home is the kind of call that fails for a moment and then works. A
    /// stored feed still on the page counts as nothing.
    fn fed(&mut self, cx: &mut Context<Self>) {
        self.feeding = false;
        if let Some(early) = self
            .snapshot
            .as_mut()
            .and_then(|snapshot| snapshot.early.take())
        {
            self.snapshot = None;
            self.take(early, cx);
        }
        self.compose();
        self.mix(cx);
        self.make(cx);
        let brought = !self.sections.is_empty() || !self.recent.is_empty();
        if self.snapshot.is_some() || !brought {
            let after = RETRIES.get(self.failures);
            self.failures += 1;
            if let Some(&after) = after {
                self.task = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(after).await;
                    this.update(cx, |this, cx| this.feed(cx)).ok();
                }));
            }
            self.stand_in(cx);
        } else {
            self.failures = 0;
        }
        // A feed with no shelf of new releases of its own gets one from the followed artists'
        // feed, which is then read again once it is half a day old.
        let lacking = brought
            && !self
                .sections
                .iter()
                .any(|section| section.more == Some(SectionLink::Releases));
        if lacking {
            self.releases
                .update(cx, |releases, cx| releases.freshen(cx));
        }
        cx.notify();
    }

    fn name_playlists(&mut self, sections: Vec<GenreSection>, cx: &mut Context<Self>) {
        if !sections
            .iter()
            .any(|section| section.items.iter().any(blank))
        {
            return;
        }
        let Some(client) = self.client(cx) else {
            return;
        };

        let io = self.io.clone();
        self.naming = Some(cx.spawn(async move |this, cx| {
            let named = io
                .spawn(async move { client.name_home_playlists(sections).await })
                .await;
            let Ok(named) = named else {
                return;
            };

            this.update(cx, |this, cx| {
                this.sections = Rc::new(named);
                this.compose();
                cx.notify();
            })
            .ok();
        }));
    }

    /// What the page draws as Quick picks: what the provider listed as played lately, mixed,
    /// tracks beside albums, playlists and artists in the provider's own order, and after
    /// them the provider's picks, up to `PICKS_LIMIT` rows in all.
    pub fn quick_picks(&self) -> Rc<Vec<GenreItem>> {
        self.quick_picks.clone()
    }

    /// Whether Quick picks are still on their way: the account is still being restored, the
    /// feed is in flight and nothing of it has landed yet, or the library the picks would
    /// otherwise be mixed from is.
    pub fn is_loading(&self, cx: &App) -> bool {
        if self.snapshot.is_some() && !self.quick_picks.is_empty() {
            return false;
        }
        let shelf = self.shelf(cx);
        self.session.read(cx).is_pending()
            || (self.feeding && self.quick_picks.is_empty())
            || self.library.read(cx).loading(shelf, LibraryPart::Tracks)
    }

    /// Mixes picks from the library, but only in place of a provider's that never came: not
    /// while the account is still being restored or the feed is in flight, and never over picks
    /// already there. A signed-out run has no feed, so it mixes as soon as the library is ready.
    fn mix(&mut self, cx: &mut Context<Self>) {
        if self.feeding || !self.picks.is_empty() || self.session.read(cx).is_pending() {
            return;
        }
        // An account that just signed in is heard of here before its feed is asked for.
        if self.task.is_none() && self.client(cx).is_some() {
            return;
        }
        let shelf = self.shelf(cx);
        let ready = matches!(self.library.read(cx).state(shelf), LibraryState::Ready(_));
        if !ready {
            return;
        }
        self.picks = picks(&self.library, shelf, self.picks_seed, cx);
        self.merge();
        cx.notify();
    }
}

fn blank(item: &GenreItem) -> bool {
    match item {
        GenreItem::Playlist(playlist) => playlist.name.is_empty(),
        _ => false,
    }
}

fn pruned(sections: &[GenreSection]) -> Vec<GenreSection> {
    sections
        .iter()
        .filter_map(|section| {
            let items: Vec<GenreItem> = section
                .items
                .iter()
                .filter(|item| !blank(item))
                .cloned()
                .collect();

            (!items.is_empty()).then(|| GenreSection {
                title: section.title.clone(),
                items,
                more: section.more.clone(),
            })
        })
        .collect()
}

/// The shelf of editors' picks a provider's page of them makes: what the page leads with, or
/// its first shelf when it leads with nothing. `None` for a page with neither.
fn editors_shelf(detail: GenreDetail) -> Option<GenreSection> {
    let mut items: Vec<GenreItem> = detail
        .featured
        .into_iter()
        .map(|featured| featured.item)
        .collect();
    if items.is_empty() {
        items = detail
            .sections
            .into_iter()
            .find(|section| !section.items.is_empty())?
            .items;
    }
    items.truncate(ADDED_LIMIT);

    Some(GenreSection {
        title: EDITORS_TITLE.to_owned(),
        items,
        more: Some(SectionLink::Picks),
    })
}

/// The shelf of editors' picks stored under `key` within `KEEP_EDITORS`. This blocks on
/// sqlite.
fn remembered(cache: &storage::Cache, key: &str) -> Option<GenreSection> {
    let stored = cache.read(key, |text| serde_json::from_str::<Stored>(text).ok());
    match stored {
        Ok(stored) => stored
            .flatten()
            .filter(|stored| now().saturating_sub(stored.saved) < KEEP_EDITORS.as_secs())
            .map(|stored| stored.shelf),
        Err(error) => {
            log::warn!("home: {error:#}");
            None
        }
    }
}

/// Stores the shelf of editors' picks under `key`, replacing the one kept before. This blocks
/// on sqlite.
fn remember(cache: &storage::Cache, key: &str, shelf: GenreSection) {
    let saved = now();
    let written = serde_json::to_string(&Stored { saved, shelf })
        .map_err(anyhow::Error::from)
        .and_then(|value| cache.write(key, &value, saved as i64));
    if let Err(error) = written {
        log::warn!("home: cannot store the editors' picks: {error:#}");
    }
}

/// The feed stored under `key` within `KEEP_FEED`, with the account it belongs to. With the
/// account `signed` in, another account's feed is not read. This blocks on sqlite.
fn remembered_feed(
    cache: &storage::Cache,
    key: &str,
    signed: Option<&str>,
) -> Option<(String, HomeFeed)> {
    let stored = cache.read(key, |text| serde_json::from_str::<StoredFeed>(text).ok());
    match stored {
        Ok(stored) => stored
            .flatten()
            .filter(|stored| now().saturating_sub(stored.saved) < KEEP_FEED.as_secs())
            .filter(|stored| signed.is_none_or(|signed| signed == stored.account))
            .map(|stored| (stored.account, stored.feed)),
        Err(error) => {
            log::warn!("home: {error:#}");
            None
        }
    }
}

/// Stores the feed `account`'s provider sent, replacing the one kept before. This blocks on
/// sqlite.
fn remember_feed(cache: &storage::Cache, key: &str, account: String, feed: HomeFeed) {
    let saved = now();
    let written = serde_json::to_string(&StoredFeed {
        saved,
        account,
        feed,
    })
    .map_err(anyhow::Error::from)
    .and_then(|value| cache.write(key, &value, saved as i64));
    if let Err(error) = written {
        log::warn!("home: cannot store the feed: {error:#}");
    }
}

/// The shelves `account` had stored under `key`, within `KEEP_FEED`. This blocks on sqlite.
fn remembered_own(cache: &storage::Cache, key: &str, account: &str) -> Option<StoredOwn> {
    match cache.read(key, |text| serde_json::from_str::<StoredOwn>(text).ok()) {
        Ok(stored) => stored
            .flatten()
            .filter(|stored| now().saturating_sub(stored.saved) < KEEP_FEED.as_secs())
            .filter(|stored| stored.account == account),
        Err(error) => {
            log::warn!("home: {error:#}");
            None
        }
    }
}

/// Stores the shelves of one account, replacing the ones kept before. This blocks on sqlite.
fn remember_own(cache: &storage::Cache, key: &str, stored: &StoredOwn) {
    let written = serde_json::to_string(stored)
        .map_err(anyhow::Error::from)
        .and_then(|value| cache.write(key, &value, stored.saved as i64));
    if let Err(error) = written {
        log::warn!("home: cannot store the shelves: {error:#}");
    }
}

/// Where the shelves Sonora makes itself are kept, beside the feed under `feed`.
fn own_key(feed: &str) -> String {
    format!("{feed}/own-v1")
}

/// Where the last feed of one account slot is kept. The slug names the slot, so the key is
/// known before the account signs in.
fn feed_key(slug: &str) -> String {
    format!("{slug}/home-feed-v1")
}

/// Where the editors' picks of one account are kept. A provider picks them by the account's
/// country, so another account on the same provider never reads them.
fn editors_key(slug: &str, account: &str) -> String {
    format!("home-editors-v2/{slug}/{account}")
}

/// The number of the day, which what Home picks at random changes with.
fn today() -> u64 {
    day(now())
}

/// The number of the day `seconds` after the epoch are in.
fn day(seconds: u64) -> u64 {
    seconds / (24 * 60 * 60)
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn picks(library: &Entity<Library>, shelf: Shelf, seed: u64, cx: &App) -> Rc<Vec<Track>> {
    let tracks = library.read(cx).state(shelf).tracks();
    Rc::new(mixed_tracks(tracks, seed))
}

fn mixed_tracks(tracks: &[Track], seed: u64) -> Vec<Track> {
    let mut random = fastrand::Rng::with_seed(seed);
    let mut selected = tracks
        .iter()
        .enumerate()
        .filter(|(_, track)| track.playable && track.id.is_some())
        .map(|(index, _)| index)
        .take(GROUP_SIZE)
        .collect::<Vec<_>>();
    let recent = selected.iter().copied().collect::<HashSet<_>>();
    let mut remaining = tracks
        .iter()
        .enumerate()
        .filter(|(index, track)| track.playable && track.id.is_some() && !recent.contains(index))
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    random.shuffle(&mut remaining);

    let random_count = GROUP_SIZE.min(remaining.len());
    selected.extend(remaining.drain(..random_count));

    let mut artists = selected
        .iter()
        .map(|index| artist_key(&tracks[*index]))
        .collect::<HashSet<_>>();
    let mut fallback = Vec::new();
    let mut diverse_count = 0;
    for index in remaining {
        if diverse_count < GROUP_SIZE && artists.insert(artist_key(&tracks[index])) {
            selected.push(index);
            diverse_count += 1;
        } else {
            fallback.push(index);
        }
    }

    selected.extend(fallback.into_iter().take(LIMIT - selected.len()));
    let mut mixed = selected
        .into_iter()
        .map(|index| tracks[index].clone())
        .collect::<Vec<_>>();
    random.shuffle(&mut mixed);
    mixed
}

fn artist_key(track: &Track) -> &str {
    track
        .artist_refs
        .first()
        .map(|artist| {
            artist
                .id
                .as_ref()
                .map(ItemId::as_str)
                .unwrap_or(&artist.name)
        })
        .unwrap_or(&track.artists)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::time::Duration;

    use music::{ArtistRef, GenreItem, HomeFeed, ItemId, Track, TrackId};

    use super::{GROUP_SIZE, LIMIT, feed_key, mixed_tracks, remember_feed, remembered_feed};

    fn track(index: usize, artist: usize, playable: bool) -> Track {
        Track {
            id: Some(TrackId::from(format!("track-{index}"))),
            name: format!("Track {index}"),
            playable,
            artists: format!("Artist {artist}").into(),
            artist_refs: std::sync::Arc::from([ArtistRef {
                name: format!("Artist {artist}"),
                id: Some(ItemId::provider(format!("artist-{artist}"))),
                channel: false,
            }]),
            duration: Duration::from_secs(180),
            ..Default::default()
        }
    }

    #[test]
    fn mixed_selection_is_stable_and_has_no_duplicates() {
        let tracks = (0..60)
            .map(|index| track(index, index, true))
            .collect::<Vec<_>>();

        let first = mixed_tracks(&tracks, 42);
        let second = mixed_tracks(&tracks, 42);
        let ids = first
            .iter()
            .filter_map(|track| track.id.as_ref())
            .collect::<HashSet<_>>();

        assert_eq!(first, second);
        assert_eq!(first.len(), LIMIT);
        assert_eq!(ids.len(), LIMIT);
        for index in 0..GROUP_SIZE {
            let expected = format!("track-{index}");
            assert!(first.iter().any(|track| track.has_id(&expected)));
        }
    }

    #[test]
    fn mixed_selection_excludes_unavailable_tracks() {
        let tracks = (0..50)
            .map(|index| track(index, index, index % 2 == 0))
            .collect::<Vec<_>>();

        let selected = mixed_tracks(&tracks, 7);

        assert_eq!(selected.len(), 25);
        assert!(selected.iter().all(|track| track.playable));
    }

    #[test]
    fn mixed_selection_adds_artist_variety() {
        let tracks = (0..64)
            .map(|index| track(index, index.saturating_sub(23), true))
            .collect::<Vec<_>>();

        let selected = mixed_tracks(&tracks, 99);
        let artists = selected
            .iter()
            .map(|track| &track.artists)
            .collect::<HashSet<_>>();

        assert!(artists.len() > GROUP_SIZE);
    }

    /// The stored feed stands in while nobody is signed in yet, but once an account is, another
    /// account's feed in the same slot is never drawn.
    #[test]
    fn a_stored_feed_is_only_read_for_its_account() {
        let dir = tempfile::tempdir().unwrap();
        let cache = storage::Cache::at(dir.path().join("cache.sqlite"));
        let key = feed_key("youtube");
        let feed = HomeFeed {
            listen_again: vec![GenreItem::Track(track(1, 1, true))],
            ..HomeFeed::default()
        };
        remember_feed(&cache, &key, "first".into(), feed.clone());

        let restoring = remembered_feed(&cache, &key, None);
        assert_eq!(restoring, Some(("first".into(), feed.clone())));
        let same = remembered_feed(&cache, &key, Some("first"));
        assert_eq!(same, Some(("first".into(), feed)));
        assert_eq!(remembered_feed(&cache, &key, Some("second")), None);
        cache.forget("youtube/").unwrap();
        assert_eq!(remembered_feed(&cache, &key, None), None);
    }
}
