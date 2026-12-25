//! What the system's back gesture shows before it is let go. A page is turned back as the gesture
//! starts, and its last frame stands over the page before it, so what the gesture uncovers is the
//! page itself. Taking the finger back turns the page forward again, as it was left.

use std::time::Duration;

use gpui::prelude::*;
use gpui::{AnyElement, App, Bounds, Context, Entity, Pixels, Point, StyleRefinement, Window, div};
use router::{Destination, back, forward};
use state::{ArtistDetail, Detail, GenreDetails, Profile, SongDetail};
use ui::{ActiveTheme as _, INPUT_CONTEXT, Scrollbar};

use super::follow::{Finger, Place};
use super::{Ground, Root, RootView, Screens, parting};
use crate::chrome::Chrome;
use crate::screens::settings::WayBack;
use crate::shared::peel::{BackGesture, Lifted, Peel, Peeled, Picture, Pose, Uncovered};
use crate::{ArtistView, DetailView, FolderView, GenreView, SongView, UserView};

/// How many frames a page just turned draws again under the last frame of another. A page that
/// measures itself, as a table under a folding header does, only stands right after a few.
const SETTLE: u8 = 8;

/// How long blurs stay cheap after a frame in which a gesture moved what is under them.
const MOTION_HOLD: Duration = Duration::from_millis(100);

/// What the system back action would do now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Answer {
    /// Go back to the page before.
    Page,
    /// Close the player over the workspace.
    Player,
    /// Shut the drawer over the page.
    Drawer,
    /// Close or leave something that has no preview.
    Plain,
    /// Nothing in the app is left to go back from.
    Leave,
}

/// What a gesture under way previews.
enum Preview {
    /// A page about to be turned back, once it has drawn without what the finger pulled at first.
    Turning(Peel),
    Page {
        peel: Peel,
        origin: Destination,
        kept: Kept,
        /// How far the page being left is scrolled, which it holds until it has settled again.
        scrolls: Vec<(Entity<Scrollbar>, Point<Pixels>)>,
        /// The frames left to cover the page turned forward again, once it is.
        cover: Option<u8>,
    },
    Player(Peel),
    Drawer,
}

/// The back gesture as the root sees it.
#[derive(Default)]
pub(super) struct Backing {
    preview: Option<Preview>,
    /// The finger the preview follows, until the gesture ends.
    finger: Option<Finger>,
    /// Whether the next frame moves the preview after the finger.
    following: bool,
    /// The player a gesture moves, and the workspace under it.
    pictures: [Picture; 2],
    /// Where the root itself is turning to, which it shows without an entrance.
    turning: Option<Destination>,
    /// How many more frames the page on show draws again to settle.
    settling: u8,
    /// Whether the system was last told that back has something to do here.
    held: Option<bool>,
}

/// What the page being left holds that showing the page before it would lose.
#[derive(Default)]
enum Kept {
    #[default]
    Nothing,
    Artist(Option<Entity<ArtistView>>, Option<Entity<ArtistDetail>>),
    Album(Option<Entity<DetailView>>, Option<Entity<Detail>>),
    Playlist(Option<Entity<DetailView>>, Option<Entity<Detail>>),
    Genre(Option<Entity<GenreView>>, Option<Entity<GenreDetails>>),
    Folder(Option<Entity<FolderView>>),
    Song(Entity<SongView>, Entity<SongDetail>),
    User(Entity<UserView>, Entity<Profile>),
    Settings(WayBack),
}

impl Kept {
    /// Puts the page's own state back in place.
    fn restore(self, screens: &mut Screens, cx: &mut Context<Root>) {
        match self {
            Self::Nothing => {}
            Self::Artist(view, detail) => {
                screens.artist = view;
                screens.artist_detail = detail;
            }
            Self::Album(view, detail) => {
                screens.album = view;
                screens.album_detail = detail;
            }
            Self::Playlist(view, detail) => {
                screens.playlist = view;
                screens.playlist_detail = detail;
            }
            Self::Genre(view, detail) => {
                screens.genre = view;
                screens.genre_detail = detail;
            }
            Self::Folder(view) => screens.folder = view,
            Self::Song(view, detail) => {
                screens.song = view;
                screens.song_detail = detail;
            }
            Self::User(view, profile) => {
                screens.user = view;
                screens.user_profile = profile;
            }
            Self::Settings(way) => screens
                .settings
                .update(cx, |view, _| view.find_way_back(way)),
        }
    }

    /// Whether this has to wait until the page is on show again, rather than come before it.
    fn waits(&self) -> bool {
        matches!(self, Self::Settings(_))
    }
}

