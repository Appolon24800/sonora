use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable as _, Pixels, Render, SharedString,
    Window, div, px, rems,
};
use input::FILTER_CONTEXT;
use ui::{Activate, Dismiss, Input, Listing, PageDown, PageUp, SelectNext, SelectPrevious};
use ui::{ActiveTheme as _, Button, Slots};

const WIDEST: Pixels = px(280.);
/// The room between two tools, in rems.
const GAP: f32 = 0.25;
/// The key of the search field's slot, which opens and closes like a tool.
const FIELD: &str = "search-field";

type Apply = Box<dyn Fn(&str, &mut App)>;
type Tools = Box<dyn Fn(&App) -> Vec<Tool>>;

pub(crate) trait Searchable: 'static {
    fn search(&mut self, query: &str, cx: &mut Context<Self>)
    where
        Self: Sized;

    fn hint() -> SharedString
    where
        Self: Sized,
    {
        "common-search".into()
    }
}

pub(crate) trait Tooled: 'static {
    fn toolbar(&self) -> Entity<Toolbar>;

    fn tools(&self, cx: &App) -> Vec<Tool>;
}

/// One control of a page's toolbar, under a key that stays the same across frames. A page
/// hands over every tool it may show, hidden ones included, so one that goes away can still
/// be drawn while it fades and folds up.
pub(crate) struct Tool {
    key: &'static str,
    element: AnyElement,
    shown: bool,
}

impl Tool {
    pub(crate) fn new(key: &'static str, element: impl IntoElement) -> Self {
        Self {
            key,
            element: element.into_any_element(),
            shown: true,
        }
    }

    /// Whether the tool belongs in the toolbar now. A hidden one folds away and stops drawing.
    pub(crate) fn shown(mut self, shown: bool) -> Self {
        self.shown = shown;
        self
    }
}

pub(crate) struct Toolbar {
    input: Entity<Input>,
    apply: Option<Apply>,
    tools: Option<Tools>,
    open: bool,
    /// Where focus was before the field took it, handed back when the field closes.
    restore: Option<FocusHandle>,
    /// The places of the tools and the search field, which grow and fold as they come and go.
    slots: Slots,
}

impl Toolbar {
    /// The fixed row above a phone page. The toolbar handles the top cutout.
    pub(crate) fn row(toolbar: Entity<Self>) -> gpui::Div {
        div()
            .flex()
            .flex_none()
            .w_full()
            .items_center()
            .justify_end()
            .child(toolbar)
    }

    fn new(hint: SharedString, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| {
            // Keep the full page-specific name for screen readers on a narrow phone.
            let input = match ui::touch::touch_layout() {
                true => Input::new("common-search", cx).name(hint),
                false => Input::new(hint, cx),
            };
            input.icon("icons/search.svg").compact()
        });

        cx.observe(&input, |this, input, cx| {
            // A closed field keeps its text in view while it folds away, but filters nothing.
            let query = match this.open {
                true => input.read(cx).text().to_owned(),
                false => String::new(),
            };
            if let Some(apply) = &this.apply {
                apply(&query, cx);
            }
            cx.notify();
        })
        .detach();

