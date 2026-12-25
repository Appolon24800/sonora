use router::Destination;
use ui::ActiveTheme as _;

use gpui::accesskit::Role;
use gpui::prelude::*;
use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Bounds, Context, DispatchPhase, Entity, EventEmitter, MouseButton,
    MouseDownEvent, MouseMoveEvent, Pixels, Point, Render, ScrollEvent, SharedString, SpringConfig,
    Stateful, Task, TouchPhase,
};
use gpui::{Div, Window, canvas, div, px, rems, svg};
use i18n::t;
use input::ToggleFullscreen;
use state::{
    AppSettings, Item, Playback, PlayerBarIsland, PlayerBarLayout, Queue, QueuePosition, Slot,
    Sonora, Variant,
};
use ui::{
    Artwork, Button, Flight, Glass as _, Pinnable, Popup, Room, Scrollbar, ScrubberState, Sprung,
    secondary_overlay,
};
use ui::{FLICK, Springs, Trail};

use crate::chrome::Chrome;
use crate::chrome::panels;
use crate::chrome::sessions_button::SessionsButton;
use crate::chrome::timeline::{Released, Timeline};
use crate::chrome::{jam, members};
use crate::shared::ahead::LinkAhead as _;
use crate::shared::menus::ItemMenu;
use crate::shared::now_playing::{TrackLayout, phone_text_height, track_details};
use crate::shared::pins::Pinned as _;
use crate::shared::seek::moved;
use crate::shared::shell_swap::{COVER_FLIGHT, Phase, ShellSwap};
use crate::shared::transport::Transport;
use crate::shared::volume::{RisingVolume, VolumeHost, rising_volume, volume_slider};

const SEEK_MAX: f32 = 560.;
const VOLUME_WIDTH: f32 = 110.;
/// The least a volume slider that gives way to the seek bar shrinks to.
const VOLUME_TIGHT: f32 = 72.;
/// How wide a small icon button draws: `SMALL_INSET` on each side of a 16 px icon. Every button
/// on the classic bar's right side is one, the sessions picker included.
const ICON_BUTTON: f32 = 32.;
/// The icon inside one of those buttons.
const ICON_GLYPH: f32 = 16.;
/// The classic bar's spacing in rems: its `px_5` at either end, its `gap_4` between the three
/// columns, the right side's `gap_2` between its groups, the `gap_1` between the panel buttons
/// and the volume group's `gap_1` between the mute button and the slider.
const BAR_PAD: f32 = 1.25;
const COLUMN_GAP: f32 = 1.;
const SIDE_GAP: f32 = 0.5;
const TOOL_GAP: f32 = 0.25;
const VOLUME_GAP: f32 = 0.25;
/// The gap between the cover and the title in a now playing row, in rems.
pub(crate) const COVER_GAP: f32 = 0.75;
/// The width the classic bar's middle column holds while the volume slider gives way beside
/// it, the least it shrinks to before the volume folds into a button, and the least it takes
/// once the volume has folded, about the transport's own width over a short seek bar.
const SEEK_KEEP: f32 = 300.;
const SEEK_LEAST: f32 = 260.;
const SEEK_FLOOR: f32 = 220.;
/// The room a side of the classic bar keeps for the track's title once the volume has folded,
/// as a share of the cover metric.
const TITLE_ROOM: f32 = 1.4;
/// The transport's `gap_2` between its buttons, and the centred bar's `gap_3` between its cover
/// and its transport, in rems.
const TRANSPORT_GAP: f32 = 0.5;
const WING_GAP: f32 = 0.75;
/// The stacked bar's `gap_2` between its two rows, in rems.
const STACK_GAP: f32 = 0.5;
/// The minimal row's `gap_5` between its transport, its middle and its tools, in rems.
const MINIMAL_GAP: f32 = 1.25;
/// The least the minimal row's middle keeps for the cover and the title beside it, as a share
/// of the cover metric.
const MINIMAL_MIDDLE: f32 = 1.3;
/// How far below what stands over it the middle of the slim seek line stands, and as far again
/// the row's content runs on below it, in pads. The line's hit area reaches no higher, so it
/// never covers the artist link over it.
pub(crate) const LINE_DROP: f32 = 0.5;
/// The space inside the minimal bar above its content and below it, in pads.
const MINIMAL_INSET: f32 = 1.;
/// How far the island keeps from the sheet's sides and the window's foot, in pads.
const ISLAND_CLEAR: f32 = 1.5;
/// The widest the island grows in every layout, so it stays a pill on a wide sheet rather than a
/// bar.
const ISLAND_MAX: f32 = 800.;
/// The width of the line drawn along the top of a see-through bar, which takes no room.
const EDGE: Pixels = px(1.);
/// How tall the seek bar's hit area stands, in pads, as `ui::Scrubber` lays it out. Its line
/// sits in the middle of it.
const SEEK_HIT: f32 = 3.;
/// How long the pointer rests on the slim seek line before the line opens.
const SEEK_DWELL: Duration = Duration::from_millis(40);
/// How long the spring that opens and shuts the seek line takes, with the cover and title fading
/// out and back as it goes, and how far it swells past open before it settles.
const SEEK_SPRING: Duration = Duration::from_millis(420);
const SEEK_BOUNCE: f32 = 0.2;
/// How close to open or shut the seek line's spring has to come to count as landed.
const SEEK_REST: f32 = 1e-3;
/// How far the song has to be from its place for a new touch to leave it to the slide it is on.
const SWIPE_SLOP: Pixels = px(8.);
/// How far towards a side, as a share of the song's room, a drag has to carry the song before
/// letting go changes it.
const SWIPE_REACH: f32 = 0.3;
/// How far a drag has to carry the song before letting go fast counts as a flick. A tap that
/// slipped moves less.
const SWIPE_FLICK_FROM: Pixels = px(8.);
/// How far up a finger has to drag the mini player before it opens the player.
const SWIPE_OPEN: Pixels = px(20.);
/// The same spring moves the outgoing and incoming songs one bar width apart.
const SONG_SLIDE: SpringConfig = Springs::SWAP_IN;
const SONG_REST: f32 = 1e-3;

/// Where a finger dragging over the mini player on a touch layout is headed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    Across,
    /// Up, which opens the player.
    Up,
    /// Anywhere else, which moves nothing.
    Away,
}

/// A finger dragging over the mini player on a touch layout, from the moment it lands.
#[derive(Default)]
struct Swipe {
    x: Pixels,
    y: Pixels,
    /// The way the drag is headed, once it has left the slop.
    way: Option<Way>,
    /// Load the adjacent cover once, when the drag first moves sideways.
    preview: Option<std::sync::Arc<str>>,
    /// Where the finger went, for the speed it lets go at.
    trail: Trail,
    /// Whether the drag has opened the player, which it does once.
    opened: bool,
}

/// How the bar draws its volume control.
#[derive(Clone, Copy)]
pub(crate) enum Volume {
    /// The mute button with a slider this wide beside it.
    Slider(Pixels),
    /// The mute button alone, with a slider that rises over it on hover.
    Rising,
}

/// What a player bar lays out in every layout but the centred one. The narrow fullscreen player
/// hands its own pieces to [`PlayerBar::arrange`], so its controls stand exactly where the bar's
/// do. `now_playing` fills the room left of the controls and `corner` ends the bar.
pub(crate) struct BarParts {
    pub(crate) now_playing: AnyElement,
    pub(crate) transport: AnyElement,
    pub(crate) seek: AnyElement,
    /// The sessions and panel buttons, which only the bar itself draws. The classic layout
    /// counts them either way, so the controls around them stay put without them.
    pub(crate) tools: Option<AnyElement>,
    /// The volume control, drawn the way [`PlayerBar::volume`] says.
    pub(crate) sound: Option<AnyElement>,
    pub(crate) corner: AnyElement,
}

