use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable as _, Pixels, Rems, Render,
    SharedString, Window, deferred, div, px, rems,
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
    /// Whether the on-screen keyboard stood open last frame, to end a search it closes on.
    keyboard: bool,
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
            keyboard: false,
            slots: Slots::new(gap()),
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
        // On a phone the search ends when its keyboard goes, whichever way it was put away.
        if ui::touch::touch_layout() {
            let up = window.insets().ime.bottom > Pixels::ZERO;
            if std::mem::replace(&mut self.keyboard, up) && !up && self.open {
                cx.defer_in(window, |this, window, cx| this.close(window, cx));
            }
        }
        let tools = match self.tools.as_ref() {
            Some(tools) => tools(cx),
            None => Vec::new(),
        };
        let searchable = self.apply.is_some();
        let phone = ui::touch::phone_layout(window);
        let (side, top, fit) = match phone {
            false => (Pixels::ZERO, Pixels::ZERO, Fit::INLINE),
            true => {
                let metrics = cx.theme().metrics;
                let safe = window.insets().effective();
                let side = (metrics.inset - ui::SMALL_INSET).max(Pixels::ZERO);
                let width = window.viewport_size().width;
                let beside = host::top_cutout().and_then(|cutout| {
                    let scale = window.scale_factor();
                    let start = px(cutout.start as f32 / scale);
                    let end = px(cutout.end as f32 / scale);
                    beside_camera(
                        start - safe.left - side,
                        width - end - safe.right - side,
                        width - safe.left - safe.right - metrics.inset * 2.,
                        tools.iter().filter(|tool| tool.shown).count(),
                        searchable,
                        gap().to_pixels(window.rem_size()),
                        metrics.touch_target,
                    )
                });
                match beside {
                    Some(fit) => (side, metrics.pad, fit),
                    None => (side, safe.top, Fit::INLINE),
                }
            }
        };
        let mut leading = tools
            .into_iter()
            .filter_map(|tool| {
                self.slots
                    .slot(tool.key, tool.shown, tool.element, window, cx)
            })
            .collect::<Vec<_>>();
        let spacing = match phone {
            true => gap(),
            false => rems(GAP),
        };
        let trailing = leading.split_off(fit.leading.min(leading.len()));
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
            let width = match fit.search {
                SearchPosition::Inline(width) | SearchPosition::Below(width) => width,
            };
            self.slots.sized(FIELD, self.open, width, field, window, cx)
        });
        self.slots.settle();
        let field = field.flatten();
        let (inline, below) = match fit.search {
            SearchPosition::Inline(_) => (field, None),
            SearchPosition::Below(_) => (None, field),
        };
        let toggle = searchable.then(|| {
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
                .on_click(cx.listener(|this, _, window, cx| this.toggle(window, cx)))
        });
        let split = !leading.is_empty();
        // Tools that do not fit right of the camera stand left of it, next to it.
        let icons = div()
            .flex()
            .min_w_0()
            .items_center()
            .gap(spacing)
            .map(|row| match split {
                true => row
                    .w_full()
                    .child(
                        div()
                            .flex()
                            .flex_none()
                            .w(fit.left)
                            .items_center()
                            .justify_end()
                            .gap(spacing)
                            .children(leading),
                    )
                    .child(div().flex_1()),
                false => row.justify_end(),
            })
            .children(trailing)
            .children(inline)
            .children(toggle);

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
            .gap(spacing)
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
            .flex_col()
            .items_end()
            .when(split || below.is_some(), |bar| bar.w_full())
            .child(icons)
            .when(below.is_some(), |bar| bar.relative())
            .children(below.map(|field| {
                // It floats over the top of the page, which keeps its layout while search is open.
                // Inset like the page's content, rather than like the icons.
                // Its fill is see-through, so it stands on the page colour over whatever scrolls
                // under it.
                let theme = cx.theme();
                deferred(
                    div()
                        .absolute()
                        .top_full()
                        .left_0()
                        .right_0()
                        .flex()
                        .px(theme.metrics.inset)
                        .justify_end()
                        .child(
                            // A margin of page colour around it covers taller controls under it.
                            div()
                                .flex()
                                .m(-theme.metrics.pad / 2.)
                                .p(theme.metrics.pad / 2.)
                                .rounded(theme.radius + theme.metrics.pad / 2.)
                                .bg(theme.background)
                                .child(field),
                        ),
                )
                .with_priority(1)
            }))
    }
}

