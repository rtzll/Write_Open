use rune::Tx;

use crate::document::{ChoiceRemoval, ChoiceSource, Scope};

use super::{ADD, ALTERNATIVE_LIST, EDITOR, State, ink::Start, sounds::EditSound};

#[derive(Default)]
pub(super) struct RemovalHistory {
    undo: Vec<ChoiceRemoval>,
    redo: Vec<ChoiceRemoval>,
}

pub(crate) struct ChoiceBurst {
    pub serial: u64,
    pub rect: [f32; 4],
    pub origin: BurstOrigin,
    start: Start,
}

pub(crate) enum BurstOrigin {
    Rail,
    /// Removed inline: the outgoing words burst while the replacement waits a beat in the
    /// draft before it shows.
    Draft {
        group: u64,
        outgoing: String,
        revealed: bool,
    },
}

/// A choice the writer holds in Alternatives: pressed, then dragged to a new place. Rows wrap
/// to different heights, so it measures them all as the press begins.
pub(crate) struct ChoiceDrag {
    pub group: u64,
    pub from: usize,
    /// Each row's top and height in window points when the press began, in list order.
    pub rows: Vec<(f32, f32)>,
    /// How far the pointer has moved down since the press.
    pub dy: f32,
    /// Past the slop: a drag, not a press that wobbled.
    pub dragging: bool,
}

impl ChoiceDrag {
    /// Points the pointer travels before a press on a choice becomes a drag.
    pub const SLOP: f32 = 4.0;
    /// The list's gap between rows.
    pub const GAP: f32 = 2.0;

    /// Where the held row lands if dropped now: past every row whose middle its own middle
    /// has crossed.
    pub fn target(&self) -> usize {
        let Some(&(top, height)) = self.rows.get(self.from) else {
            return self.from;
        };
        let middle = top + height / 2.0 + self.dy;
        self.rows
            .iter()
            .enumerate()
            .filter(|&(index, &(top, height))| index != self.from && top + height / 2.0 < middle)
            .count()
    }

    /// How far row `index` sits from its place: the held row follows the pointer, and the rows
    /// it passes step aside by its height to show the gap it would fill.
    pub fn shift(&self, index: usize) -> f32 {
        if !self.dragging {
            return 0.0;
        }
        if index == self.from {
            return self.dy;
        }
        let step = self
            .rows
            .get(self.from)
            .map_or(0.0, |&(_, h)| h + Self::GAP);
        let to = self.target();
        if self.from < index && index <= to {
            -step
        } else if to <= index && index < self.from {
            step
        } else {
            0.0
        }
    }
}

pub(crate) fn draft_choice_key(id: u64) -> String {
    format!("draft-choice-burst-{id}")
}

impl ChoiceBurst {
    pub const DURATION: f64 = 0.42;
    const REVEAL_AFTER: f64 = 0.18;

    pub fn hidden_choice(&self) -> Option<u64> {
        match self.origin {
            BurstOrigin::Draft {
                group,
                revealed: false,
                ..
            } => Some(group),
            _ => None,
        }
    }

    fn reveal_at(until: f64) -> f64 {
        until - Self::DURATION + Self::REVEAL_AFTER
    }
}

impl State {
    pub fn selection_changed(&mut self) {
        if self.ui.show_alternatives {
            let selection = self.draft.selection();
            let byte = self.draft.editor.focus;
            self.ui.group = self
                .draft
                .at(byte, Some(self.scope))
                .or_else(|| {
                    self.draft.at(byte, None).inspect(|id| {
                        if let Some(group) = self.draft.find(*id) {
                            self.scope = group.scope;
                        }
                    })
                })
                .filter(|id| {
                    selection.is_empty()
                        || self.draft.find(*id).is_some_and(|a| {
                            a.range.start <= selection.start && selection.end <= a.range.end
                        })
                });
            self.reconcile_ai_suggestions();
        }
    }

    pub fn toggle_alternatives(&mut self, tx: &mut Tx) {
        if self.ui.show_alternatives {
            self.close_alternatives(tx);
        } else {
            self.open_alternatives(tx);
        }
    }

    fn close_alternatives(&mut self, tx: &mut Tx) {
        self.ui.show_alternatives = false;
        self.cancel_ai_suggestions();
        tx.focus(EDITOR, false);
    }

    pub fn open_alternatives(&mut self, tx: &mut Tx) {
        self.prepare_alternatives(tx);
        if self.ui.group.is_some() {
            tx.focus(ADD, false);
        }
    }

