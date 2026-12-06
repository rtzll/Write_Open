//! Timed ink effects: inline marks that draw themselves in as Focus ends and sink back into
//! the text as it begins, and ghosting that spreads through a passage in reading order.

use std::{ops::Range, time::Duration};

use rune::{Easing, Tx};

use super::State;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MarkPhase {
    Reveal,
    Sink,
}

impl MarkPhase {
    /// Long enough for the last mark on screen to finish drawing and its dots to land.
    fn duration(self) -> f64 {
        match self {
            Self::Reveal => 1.1,
            Self::Sink => 0.3,
        }
    }
}

/// When a timed effect started. A handler's clock is the last drawn frame's, which is old once
/// the window has sat idle, so an effect takes its start from the first poll that sees it: that
/// poll's clock is the frame it first draws in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Start {
    Pending,
    At(f64),
}

impl Start {
    /// The start, and whether `clock` just became it.
    pub(super) fn stamp(&mut self, clock: f64) -> (f64, bool) {
        match *self {
            Self::At(start) => (start, false),
            Self::Pending => {
                *self = Self::At(clock);
                (clock, true)
            }
        }
    }
}

pub(crate) struct MarkMotion {
    pub phase: MarkPhase,
    start: Start,
}

/// A ghost or revival travelling through `range`: text the wipe has not reached keeps the
/// colour it had before the toggle.
pub(crate) struct GhostWipe {
    pub range: Range<usize>,
    pub ghosting: bool,
    pub progress: f32,
    start: Start,
}

/// Moves through the passage: quick off the mark, quick to settle.
const WIPE_EASING: Easing = Easing::cubic(0.77, 0.0, 0.175, 1.0);

impl GhostWipe {
    /// Ghosting is a keyboard action the writer repeats while revising, so the wipe stays
    /// short: a phrase takes a quarter second, the longest passage under half of one.
    fn duration(&self) -> f64 {
        (0.24 + self.range.len() as f64 * 0.0008).min(0.4)
    }
}

impl State {
    pub(crate) fn mark_phase(&self) -> Option<MarkPhase> {
        self.mark_motion.as_ref().map(|motion| motion.phase)
    }

    pub(super) fn animate_marks(&mut self, phase: MarkPhase, tx: &mut Tx) {
        self.mark_motion = Some(MarkMotion {
            phase,
            start: Start::Pending,
        });
        tx.request_poll();
    }

    /// Leave Focus from a tool that needs the workspace, drawing the marks back in.
    pub(super) fn leave_focus(&mut self, tx: &mut Tx) {
        if std::mem::take(&mut self.focus).on() {
            self.animate_marks(MarkPhase::Reveal, tx);
        }
    }

    pub(super) fn start_ghost_wipe(&mut self, range: Range<usize>, ghosting: bool, tx: &mut Tx) {
        self.ui.ghost_wipe = Some(GhostWipe {
            range,
            ghosting,
            progress: 0.0,
            start: Start::Pending,
        });
        tx.request_poll();
    }

    pub(super) fn poll_ink(&mut self, clock: f64, tx: &mut Tx) -> bool {
        let marks = self.poll_mark_motion(clock, tx);
        self.poll_ghost_wipe(clock, tx) || marks
    }

    fn poll_mark_motion(&mut self, clock: f64, tx: &mut Tx) -> bool {
        let Some(motion) = &mut self.mark_motion else {
            return false;
        };
        let (start, fresh) = motion.start.stamp(clock);
        let until = start + motion.phase.duration();
        if fresh {
            tx.wake_at(until);
        }
        let done = clock >= until;
        if done {
            self.mark_motion = None;
        }
        done
    }

    fn poll_ghost_wipe(&mut self, clock: f64, tx: &mut Tx) -> bool {
        let Some(wipe) = &mut self.ui.ghost_wipe else {
            return false;
        };
        let (start, _) = wipe.start.stamp(clock);
        let t = ((clock - start) / wipe.duration()) as f32;
        if t >= 1.0 {
            self.ui.ghost_wipe = None;
            return true;
        }
        let progress = WIPE_EASING.eval(t);
        tx.wake_after(Duration::ZERO);
        let moved = progress != wipe.progress;
        wipe.progress = progress;
        moved
    }
}
