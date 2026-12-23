use std::rc::Rc;

use gpui::prelude::*;
use gpui::{AnyElement, App, Context, ElementId, Entity, Render, StyleRefinement, Window, div};

use crate::artwork::prefetching;

type Build<L> = Rc<dyn Fn(&L, &mut Window, &mut App) -> AnyElement>;

/// A row or card of a scrolled list drawn as a view of its own, so that a scroll moves what it
/// drew last frame instead of building it again. It builds again when its `look` changes, when
/// something inside it redraws, such as a cover landing or a hover, and when the window does.
///
/// `look` holds everything `build` draws that can change, since nothing else has the row build
/// again. The caller styles the box the row stands in, which has to have a definite size: the
/// box is laid out without building the row. Rows only replay where a [`Deck`](crate::Deck) is
/// `spilling`, or in a list that does not clip each row.
#[derive(IntoElement)]
pub struct Replay<L: PartialEq + 'static> {
    key: ElementId,
    look: L,
    build: Build<L>,
    style: StyleRefinement,
}

/// The view a [`Replay`] keeps between frames.
struct Piece<L> {
    look: L,
    build: Build<L>,
}

impl<L: PartialEq + 'static> Replay<L> {
    /// Draws `build` from `look`. `key` keeps the view across frames and has to be unique among
    /// the siblings under the nearest parent with an id.
    pub fn new(
        key: impl Into<ElementId>,
        look: L,
        build: impl Fn(&L, &mut Window, &mut App) -> AnyElement + 'static,
    ) -> Self {
        Self {
            key: key.into(),
            look,
            build: Rc::new(build),
            style: StyleRefinement::default(),
        }
    }
}

impl<L: PartialEq + 'static> Styled for Replay<L> {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl<L: 'static> Render for Piece<L> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // What is built is laid out as a root, which would shrink or grow to what it holds
        // rather than fill the box the way it does inline.
        div()
            .size_full()
            .child((self.build)(&self.look, window, cx))
    }
}

impl<L: PartialEq + 'static> RenderOnce for Replay<L> {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            key,
            look,
            build,
            style,
        } = self;
        // A cached view is laid out without building it, which would load no covers.
        if prefetching() {
            return div().child(build(&look, window, cx)).into_any_element();
        }

        let (piece, changed) = window.with_global_id(key, |id, window| {
            window.with_element_state(id, |kept: Option<Entity<Piece<L>>>, _| {
                let (piece, changed) = match kept {
                    Some(piece) => {
                        let changed = piece.update(cx, |piece, _| {
                            let changed = piece.look != look;
                            if changed {
                                piece.look = look;
                                piece.build = build;
                            }
                            changed
                        });
                        (piece, changed)
                    }
                    None => (cx.new(|_| Piece { look, build }), false),
                };
                ((piece.clone(), changed), piece)
            })
        });
        piece
            .cached(style)
            .movable()
            .stale(changed)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use gpui::prelude::*;
    use gpui::{
        AnyWindowHandle, Context, Render, ScrollHandle, TestAppContext, Window, div, point, px,
    };

    use super::Replay;
    use crate::Deck;
    use crate::artwork::prefetching;

    const ROWS: usize = 20;

    /// Rows 60 px tall, each a box holding a line cut across as truncated text is, in a list
    /// 200 px tall that cuts the rows at both of its edges.
    struct List {
        scroll: ScrollHandle,
        /// What row 2 shows, which the other rows leave alone.
        shown: usize,
        built: Rc<Cell<usize>>,
    }

    impl Render for List {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let (shown, built) = (self.shown, self.built.clone());
            let deck =
                Deck::new("rows")
                    .spilling()
                    .rows([px(60.); ROWS])
                    .draw(move |index, _, _| {
                        let built = built.clone();
                        let look = match index {
                            2 => shown,
                            _ => 0,
                        };
                        Replay::new(("row", index), look, move |_, _, _| {
                            // A deck also lays out rows past its edge unseen, for their covers.
                            if !prefetching() {
                                built.set(built.get() + 1);
                            }
                            div()
                                .size_full()
                                .child(
                                    div()
                                        .w(px(40.))
                                        .overflow_x_hidden()
                                        .child(div().w(px(80.)).h(px(50.)).bg(gpui::red())),
                                )
                                .into_any_element()
                        })
                        .w_full()
                        .h(px(60.))
                        .into_any_element()
                    });
            div().size_full().pt(px(20.)).child(
                div()
                    .id("list")
                    .w(px(300.))
                    .h(px(200.))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(deck),
            )
        }
    }

    #[gpui::test]
    fn a_scroll_builds_only_the_rows_that_come_into_view(cx: &mut TestAppContext) {
        let built = Rc::new(Cell::new(0));
        let scroll = ScrollHandle::new();
        let window = cx.add_window(|_, _| List {
            scroll: scroll.clone(),
            shown: 0,
            built: built.clone(),
        });
        let handle: AnyWindowHandle = window.into();
        let frame = |cx: &mut TestAppContext, offset: f32, shown: usize| {
            built.set(0);
            window
                .update(cx, |list, _, cx| {
                    list.scroll.set_offset(point(px(0.), px(-offset)));
                    list.shown = shown;
                    cx.notify();
                })
                .unwrap();
            cx.update_window(handle, |_, window, cx| window.draw(cx).clear(cx))
                .unwrap();
            built.get()
        };

        // Rows 0 to 4 meet the list, the first and the last of them cut by its edges.
        frame(cx, 50., 0);
        assert_eq!(frame(cx, 50., 0), 0, "nothing moved");
        for step in 1..=9 {
            assert_eq!(frame(cx, 50. - step as f32, 0), 0, "moved {step} px");
        }
        assert_eq!(frame(cx, 41., 1), 1, "one row changed");
        // Row 5 comes in at the foot as the list reaches it.
        assert_eq!(frame(cx, 110., 1), 1, "one row came in");
    }

    /// A shelf in the box of a `Replay`: a sideways scroller that takes no width of its own.
    struct Shelf {
        scroll: ScrollHandle,
    }

    impl Render for Shelf {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let scroll = self.scroll.clone();
            div().w(px(300.)).h(px(60.)).child(
                Replay::new("shelf", (), move |_, _, _| {
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .id("cards")
                                .overflow_x_scroll()
                                .track_scroll(&scroll)
                                .child(div().w(px(900.)).h(px(50.))),
                        )
                        .into_any_element()
                })
                .size_full(),
            )
        }
    }

    #[gpui::test]
    fn what_a_replay_builds_is_as_wide_as_its_box(cx: &mut TestAppContext) {
        let scroll = ScrollHandle::new();
        let window = cx.add_window(|_, _| Shelf {
            scroll: scroll.clone(),
        });
        cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))
            .unwrap();

        assert_eq!(scroll.bounds().size.width, px(300.));
        assert_eq!(scroll.max_offset().x, px(600.));
    }
}