    /// A click on a passage's mark opens Alternatives on that passage. The caret moves into the
    /// passage, near the click when it lands under the text, and keeps the keyboard, so writing
    /// carries on.
    pub fn open_alternatives_at_mark(&mut self, id: u64, tx: &mut Tx) {
        let Some(range) = self.draft.find(id).map(|group| group.range.clone()) else {
            return;
        };
        let selection = self.draft.selection();
        if !(range.start <= selection.start && selection.end <= range.end) {
            self.draft.editor.set_caret(range.start);
        }
        self.show_mark(id, tx);
        if let Some(point) = tx.press_point() {
            let (x, y) = (point.window_x, point.window_y);
            tx.text_offset_at(EDITOR, x, y, move |s: &mut State, at, tx| {
                // Stop short of the end, where Backspace would remove the version.
                if let Some(at) = at.filter(|at| range.start <= *at && *at < range.end) {
                    s.draft.editor.set_caret(at);
                    s.show_mark(id, tx);
                }
            });
        }
    }

    /// A press in the text of a marked passage opens Alternatives on it, as a press on its mark
    /// does. Once Alternatives is open, the caret alone moves it between passages.
    pub fn open_alternatives_in_text(&mut self, byte: usize, tx: &mut Tx) {
        if self.alternatives_visible() || self.focus_mode() || !self.draft.selection().is_empty() {
            return;
        }
        if let Some(id) = self.draft.variant_at(byte) {
            self.show_mark(id, tx);
        }
    }

    fn show_mark(&mut self, id: u64, tx: &mut Tx) {
        self.prepare_alternatives(tx);
        if let Some(group) = self.draft.find(id) {
            self.scope = group.scope;
            self.ui.group = Some(id);
        }
        tx.focus(EDITOR, false);
    }

    pub(super) fn open_and_suggest(&mut self, tx: &mut Tx) {
        self.prepare_alternatives(tx);
        self.request_opencode_suggestions(tx);
    }

    fn prepare_alternatives(&mut self, tx: &mut Tx) {
        let selection = self.draft.selection();
        let byte = self.draft.editor.focus;
        let current = if selection.is_empty() {
            self.draft.at(byte, None)
        } else {
            self.draft
                .alternatives()
                .iter()
                .find(|a| a.range == selection && a.choices.len() > 1)
                .map(|a| a.id)
        };
        let scope = current
            .and_then(|id| self.draft.find(id).map(|a| a.scope))
            .unwrap_or_else(|| {
                if selection.is_empty() {
                    self.scope
                } else {
                    Scope::infer(self.draft.editor.selected())
                }
            });
        if !self.alternatives_visible() {
            self.warm_up_opencode();
        }
        self.ui.show_alternatives = true;
        self.leave_focus(tx);
        self.scope = scope;
        self.ui.group = current.or_else(|| self.group_selection());
        self.ui.new_choice.clear();
        self.reconcile_ai_suggestions();
    }

    fn group_selection(&mut self) -> Option<u64> {
        let selection = self.draft.selection();
        let range = if selection.is_empty() {
            self.scope
                .at(&self.draft.editor.text, self.draft.editor.focus)
        } else {
            selection
        };
        self.draft.group(range, self.scope)
    }

    pub fn set_scope(&mut self, scope: Scope) {
        let caret = self.draft.editor.focus;
        let selection = self.draft.selection();
        self.ui.group = self.draft.at(caret, Some(scope)).or_else(|| {
            let range =
                if selection.is_empty() || scope != Scope::infer(self.draft.editor.selected()) {
                    let byte = if selection.is_empty() {
                        caret
                    } else {
                        selection.start
                    };
                    scope.at(&self.draft.editor.text, byte)
                } else {
                    selection
                };
            self.draft.group(range, scope)
        });
        self.scope = scope;
        self.ui.new_choice.clear();
        self.reconcile_ai_suggestions();
    }

    pub fn choose(&mut self, id: u64, index: usize, tx: &mut Tx) {
        self.apply_choice(id, index, false, tx);
    }

    fn apply_choice(&mut self, id: u64, index: usize, keep_selection: bool, tx: &mut Tx) {
        if self.draft.choose(id, index, keep_selection) {
            self.draft_changed(tx);
            self.play_edit_sound(EditSound::Alternative, tx);
            if self.ui.show_alternatives && self.ui.group == Some(id) {
                tx.scroll_into_view_in(ALTERNATIVE_LIST, format!("choice-{index}"));
            }
        }
    }

    /// Move a choice to a new place in its list; the draft keeps the version it shows.
    pub fn move_alternative(&mut self, id: u64, from: usize, to: usize, tx: &mut Tx) -> bool {
        if !self.draft.move_choice(id, from, to) {
            return false;
        }
        self.changed(tx);
        tx.instant();
        true
    }

