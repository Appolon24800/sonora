//! The preview the system's back gesture draws: the page on show shrinks and follows the finger
//! over the page a release goes back to. Letting go carries it off, and taking the finger back
//! lays it down again. The sizes and curves are those Android documents for predictive back.

use gpui::prelude::*;
use gpui::{
    AnyElement, App, BorderStyle, Bounds, Corners, Div, Element, ElementId, GlobalElementId, Hsla,
    InspectorElementId, LayerFilter, LayoutId, Pixels, Point, Position, Size, SpanId, Style,
    Window, div, fill, point, px, quad, relative,
};
use ui::{ActiveTheme as _, Lens, Springs, Sprung};

/// How much of its size the page loses at the end of the gesture.
const SHRINK: f32 = 0.1;
/// The room the shrunken page keeps to the edge it moves towards.
const MARGIN: Pixels = px(8.);
/// How far the page slides on as it leaves.
const DEPARTURE: Pixels = px(96.);
/// How dark the page underneath stands until the one over it has gone.
const SHADE: f32 = 0.5;
/// How far off the page has to be for the line around it to show in full.
const EDGE: f32 = 0.2;
/// How far off a page let go early has to come before it fades, so that a quick flick shows it.
const CLEAR: f32 = 0.9;
/// How near its end a peel has to be to count as landed.
const REST: f32 = 1e-3;

/// Which edge of the screen the finger set out from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackEdge {
    Left,
    Right,
}

/// A step of the system's back gesture. `progress` runs from 0 to 1 and `y` is where the finger
/// is, down from the top of the window. The end that goes back is `system_back`, which a press of
/// a back button reaches without any of these.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BackGesture {
    Started { edge: BackEdge, y: Pixels },
    Moved { progress: f32, y: Pixels },
    Cancelled,
}

/// Where a peel is in its life.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// The finger holds it.
    Held,
    /// The finger went back, and the page lies down again.
    Returning,
    /// The finger let go, and the page leaves.
    Leaving,
}

/// A page peeled off the one underneath by a back gesture.
#[derive(Clone, Debug)]
pub(crate) struct Peel {
    edge: BackEdge,
    stage: Stage,
    /// Where the finger landed, down from the top of the window.
    from: Pixels,
    /// How far the finger has moved up or down since, against half the window's height.
    lean: f32,
    /// How far the page has come off, from 0 lying flat to 1.
    lift: Sprung,
    /// How far through leaving the page is, from 0 to 1.
    exit: Sprung,
    /// How much of its opacity the last frame kept, since each frame fades the one before.
    kept: f32,
}

/// How a peel stands this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pose {
    edge: BackEdge,
    lean: f32,
    lift: f32,
    exit: f32,
    /// How much of its opacity the page keeps.
    shown: f32,
    /// What to fade the last frame by to get this one.
    fade: f32,
}

impl Peel {
    pub(crate) fn new(edge: BackEdge, y: Pixels) -> Self {
        Self {
            edge,
            stage: Stage::Held,
            from: y,
            lean: 0.,
            lift: Sprung::at(0.),
            exit: Sprung::at(0.),
            kept: 1.,
        }
    }

    /// Whether the finger still decides where the page goes.
    pub(crate) fn held(&self) -> bool {
        self.stage == Stage::Held
    }

    pub(crate) fn leaving(&self) -> bool {
        self.stage == Stage::Leaving
    }

    /// Follows the finger over a window `height` tall.
    pub(crate) fn follow(&mut self, progress: f32, y: Pixels, height: Pixels) {
        if self.held() {
            self.lift.jump(ui::ease_back(progress));
            self.lean = ((y - self.from) / (height / 2.).max(px(1.))).clamp(-1., 1.);
        }
    }

    pub(crate) fn cancel(&mut self) {
        if self.held() {
            self.stage = Stage::Returning;
        }
    }

    pub(crate) fn commit(&mut self) {
        if self.held() {
            self.stage = Stage::Leaving;
            // It sets off at the most speed that does not carry it past its place.
            self.lift.fling(f32::MAX, 1., Springs::shell());
        }
    }

    /// How the peel stands without moving on.
    pub(crate) fn still(&self) -> Pose {
        Pose {
            edge: self.edge,
            lean: self.lean,
            lift: self.lift.position().clamp(0., 1.),
            exit: 0.,
            shown: 1.,
            fade: 1.,
        }
    }

    /// Steps the peel and answers how it stands, asking for the next frame while it moves on its
    /// own. `None` once the page lies flat again or has gone.
    pub(crate) fn step(&mut self, window: &Window, cx: &App) -> Option<Pose> {
        match self.stage {
            Stage::Held => {}
            Stage::Returning => {
                if self.lift.follow(0., Springs::shell(), REST, window, cx) <= 0. {
                    return None;
                }
            }
            Stage::Leaving => {
                let lift = self.lift.follow(1., Springs::shell(), REST, window, cx);
                if lift >= CLEAR && self.exit.follow(1., Springs::shell(), REST, window, cx) >= 1. {
                    return None;
                }
            }
        }
        let exit = self.exit.position().clamp(0., 1.);
        let shown = (1. - exit) * (1. - exit);
        let fade = (shown / self.kept.max(f32::EPSILON)).min(1.);
        self.kept = shown;
        Some(Pose {
            exit,
            shown,
            fade,
            ..self.still()
        })
    }
}

