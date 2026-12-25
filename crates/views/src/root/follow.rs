//! Where the finger of a back gesture is in each frame. Android reports it once a refresh, from
//! its own thread and close to the moment a frame begins, so a page that took each report as it
//! came would stand still in one frame and move twice as far in the next.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use gpui::Pixels;

/// How long before the frame the finger is looked up, as gpui-mobile does for touches.
const LATENCY: Duration = Duration::from_millis(5);
/// How long without a report means that the finger rests.
const REST: Duration = Duration::from_millis(34);
/// The reports kept, enough for the two around the time a frame looks up.
const KEPT: usize = 4;

/// How far along the gesture is, from 0 to 1, and where the finger is down the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Place {
    pub(super) progress: f32,
    pub(super) y: Pixels,
}

/// The latest reports of one back gesture.
#[derive(Default)]
pub(super) struct Finger {
    /// Oldest first.
    reports: VecDeque<(Instant, Place)>,
    shown: Option<Place>,
}

impl Finger {
    /// Takes in where the finger was at `time`.
    pub(super) fn report(&mut self, time: Instant, place: Place) {
        // The system can report twice in one refresh, and the later one counts.
        if let Some((last, held)) = self.reports.back_mut()
            && time <= *last
        {
            *held = place;
            return;
        }
        if self.reports.len() == KEPT {
            self.reports.pop_front();
        }
        self.reports.push_back((time, place));
    }

    /// Where the finger is in the frame drawn for `frame_time`. `None` before the first report.
    pub(super) fn at(&mut self, frame_time: Instant) -> Option<Place> {
        let place = self.look_up(frame_time.checked_sub(LATENCY)?)?;
        self.shown = Some(place);
        Some(place)
    }

    /// Whether the finger has moved further than the last frame showed.
    pub(super) fn is_behind(&self) -> bool {
        self.reports.back().map(|(_, place)| *place) != self.shown
    }

    fn look_up(&self, at: Instant) -> Option<Place> {
        let (newest, last) = *self.reports.back()?;
        let after = self.reports.iter().position(|(time, _)| *time > at);
        let (from, to, at) = match after {
            Some(0) => return Some(self.reports[0].1),
            Some(after) => (self.reports[after - 1], self.reports[after], at),
            // The report for this refresh is still on its way, so the finger is taken to go on as
            // it did, for half the time between two reports at most.
            None => {
                let Some(before) = self.reports.iter().rev().nth(1).copied() else {
                    return Some(last);
                };
                let apart = newest.duration_since(before.0);
                if at.duration_since(newest) > REST || apart > REST {
                    return Some(last);
                }
                (before, (newest, last), at.min(newest + apart / 2))
            }
        };
        let part = at.duration_since(from.0).as_secs_f32()
            / to.0.duration_since(from.0).as_secs_f32().max(f32::EPSILON);
        Some(Place {
            progress: (from.1.progress + (to.1.progress - from.1.progress) * part).clamp(0., 1.),
            y: from.1.y + (to.1.y - from.1.y) * part,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::px;

    const FRAME: Duration = Duration::from_nanos(8_333_333);

    fn place(progress: f32) -> Place {
        Place {
            progress,
            y: px(400.),
        }
    }

    #[test]
    fn a_steady_finger_moves_the_page_evenly_whether_a_report_makes_its_frame_or_not() {
        let start = Instant::now();
        let mut finger = Finger::default();
        let mut late = None;
        let mut shown = Vec::new();
        for n in 0..40u32 {
            let refresh = start + FRAME * n;
            if let Some((time, place)) = late.take() {
                finger.report(time, place);
            }
            let report = (refresh, place(n as f32 * 0.02));
            match n % 3 {
                0 => late = Some(report),
                _ => finger.report(report.0, report.1),
            }
            shown.extend(finger.at(refresh).map(|place| place.progress));
        }
        for pair in shown[4..].windows(2) {
            let step = pair[1] - pair[0];
            assert!((step - 0.02).abs() < 0.001, "{shown:?}");
        }
    }

    #[test]
    fn a_finger_that_rests_ends_up_where_it_is() {
        let start = Instant::now();
        let mut finger = Finger::default();
        finger.report(start, place(0.));
        finger.report(start + FRAME, place(0.1));
        let mut frame = 1;
        while finger.is_behind() {
            finger.at(start + FRAME * frame);
            frame += 1;
            assert!(frame < 10, "still behind after {frame} frames");
        }
        assert_eq!(finger.shown, Some(place(0.1)));
    }
}
