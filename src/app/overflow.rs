use std::ops::Range;

use rune::{KeyEvent, Live, Tx};

use super::{EDITOR, OVERFLOW, State, shortcuts::INSERT_OVERFLOW, sounds::EditSound};

/// Notes on their way from Overflow to the draft.
pub enum OverflowDrag {
    /// Pressed but not yet moved far enough to be a drag, so a release drops nothing.
    Pressed { text: String },
    /// Moved past the threshold: a preview follows the pointer and a release drops the notes.
    Dragging { text: String, at: Live<[f32; 2]> },
}

impl State {
    pub fn toggle_overflow(&mut self, tx: &mut Tx) {
        self.ui.show_overflow = self.focus_mode() || !self.ui.show_overflow;
        self.leave_focus(tx);
        tx.focus(
            if self.ui.show_overflow {
                OVERFLOW
            } else {
                EDITOR
            },
            false,
        );
    }

    pub fn stash(&mut self, range: Range<usize>, tx: &mut Tx) {
        let Some(value) = self
            .draft
            .editor
            .text
            .get(range.clone())
            .filter(|s| !s.trim().is_empty())
        else {
            return;
        };
        let prefix = if self.draft.overflow.text.trim().is_empty() {
            ""
        } else {
            "\n\n"
        };
        let value = format!("{prefix}{value}");
        if !self.draft.replace(range, "") {
            return;
        }
        self.draft
            .overflow
            .set_caret(self.draft.overflow.text.len());
        self.draft.overflow.insert(&value);
        self.ui.show_overflow = true;
        self.leave_focus(tx);
        self.draft_changed(tx);
        self.play_edit_sound(EditSound::Overflow, tx);
        tx.focus(EDITOR, false);
    }

    pub fn insert_overflow(&mut self, tx: &mut Tx) {
        if let Some(value) = self.overflow_text() {
            self.insert_overflow_at(self.draft.selection(), value.to_owned(), tx);
        }
    }

    pub fn overflow_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if !INSERT_OVERFLOW.matches_tx(event, tx) {
            return false;
        }
        self.insert_overflow(tx);
        tx.instant();
        true
    }

    pub fn insert_overflow_newline(&mut self, tx: &mut Tx) {
        self.draft.overflow.insert("\n");
        self.changed(tx);
        tx.instant();
    }

    pub fn overflow_text(&self) -> Option<&str> {
        let selection = self.draft.overflow.selected();
        let value = if selection.is_empty() {
            self.draft.overflow.text.trim()
        } else {
            selection
        };
        (!value.is_empty()).then_some(value)
    }

    pub fn insert_overflow_at(&mut self, range: Range<usize>, value: String, tx: &mut Tx) {
        if self.draft.replace(range, &value) {
            self.draft_changed(tx);
            self.play_edit_sound(EditSound::Overflow, tx);
            tx.focus(EDITOR, false);
        }
    }
}