impl Root {
    /// What back would do now, in the order `system_back` tries things.
    fn answer(&self, window: &Window, cx: &Context<Self>) -> Answer {
        let typing = window
            .context_stack()
            .iter()
            .any(|context| context.contains(INPUT_CONTEXT));
        let trail = router::trail(cx).read(cx);
        let screens = &self.screens;
        let open = match trail.current() {
            Destination::Equalizer => screens.equalizer.read(cx).escapes(),
            Destination::Settings(_) => screens.settings.read(cx).escapes(cx),
            Destination::Artist(_) => screens
                .artist
                .as_ref()
                .is_some_and(|artist| artist.read(cx).escapes()),
            Destination::Customize => true,
            Destination::Library(_) => screens.library.read(cx).showing_downloads(),
            _ => false,
        };
        if typing || ui::menu_open(cx) || ui::dialog_open(cx) || crate::holds_escape(window) || open
        {
            return Answer::Plain;
        }
        match self.view {
            RootView::Fullscreen => Answer::Player,
            RootView::Workspace if self.shells.workspace.read(cx).covered(cx) => Answer::Drawer,
            RootView::Workspace => match (trail.previous(), self.signing_in) {
                (None, _) => Answer::Leave,
                (Some(Destination::Fullscreen), _) | (_, true) => Answer::Plain,
                (Some(_), false) => Answer::Page,
            },
        }
    }

    /// Draws the root again as a menu or a dialog opens or closes, which `tell_back` has to hear
    /// of. Both draw inside their page, without the root.
    pub(super) fn watch_menus(cx: &mut Context<Self>) {
        let root = cx.weak_entity();
        ui::on_menu(cx, move |cx| {
            root.update(cx, |_, cx| cx.notify()).ok();
        })
        .detach();
        let root = cx.weak_entity();
        ui::on_dialog(cx, move |cx| {
            root.update(cx, |_, cx| cx.notify()).ok();
        })
        .detach();
    }

    /// Tells the system whether back has something to do in the app, once this frame has drawn.
    pub(super) fn tell_back(&self, window: &Window, cx: &mut Context<Self>) {
        if !ui::touch::touch_layout() {
            return;
        }
        cx.defer_in(window, |this, window, cx| {
            // A page still under the finger goes on being the app's.
            let held = this.backing.preview.is_some() || this.answer(window, cx) != Answer::Leave;
            if this.backing.held.replace(held) != Some(held) {
                host::hold_back(held);
            }
        });
    }

    /// Previews what back would do as the finger that leads to it moves.
    pub(crate) fn back_gesture(
        &mut self,
        gesture: BackGesture,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !matches!(gesture, BackGesture::Moved { .. }) {
            self.backing.finger = None;
        }
        match gesture {
            BackGesture::Started { edge, y } => {
                if cx.reduce_motion() {
                    return;
                }
                self.shells
                    .workspace
                    .update(cx, |workspace, cx| workspace.tuck(cx));
                let peel = Peel::new(edge, y);
                // A page still on its way to lying flat is picked up again, turned as it is.
                if let Some(Preview::Page {
                    peel: last,
                    cover: None,
                    ..
                }) = self.backing.preview.as_mut()
                    && !last.leaving()
                {
                    *last = peel;
                    cx.notify();
                    return;
                }
                self.backing.preview = match self.answer(window, cx) {
                    Answer::Page => Some(Preview::Turning(peel)),
                    Answer::Player => Some(Preview::Player(peel)),
                    Answer::Drawer => Some(Preview::Drawer),
                    Answer::Plain | Answer::Leave => None,
                };
            }
            BackGesture::Moved { progress, y, time } => {
                if self.backing.preview.is_none() {
                    return;
                }
                let finger = self.backing.finger.get_or_insert_default();
                finger.report(time, Place { progress, y });
                self.follow_finger(window, cx);
                return;
            }
            BackGesture::Cancelled => match self.backing.preview.as_mut() {
                Some(Preview::Turning(_)) => self.backing.preview = None,
                Some(Preview::Page { peel, .. } | Preview::Player(peel)) => peel.cancel(),
                Some(Preview::Drawer) => {
                    self.backing.preview = None;
                    self.recede(None, cx);
                }
                None => return,
            },
        }
        cx.notify();
    }