        Self {
            input,
            apply: None,
            tools: None,
            open: false,
            restore: None,
            slots: Slots::new(rems(GAP)),
        }
    }

    pub fn searchable<V: Searchable + Tooled>(
        view: &Entity<V>,
        cx: &mut Context<V>,
    ) -> Entity<Self> {
        let view = view.clone();
        cx.new(|cx| {
            let mut toolbar = Self::new(V::hint(), cx);
            toolbar.bind(&view, cx);
            toolbar.wire(&view, cx);
            toolbar
        })
    }

    pub fn tooled<V: Tooled>(view: &Entity<V>, cx: &mut Context<V>) -> Entity<Self> {
        let view = view.clone();
        cx.new(|cx| {
            let mut toolbar = Self::new("common-search".into(), cx);
            toolbar.wire(&view, cx);
            toolbar
        })
    }

    pub fn bind<V: Searchable>(&mut self, view: &Entity<V>, cx: &mut Context<Self>) {
        let target = view.downgrade();
        self.apply = Some(Box::new(move |query, cx| {
            let query = query.to_owned();
            target.update(cx, |view, cx| view.search(&query, cx)).ok();
        }));
        cx.notify();
    }

    pub fn wire<V: Tooled>(&mut self, view: &Entity<V>, cx: &mut Context<Self>) {
        let source = view.downgrade();
        self.tools = Some(Box::new(move |cx| {
            source
                .upgrade()
                .map(|view| view.read(cx).tools(cx))
                .unwrap_or_default()
        }));

        cx.observe(view, |_, _, cx| {
            if !ui::scrolling(cx) {
                cx.notify();
            }
        })
        .detach();
        cx.notify();
    }

    /// Shows the tools straight where they belong on the next frame, for a page that comes
    /// back into view, so tools it gained or lost while away do not slide.
    pub fn rest(&mut self, cx: &mut Context<Self>) {
        self.slots.rest();
        cx.notify();
    }

    /// Whether a phone page gives the filtered list its room. It follows the field rather than
    /// the keyboard, so the page changes only as search opens and closes.
    pub(crate) fn searching(&self) -> bool {
        self.open && ui::touch::touch_layout()
    }

    pub fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.apply.is_none() {
            return;
        }

        // A closed field may still hold the query it folded away with. A new search starts empty.
        if !self.open {
            self.input.update(cx, |input, cx| input.set_text("", cx));
        }
        self.open = true;
        let own = self.input.read(cx).focus_handle(cx);
        if !own.is_focused(window) {
            self.restore = window.focused(cx);
        }
        window.focus(&own, cx);
        cx.notify();
    }

    fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.open {
            true => self.close(window, cx),
            false => self.focus(window, cx),
        }
    }

    /// Drop a previous page's query when opening a different list in the same toolbar.
    pub(crate) fn clear_filter(&mut self, cx: &mut Context<Self>) {
        self.open = false;
        self.input.update(cx, |input, cx| input.set_text("", cx));
        self.restore = None;
        cx.notify();
    }

    /// Hides the field and shows the whole list, and hands focus back to where it was before the
    /// field took it. Focus left on a field that is no longer drawn reaches no handler, shortcuts
    /// included. The query stays in the field as it folds away, so its hint never flashes.
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let restore = self.restore.take();
        self.open = false;
        if let Some(apply) = &self.apply {
            apply("", cx);
        }
        cx.notify();
        if self.input.read(cx).focus_handle(cx).is_focused(window) {
            match restore {
                Some(focus) => window.focus(&focus, cx),
                None => ui::FocusFallback::release(window, cx),
            }
        }
    }
}

