//! Opens the player as a phone with a song loaded is turned on its side, and closes it again as
//! the phone is turned upright.

use std::time::{Duration, Instant};

use gpui::{Context, Pixels, Window};
use input::{CHECKLIST_CONTEXT, COVER_VIEWER_CONTEXT, POWERBAR_CONTEXT};
use router::{Destination, back, navigate};

use super::Root;

/// How long after the keyboard was last up a turn still counts as made while typing. Android can
/// put it away before the window turns.
const TYPED: Duration = Duration::from_secs(1);

/// How the phone was held in the last frame, and whether turning it opened the player.
#[derive(Default)]
pub(super) struct Turn {
    /// Whether the phone lay on its side, `None` until the first frame. An app opened on its
    /// side has not been turned.
    side: Option<bool>,
    /// When the keyboard was last up.
    typed: Option<Instant>,
    /// Whether the player on show opened by a turn, so that turning back closes it.
    opened: bool,
}

/// What a turn asks for.
#[derive(Debug, PartialEq)]
enum Move {
    Open,
    Close,
}

impl Turn {
    /// Takes in a frame: whether the phone lies on its `side`, the player is on show and the
    /// keyboard is up.
    fn follow(&mut self, side: bool, playing: bool, typing: bool, now: Instant) -> Option<Move> {
        // A player closed by hand stays closed, and one opened by hand is not the turn's.
        self.opened &= playing;
        if typing {
            self.typed = Some(now);
        }
        if self.side.replace(side).is_none_or(|was| was == side) {
            return None;
        }
        let typed = self.typed.is_some_and(|typed| now - typed < TYPED);
        match side {
            true => (!playing && !typed).then_some(Move::Open),
            false => std::mem::take(&mut self.opened).then_some(Move::Close),
        }
    }
}

impl Root {
    /// Follows how the phone is held, once a frame.
    pub(super) fn follow_turn(&mut self, window: &Window, cx: &mut Context<Self>) {
        if host::form_factor() != host::FormFactor::Phone {
            return;
        }
        let playing = router::trail(cx).read(cx).current() == Destination::Fullscreen;
        let typing = window.insets().ime.bottom > Pixels::ZERO;
        let side = !ui::touch::phone_layout(window);
        match self.turn.follow(side, playing, typing, Instant::now()) {
            Some(Move::Open) => cx.defer_in(window, |this, window, cx| {
                if this.free_to_turn(window, cx) {
                    navigate(Destination::Fullscreen, cx);
                    this.turn.opened = true;
                }
            }),
            Some(Move::Close) => cx.defer_in(window, |_, _, cx| back(cx)),
            None => {}
        }
    }

    /// Whether the player may take the page's place: a song is loaded, and nothing on show is
    /// halfway through, such as a setting, a menu or a dialog.
    fn free_to_turn(&self, window: &Window, cx: &Context<Self>) -> bool {
        let page = router::trail(cx).read(cx).current();
        // A search field keeps the focus once its keyboard has gone, and does not count.
        let busy = window.context_stack().iter().any(|context| {
            [
                ui::FORM_CONTEXT,
                COVER_VIEWER_CONTEXT,
                POWERBAR_CONTEXT,
                CHECKLIST_CONTEXT,
            ]
            .iter()
            .any(|open| context.contains(open))
        });
        !self.signing_in
            && self.playback.read(cx).has_shown_track(cx)
            && !page.in_settings()
            && page != Destination::Customize
            && !ui::menu_open(cx)
            && !ui::dialog_open(cx)
            && !busy
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_player_the_turn_opened_closes_with_it() {
        let now = Instant::now();
        let mut turn = Turn::default();
        assert_eq!(turn.follow(false, false, false, now), None);
        assert_eq!(turn.follow(true, false, false, now), Some(Move::Open));
        turn.opened = true;
        assert_eq!(turn.follow(true, true, false, now), None);
        assert_eq!(turn.follow(false, true, false, now), Some(Move::Close));

        // Closed by hand on its side, then opened by hand: turning back leaves it.
        turn.follow(true, false, false, now);
        turn.opened = true;
        turn.follow(true, false, false, now);
        turn.follow(true, true, false, now);
        assert_eq!(turn.follow(false, true, false, now), None);
    }

    #[test]
    fn a_start_on_its_side_or_a_turn_while_typing_opens_nothing() {
        let now = Instant::now();
        assert_eq!(Turn::default().follow(true, false, false, now), None);

        let mut turn = Turn::default();
        turn.follow(false, false, true, now);
        let soon = now + TYPED / 2;
        assert_eq!(turn.follow(true, false, false, soon), None);
        turn.follow(false, false, false, soon);
        assert_eq!(
            turn.follow(true, false, false, now + TYPED * 2),
            Some(Move::Open)
        );
    }
}