    /// Moves the preview to where the finger is in the next frame, and goes on for as long as the
    /// finger moves.
    fn follow_finger(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let behind = self.backing.finger.as_ref().is_some_and(Finger::is_behind);
        if !behind || std::mem::replace(&mut self.backing.following, true) {
            return;
        }
        cx.on_next_frame(window, |this, window, cx| {
            this.backing.following = false;
            let finger = this.backing.finger.as_mut();
            if let Some(place) = finger.and_then(|finger| finger.at(window.frame_time())) {
                this.follow(place, window, cx);
                cx.notify();
                this.follow_finger(window, cx);
            }
        });
    }

    fn follow(&mut self, Place { progress, y }: Place, window: &Window, cx: &mut Context<Self>) {
        match self.backing.preview.as_mut() {
            Some(Preview::Turning(peel) | Preview::Page { peel, .. } | Preview::Player(peel)) => {
                peel.follow(progress, y, window.viewport_size().height);
            }
            Some(Preview::Drawer) => self.recede(Some(progress), cx),
            None => {}
        }
    }

    /// Lets go of the preview as the user goes back. Answers whether that was all there was to
    /// do, as it is for a page the gesture had turned back already.
    pub(crate) fn commit_back(&mut self, window: &Window, cx: &mut Context<Self>) -> bool {
        self.backing.finger = None;
        // A flick can end before the page it turns has drawn again.
        if let Some(Preview::Turning(peel)) = &self.backing.preview {
            self.backing.preview = self.turn_back(peel.clone(), cx);
        }
        let turned = match self.backing.preview.as_mut() {
            Some(Preview::Page { peel, .. }) if peel.held() => {
                peel.commit();
                Chrome::hold_status(false, cx);
                // The page has gone for good, and so has the use of what it was still loading.
                let song = &self.screens.song_detail;
                if !matches!(router::trail(cx).read(cx).current(), Destination::Song(_))
                    && song.read(cx).lyrics_loading()
                {
                    song.update(cx, SongDetail::cancel_lyrics);
                }
                true
            }
            Some(Preview::Player(peel)) => {
                peel.commit();
                let bounds = Bounds::new(Point::default(), window.viewport_size());
                let lens = Some(peel.still().lens(bounds));
                self.shells
                    .fullscreen
                    .update(cx, |fullscreen, _| fullscreen.set_lens(lens));
                false
            }
            Some(Preview::Drawer) => {
                self.backing.preview = None;
                self.recede(None, cx);
                false
            }
            _ => false,
        };
        cx.notify();
        turned
    }

    fn recede(&self, progress: Option<f32>, cx: &mut Context<Self>) {
        self.shells
            .workspace
            .update(cx, |workspace, cx| workspace.recede(progress, cx));
    }

    /// Turns a page that waits for it as soon as this frame has drawn.
    pub(super) fn turn_after(&self, window: &Window, cx: &mut Context<Self>) {
        if !matches!(self.backing.preview, Some(Preview::Turning(_))) {
            return;
        }
        cx.defer_in(window, |this, _, cx| {
            if let Some(Preview::Turning(peel)) = &this.backing.preview {
                this.backing.preview = this.turn_back(peel.clone(), cx);
                cx.notify();
            }
        });
    }

    /// Turns the page back under its own last frame.
    fn turn_back(&mut self, peel: Peel, cx: &mut Context<Self>) -> Option<Preview> {
        let trail = router::trail(cx).read(cx);
        let (origin, before) = (trail.current(), trail.previous()?);
        let scrolls = self
            .bars(&origin, cx)
            .into_iter()
            .map(|bar| {
                let at = bar.read(cx).scroll().offset();
                (bar, at)
            })
            .collect();
        let kept = self.keep(&origin, &before, cx);
        self.shells
            .workspace
            .update(cx, |workspace, _| workspace.pages.turn());
        self.backing.settling = SETTLE;
        self.backing.turning = Some(before);
        Chrome::hold_status(true, cx);
        back(cx);
        Some(Preview::Page {
            peel,
            origin,
            kept,
            scrolls,
            cover: None,
        })
    }

    /// What scrolls `page`, for the pages whose scroll does not outlive being left for a moment.
    fn bars(&self, page: &Destination, cx: &App) -> Vec<Entity<Scrollbar>> {
        let screens = &self.screens;
        let detail = |view: &Option<Entity<DetailView>>| {
            view.as_ref()
                .map(|view| view.read(cx).bars())
                .unwrap_or_default()
        };
        match page {
            Destination::Album(_) => detail(&screens.album),
            Destination::Playlist(_) => detail(&screens.playlist),
            Destination::Artist(_) => screens
                .artist
                .as_ref()
                .map(|view| view.read(cx).bars())
                .unwrap_or_default(),
            Destination::Library(_) => screens.library.read(cx).bars(),
            Destination::Settings(_) => screens.settings.read(cx).bars(),
            _ => Vec::new(),
        }
    }