pub(crate) struct PlayerBar {
    playback: Entity<Playback>,
    settings: Entity<AppSettings>,
    track_menu: ItemMenu,
    sessions: Entity<SessionsButton>,
    context_menu: Option<(music::Track, Point<Pixels>)>,
    /// The clocks and the seek bar, which follow the position without redrawing the bar.
    timeline: Entity<Timeline>,
    volume: ScrubberState,
    /// The mute memory and the drag both volume controls share, and the slider that rises
    /// over the button where the bar has no room for one beside it.
    rising: RisingVolume,
    over_volume: Option<f32>,
    /// How far the slim seek line has opened on its spring, 0 shut and 1 open with a
    /// little swing past either end, and whether it is headed for open. It opens once the pointer
    /// has rested on the line and shuts when it leaves.
    seek_open: Sprung,
    opening: bool,
    /// The wait before the line opens, kept so the pointer leaving the line drops it.
    dwell: Option<Task<()>>,
    /// How wide the workspace stands the island this frame, clear space included, while the bar
    /// floats as one.
    span: Option<Pixels>,
    /// Whether the pointer rests on the bar, which holds a floating island where it stands.
    held: bool,
    /// A finger dragging over the mini player on a touch layout, while it is down.
    swipe: Option<Swipe>,
    /// How wide the room the song stands in is, as the mini player last laid it out.
    stage: Rc<Cell<Pixels>>,
    /// Offset of the current song, in logical pixels.
    slide: Sprung,
    /// The outgoing song and its signed distance from the current one.
    leaving: Option<(music::Track, f32)>,
}

/// Says that the pointer came to rest on the bar or left it. The workspace holds a floating
/// island still while the pointer is on it, so its buttons stay under the pointer as a sidebar
/// comes or goes, and lets it move on once the pointer leaves.
pub(crate) struct Held;

impl EventEmitter<Held> for PlayerBar {}

impl VolumeHost for PlayerBar {
    fn volume(&mut self) -> &mut RisingVolume {
        &mut self.rising
    }

    fn playback(&self) -> &Entity<Playback> {
        &self.playback
    }
}

impl PlayerBar {
    pub fn new(playback: Entity<Playback>, queue: Entity<Queue>, cx: &mut Context<Self>) -> Self {
        let library = Sonora::global(cx).library.clone();
        let settings = Sonora::global(cx).settings.clone();
        let devices = Sonora::global(cx).devices.clone();
        cx.observe(&playback, |_, _, cx| cx.notify()).detach();
        cx.observe(&devices, |_, _, cx| cx.notify()).detach();
        cx.observe(&queue, |_, _, cx| cx.notify()).detach();
        cx.observe(&library, |_, _, cx| cx.notify()).detach();
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
        if ui::touch::touch_layout() {
            let chrome = Chrome::entity(cx);
            cx.observe(&chrome, |_, _, cx| cx.notify()).detach();
        }
        cx.observe_global::<ShellSwap>(|_, cx| cx.notify()).detach();
        // The bar's buttons turn into tiles while the customize page shows, and any item it holds
        // shows or lights as stations, sessions, listening along and comments come and go.
        cx.observe(&router::trail(cx), |_, _, cx| cx.notify())
            .detach();
        let sonora = Sonora::global(cx);
        let (stations, session, listening, comments) = (
            sonora.radio_stations.clone(),
            sonora.session.clone(),
            sonora.listening.clone(),
            sonora.comments.clone(),
        );
        cx.observe(&stations, |_, _, cx| cx.notify()).detach();
        cx.observe(&session, |_, _, cx| cx.notify()).detach();
        cx.observe(&listening, |_, _, cx| cx.notify()).detach();
        cx.observe(&comments, |_, _, cx| cx.notify()).detach();

        let me = cx.entity_id();
        let playlist_scrollbar = cx.new(|_| Scrollbar::inset().watching(me));
        let sessions = cx.new(SessionsButton::new);
        let timeline = cx.new(|cx| Timeline::new(playback.clone(), cx));
        // Pointer hover is suspended during a drag, so where the pointer lets go is what says
        // whether it is still on the seek line.
        cx.subscribe(&timeline, |this, timeline, released: &Released, cx| {
            let on_seek = timeline.read(cx).on_seek(released.0, cx);
            this.aim_seek(on_seek, cx);
        })
        .detach();

        Self {
            playback,
            settings,
            track_menu: ItemMenu::new(playlist_scrollbar, cx),
            sessions,
            context_menu: None,
            timeline,
            volume: ScrubberState::new("volume"),
            over_volume: None,
            rising: RisingVolume::new("volume-rise"),
            seek_open: Sprung::at(0.),
            opening: false,
            dwell: None,
            span: None,
            held: false,
            swipe: None,
            stage: Rc::default(),
            slide: Sprung::at(0.),
            leaving: None,
        }
    }

    /// Whether the pointer rests on the bar.
    pub(crate) fn held(&self) -> bool {
        self.held
    }

    /// Follows the pointer onto the bar and off it. Leaving shuts the slim seek line
    /// and drops the seek bar's hover. Only a floating island is held, so a bar along the
    /// window's foot never stirs the workspace.
    fn hovered(&mut self, hovered: bool, window: &Window, cx: &mut Context<Self>) {
        if !hovered {
            self.aim_seek(false, cx);
            self.timeline.update(cx, |timeline, cx| timeline.leave(cx));
        }
        let held = hovered && Self::floating(window, cx);
        if self.held != held {
            self.held = held;
            cx.emit(Held);
        }
    }

    /// Hears how wide the workspace stands the island this frame, clear space included, or that
    /// the bar runs along the window's foot. The classic layout splits the island's row by it.
    pub(crate) fn stand(&mut self, span: Option<Pixels>, cx: &mut Context<Self>) {
        if self.span != span {
            self.span = span;
            cx.notify();
        }
    }