impl Pose {
    /// The scale the page is drawn at.
    fn scale(self) -> f32 {
        1. - SHRINK * self.lift
    }

    /// How far a page of `size` is moved. It goes away from the edge the finger came from and
    /// leans after the finger up and down, slowing towards the end, and never past the margin.
    fn shift(self, size: Size<Pixels>) -> Point<Pixels> {
        let room = |side: Pixels| (side * (SHRINK / 2.) - MARGIN).max(Pixels::ZERO);
        let away = match self.edge {
            BackEdge::Left => 1.,
            BackEdge::Right => -1.,
        };
        let lean = self.lean.signum() * (1. - (1. - self.lean.abs()).powi(2));
        point(
            (room(size.width) * self.lift + DEPARTURE * self.exit) * away,
            room(size.height) * self.lift * lean,
        )
    }

    /// Where the page's own parts are drawn while it holds this pose in `bounds`, for one that
    /// leaves the page on its own.
    pub(crate) fn lens(self, bounds: Bounds<Pixels>) -> Lens {
        Lens {
            center: bounds.center(),
            scale: self.scale(),
            shift: self.shift(bounds.size),
        }
    }

    /// The dark over the page underneath, `shown` of it, for the caller to lay between the two.
    pub(crate) fn shade(self, shown: f32, cx: &App) -> Div {
        div()
            .absolute()
            .inset_0()
            .bg(cx.theme().overlay.opacity(SHADE * shown))
            // A blur along the foot of the page over this reads past the window's edge, where the
            // scaled page has nothing and the one underneath would show through.
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(relative(1.))
                    .h_full()
                    .bg(cx.theme().background),
            )
    }
}

/// A part of a page that the workspace places on its own, both under the player bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    /// The row of tools over the page.
    Tools,
    /// The page itself, with what stands beside it.
    Page,
}

impl Part {
    const ALL: [Self; 2] = [Self::Tools, Self::Page];

    /// The name this part of the page shown after `turn` turns is painted under.
    fn span(self, turn: SpanId) -> SpanId {
        turn * Self::ALL.len() as SpanId + self as SpanId
    }
}

/// How the page being left lies over the one before it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Lifted {
    pub(crate) pose: Pose,
    /// Whether the pages answer no touch, as while the gesture lasts.
    pub(crate) blocks: bool,
}

/// The pages of the workspace as a back gesture turns them. The workspace draws them under its
/// player bar, whose glass blurs whichever page lies on top.
#[derive(Default)]
pub(crate) struct Pages {
    /// Counts the pages turned, so each paints under names of its own.
    turn: SpanId,
    lifted: Option<Lifted>,
}

impl Pages {
    /// Lets the next frame show another page under the last frame of this one.
    pub(crate) fn turn(&mut self) {
        self.turn += 1;
    }

    /// Lays the page turned last at its place for this frame, or takes it off. Answers whether
    /// the workspace has to draw again for it.
    pub(crate) fn lift(&mut self, lifted: Option<Lifted>) -> bool {
        let was = std::mem::replace(&mut self.lifted, lifted);
        was.is_some() || lifted.is_some()
    }

    /// Names what `part` of the page on show paints, so it can be painted again once it is turned.
    pub(crate) fn marked(&self, part: Part, element: impl IntoElement) -> AnyElement {
        match ui::touch::touch_layout() {
            true => Marked {
                span: part.span(self.turn),
                page: element.into_any_element(),
            }
            .into_any_element(),
            false => element.into_any_element(),
        }
    }

    /// The last frame of the page being left, over the page before it and `bottom` clear of the
    /// window's foot, for a bar that hides what is under it.
    pub(crate) fn over(&self, bottom: Pixels, window: &Window, cx: &App) -> Option<AnyElement> {
        let Lifted { pose, blocks } = self.lifted?;
        let past = self.turn.checked_sub(1)?;
        let over = div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .bottom(bottom)
            // Only a page that ends over an opaque bar is cut there. The glass of the other reads
            // past the window's edge, which the shade fills.
            .when(bottom > Pixels::ZERO, |this| this.overflow_hidden())
            .when(blocks, |this| this.occlude())
            .child(pose.shade(pose.shown, cx))
            .child(Peeled::past(past, pose, window, cx));
        Some(over.into_any_element())
    }
}

/// Names what a page paints, so that a [`Peeled`] can paint its last frame again once its view
/// shows another page.
struct Marked {
    span: SpanId,
    page: AnyElement,
}

