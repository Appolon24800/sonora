//! Keeps the text of a folding hero whole on a touch layout. The title and the facts under it show
//! what they show at rest or compact all the way between the two, and never less.
//!
//! Halfway through its fold a phone's hero has the least room for its text: the title is still
//! large, the cover it has moved beside is too, and the actions come in at the right edge. So the
//! title shrinks ahead of the fold when it would run out of the hero, and the actions slide in from
//! further right while the text stands where they will.

use gpui::{App, Bounds, Entity, FontWeight, Pixels, Rems, SharedString, Window, px, rems};
use ui::smoothstep;

use super::{ACTIONS_WIDTH, Folding, PageHero, Pose};

/// Where in its fold a stacked hero leaves its text the least room, with the text just beside a
/// cover that has yet to shrink.
const TIGHTEST: f32 = 0.49;
/// The room a title takes past its measured width, since the size it is drawn at rounds its
/// letters apart from the size it was measured at.
const SLACK: Pixels = px(8.);

/// The room the explicit badge after a title takes, with the space before it.
const BADGE: Rems = rems(1.75);

/// How wide a hero pinned over a page stands at rest, now and compact.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Across {
    pub(crate) rest: Pixels,
    pub(crate) now: Pixels,
    pub(crate) compact: Pixels,
}

/// How a folding hero's text and the actions at its right edge stand for one pose.
pub(super) struct Fit {
    /// The title as far as it shows, with an ellipsis where it is cut.
    pub(super) title: SharedString,
    /// Where the line of facts reports its width.
    pub(super) facts: Entity<Option<Pixels>>,
    pub(super) places: Places,
}

/// The widths of a folding hero's text, which decide how it stands between rest and compact.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Words {
    across: Across,
    /// How wide the whole title sets at its size at rest.
    title: Pixels,
    /// The room the title leaves for the badge after it.
    badge: Pixels,
    /// How wide the facts that show under the title stand, once they have been laid out.
    facts: Option<Pixels>,
}

/// Where a folding hero's text and the actions at its right edge stand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Places {
    title_size: Pixels,
    /// How much of the title shows, as a width at its size at rest, or `None` when it shows whole.
    cut: Option<Pixels>,
    /// How far from the hero's right edge the title's room ends. It reaches past the edge for a
    /// title that needs the room.
    pub(super) title_right: Pixels,
    /// How far from the right edge the line of facts ends in a stacked hero. One that stands
    /// beside its cover at rest already keeps its facts, see [`Folding::meta_bounds`].
    pub(super) facts_right: Option<Pixels>,
    /// How far past the right edge the actions there still stand.
    slide: Pixels,
}