    /// Opens the slim seek line once the pointer has rested on it for `SEEK_DWELL`, and shuts
    /// it as soon as the pointer is off it, unless a drag on it is still going.
    fn aim_seek(&mut self, on_seek: bool, cx: &mut Context<Self>) {
        if on_seek {
            if self.opening || self.dwell.is_some() {
                return;
            }
            self.dwell = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SEEK_DWELL).await;
                this.update(cx, |this, cx| {
                    this.dwell = None;
                    this.opening = true;
                    cx.notify();
                })
                .ok();
            }));
            return;
        }
        self.dwell = None;
        if self.opening && !self.timeline.read(cx).dragging() {
            self.opening = false;
            cx.notify();
        }
    }

    fn open_context_menu(
        &mut self,
        track: music::Track,
        position: Point<Pixels>,
        cx: &mut Context<Self>,
    ) {
        self.track_menu.reset(cx);
        self.context_menu = Some((track, position));
        cx.notify();
    }

    /// Opens the track menu on whatever is playing when the click lands, so a render does not
    /// have to hold a copy of the track for a menu that is rarely asked for.
    fn open_playing_menu(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(track) = self.playback.read(cx).shown_track(cx) else {
            return;
        };
        self.open_context_menu(track, position, cx);
    }

    fn hover(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let pad = cx.theme().metrics.pad;
        self.timeline
            .update(cx, |timeline, cx| timeline.hover(event.position, cx));
        let on_seek = Self::slim(window, cx) && self.timeline.read(cx).over_seek();
        self.aim_seek(on_seek, cx);
        let volume = self.volume.hovered(event.position, pad);

        if moved(self.over_volume, volume) {
            self.over_volume = volume;
            cx.notify();
        }
    }

    /// The volume control, drawn the way `volume` says.
    fn sound(&self, volume: Volume, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        (!ui::touch::phone_layout(window)).then(|| match volume {
            Volume::Slider(width) => volume_slider(
                &self.volume,
                self.over_volume,
                self.rising.held,
                width,
                &self.playback,
                cx,
            )
            .into_any_element(),
            Volume::Rising => {
                rising_volume(&self.rising, &self.playback, false, cx).into_any_element()
            }
        })
    }

    /// The buttons one of the player bar's slots holds, before the volume or after it, or its
    /// tiles while the bars are arranged. The bar draws the Sessions picker and the fullscreen
    /// button itself, since both have state of their own.
    fn items(&self, slot: Slot, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let base = div()
            .id(slot.id())
            .flex()
            .flex_none()
            .items_center()
            .gap(panels::spacing(window));
        if panels::tiled(cx) {
            let tiles = panels::tiles(slot, Variant::Compact, window, cx);
            return panels::frame(slot, base, window, cx)
                .children(tiles)
                .into_any_element();
        }
        let drawn = panels::items(slot, cx)
            .into_iter()
            .map(|item| {
                let element = match item {
                    Item::Sessions => panels::present(item, window, cx)
                        .then(|| self.sessions.clone().into_any_element()),
                    Item::Fullscreen => Some(self.fullscreen_button(slot, cx)),
                    item => panels::control(item, slot, Variant::Compact, window, cx),
                };
                (item, element)
            })
            .collect();
        base.children(panels::lay_out(slot, drawn, cx))
            .into_any_element()
    }

    /// The button that opens the fullscreen player, muted in a slot that mutes it. It takes over
    /// from the player's leave button the moment the player starts closing and paints above its
    /// fade, and it paints nothing while the player opens over it.
    fn fullscreen_button(&self, slot: Slot, cx: &gpui::App) -> AnyElement {
        let muted = cx.theme().muted_foreground;
        let button = Button::new("toggle-fullscreen")
            .ghost()
            .small()
            .icon("icons/maximize.svg")
            .when(slot.muted(), |button| button.tint(muted))
            .tooltip_above("player-fullscreen")
            .on_click(|_, window, cx| window.dispatch_action(Box::new(ToggleFullscreen), cx));
        ShellSwap::global(cx).handoff(button, Phase::Closing)
    }

    fn now_playing(&self, room: bool, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let playback = self.playback.read(cx);
        let recommended = playback
            .shown_queue(cx)
            .recommended(QueuePosition::Current, cx);
        let label = match playback.shown_track(cx) {
            Some(track) => {
                let mut label = format!("{} — {}", track.name, track.artists);
                if let Some(added) = members::picked_by(cx) {
                    label = format!(
                        "{label}, {}",
                        t!("queue-added-by", name = added.name.as_str())
                    );
                }
                if recommended {
                    label = format!("{label}, {}", t!("queue-recommended"));
                }
                SharedString::from(label)
            }
            None => t!("player-nothing-playing"),
        };
        div()
            .id("now-playing")
            .role(Role::Group)
            .aria_label(label)
            .flex()
            .items_center()
            .gap(rems(COVER_GAP))
            .flex_1()
            .min_w_0()
            .child(Self::tuck(
                self.artwork(window, cx),
                Self::cover(window, cx),
                Self::cover_room(cx),
                window,
            ))
            .when(room, |this| this.child(self.details(window, cx)))
    }

    /// The title and artist beside the cover. On a touch layout a tap anywhere on the mini player
    /// opens the player, so there the title is no link to its album.
    fn details(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.playback.read(cx).shown_track(cx);
        let layout = match ui::touch::phone_layout(window) {
            true => TrackLayout::MiniPlayer,
            false => TrackLayout::Leading,
        };
        track_details(shown.as_ref(), &self.playback, layout, Self::menu_at, cx)
    }

    fn menu_at(&mut self, position: Point<Pixels>, _: &mut Window, cx: &mut Context<Self>) {
        self.open_playing_menu(position, cx);
    }

    /// The phone cover opens the player. Other layouts link to the album.
    fn artwork(&self, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme();
        let artwork = Self::cover(window, cx);
        let away = ShellSwap::global(cx).away;
        let shown = self.playback.read(cx).shown_track(cx);
        let track = shown.as_ref();
        let cover = track.and_then(|track| track.cover.clone());
        let album = track.map(|track| match track.album.is_empty() {
            true => t!("song-view-album"),
            false => SharedString::from(track.album.clone()),
        });
        let stamp = members::picked_by(cx).filter(|_| !away).map(|added| {
            let ring = match self.settings.read(cx).player_bar_translucent() {
                true => theme.popover,
                false => theme.secondary,
            };
            jam::stamp("now-playing-adder", &added, artwork, ring, window)
        });
        div()
            .id("now-playing-artwork")
            .relative()
            .when(!Self::touch_controls(window), |this| {
                this.when_some(track.and_then(|track| track.pin()), Pinnable::pin)
                    .when_some(
                        track.and_then(|track| track.album_id.clone()),
                        |this, album| this.link_ahead(Destination::Album(album.text().into())),
                    )
            })
            .when_some(album, |this, album| this.aria_label(album))
            .when(track.is_some(), |this| {
                let menu = cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    this.open_playing_menu(event.position, cx);
                });
                this.on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        window.prevent_default();
                        this.open_playing_menu(event.position, cx);
                    }),
                )
                .child(secondary_overlay(menu))
            })
            .child(
                // The fullscreen player's cover flies to and from this one, which stays undrawn
                // while that one is in the air.
                Flight::new(
                    "now-playing-cover",
                    div()
                        .when(away, |this| this.invisible())
                        .child(Artwork::new(cover).size(artwork)),
                )
                .seen_as(COVER_FLIGHT)
                // The island and mini player move their whole row. A separate
                // flight would make the cover trail behind its title.
                .follows(!Self::touch_controls(window) && !Self::floating(window, cx)),
            )
            .children(stamp)
            .flex_none()
    }
}

impl PlayerBar {
    /// Splits the classic bar's row, `row` wide inside the bar's padding: how wide the seek bar's
    /// column in the middle is, and how the volume draws. The two sides always share what is left
    /// evenly, so the middle stays centred. While the middle has `SEEK_KEEP` the row splits in even thirds. Narrower, the
    /// volume slider gives way first, down to `VOLUME_TIGHT`, then the middle, down to
    /// `SEEK_LEAST`, and only then does the volume fold into a button whose slider rises on
    /// hover. From there the middle gives the track's title `TITLE_ROOM`, down to
    /// `SEEK_FLOOR`.
    fn classic(row: Pixels, window: &Window, cx: &gpui::App) -> (Pixels, Volume) {
        let title = cx.theme().metrics.cover * TITLE_ROOM;
        let rem = window.rem_size();
        let row = row - rem * COLUMN_GAP * 2.;
        let rising = Self::rising_side(window, cx);
        let around = rising + rem * VOLUME_GAP;
        let keep = (row / 3.).max(px(SEEK_KEEP)).min(px(SEEK_MAX));
        let slider = (row - keep) / 2. - around;
        if slider >= px(VOLUME_TIGHT) {
            return (keep, Volume::Slider(slider.min(px(VOLUME_WIDTH))));
        }
        let middle = row - (around + px(VOLUME_TIGHT)) * 2.;
        if middle >= px(SEEK_LEAST) {
            return (middle, Volume::Slider(px(VOLUME_TIGHT)));
        }
        let middle = (row - title * 2.)
            .max(px(SEEK_FLOOR))
            .min(keep)
            .min(row - rising * 2.);
        (middle, Volume::Rising)
    }

    /// The layout the settings pick for the bar.
    fn layout(cx: &App) -> PlayerBarLayout {
        Sonora::global(cx).settings.read(cx).player_bar_layout()
    }

    /// The narrowest window `layout` lays out in one row. Centered and minimal need room for all
    /// their controls in it, and below its room every control stays reachable in the shared
    /// stacked layout.
    fn one_row(layout: PlayerBarLayout) -> Room {
        match layout {
            PlayerBarLayout::Centered | PlayerBarLayout::Minimal => Room::Wide,
            PlayerBarLayout::Classic | PlayerBarLayout::Compact => Room::Roomy,
        }
    }

    /// Whether `layout` stacks into two rows at this width. Only the whole window's width
    /// determines the choice.
    fn stacked(window: &Window, layout: PlayerBarLayout) -> bool {
        !Chrome::window_room(window).fits(Self::one_row(layout))
    }

    /// Whether player controls need phone-sized touch targets.
    pub(crate) fn touch_controls(window: &Window) -> bool {
        ui::touch::touch_layout() && !Chrome::window_room(window).fits(Room::Roomy)
    }

    /// Whether the bar draws the slim seek line, which opens under the pointer with its clocks
    /// over it: in the island whatever its layout, and in the minimal row along the window's
    /// foot.
    fn slim(window: &Window, cx: &App) -> bool {
        let layout = Self::layout(cx);
        Self::floating(window, cx)
            || (layout == PlayerBarLayout::Minimal && !Self::stacked(window, layout))
    }

    /// How tall `layout` stands in one row along the window's foot.
    fn row_height(layout: PlayerBarLayout, cx: &App) -> Pixels {
        let metrics = cx.theme().metrics;
        match layout {
            PlayerBarLayout::Classic | PlayerBarLayout::Centered => metrics.player_bar,
            PlayerBarLayout::Compact => metrics.row + metrics.pad * 2.,
            PlayerBarLayout::Minimal => Self::slim_height(cx),
        }
    }

    /// How tall a row stands that holds a thumbnail or the title and artist lines, whichever is
    /// taller, with the slim seek line under it and no more: the minimal row along the window's
    /// foot, and the island's pill in every layout.
    fn slim_height(cx: &App) -> Pixels {
        let theme = cx.theme();
        let metrics = theme.metrics;
        let lines = (theme.text(ui::Text::Body) + theme.text(ui::Text::Small)) * ui::LEADING;
        metrics.thumb.max(lines) + metrics.pad * (LINE_DROP + MINIMAL_INSET) * 2.
    }