/// What a [`Peeled`] draws.
enum Page {
    /// A page still drawn by its view.
    Live(AnyElement),
    /// The last frame of the page shown after this many turns. Only its pixels come back, and
    /// nothing in it answers a touch.
    Past(SpanId),
}

/// The page over the one underneath, drawn at its pose. It fills the box it is placed in.
pub(crate) struct Peeled {
    page: Page,
    pose: Pose,
    ground: Hsla,
    /// The line around the page, which a page as dark as the one underneath needs.
    edge: Hsla,
    radius: Pixels,
}

impl Peeled {
    pub(crate) fn live(page: impl IntoElement, pose: Pose, window: &Window, cx: &App) -> Self {
        Self::of(Page::Live(page.into_any_element()), pose, window, cx)
    }

    /// What the page shown after `turn` turns last painted.
    fn past(turn: SpanId, pose: Pose, window: &Window, cx: &App) -> Self {
        Self::of(Page::Past(turn), pose, window, cx)
    }

    fn of(page: Page, pose: Pose, window: &Window, cx: &App) -> Self {
        let theme = cx.theme();
        let screen = host::window_corner_radius().map_or(theme.radius * 2., |radius| {
            px(radius as f32 / window.scale_factor())
        });
        Self {
            page,
            pose,
            ground: theme.background.opacity(pose.shown),
            edge: theme
                .border
                .opacity(pose.shown * (pose.lift / EDGE).min(1.)),
            radius: screen * pose.lift,
        }
    }
}

/// Draws an element through the layer of a back gesture, if there is one.
pub(crate) trait Peeling: IntoElement + Sized {
    fn peeled(self, pose: Option<Pose>, window: &Window, cx: &App) -> AnyElement {
        match pose {
            Some(pose) => Peeled::live(self, pose, window, cx).into_any_element(),
            None => self.into_any_element(),
        }
    }
}

impl<E: IntoElement> Peeling for E {}

impl Element for Marked {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.page.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.page.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        _prepaint: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let page = &mut self.page;
        window.with_paint_span(self.span, bounds, |window| page.paint(window, cx));
    }
}

impl Element for Peeled {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let page = match &mut self.page {
            Page::Live(page) => Some(page.request_layout(window, cx)),
            Page::Past(_) => None,
        };
        let mut style = Style {
            position: Position::Absolute,
            ..Style::default()
        };
        style.inset.top = px(0.).into();
        style.inset.left = px(0.).into();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, page, cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Page::Live(page) = &mut self.page {
            page.prepaint(window, cx);
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        _prepaint: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let filter = LayerFilter {
            scale: Some(self.pose.scale()),
            translate: Some(self.pose.shift(bounds.size)),
            clip_corners: true,
            ..LayerFilter::default()
        };
        let corners = Corners::all(self.radius);
        let (ground, edge, fade) = (self.ground, self.edge, self.pose.fade);
        let page = &mut self.page;
        window.with_clipped_filter(bounds, filter, corners, 0., Pixels::ZERO, |window| {
            window.paint_quad(fill(bounds, ground));
            match page {
                Page::Live(page) => page.paint(window, cx),
                Page::Past(turn) => {
                    for part in Part::ALL {
                        window.replay_span(part.span(*turn), fade);
                    }
                }
            }
            window.paint_quad(quad(
                bounds,
                corners,
                gpui::transparent_black(),
                px(1.),
                edge,
                BorderStyle::default(),
            ));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    const PHONE: Size<Pixels> = size(px(360.), px(800.));

    fn held(edge: BackEdge, progress: f32, y: Pixels) -> Pose {
        let mut peel = Peel::new(edge, px(400.));
        peel.follow(progress, y, PHONE.height);
        peel.still()
    }

    #[test]
    fn a_page_keeps_the_margin_at_the_end_of_the_gesture() {
        let pose = held(BackEdge::Left, 1., px(800.));
        let shift = pose.shift(PHONE);
        let room = PHONE.map(|side| side * (1. - pose.scale()) / 2.);
        assert!((room.width - shift.x - MARGIN).abs() < px(0.01));
        assert!((room.height - shift.y - MARGIN).abs() < px(0.01));
    }

    #[test]
    fn a_page_moves_away_from_the_edge_the_finger_came_from() {
        let left = held(BackEdge::Left, 0.5, px(400.)).shift(PHONE);
        let right = held(BackEdge::Right, 0.5, px(400.)).shift(PHONE);
        assert!(left.x > Pixels::ZERO);
        assert_eq!(left.x, -right.x);
        assert_eq!(left.y, Pixels::ZERO);
    }

    #[test]
    fn a_page_let_go_no_longer_follows_the_finger() {
        let mut peel = Peel::new(BackEdge::Left, px(400.));
        peel.follow(0.5, px(400.), PHONE.height);
        peel.commit();
        let gone = peel.still();
        peel.follow(0.1, px(100.), PHONE.height);
        peel.cancel();
        assert_eq!(peel.still(), gone);
        assert!(peel.leaving());
    }
}