/// Where the open search field goes in the toolbar.
#[derive(Debug, PartialEq)]
enum SearchPosition {
    /// Beside the tools, at most this wide.
    Inline(Pixels),
    /// Floating under the tools over the top of the page, this wide.
    Below(Pixels),
}

/// How the toolbar sits beside the camera.
#[derive(Debug, PartialEq)]
struct Fit {
    /// How many tools stand left of the camera, in a box `left` wide.
    leading: usize,
    left: Pixels,
    search: SearchPosition,
}

impl Fit {
    /// Every tool in one row with the field among them, as on a desktop.
    const INLINE: Fit = Fit {
        leading: 0,
        left: Pixels::ZERO,
        search: SearchPosition::Inline(WIDEST),
    };
}

/// The room between two tools. On a phone their finger-sized areas hold it already, as they do
/// the room beside the camera.
fn gap() -> Rems {
    rems(match ui::touch::touch_layout() {
        true => 0.,
        false => GAP,
    })
}

/// Fits the toolbar beside the camera, with `left` and `right` the room on either side of it,
/// out of a `row` that wide. The tools fill the right first and the rest stand left of the
/// camera. It decides from the space the open field needs even while the field is closed, so
/// the tools stay put as search opens. When the tools do not fit, the whole row stays below the
/// cutout.
fn beside_camera(
    left: Pixels,
    right: Pixels,
    row: Pixels,
    tools: usize,
    searchable: bool,
    gap: Pixels,
    target: Pixels,
) -> Option<Fit> {
    let icon = Button::small_icon_width();
    let span = |count: usize| icon * count as f32 + gap * count.saturating_sub(1) as f32;
    let count = tools + usize::from(searchable);
    if right < icon {
        return None;
    }
    let trailing = (0..=count)
        .rev()
        .find(|&trailing| span(trailing) <= right)?;
    let leading = count - trailing;
    if span(leading) > left {
        return None;
    }
    // Beside the tools the field keeps room for its icon and two touch targets of text, and
    // otherwise opens under them, as wide as the row.
    let inline = right - span(count) - gap;
    let search = match !searchable || (leading == 0 && inline >= icon + target * 2.) {
        true => SearchPosition::Inline(inline.clamp(Pixels::ZERO, WIDEST)),
        false => SearchPosition::Below(row),
    };
    Some(Fit {
        leading,
        left,
        search,
    })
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
    fn tools_fill_the_right_of_the_camera_first() {
        let fit = |left, right, tools| {
            beside_camera(px(left), px(right), px(328.), tools, true, px(4.), px(48.))
        };
        let at = |leading, search| {
            Some(Fit {
                leading,
                left: px(144.),
                search,
            })
        };
        assert_eq!(fit(144., 300., 2), at(0, SearchPosition::Inline(px(192.))));
        assert_eq!(fit(144., 144., 2), at(0, SearchPosition::Below(px(328.))));
        // Five buttons: four fit right of the camera, the first tool stands left of it.
        assert_eq!(fit(144., 144., 4), at(1, SearchPosition::Below(px(328.))));
        // Finger-sized buttons on a Galaxy S21: three on the right and Playlists' other two left.
        let phone = |tools| {
            let room = px(Button::small_icon_width() / px(1.) * 3. + 9.);
            beside_camera(room, room, px(312.), tools, true, px(0.), px(48.)).unwrap()
        };
        assert_eq!((phone(2).leading, phone(4).leading), (0, 2));
        assert_eq!(fit(20., 144., 4), None);
        assert_eq!(fit(144., 20., 2), None);
    }
}