    /// How wide the row of the bar along the window's foot is inside its padding.
    fn strip_row(window: &Window) -> Pixels {
        Chrome::viewport(window).width - Self::strip_pad(window) * 2.
    }

    /// On phones each row accounts for the padding inside its outer buttons.
    fn strip_pad(window: &Window) -> Pixels {
        match Self::touch_controls(window) {
            true => Pixels::ZERO,
            false => window.rem_size() * BAR_PAD,
        }
    }

    /// The clear space the island keeps around its pill, above and below as on the sheet's
    /// sides.
    pub(crate) fn clear(cx: &App) -> Pixels {
        cx.theme().metrics.pad * ISLAND_CLEAR
    }

    /// The narrowest the island's pill draws around `layout`. The minimal row counts every
    /// control, sized the way the classic bar sizes its right side, around a middle that keeps
    /// `MINIMAL_MIDDLE` for the cover and the title. The centred layout takes as much as the
    /// narrowest window it lays out in one row. The classic row takes that too, and never less
    /// than its transport needs between two sides as wide as its right one, which grows with
    /// every panel button.
    fn island_least(layout: PlayerBarLayout, window: &Window, cx: &App) -> Pixels {
        let pill = Self::slim_height(cx);
        let rem = window.rem_size();
        match layout {
            PlayerBarLayout::Minimal => {
                Self::island_pad(pill, cx) * 2.
                    + Self::transport_width(window)
                    + rem * MINIMAL_GAP * 2.
                    + cx.theme().metrics.cover * MINIMAL_MIDDLE
                    + Self::rising_side(window, cx)
            }
            PlayerBarLayout::Centered => Self::one_row(layout).least(),
            PlayerBarLayout::Classic | PlayerBarLayout::Compact => {
                let row = Self::island_lead(pill, cx)
                    + Self::island_pad(pill, cx)
                    + rem * COLUMN_GAP * 2.
                    + Self::transport_width(window)
                    + Self::rising_side(window, cx) * 2.;
                Self::one_row(layout).least().max(row)
            }
        }
    }

    /// How wide the small transport stands: five icon buttons `TRANSPORT_GAP` apart.
    fn transport_width(window: &Window) -> Pixels {
        px(ICON_BUTTON) * 5. + window.rem_size() * TRANSPORT_GAP * 4.
    }

    /// How wide the bar's right side stands with its volume folded into a button: the icon
    /// buttons of the slot before the volume, the mute button `SIDE_GAP` on from them and the
    /// buttons of the end slot `SIDE_GAP` on again, each slot's buttons `TOOL_GAP` apart.
    fn rising_side(window: &Window, cx: &App) -> Pixels {
        let rem = window.rem_size();
        let button = px(ICON_BUTTON);
        let run = |count: usize| {
            let count = count as f32;
            button * count + rem * TOOL_GAP * (count - 1.).max(0.)
        };
        run(Self::tool_count(Slot::Player, window, cx))
            + button
            + run(Self::tool_count(Slot::PlayerEnd, window, cx))
            + rem * SIDE_GAP * 2.
    }

    /// Whether the whole island fits on a sheet `sheet_width` wide. One that does not widens over
    /// the sidebars and stands centred on the window instead.
    pub(crate) fn island_fits(sheet_width: Pixels, window: &Window, cx: &App) -> bool {
        let layout = Self::layout(cx);
        (sheet_width - Self::clear(cx) * 2.).min(px(ISLAND_MAX))
            >= Self::island_least(layout, window, cx)
    }

    /// Where the island's bar stands across the window, as its left edge and its width, clear
    /// space included, for a sheet starting at `sheet_left` and `sheet_width` wide. The pill
    /// takes the sheet's width up to `ISLAND_MAX`, and never less than every control needs nor
    /// more than the window has. `shift` runs from 0, centred on the sheet, to 1,
    /// centred on the window, so the pill can glide between the two as
    /// [`island_fits`](Self::island_fits) turns.
    pub(crate) fn island_span(
        sheet_left: Pixels,
        sheet_width: Pixels,
        shift: f32,
        window: &Window,
        cx: &App,
    ) -> (Pixels, Pixels) {
        let layout = Self::layout(cx);
        let clear = Self::clear(cx);
        let viewport = Chrome::viewport(window).width;
        let room = (viewport - clear * 2.).max(Pixels::ZERO);
        let width = (sheet_width - clear * 2.)
            .min(px(ISLAND_MAX))
            .max(Self::island_least(layout, window, cx))
            .min(room);
        let on_sheet = sheet_left + sheet_width / 2.;
        let centre = on_sheet + (viewport / 2. - on_sheet) * shift;
        (centre - width / 2. - clear, width + clear * 2.)
    }

    /// Whether the bar floats over the page as an island: the settings ask for one at this
    /// width, the layout lays out in one row here and the window has room for its pill. The
    /// workspace then stands it over the page's sheet where [`island_span`](Self::island_span)
    /// puts it, and lets the page run under it to the window's foot whatever the bar's
    /// transparency.
    pub(crate) fn floating(window: &Window, cx: &App) -> bool {
        let settings = Sonora::global(cx).settings.read(cx);
        let layout = settings.player_bar_layout();
        let wanted = match settings.player_bar_island() {
            PlayerBarIsland::Off => false,
            PlayerBarIsland::Wide => Chrome::window_room(window).fits(Room::Grand),
            PlayerBarIsland::Fits => true,
        };
        let room = Chrome::viewport(window).width - Self::clear(cx) * 2.;
        !ui::touch::phone_layout(window)
            && wanted
            && !Self::stacked(window, layout)
            && room >= Self::island_least(layout, window, cx)
    }

    /// How far below its place in a full-height bar the fullscreen button sits, which is where
    /// a stacked or compact bar puts it. The fullscreen player drops its own corner by as
    /// much, so the button stays under the pointer when the player opens and closes.
    pub(crate) fn fullscreen_drop(window: &Window, cx: &gpui::App) -> Pixels {
        let theme = *cx.theme();
        let layout = Self::layout(cx);
        let spare = theme.metrics.player_bar - Self::own_height(window, cx);
        let drop = match Self::stacked(window, layout) {
            // The button's row is centred under the cover's row and the gap between the two.
            true => spare + theme.metrics.row + window.rem_size() * STACK_GAP,
            false => spare,
        };
        ui::snapped((drop / 2.).max(Pixels::ZERO), window)
    }

    /// The padding inside the island's round ends, which centres a control's height on the curve
    /// so the first and last buttons sit as far from the edge as from the top and bottom.
    fn island_pad(pill: Pixels, cx: &App) -> Pixels {
        (pill - cx.theme().metrics.control) / 2.
    }

    /// The padding before a cover that starts the island's pill: as far in as the icon of the
    /// button that ends the pill, so the two ends mirror each other. On a round end that also
    /// leaves the cover's corner nearly as much room along the curve as above and below it.
    fn island_lead(pill: Pixels, cx: &App) -> Pixels {
        Self::island_pad(pill, cx) + px(ICON_BUTTON - ICON_GLYPH) / 2.
    }

    /// The height the workspace gives the bar from the window's foot, shared by the overlay's
    /// bottom scroll clearance: the island's pill with the clear space around it while the bar
    /// floats, and otherwise the bar's own height over the room its ground runs on along the
    /// foot.
    pub(crate) fn height(window: &Window, cx: &gpui::App) -> Pixels {
        let own = match Self::touch_controls(window) {
            true => return Self::mini_height(window, cx),
            false => match Self::floating(window, cx) {
                true => ui::snapped(Self::slim_height(cx) + Self::clear(cx) * 2., window),
                false => Self::strip_height(window, cx),
            },
        };
        match Self::floating(window, cx) {
            true => own,
            false => own + Chrome::foot(window),
        }
    }

    /// The mini player's height on a phone, down to the window's edge. The room the foot keeps for
    /// the gesture bar stands in for the padding under the controls rather than adding to it.
    fn mini_height(window: &Window, cx: &App) -> Pixels {
        let metrics = cx.theme().metrics;
        let controls = metrics
            .row
            .max(metrics.touch_target)
            .max(phone_text_height(TrackLayout::MiniPlayer, cx));
        let controls = match Self::layout(cx) {
            PlayerBarLayout::Centered => controls + metrics.touch_target,
            _ => controls,
        };
        let (above, below) = Self::mini_pads(window, cx);
        ui::snapped(above + controls + below, window)
    }