    pub fn remove_alternative(
        &mut self,
        id: u64,
        index: usize,
        fallback: usize,
        tx: &mut Tx,
    ) -> bool {
        let Some(removal) = self.draft.remove_choice(id, index, fallback) else {
            return false;
        };
        let history = &mut self.ui.removal_history;
        let depth = if self.draft.editor.text.len() > 128 * 1024 {
            1
        } else {
            16
        };
        let drop_count = (history.undo.len() + 1).saturating_sub(depth);
        history.undo.drain(..drop_count);
        history.undo.push(removal);
        history.redo.clear();
        if self.ui.group == Some(id) {
            self.cancel_ai_suggestions();
        }
        self.record_draft_change(tx);
        self.play_edit_sound(EditSound::RemoveAlternative, tx);
        tx.instant();
        true
    }

    pub(super) fn remove_inline_alternative(&mut self, id: u64, tx: &mut Tx) -> bool {
        let Some(group) = self.draft.find(id).filter(|group| group.choices.len() > 1) else {
            return false;
        };
        let index = group.selected;
        let outgoing = group.choices[index].text.clone();
        let fallback = if index == 0 { 1 } else { index - 1 };
        if self.remove_alternative(id, index, fallback, tx) {
            self.burst_choice(
                draft_choice_key(id),
                BurstOrigin::Draft {
                    group: id,
                    outgoing,
                    revealed: false,
                },
                (220.0, f32::INFINITY),
                tx,
            );
            return true;
        }
        false
    }

    pub(super) fn undo_alternative_removal(&mut self, redo: bool, tx: &mut Tx) -> bool {
        let RemovalHistory { undo, redo: undone } = &mut self.ui.removal_history;
        let (from, to) = if redo { (undone, undo) } else { (undo, undone) };
        let Some(mut removal) = from.pop() else {
            return false;
        };
        self.draft.replay_choice_removal(&mut removal);
        to.push(removal);
        self.record_draft_change(tx);
        tx.instant();
        true
    }

    pub fn burst_choice(&self, key: String, origin: BurstOrigin, size: (f32, f32), tx: &mut Tx) {
        let (width, height) = size;
        let serial = self.revision.edit;
        tx.read_presented(key, move |s: &mut Self, drawn, tx| {
            if let Some(([x, y, w, h], opacity)) = drawn
                && opacity > 0.0
                && width.min(w) > 0.0
                && height.min(h) > 0.0
            {
                s.ui.choice_burst = Some(ChoiceBurst {
                    serial,
                    rect: [x, y, width.min(w), height.min(h)],
                    origin,
                    start: Start::Pending,
                });
                tx.request_poll();
            }
        });
    }

    pub(super) fn poll_choice_burst(&mut self, clock: f64, tx: &mut Tx) -> bool {
        let Some(burst) = &mut self.ui.choice_burst else {
            return false;
        };
        let (start, fresh) = burst.start.stamp(clock);
        let until = start + ChoiceBurst::DURATION;
        if fresh {
            if burst.hidden_choice().is_some() {
                tx.wake_at(ChoiceBurst::reveal_at(until));
            }
            tx.wake_at(until);
        }
        if clock >= until {
            self.ui.choice_burst = None;
            return true;
        }
        match &mut burst.origin {
            BurstOrigin::Draft { revealed, .. }
                if !*revealed && clock >= ChoiceBurst::reveal_at(until) =>
            {
                *revealed = true;
                true
            }
            _ => false,
        }
    }

    pub fn cycle(&mut self, id: u64, delta: isize, tx: &mut Tx) -> bool {
        let Some(group) = self.draft.find(id).filter(|a| a.choices.len() > 1) else {
            return false;
        };
        let index =
            (group.selected as isize + delta).rem_euclid(group.choices.len() as isize) as usize;
        self.apply_choice(id, index, true, tx);
        true
    }

    pub(super) fn ensure_group(&mut self) -> Option<u64> {
        let id = self
            .ui
            .group
            .filter(|id| self.draft.find(*id).is_some())
            .or_else(|| self.group_selection());
        self.ui.group = id;
        id
    }

    pub fn add_alternative(&mut self, tx: &mut Tx) {
        if self.consume_ai_trigger(tx) {
            return;
        }
        let Some(id) = self.ensure_group() else {
            return;
        };
        let Some(index) = self
            .draft
            .add_choice(id, &self.ui.new_choice.text, ChoiceSource::Writer)
        else {
            return;
        };
        self.choose(id, index, tx);
        self.ui.new_choice.clear();
        tx.focus(ADD, false);
    }

    pub fn alternative_input_changed(&mut self, tx: &mut Tx) {
        self.consume_ai_trigger(tx);
    }

    fn consume_ai_trigger(&mut self, tx: &mut Tx) -> bool {
        if !self.opencode_enabled()
            || !matches!(
                self.ui.new_choice.text.trim(),
                "??" | "？？" | "?？" | "？?"
            )
        {
            return false;
        }
        self.ui.new_choice.clear();
        self.request_opencode_suggestions(tx);
        true
    }
}

#[cfg(test)]
mod tests;