impl Render for Toolbar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tools = match self.tools.as_ref() {
            Some(tools) => tools(cx),
            None => Vec::new(),
        };
        let searchable = self.apply.is_some();
        let (side, top, placement) = match ui::touch::touch_layout() {
            false => (Pixels::ZERO, Pixels::ZERO, SearchPosition::Inline(WIDEST)),
            true => {
                let metrics = cx.theme().metrics;
                let safe = window.insets().effective();
                let side = (metrics.inset - ui::SMALL_INSET).max(Pixels::ZERO);
                let beside = host::top_cutout_right().and_then(|right| {
                    let edge = px(right as f32 / window.scale_factor());
                    beside_camera(
                        window.viewport_size().width - edge - safe.right - side - metrics.pad,
                        tools.iter().filter(|tool| tool.shown).count(),
                        searchable,
                        rems(GAP).to_pixels(window.rem_size()),
                        metrics.touch_target,
                    )
                });
                match beside {
                    Some(position) => (side, metrics.pad, position),
                    None => (side, safe.top, SearchPosition::Inline(WIDEST)),
                }
            }
        };
        let replaced = self.open && matches!(placement, SearchPosition::Instead(_));
        let tools = tools
            .into_iter()
            .filter_map(|tool| {
                let shown = tool.shown && !replaced;
                self.slots.slot(tool.key, shown, tool.element, window, cx)
            })
            .collect::<Vec<_>>();
        let field = self.apply.is_some().then(|| {
            let field = div()
                .flex()
                .relative()
                .flex_1()
                .min_w_0()
                .child(self.input.clone())
                // A closing field takes no click, which would hand it focus as it goes.
                .when(!self.open, |this| {
                    this.child(div().absolute().inset_0().occlude())
                });
            let width = match placement {
                SearchPosition::Inline(width) | SearchPosition::Instead(width) => width,
            };
            self.slots.sized(FIELD, self.open, width, field, window, cx)
        });
        self.slots.settle();

        div()
            .id("toolbar")
            .px(side)
            .pt(top)
            .role(Role::Toolbar)
            .when(searchable, |this| {
                this.aria_label(i18n::lookup("common-search", None))
            })
            .flex()
            .min_w_0()
            .items_center()
            .justify_end()
            .gap(rems(GAP))
            .on_action(cx.listener(|this, _: &Dismiss, window, cx| this.close(window, cx)))
            // The field answers the keys it has no use for by walking the page's list, and
            // keeps them from reaching the page, which would take the focus off the query.
            .when(self.open, |this| {
                this.key_context(FILTER_CONTEXT)
                    .on_action(|_: &SelectNext, window, cx| {
                        walk(window, cx, |list, window, cx| list.select_next(window, cx));
                    })
                    .on_action(|_: &SelectPrevious, window, cx| {
                        walk(window, cx, |list, window, cx| {
                            list.select_previous(window, cx)
                        });
                    })
                    .on_action(|_: &PageDown, window, cx| {
                        walk(window, cx, |list, window, cx| list.page_down(window, cx));
                    })
                    .on_action(|_: &PageUp, window, cx| {
                        walk(window, cx, |list, window, cx| list.page_up(window, cx));
                    })
                    .on_action(|_: &Activate, window, cx| {
                        walk(window, cx, |list, _, cx| list.activate(cx));
                    })
            })
            .children(tools)
            .when(searchable, |this| {
                this.children(field.flatten()).child(
                    Button::new("search-toggle")
                        .icon(match self.open {
                            true => "icons/x.svg",
                            false => "icons/search.svg",
                        })
                        .tooltip(match self.open {
                            true => "common-dismiss",
                            false => "common-search",
                        })
                        .small()
                        .ghost()
                        .aria_expanded(self.open)
                        .on_click(cx.listener(|this, _, window, cx| this.toggle(window, cx))),
                )
            })
    }
}

/// Where the open search field goes in the toolbar.
#[derive(Debug, PartialEq)]
enum SearchPosition {
    /// Beside the tools, at most this wide.
    Inline(Pixels),
    /// In place of the tools, which fold away while the field is open.
    Instead(Pixels),
}

/// Fits the toolbar into `right`, the room right of the camera. It decides from the space the
/// open field needs even while the field is closed, so the row stays put as search opens. When
/// the tools do not fit, or the field has no usable room even in their place, the whole row
/// stays below the cutout in both states.
fn beside_camera(
    right: Pixels,
    tools: usize,
    searchable: bool,
    gap: Pixels,
    target: Pixels,
) -> Option<SearchPosition> {
    let icon = Button::small_icon_width();
    let count = tools + usize::from(searchable);
    let buttons = icon * count as f32 + gap * count.saturating_sub(1) as f32;
    if right < buttons {
        return None;
    }
    if !searchable {
        return Some(SearchPosition::Inline(WIDEST));
    }
    // Beside the tools the field keeps room for its icon and two touch targets of text.
    let inline = right - buttons - gap;
    if inline >= icon + target * 2. {
        return Some(SearchPosition::Inline(inline.min(WIDEST)));
    }
    // In their place it makes do with one, next to the button that closes it.
    let instead = right - icon - gap;
    (instead >= icon + target).then(|| SearchPosition::Instead(instead.min(WIDEST)))
}

/// Hands a key the filter field has no use for to the list the page shows, and stops it there,
/// since the page would answer the same key by taking the focus for its rows.
fn walk(window: &mut Window, cx: &mut App, step: impl FnOnce(&dyn Listing, &mut Window, &mut App)) {
    let Some(list) = ui::shown_listing(cx) else {
        return;
    };

    step(list.as_ref(), window, cx);
    cx.stop_propagation();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_takes_the_place_of_tools_beside_a_camera() {
        let position = |right| beside_camera(px(right), 2, true, px(4.), px(48.));
        assert_eq!(position(300.), Some(SearchPosition::Inline(px(192.))));
        assert_eq!(position(144.), Some(SearchPosition::Instead(px(108.))));
        assert_eq!(position(110.), None);
        assert_eq!(position(90.), None);
    }
}