    /// The mini player's padding over and under its controls.
    fn mini_pads(window: &Window, cx: &App) -> (Pixels, Pixels) {
        let pad = match Self::layout(cx) {
            PlayerBarLayout::Classic | PlayerBarLayout::Centered => cx.theme().metrics.pad,
            PlayerBarLayout::Compact | PlayerBarLayout::Minimal => cx.theme().metrics.pad / 2.,
        };
        (pad, pad.max(Chrome::foot(window)))
    }

    /// The bar's height without the room its ground takes along the window's foot. Its controls
    /// sit from its top edge, so whatever lines up with them measures this one.
    fn own_height(window: &Window, cx: &gpui::App) -> Pixels {
        Self::height(window, cx) - Chrome::foot(window)
    }

    /// How far above the window's foot the bar's own surface reaches, which toasts slide out
    /// from under: the top of the island's pill while it floats, centred in the clear space
    /// around it, and the top of the bar along the foot otherwise.
    pub(crate) fn top(window: &Window, cx: &gpui::App) -> Pixels {
        match Self::floating(window, cx) {
            true => {
                let pill = ui::snapped(Self::slim_height(cx), window);
                (Self::height(window, cx) + pill) / 2.
            }
            false => Self::height(window, cx),
        }
    }

    /// The height of a bar along the window's foot in the layout it has at this width, which the
    /// narrow fullscreen player gives its own bar whether or not the workspace's floats.
    pub(crate) fn strip_height(window: &Window, cx: &gpui::App) -> Pixels {
        let metrics = cx.theme().metrics;
        let layout = Self::layout(cx);
        let height = match (Self::touch_controls(window), Self::stacked(window, layout)) {
            (true, _) => {
                // Track, seek bar and transport, with room above and below.
                Self::cover_side(window, cx)
                    .max(phone_text_height(TrackLayout::PhoneFullscreen, cx))
                    + metrics.pad * (SEEK_HIT + 2.)
                    + metrics.touch_target
            }
            (false, true) => metrics.player_bar + metrics.pad * 3.,
            (false, false) => Self::row_height(layout, cx),
        };
        ui::snapped(height, window)
    }

    /// How many icon buttons one of the bar's slots stands: its items that have something to
    /// show, or room for its tiles while the bars are arranged, two at least before the volume
    /// and one after it, so an empty slot still takes a drop.
    fn tool_count(slot: Slot, window: &Window, cx: &App) -> usize {
        match panels::tiled(cx) {
            true => panels::shown(slot, cx).max(match slot {
                Slot::PlayerEnd => 1,
                _ => 2,
            }),
            false => panels::items(slot, cx)
                .into_iter()
                .filter(|item| panels::present(*item, window, cx))
                .count(),
        }
    }

    /// Whether the bar shows its Sessions picker.
    fn picker_shown(cx: &App) -> bool {
        Sonora::global(cx).settings.read(cx).sessions_button()
            && (Sonora::global(cx).devices.read(cx).available()
                || Sonora::global(cx).listening.read(cx).available(cx))
    }

    /// The tools for a view below `Room::Wide` that copies the bar's layout: `sessions` where the
    /// bar shows its picker. The bar has no panel buttons there, and its tools take their place
    /// in the row even when they draw nothing, so the copy's do too and its seek bar ends where
    /// the bar's does.
    pub(crate) fn tools_like(sessions: Entity<SessionsButton>, cx: &App) -> Div {
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .when(Self::picker_shown(cx), |this| this.child(sessions))
    }

    /// The end slot as the fullscreen player draws it in the bar's corner: `leave` where the
    /// fullscreen button stands, or last when the slot leaves it out, with every other item that
    /// still does something over the fullscreen player beside it. A touch layout draws no `leave`,
    /// since Back closes the player there, and so does a pull down on the cover.
    pub(crate) fn corner_like(leave: AnyElement, window: &Window, cx: &App) -> Div {
        let mut leave = (!ui::touch::touch_layout()).then_some(leave);
        let mut row: Vec<AnyElement> = panels::items(Slot::PlayerEnd, cx)
            .into_iter()
            .filter_map(|item| match item {
                Item::Fullscreen => leave.take(),
                item if panels::follows_fullscreen(item) => {
                    panels::control(item, Slot::PlayerEnd, Variant::Compact, window, cx)
                }
                _ => None,
            })
            .collect();
        row.extend(leave);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(panels::spacing(window))
            .children(row)
    }

    /// How a bar along the window's foot draws its volume control at this width, in whatever
    /// layout it has. The narrow fullscreen player draws its own the same way.
    pub(crate) fn volume(window: &Window, cx: &App) -> Volume {
        Self::volume_in(Self::strip_row(window), window, cx)
    }

    /// How the bar draws its volume control with `row` across inside its padding.
    fn volume_in(row: Pixels, window: &Window, cx: &App) -> Volume {
        let layout = Self::layout(cx);
        match (Self::stacked(window, layout), layout) {
            // A narrow bar keeps its seek bar long and folds the volume into the mute button.
            (true, _) => Volume::Rising,
            (false, PlayerBarLayout::Classic) => Self::classic(row, window, cx).1,
            // The minimal row keeps to its low height, so its volume is a button with a slider
            // that rises.
            (false, PlayerBarLayout::Minimal) => Volume::Rising,
            (false, _) => Volume::Slider(px(VOLUME_WIDTH)),
        }
    }

    /// How big the playing cover draws in a bar along the window's foot at this width: a
    /// thumbnail in an unstacked compact or minimal bar, which leave no height for more, and a
    /// row's height everywhere else.
    pub(crate) fn cover_side(window: &Window, cx: &App) -> Pixels {
        let theme = cx.theme();
        let layout = Self::layout(cx);
        let small = matches!(layout, PlayerBarLayout::Compact | PlayerBarLayout::Minimal);
        let side = match (
            Self::touch_controls(window),
            small && !Self::stacked(window, layout),
        ) {
            (true, _) if small => theme.metrics.thumb.min(theme.metrics.touch_target),
            (true, _) => theme.metrics.row.max(theme.metrics.touch_target),
            (false, true) => theme.metrics.thumb,
            (false, false) => theme.metrics.row,
        };
        ui::snapped(side, window)
    }

    /// How big the bar's own playing cover draws: a thumbnail in the island, whose pill leaves
    /// no height for more in any layout, and what [`cover_side`](Self::cover_side) says along
    /// the window's foot.
    fn cover(window: &Window, cx: &App) -> Pixels {
        match Self::floating(window, cx) {
            true => ui::snapped(cx.theme().metrics.thumb, window),
            false => Self::cover_side(window, cx),
        }
    }

    /// How far above the bar's middle a stacked bar's cover and title row sits, half of the seek
    /// row and the gap over it. The narrow fullscreen player lowers that row by as much while
    /// its controls sleep, so it rests centred in the bar. An unstacked bar is already centred.
    pub(crate) fn title_lift(window: &Window, cx: &App) -> Pixels {
        let layout = Self::layout(cx);
        match Self::stacked(window, layout) {
            true => {
                let metrics = cx.theme().metrics;
                let bottom = match Self::touch_controls(window) {
                    true => metrics.control_small.max(metrics.touch_target),
                    false => metrics.control_small,
                };
                let lift = (window.rem_size() * STACK_GAP + bottom) / 2.;
                ui::snapped(lift, window)
            }
            false => Pixels::ZERO,
        }
    }

    /// Whether the title and artist show beside the cover, which needs a window from
    /// `Room::Snug` up.
    pub(crate) fn shows_track(window: &Window) -> bool {
        Chrome::window_room(window).fits(Room::Snug)
    }

    /// Gives `base` the bar's ground: the frosted surface or the secondary colour the settings
    /// pick, the border along its top and the window's bottom corners. The narrow fullscreen
    /// player stands its own bar on the same ground, so the two draw alike to the pixel. A
    /// floating island is a raised pill instead, edged all round, shadowed and clear of the
    /// window's corners. Under square corners it keeps square corners too.
    pub(crate) fn surface(base: Stateful<Div>, window: &Window, cx: &App) -> Stateful<Div> {
        let theme = *cx.theme();
        let transparent = Sonora::global(cx)
            .settings
            .read(cx)
            .player_bar_translucent();
        let island = Self::floating(window, cx);
        // A phone's display cuts its own corners, and a bar rounded along with them would let the
        // page show between the two.
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        let radius = crate::chrome::window_radius(Sonora::global(cx).settings.read(cx), cx, window);
        #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
        let radius: Option<Pixels> = {
            let _ = window;
            None
        };
        base.when_some(radius.filter(|_| !island), |this, radius| {
            this.rounded_b(radius)
        })
        .when_else(
            transparent,
            |this| this.bar_surface(cx).text_color(theme.popover_foreground),
            |this| match island {
                true => this.bg(theme.popover).text_color(theme.popover_foreground),
                false if ui::touch::phone_layout(window) => this.bg(theme.background),
                false => this.bg(theme.sidebar),
            },
        )
        // Glass over the page needs an edge, while an opaque bar is chrome that the sheet's own
        // edge already parts from the page. The line is a child drawn before the bar's content
        // rather than a border, since gpui paints a border over children and it would cut through
        // the volume bubble that rises past the top of a compact bar. It takes no room, so the
        // bar's content sits where it does on an opaque bar.
        .when(
            transparent && !island && !ui::touch::phone_layout(window),
            |this| {
                this.child(
                    div()
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .h(EDGE)
                        .bg(theme.border),
                )
            },
        )
        .when(island, |this| {
            this.when_else(
                theme.radius == px(0.),
                |this| this.rounded_none(),
                |this| this.rounded_full(),
            )
            .border_1()
            .border_color(theme.border)
            .shadow_md()
        })
    }