    /// Draws a page just turned again for the frames it takes to settle, and holds one that came
    /// back at the scroll it was left at.
    pub(super) fn settle_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(left) = self.backing.settling.checked_sub(1) else {
            return;
        };
        self.backing.settling = left;
        cx.on_next_frame(window, |this, _, cx| {
            if let Some(Preview::Page {
                scrolls,
                cover: Some(_),
                ..
            }) = &this.backing.preview
            {
                for (bar, at) in scrolls {
                    let scroll = bar.read(cx).scroll();
                    if scroll.offset() != *at {
                        scroll.set_offset(*at);
                    }
                }
            }
            let page = this.shells.workspace.read(cx).page();
            App::notify(cx, page);
            cx.notify();
        });
    }

    /// Goes forward again to the page a gesture had turned back.
    fn turn_forward(&mut self, origin: Destination, kept: Kept, cx: &mut Context<Self>) {
        let kept = match kept.waits() {
            true => Some(kept),
            false => {
                kept.restore(&mut self.screens, cx);
                None
            }
        };
        self.backing.turning = Some(origin);
        forward(cx);
        // The page moves its scroll and asks for its icons as it comes on show, which `forward`
        // has only queued.
        cx.defer(move |cx| {
            if let Some(kept) = kept {
                kept_after(kept, cx);
            }
            Chrome::hold_status(false, cx);
        });
    }

    /// Takes what `origin` would lose as `before` comes on show through the same view, or as it
    /// comes back. A view of a page that opens by id is set aside whole.
    fn keep(&mut self, origin: &Destination, before: &Destination, cx: &mut Context<Self>) -> Kept {
        let screens = &mut self.screens;
        let browses = |page: &Destination| {
            matches!(
                page,
                Destination::Genre(_) | Destination::Picks | Destination::Shelf(_)
            )
        };
        match (origin, before) {
            (Destination::Artist(_), Destination::Artist(_)) => {
                Kept::Artist(screens.artist.take(), screens.artist_detail.take())
            }
            (Destination::Album(_), Destination::Album(_)) => {
                Kept::Album(screens.album.take(), screens.album_detail.take())
            }
            (Destination::Playlist(_), Destination::Playlist(_)) => {
                Kept::Playlist(screens.playlist.take(), screens.playlist_detail.take())
            }
            (Destination::Folder(_), Destination::Folder(_)) => Kept::Folder(screens.folder.take()),
            (origin, before) if browses(origin) && browses(before) => {
                Kept::Genre(screens.genre.take(), screens.genre_detail.take())
            }
            (Destination::Song(_), Destination::Song(_)) => {
                let detail =
                    cx.new(|cx| SongDetail::new(self.session.clone(), self.io.clone(), cx));
                let view = cx.new(|cx| SongView::new(detail.clone(), self.playback.clone(), cx));
                Kept::Song(
                    std::mem::replace(&mut screens.song, view),
                    std::mem::replace(&mut screens.song_detail, detail),
                )
            }
            (Destination::User(_), Destination::User(_)) => {
                let profile = cx.new(|cx| Profile::new(self.session.clone(), self.io.clone(), cx));
                let view = cx.new(|cx| UserView::new(profile.clone(), self.playback.clone(), cx));
                Kept::User(
                    std::mem::replace(&mut screens.user, view),
                    std::mem::replace(&mut screens.user_profile, profile),
                )
            }
            (page, _) if page.in_settings() => Kept::Settings(screens.settings.read(cx).way_back()),
            _ => Kept::Nothing,
        }
    }

    /// Shows a page the gesture turned to, without an entrance. Answers `false` for any other
    /// move, which ends the preview it finds.
    pub(super) fn turned(&mut self, destination: &Destination, cx: &mut Context<Self>) -> bool {
        if self.backing.turning.take().as_ref() == Some(destination) {
            self.navigation_transition = None;
            self.shell_entrance = None;
            self.shell_zoom = None;
            self.shell_leave = None;
            self.shell_left = false;
            self.shells
                .workspace
                .update(cx, |workspace, cx| workspace.finish_transition(cx));
            self.show(destination.clone(), cx);
            return true;
        }
        let closing = matches!(&self.backing.preview, Some(Preview::Player(peel)) if peel.leaving())
            && RootView::of(destination) == RootView::Workspace;
        if !closing {
            self.backing.preview = None;
            Chrome::hold_status(false, cx);
        }
        false
    }

    /// Whether a back gesture is closing the player over a workspace it has shown.
    pub(super) fn uncovered(&self) -> bool {
        matches!(self.backing.preview, Some(Preview::Player(_)))
    }

    /// The player at `pose` over the workspace a release goes back to, in the theme that wears.
    pub(super) fn over_workspace(
        &self,
        player: AnyElement,
        ambient: bool,
        pose: Pose,
        radius: Option<Pixels>,
        window: &Window,
        cx: &Context<Self>,
    ) -> AnyElement {
        let theme = self.parted.unwrap_or_else(|| *cx.theme());
        let [moved, under] = &self.backing.pictures;
        let workspace = self
            .shells
            .workspace
            .clone()
            .cached(StyleRefinement::default().flex_1().min_h_0().w_full());
        let player = div()
            .size_full()
            .flex()
            .flex_col()
            .when(ambient, |this| {
                this.child(
                    self.ambient
                        .clone()
                        .cached(StyleRefinement::default().absolute().inset_0()),
                )
            })
            .child(player);
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(div().absolute().inset_0().child(Uncovered::new(
                parting(
                    &theme,
                    Pixels::ZERO,
                    radius,
                    Some(Ground::Page),
                    self.workspace_under(workspace, window, cx),
                ),
                under.clone(),
            )))
            .child(pose.shade(1., cx))
            .child(Peeled::live(player, Some(moved.clone()), pose, window, cx))
            .into_any_element()
    }

    /// Has the workspace lay the page being left over the one before it, under the player bar,
    /// which stays. Answers whether the workspace has to draw again for it.
    pub(super) fn lift_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let lifted = self.lifted(window, cx);
        if lifted.is_some() {
            ease_blurs(window, cx);
        }
        self.shells
            .workspace
            .update(cx, |workspace, _| workspace.pages.lift(lifted))
    }

    /// How the page being left stands this frame.
    fn lifted(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Lifted> {
        let Some(Preview::Page { peel, cover, .. }) = self.backing.preview.as_mut() else {
            return None;
        };
        let pose = match cover {
            Some(0) => None,
            Some(left) => {
                *left -= 1;
                window.request_animation_frame();
                Some(peel.still())
            }
            None => peel.step(window, cx),
        };
        let leaving = peel.leaving();
        let Some(pose) = pose else {
            if leaving || cover.is_some() {
                self.backing.preview = None;
                return None;
            }
            // Flat again: its view takes over, under the last frame until it stands as it did.
            *cover = Some(SETTLE + 1);
            self.backing.settling = SETTLE;
            let pose = peel.still();
            cx.defer_in(window, |this, _, cx| this.lay_down(cx));
            window.request_animation_frame();
            return Some(Lifted { pose, blocks: true });
        };
        Some(Lifted {
            pose,
            blocks: !leaving,
        })
    }

    /// Turns the page forward again under its last frame.
    fn lay_down(&mut self, cx: &mut Context<Self>) {
        if let Some(Preview::Page { origin, kept, .. }) = self.backing.preview.as_mut() {
            let (origin, kept) = (origin.clone(), std::mem::take(kept));
            self.turn_forward(origin, kept, cx);
        }
    }

    /// How the player stands under a back gesture, or stood as it was let go. `left` is how much
    /// of a closing player still shows.
    pub(super) fn peeled_player(
        &mut self,
        left: Option<f32>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<Pose> {
        let Some(Preview::Player(peel)) = self.backing.preview.as_mut() else {
            return None;
        };
        let pose = match self.view {
            RootView::Fullscreen if peel.leaving() => Some(peel.still()),
            RootView::Fullscreen => peel.step(window, cx),
            RootView::Workspace => left.map(|_| peel.still()),
        };
        if pose.is_none() {
            self.backing.preview = None;
        }
        pose
    }
}

/// Blurs at less cost while a gesture moves a page or the player opens or closes, as scrolling
/// does. The full blur comes back once it rests.
pub(super) fn ease_blurs(window: &mut Window, cx: &mut App) {
    window.coarsen_backdrops(MOTION_HOLD, cx);
}

/// Puts back what a page keeps in a view it shares, once that view shows the page again.
fn kept_after(kept: Kept, cx: &mut gpui::App) {
    let windows = cx.windows();
    let Some(window) = windows.first() else {
        return;
    };
    window
        .update(cx, |_, window, cx| {
            if let Some(root) = window.root::<Root>().flatten() {
                root.update(cx, |root, cx| {
                    kept.restore(&mut root.screens, cx);
                    cx.notify();
                });
            }
        })
        .ok();
}