impl PageHero {
    /// Fits the hero's text to `pose`, for a hero whose text stays whole as it folds.
    pub(super) fn fit(
        &self,
        pose: &Pose,
        folding: &Folding,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Fit> {
        let across = self.across.filter(|_| !self.pending)?;
        let kept = |key, window: &mut Window, cx: &mut App| {
            window.use_keyed_state((self.id.clone(), key), cx, |_, _| None::<Pixels>)
        };
        let facts = kept("hero-facts-width", window, cx);
        let actions = *kept(ACTIONS_WIDTH, window, cx).read(cx);

        let mut style = window.text_style();
        style.font_weight = FontWeight::BOLD;
        let width = |title: &SharedString| {
            window
                .text_system()
                .shape_line(
                    title.clone(),
                    folding.title.0,
                    &[style.to_run(title.len())],
                    None,
                )
                .width()
        };
        let words = Words {
            across,
            title: width(&self.title),
            badge: match self.explicit {
                true => BADGE.to_pixels(window.rem_size()),
                false => Pixels::ZERO,
            },
            facts: *facts.read(cx),
        };
        let places = words.place(pose, folding, actions.filter(|_| !self.actions.is_empty()));
        Some(Fit {
            title: match places.cut {
                Some(room) => cut(&self.title, |title| width(title) <= room),
                None => self.title.clone(),
            },
            facts,
            places,
        })
    }
}

impl Fit {
    /// `pose` with the title and the actions where they fit.
    pub(super) fn pose(&self, pose: Pose) -> Pose {
        Pose {
            title_size: self.places.title_size,
            slide: self.places.slide,
            ..pose
        }
    }
}

impl Words {
    /// Where everything stands for `pose`, with a row `actions` wide at the right edge, `None` for
    /// a hero without one or one that has yet to lay it out.
    fn place(&self, pose: &Pose, folding: &Folding, actions: Option<Pixels>) -> Places {
        let Across { rest, now, compact } = self.across;
        let (large, small) = folding.title;
        let reach = actions.map_or(Pixels::ZERO, |width| width + folding.aside);
        let left = pose.text_left();
        let compact_room = compact - folding.thumb - folding.thumb_gap - reach;

        // How much of the title has to show, measured in title sizes: what shows at rest until the
        // tightest place is past, and from there on down to what shows compact. Where more shows
        // compact, the rest of it comes in as the actions leave it room.
        let whole = self.title / large;
        let share =
            |room: Pixels, size: Pixels| whole.min((room - self.badge).max(Pixels::ZERO) / size);
        let resting = share(rest - folding.at(0., Pixels::ZERO).text_left(), large);
        let landed = share(compact_room, small).min(resting);
        let turn = smoothstep((pose.progress - TIGHTEST) / (1. - TIGHTEST));
        let shown = resting + (landed - resting) * turn;

        // Past the tightest place the title keeps the size it had to take there until the fold
        // catches up, so it never grows back on its way down.
        let furthest = match pose.progress > TIGHTEST {
            true => folding.at(TIGHTEST, Pixels::ZERO).text_left().max(left),
            false => left,
        };
        let title_size = match pose.scaling && shown > 0. {
            true => pose
                .title_size
                .min((rest - furthest - self.badge) / shown)
                .max(small),
            false => pose.title_size,
        };
        let title = title_size * shown + self.badge;
        let beside = reach * pose.beside;
        let shows = match pose.progress > TIGHTEST {
            true => shown.max((now - left - beside - self.badge) / title_size),
            false => shown,
        };

        // The facts keep at least the room they have compact, so none drops out on the way and
        // comes back.
        let stands = folding.stacked && folding.lines.meta;
        let facts = match actions.filter(|_| stands) {
            Some(_) => self.facts.unwrap_or(compact_room).min(compact_room),
            None => Pixels::ZERO,
        };
        let facts_right = match actions {
            Some(_) => (now - left - compact_room) * pose.beside,
            None => Pixels::ZERO,
        };

        Places {
            title_size,
            cut: (shows < whole).then_some(large * shows),
            title_right: beside.min(now - left - title) - SLACK,
            facts_right: stands.then_some(facts_right),
            slide: pose.slide.max(left + title.max(facts) + reach - now),
        }
    }
}

impl Pose {
    /// How far right of the hero's left edge its text starts.
    fn text_left(&self) -> Pixels {
        self.cover + self.gap - self.under
    }
}

/// As much of `title` as `fits`, ending in an ellipsis. Asked at one size for the whole fold, it
/// keeps a letter from coming and going as the title scales and its letters round to the pixels.
fn cut(title: &SharedString, fits: impl Fn(&SharedString) -> bool) -> SharedString {
    let until = |end: usize| SharedString::from(format!("{}…", title[..end].trim_end()));
    let ends: Vec<usize> = title.char_indices().map(|(end, _)| end).collect();
    let fitting = ends.partition_point(|end| fits(&until(*end)));
    until(ends.get(fitting.saturating_sub(1)).copied().unwrap_or(0))
}

/// Notes in `measured` how wide the `facts` on the first line of a strip stand together. A change
/// of less than a pixel is only where the strip stands on the pixel grid.
pub(super) fn measure(facts: &[Bounds<Pixels>], measured: &Entity<Option<Pixels>>, cx: &mut App) {
    let Some(first) = facts.first() else {
        return;
    };
    let end = facts
        .iter()
        .filter(|fact| fact.top() < first.bottom())
        .fold(first.right(), |end, fact| end.max(fact.right()));
    let width = end - first.left();
    let known = *measured.read(cx);
    if known.is_none_or(|known| (known - width).abs() >= px(1.)) {
        measured.update(cx, |measured, cx| {
            *measured = Some(width);
            cx.notify();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::stacked;
    use super::*;

    /// A title `share` of the widest a phone `width` wide shows whole both at rest and compact.
    fn words(share: f32, width: Pixels, folding: &Folding, actions: Pixels) -> Words {
        let across = Across {
            rest: width - px(48.),
            now: width - px(48.),
            compact: width - px(20.),
        };
        let landed = across.compact - folding.thumb - folding.thumb_gap - folding.aside - actions;
        let whole = (across.rest / folding.title.0).min(landed / folding.title.1);
        Words {
            across,
            title: folding.title.0 * whole * share,
            badge: Pixels::ZERO,
            facts: None,
        }
    }

    /// Every step of the way through the fold, with the hero widening as the page's header does.
    fn poses(
        words: Words,
        folding: &Folding,
        actions: Pixels,
    ) -> impl Iterator<Item = (Pose, Words, Places)> {
        (0..=1000).map(move |step| {
            let progress = step as f32 / 1000.;
            let pose = folding.at(progress, folding.pad);
            let Across { rest, compact, .. } = words.across;
            let across = Across {
                now: rest + (compact - rest) * smoothstep((progress - 0.3) / 0.6),
                ..words.across
            };
            let words = Words { across, ..words };
            (pose, words, words.place(&pose, folding, Some(actions)))
        })
    }

    #[test]
    fn a_title_whole_at_both_ends_stays_whole_on_the_way() {
        let (folding, actions) = (stacked(), px(88.));
        for width in [px(360.), px(411.)] {
            for share in [0.4, 0.7, 0.999] {
                let words = words(share, width, &folding, actions);
                for (pose, words, places) in poses(words, &folding, actions) {
                    let title = words.title * (places.title_size / folding.title.0);
                    let left = pose.text_left();
                    let room = words.across.now - left - places.title_right;
                    let at = pose.progress;
                    assert_eq!(places.cut, None, "cut at {at}");
                    assert!(room >= title, "no room at {at}");
                    // and it runs neither out of the hero nor into the actions
                    assert!(left + title <= words.across.now + px(0.01), "out at {at}");
                    if pose.edge > 0. {
                        let row = words.across.now + places.slide - actions;
                        assert!(left + title <= row, "over the actions at {at}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_title_only_ever_shrinks_on_its_way_down() {
        let (folding, actions) = (stacked(), px(88.));
        for share in [0.4, 0.999, 3.] {
            let words = words(share, px(360.), &folding, actions);
            let mut last = folding.title.0;
            for (pose, _, places) in poses(words, &folding, actions) {
                let (size, at) = (places.title_size, pose.progress);
                assert!(size <= last + px(0.001), "{share} grows at {at}");
                assert!(last - size < px(0.5), "{share} jumps at {at}");
                last = size;
            }
            assert_eq!(last, folding.title.1);
        }
    }

    #[test]
    fn a_title_too_long_for_either_end_is_cut_one_way_alone() {
        let (folding, actions) = (stacked(), px(88.));
        let words = words(3., px(360.), &folding, actions);
        let cuts: Vec<Pixels> = poses(words, &folding, actions)
            .map(|(_, _, places)| places.cut.expect("a title too long to show whole"))
            .collect();
        assert!((cuts[0] - words.across.rest).abs() < px(0.01));
        assert!(cuts.is_sorted_by(|before, after| *after >= *before - px(0.01)));
    }

    #[test]
    fn the_facts_keep_their_compact_room_and_clear_the_actions() {
        let (folding, actions) = (stacked(), px(88.));
        let words = words(0.4, px(360.), &folding, actions);
        let compact = words.across.compact - folding.thumb - folding.thumb_gap;
        let compact = compact - folding.aside - actions;
        for (pose, words, places) in poses(words, &folding, actions) {
            let left = pose.text_left();
            let room = words.across.now - left - places.facts_right.expect("a stacked hero");
            assert!(room >= compact - px(0.01), "{}", pose.progress);
            if pose.edge > 0. {
                let row = words.across.now + places.slide - actions;
                assert!(left + compact <= row + px(0.01), "{}", pose.progress);
            }
        }
    }

    #[test]
    fn the_ends_of_the_fold_stand_as_they_would_without_a_fit() {
        let (folding, actions) = (stacked(), px(88.));
        let words = words(3., px(360.), &folding, actions);
        let all: Vec<_> = poses(words, &folding, actions).collect();
        let (rest, compact) = (all[0].2, all[1000].2);
        let near = |a: Pixels, b: Pixels| (a - b).abs() < px(0.01);
        assert_eq!((rest.title_size, compact.title_size), folding.title);
        assert!(near(rest.title_right + SLACK, px(0.)));
        assert!(near(compact.title_right + SLACK, actions + folding.aside));
        assert!(near(compact.facts_right.unwrap(), actions + folding.aside));
        assert!(near(compact.slide, px(0.)));
    }

    #[test]
    fn a_cut_title_keeps_what_fits_before_the_ellipsis() {
        let title = SharedString::from("Déjà vu again");
        let within = |count: usize| move |title: &SharedString| title.chars().count() <= count;
        assert_eq!(cut(&title, within(5)), "Déjà…");
        // a cut after a space leaves the space out
        assert_eq!(cut(&title, within(6)), "Déjà…");
        assert_eq!(cut(&title, within(7)), "Déjà v…");
        assert_eq!(cut(&title, within(0)), "…");
    }
}