    /// How much room the cover takes beside the title right now, which [`ShellSwap`] sets.
    pub(crate) fn cover_room(cx: &App) -> f32 {
        ShellSwap::global(cx).room.clamp(0., 1.)
    }

    /// Tucks the cover, `side` across, that starts a now playing row away by `room`. It keeps
    /// its size and spot and fades, while what follows it slides over its place, so a cover a
    /// flight targets never changes its bounds. With no room left it answers no pointer either.
    pub(crate) fn tuck(
        cover: Stateful<Div>,
        side: Pixels,
        room: f32,
        window: &Window,
    ) -> Stateful<Div> {
        if room >= 1. {
            return cover;
        }
        let taken = side + window.rem_size() * COVER_GAP;
        cover
            .mr(Pixels::ZERO - taken * (1. - room))
            .opacity(room)
            .when(room <= 0., |this| this.invisible())
    }

    /// Gives `base` the height and padding of a bar along the window's foot in the layout it has
    /// at this width. Its ground runs on under its controls over the room the foot keeps, and on
    /// under a cutout at a side, with the controls clear of both.
    fn frame(base: Stateful<Div>, window: &Window, cx: &App) -> Stateful<Div> {
        let layout = Self::layout(cx);
        let sides = window.insets().effective();
        let foot = Chrome::foot(window);
        let row_pad = match (Self::touch_controls(window), Self::stacked(window, layout)) {
            (true, _) => cx.theme().metrics.pad,
            (false, true) => window.rem_size() / 2.,
            (false, false) => Pixels::ZERO,
        };
        let pad = Self::strip_pad(window);
        base.flex()
            .w_full()
            .h(Self::strip_height(window, cx) + foot)
            .flex_none()
            .pt(row_pad)
            .pb(row_pad + foot)
            .pl(pad + sides.left)
            .pr(pad + sides.right)
    }

    /// Lays `parts` out in `base` as a bar along the window's foot is laid out at this width,
    /// for every layout but an unstacked centred or minimal one, which the bar draws itself.
    /// `base` is sized and padded here.
    pub(crate) fn arrange(
        base: Stateful<Div>,
        parts: BarParts,
        window: &Window,
        cx: &App,
    ) -> Stateful<Div> {
        let base = Self::frame(base, window, cx);
        if Self::touch_controls(window) {
            // Five touch targets beside the cover leave almost no room for the title.
            // Match the cover and clocks to the icons inside the outer buttons.
            let inset = (cx.theme().metrics.touch_target - px(ICON_GLYPH)) / 2.;
            // The track fills the room the bar keeps for its longest title, so the seek bar and
            // the transport under it stay put from one song to the next.
            return base
                .flex_col()
                .child(
                    div()
                        .flex()
                        .flex_1()
                        .items_center()
                        .pl(inset)
                        .child(parts.now_playing)
                        .children(parts.tools)
                        .child(parts.corner),
                )
                .child(div().px(inset).child(parts.seek))
                .child(parts.transport);
        }
        Self::lay_out(base, parts, Self::strip_row(window), None, window, cx)
    }

    /// Lays `parts` out in `base`, already sized and padded with `row` across inside, the way
    /// the layout lays them out at this width. `slim` is how far the island's slim seek line has
    /// opened, which the classic middle sets under its transport, and `None` along the window's
    /// foot.
    fn lay_out(
        base: Stateful<Div>,
        parts: BarParts,
        row: Pixels,
        slim: Option<f32>,
        window: &Window,
        cx: &App,
    ) -> Stateful<Div> {
        let theme = *cx.theme();
        let layout = Self::layout(cx);
        let BarParts {
            now_playing,
            transport,
            seek,
            tools,
            sound,
            corner,
        } = parts;
        let now_playing = div().flex().flex_1().min_w_0().child(now_playing);
        match (Self::stacked(window, layout), layout) {
            (true, _) => base
                .flex_col()
                .justify_center()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(now_playing)
                        .child(transport),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .w_full()
                        .child(div().flex_1().min_w_0().child(seek))
                        .children(tools)
                        .children(sound)
                        .child(corner),
                ),
            (false, PlayerBarLayout::Compact) => base
                .items_center()
                .gap_3()
                .child(now_playing.max_w(theme.metrics.cover * 1.6))
                .child(transport)
                // The compact row never floats, since the settings lay it out as classic while
                // the bar may, so its seek bar is always the full one.
                .child(div().flex_1().min_w_0().child(seek))
                .children(tools)
                .children(sound)
                .child(corner),
            // The two sides share what the middle leaves them evenly, so the transport and the
            // seek bar stay centred. `classic` works out how wide the middle is.
            _ => {
                let (middle, _) = Self::classic(row, window, cx);
                let column = div().flex().flex_col().items_center().flex_none().w(middle);
                let column = match slim {
                    // In the island the transport stands in the middle of the room over the
                    // slim line rather than right on it, clear of the line and the pill's top
                    // alike.
                    Some(_) => column
                        .h_full()
                        .pb(theme.metrics.pad * MINIMAL_INSET)
                        .child(under_line(
                            div().flex().flex_1().items_center().child(transport),
                            slim,
                        ))
                        .child(Self::slim_line(seek, cx)),
                    None => column.gap_1().child(transport).child(seek),
                };
                base.items_center()
                    .gap_4()
                    .child(now_playing)
                    .child(column)
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .justify_end()
                            .gap_2()
                            .children(tools)
                            .children(sound)
                            .child(corner),
                    )
            }
        }
    }

    /// Sets the slim seek line under what stands over it. The seek bar's hit area reaches only
    /// `LINE_DROP` above the line's middle but further below it, where it overlaps the bar's
    /// inset, so in the flow it takes `LINE_DROP` on either side of the line's middle.
    fn slim_line(seek: impl IntoElement, cx: &App) -> Div {
        let overlap = cx.theme().metrics.pad * (SEEK_HIT / 2. - LINE_DROP);
        div().flex_none().w_full().mb(-overlap).child(seek)
    }
}

impl PlayerBar {
    /// Follows a finger dragging over the mini player on a touch layout. Sideways it carries the
    /// song towards the next one or the previous one, and up it opens the player. The drag
    /// chooses once it has left the slop, so it never turns from one into the other.
    fn swipe(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let delta = event.delta.pixel_delta(px(1.), Default::default());
        let now = Instant::now();
        // A swipe only exists from the moment the finger lands to the moment it lifts. What the
        // page's momentum sends after that belongs to no swipe.
        let mut swipe = match event.touch_phase {
            // Every new touch starts a swipe of its own.
            TouchPhase::Started => {
                if self.leaving.is_some() && self.slide.position().abs() > f32::from(SWIPE_SLOP) {
                    return;
                }
                self.leaving = None;
                Swipe::default()
            }
            TouchPhase::Moved | TouchPhase::Ended => match self.swipe.take() {
                Some(swipe) => swipe,
                None => return,
            },
            TouchPhase::Cancelled => {
                if self.swipe.take().is_some() {
                    cx.notify();
                }
                return;
            }
        };
        match event.touch_phase {
            TouchPhase::Started | TouchPhase::Moved => {
                swipe.x += delta.x;
                swipe.y += delta.y;
                if swipe.way.is_none() && (swipe.x != Pixels::ZERO || swipe.y != Pixels::ZERO) {
                    swipe.way = Some(
                        match (swipe.x.abs() > swipe.y.abs(), swipe.y < Pixels::ZERO) {
                            (true, _) => {
                                swipe.preview = self.adjacent_cover(swipe.x, cx);
                                Way::Across
                            }
                            (false, true) => Way::Up,
                            (false, false) => Way::Away,
                        },
                    );
                }
                match swipe.way {
                    Some(Way::Across) => {
                        // The song follows the finger, giving less ground the further it goes.
                        let x = swipe.x / px(1.);
                        let stage = self.stage.get() / px(1.);
                        let eased = x * stage / (stage + x.abs()).max(1.);
                        self.slide.jump(eased);
                        swipe.trail.push(now, x);
                    }
                    Some(Way::Up) if !swipe.opened && swipe.y < -SWIPE_OPEN => {
                        swipe.opened = true;
                        window.dispatch_action(Box::new(ToggleFullscreen), cx);
                    }
                    _ => {}
                }
            }
            TouchPhase::Ended => {
                if swipe.way != Some(Way::Across) {
                    return;
                }
                let x = self.slide.position();
                let speed = swipe.trail.speed(now);
                // A flick is fast at the let-go and on its way.
                let flick = swipe.x.abs() > SWIPE_FLICK_FROM
                    && speed.abs() >= FLICK
                    && (speed > 0.) == (swipe.x > Pixels::ZERO);
                let stage = self.stage.get() / px(1.);
                if stage > 0. && (flick || x.abs() >= stage * SWIPE_REACH) {
                    self.skip(stage.copysign(x), speed, cx);
                }
                // The swipe is over, so it is not put back.
                cx.notify();
                return;
            }
            // The system took the touch, which changes nothing.
            TouchPhase::Cancelled => return,
        }
        self.swipe = Some(swipe);
        cx.notify();
    }

    /// Guess which cover to load during the drag. Playback decides which song
    /// actually plays at release, including a restart or a queue wrap.
    fn adjacent_cover(&self, x: Pixels, cx: &App) -> Option<std::sync::Arc<str>> {
        let queue = self.playback.read(cx).shown_queue(cx);
        let position = match x < Pixels::ZERO {
            true => QueuePosition::Upcoming(0),
            false => QueuePosition::Past(queue.sections.past.checked_sub(1)?),
        };
        queue.track(position, cx)?.cover
    }

    /// Change playback at release, then place the incoming song just beyond
    /// the trailing edge. Both rows stay on the same spring until it lands.
    fn skip(&mut self, distance: f32, speed: f32, cx: &mut Context<Self>) {
        if Sonora::global(cx).listening.read(cx).held_from_moving_on() {
            return;
        }
        let Some(from) = self.playback.read(cx).shown_track(cx) else {
            return;
        };
        self.playback
            .update(cx, |playback, cx| match distance > 0. {
                true => playback.previous(cx),
                false => playback.next(cx),
            });
        // Spring back when Previous restarts the song or Next reaches the end of the queue.
        let shown = self.playback.read(cx).shown_track(cx);
        if shown.as_ref().is_none_or(|track| *track == from) {
            return;
        }
        self.leaving = Some((from, distance));
        self.slide.shift(-distance);
        self.slide.fling(speed, 0., SONG_SLIDE);
    }

    /// The song's cover and title as the mini player shows them, for the song a swipe sent on
    /// its way. It takes no part in the cover's flight to the player.
    fn departed(
        &self,
        track: &music::Track,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .flex()
            .items_center()
            .gap(rems(COVER_GAP))
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .flex_none()
                    .child(Artwork::new(track.cover.clone()).size(Self::cover(window, cx))),
            )
            .child(track_details(
                Some(track),
                &self.playback,
                TrackLayout::MiniPlayer,
                Self::menu_at,
                cx,
            ))
    }

    /// The round mark that says which way the song is going. It comes up with the pull, from
    /// nothing to whole at the reach that changes the song.
    fn hint(offset: Pixels, pull: f32, cx: &App) -> impl IntoElement {
        let theme = *cx.theme();
        let size = theme.metrics.control;
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .w(offset.abs())
            .overflow_hidden()
            .map(|this| match offset > Pixels::ZERO {
                true => this.left_0(),
                false => this.right_0(),
            })
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.popover)
                    .shadow_md()
                    .opacity(pull)
                    .size(size * (0.7 + 0.3 * pull))
                    .child(
                        svg()
                            .path(icons::path(match offset > Pixels::ZERO {
                                true => "icons/skip-back.svg",
                                false => "icons/skip-forward.svg",
                            }))
                            .size(theme.metrics.control_small)
                            .text_color(theme.foreground),
                    ),
            )
    }
}

impl Render for PlayerBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.theme();
        let layout = self.settings.read(cx).player_bar_layout();
        let stacked = Self::stacked(window, layout);
        let touch = Self::touch_controls(window);
        let floating = Self::floating(window, cx);
        // A pill that is gone leaves no pointer resting on it.
        if !floating {
            self.held = false;
        }
        let base = Self::surface(
            div()
                .id("player-bar")
                .role(Role::Toolbar)
                .aria_label(t!("settings-page-player-bar")),
            window,
            cx,
        )
        .occlude();

        let context_menu = self.context_menu.clone().map(|(track, position)| {
            Popup::new(position, self.track_menu.for_track(&track, cx)).on_close(cx.listener(
                |this, _, _, cx| {
                    this.context_menu = None;
                    cx.notify();
                },
            ))
        });

        if touch {
            // The ground runs on over the foot's room and under a cutout at a side, with the
            // controls clear of both.
            let sides = window.insets().effective();
            let (above, below) = Self::mini_pads(window, cx);
            let stage = self.stage.clone();
            let me = cx.entity().downgrade();
            if let Some(cover) = self.swipe.as_mut().and_then(|swipe| swipe.preview.take()) {
                let artwork = Artwork::new(Some(cover)).size(Self::cover(window, cx));
                ui::prefetch(artwork.into_any_element(), window, cx);
            }
            let carried = self
                .swipe
                .as_ref()
                .is_some_and(|swipe| swipe.way == Some(Way::Across));
            let x = match carried {
                true => self.slide.position(),
                false => self.slide.follow(0., SONG_SLIDE, SONG_REST, window, cx),
            };
            if x == 0. {
                self.leaving = None;
            }
            let leaving = self
                .leaving
                .as_ref()
                .map(|(track, distance)| (track, x + distance));
            let pull = match carried && stage.get() > Pixels::ZERO {
                true => (px(x.abs()) / stage.get() / SWIPE_REACH).min(1.),
                false => 0.,
            };
            let base = base
                .relative()
                .flex()
                .flex_none()
                .w_full()
                .h(Self::height(window, cx))
                .pt(above)
                .pb(below)
                .pl(theme.metrics.pad * 2. + sides.left)
                .pr(theme.metrics.pad * 2. + sides.right)
                .items_center()
                .gap_2()
                // A finger's drag over the bar, caught at the window before anything on the page
                // can scroll with it. The bar's own box is what it is caught over, since what
                // stands on the bar moves under the finger.
                .child(
                    canvas(
                        move |bounds, _, _| bounds,
                        move |bounds: Bounds<Pixels>, _, window, _| {
                            window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                                if phase != DispatchPhase::Capture
                                    || !bounds.contains(&event.position)
                                {
                                    return;
                                }
                                me.update(cx, |bar, cx| bar.swipe(event, window, cx)).ok();
                                cx.stop_propagation();
                            });
                        },
                    )
                    .absolute()
                    .size_full(),
                );
            let song =
                    // The room the song stands in, which whatever leaves or arrives stays inside.
                    // A tap on the song opens the player, so for a screen reader the room is the
                    // button that does that.
                    div()
                        .id("mini-player-open")
                        .role(Role::Button)
                        .aria_label(t!("player-fullscreen"))
                        .cursor_pointer()
                        .on_click(|_, window, cx| {
                            window.dispatch_action(Box::new(ToggleFullscreen), cx)
                        })
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .overflow_hidden()
                        .child(
                            canvas(
                                move |bounds, _, _| stage.set(bounds.size.width),
                                |_, _, _, _| {},
                            )
                            .absolute()
                            .size_full(),
                        )
                        .when_some(leaving, |this, (track, x)| {
                            this.child(
                                // Moved by layout rather than in a layer, which would cost
                                // a pass to encode and one to submit every frame.
                                div()
                                    .id("mini-player-outgoing")
                                    .absolute()
                                    .top_0()
                                    .bottom_0()
                                    .left(px(x))
                                    .right(px(-x))
                                    .flex()
                                    .items_center()
                                    .child(self.departed(track, window, cx))
                                    // The old heart must not toggle the incoming song.
                                    .child(div().absolute().inset_0().block_mouse_except_scroll()),
                            )
                        })
                        .child(
                            div()
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .map(|this| match x == 0. {
                                    true => this.inset_0(),
                                    false => this.left(px(x)).right(px(-x)),
                                })
                                .flex()
                                .items_center()
                                .child(self.now_playing(true, window, cx)),
                        )
                        .when(pull > 0., |this| this.child(Self::hint(px(x), pull, cx)));
            let controls = Transport::new(&self.playback);
            let bar = match layout {
                PlayerBarLayout::Classic => base.child(song).child(controls.compact(false)),
                PlayerBarLayout::Centered => {
                    base.flex_col().gap_0().child(song.w_full()).child(controls)
                }
                PlayerBarLayout::Compact => base.gap_1().child(song).child(controls.compact(true)),
                PlayerBarLayout::Minimal => base.child(controls.compact(false)).child(song),
            };
            return bar.when_some(context_menu, |this, menu| this.child(menu));
        }

        // Equal wings keep the title centered. Along the window's foot they reserve the volume
        // slider's width, and in the island, whose volume folds into a button, they hold the
        // cover and the transport.
        let centered_wing = match floating {
            true => {
                let left = Self::cover(window, cx)
                    + window.rem_size() * WING_GAP
                    + Self::transport_width(window);
                left.max(Self::rising_side(window, cx))
            }
            false => theme.metrics.control * 4. + px(VOLUME_WIDTH) + theme.metrics.pad * 3.,
        };
        // The island keeps to the minimal row's width in every layout, so its volume is a button
        // with a slider that rises, as the minimal row's is.
        let island_volume = floating.then_some(Volume::Rising);
        panels::animate(window, cx);
        let buttons = self.items(Slot::Player, window, cx);

        // Only the slim seek line opens. A bar that draws the full seek bar starts it shut the
        // next time.
        let opened = match Self::slim(window, cx) {
            true => {
                let spring = ui::spring(ui::paced(SEEK_SPRING).as_secs_f32(), SEEK_BOUNCE);
                let target = f32::from(u8::from(self.opening));
                Some(self.seek_open.follow(target, spring, SEEK_REST, window, cx))
            }
            false => {
                self.opening = false;
                self.dwell = None;
                self.seek_open.jump(0.);
                None
            }
        };
        // The compact row is too low for the seek bar's bubble to stand its usual height over it.
        let low = layout == PlayerBarLayout::Compact && !stacked;
        self.timeline
            .update(cx, |timeline, cx| timeline.spread(opened, low, cx));
        let seek = self.timeline.clone();

        let base = base
            .on_mouse_move(cx.listener(Self::hover))
            .on_hover(cx.listener(|this, hovered: &bool, window, cx| {
                this.hovered(*hovered, window, cx);
            }));

        // The island's pill takes its layout's own height and keeps the controls clear of its
        // round ends, with as much row inside as the workspace gives it. A bar runs along the
        // window's foot.
        let clear = Self::clear(cx);
        let (base, row) = match floating {
            true => {
                let pill = ui::snapped(Self::slim_height(cx), window);
                let pad = ui::snapped(Self::island_pad(pill, cx), window);
                // Every layout but the minimal row starts the pill with the cover.
                let lead = match layout == PlayerBarLayout::Minimal {
                    true => pad,
                    false => ui::snapped(Self::island_lead(pill, cx), window),
                };
                let span = self.span.unwrap_or_else(|| Chrome::viewport(window).width);
                let base = base.flex().w_full().h(pill).flex_none().pl(lead).pr(pad);
                (base, span - clear * 2. - pad - lead)
            }
            false => (Self::frame(base, window, cx), Self::strip_row(window)),
        };

        let content = match (stacked, layout) {
            (false, PlayerBarLayout::Centered) => base
                .items_center()
                // The island's pill is only as tall as the slim line lets it be, with no room
                // for a bar's padding.
                .when(!floating, |this| this.py(theme.metrics.pad))
                .gap_3()
                .child(
                    div()
                        .flex_1()
                        .min_w(centered_wing)
                        .h_full()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(self.artwork(window, cx))
                        .child(Transport::new(&self.playback)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .max_w(px(SEEK_MAX))
                        .h_full()
                        .flex()
                        .flex_col()
                        // In the island the slim line keeps the inset under it that it has in
                        // the other layouts, and the title and artist stand on it.
                        .map(|this| match floating {
                            true => this.justify_end().pb(theme.metrics.pad * MINIMAL_INSET),
                            false => this.justify_center(),
                        })
                        .child({
                            let shown = self.playback.read(cx).shown_track(cx);
                            let details = track_details(
                                shown.as_ref(),
                                &self.playback,
                                TrackLayout::Centered,
                                Self::menu_at,
                                cx,
                            )
                            .w_full();
                            // Over the island's slim line the two lines stand flush and fade
                            // as it opens, its clocks taking their place.
                            match floating {
                                true => under_line(details.gap_0(), opened),
                                false => details,
                            }
                        })
                        .child(match floating {
                            true => Self::slim_line(seek, cx),
                            false => div().flex_none().w_full().child(seek),
                        }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(centered_wing)
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_end()
                        .gap_2()
                        .child(buttons)
                        .children(self.sound(
                            island_volume.unwrap_or(Volume::Slider(px(VOLUME_WIDTH))),
                            window,
                            cx,
                        ))
                        .child(self.items(Slot::PlayerEnd, window, cx)),
                ),
            (false, PlayerBarLayout::Minimal) => {
                let shown = self.playback.read(cx).shown_track(cx);
                base.items_center()
                    .gap(rems(MINIMAL_GAP))
                    .child(div().flex_none().child(Transport::new(&self.playback)))
                    .child(
                        // The seek bar runs under the cover and the title both. Opening
                        // it fades them out and puts its clocks in their place.
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .justify_end()
                            .pb(theme.metrics.pad * MINIMAL_INSET)
                            .child(
                                under_line(
                                    div().flex().items_center().gap(rems(COVER_GAP)),
                                    opened,
                                )
                                .child(self.artwork(window, cx))
                                .child(
                                    track_details(
                                        shown.as_ref(),
                                        &self.playback,
                                        TrackLayout::Leading,
                                        Self::menu_at,
                                        cx,
                                    )
                                    // The two lines stand flush, so they read as one block
                                    // beside the row's small cover.
                                    .gap_0()
                                    .flex_1()
                                    .min_w_0(),
                                ),
                            )
                            .child(Self::slim_line(seek, cx)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .items_center()
                            .gap_2()
                            .child(buttons)
                            .children(self.sound(Volume::Rising, window, cx))
                            .child(self.items(Slot::PlayerEnd, window, cx)),
                    )
            }
            _ => {
                let parts = BarParts {
                    now_playing: self
                        .now_playing(Self::shows_track(window), window, cx)
                        .into_any_element(),
                    // The wrapper matches the one the fullscreen player hears the pointer through, so
                    // the two round to the same pixels.
                    transport: div()
                        .flex()
                        .items_center()
                        .child(Transport::new(&self.playback))
                        .into_any_element(),
                    seek: seek.into_any_element(),
                    tools: Some(buttons.into_any_element()),
                    sound: self.sound(
                        island_volume.unwrap_or_else(|| Self::volume_in(row, window, cx)),
                        window,
                        cx,
                    ),
                    corner: self.items(Slot::PlayerEnd, window, cx),
                };
                let slim = opened.filter(|_| floating);
                Self::lay_out(base, parts, row, slim, window, cx)
            }
        };
        // The island's wrapper takes the whole bar's height and answers no pointer, so the page
        // shows and scrolls around the pill that floats in it.
        let content = match floating {
            true => div()
                .id("player-island")
                .flex()
                .w_full()
                .h(Self::height(window, cx))
                .flex_none()
                .items_center()
                .justify_center()
                .px(clear)
                .child(content),
            false => content,
        };

        content
            .relative()
            .when_some(context_menu, |this, menu| this.child(menu))
    }
}

/// Fades what stands over the slim seek line as the line opens to `opened`, its clocks taking
/// its place. Opacity leaves it under the pointer, so once it has faded all the way it is hidden
/// for good measure and a click on the clocks cannot reach its links.
fn under_line<E: Styled + FluentBuilder>(element: E, opened: Option<f32>) -> E {
    element
        .opacity((1. - opened.unwrap_or_default()).clamp(0., 1.))
        .when(opened.is_some_and(|open| open >= 1.), |this| {
            this.invisible()
        })
}
