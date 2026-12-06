use std::ops::Range;

use rune::{Chord, ChordKey, ChordMod, KeyEvent, PointerEvent, Tx};

use super::{EDITOR, Overlay, State, shortcuts};

#[derive(Clone, Copy)]
pub(crate) enum WritingAction {
    Alternatives,
    Suggest,
    Ghost,
    Stash,
}

impl WritingAction {
    pub(crate) const ALL: [Self; 4] = [Self::Alternatives, Self::Suggest, Self::Ghost, Self::Stash];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Alternatives => "Alternatives for selection",
            Self::Suggest => "Suggest alternatives",
            Self::Ghost => "Ghost it",
            Self::Stash => "Stash this in Overflow",
        }
    }

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Alternatives => "writing-alternatives",
            Self::Suggest => "writing-suggest",
            Self::Ghost => "writing-ghost",
            Self::Stash => "writing-stash",
        }
    }

    pub(crate) fn chord(self) -> Chord {
        let key = match self {
            Self::Alternatives => 'a',
            Self::Suggest => 'g',
            Self::Ghost => '/',
            Self::Stash => 'x',
        };
        let chord = Chord::new(ChordKey::Char(key)).with(ChordMod::Ctrl);
        if matches!(self, Self::Ghost) {
            chord
        } else {
            chord.with(ChordMod::Shift)
        }
    }

    pub(crate) fn shortcut_label(self) -> String {
        shortcuts::label(self.chord())
    }

    pub(super) fn from_key(event: &KeyEvent, tx: &Tx) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|action| action.chord().matches_tx(event, tx))
    }

    pub(crate) fn enabled(self, state: &State) -> bool {
        let selection = state.draft.editor.selected();
        let has_selection = !selection.trim().is_empty();
        match self {
            Self::Alternatives | Self::Suggest => !state.draft.editor.text.trim().is_empty(),
            Self::Ghost => has_selection || state.ghost_targeted(),
            Self::Stash => has_selection,
        }
    }
}

impl State {
    pub fn toggle_ghost(&mut self, range: Range<usize>, tx: &mut Tx) {
        let (target, ghosting) = self.draft.ghost_target(range.clone());
        if self.draft.toggle_ghost(range) {
            self.changed(tx);
            self.start_ghost_wipe(target, ghosting, tx);
            tx.focus(EDITOR, false);
        }
    }

    pub(crate) fn ghost_targeted(&self) -> bool {
        self.draft.ghost_at(&self.draft.selection()).is_some()
    }

    pub(crate) fn open_writing_menu(&mut self, point: PointerEvent, tx: &mut Tx) {
        self.set_overlay(Some(Overlay::WritingMenu(point.window())));
        tx.instant();
        if self.draft.selection().is_empty() && !tx.by_keys() {
            tx.text_offset_at(
                EDITOR,
                point.window_x,
                point.window_y,
                |s: &mut State, at, _| {
                    if let Some(at) = at {
                        s.draft.editor.set_caret(at);
                        s.selection_changed();
                    }
                },
            );
        }
    }

    pub(crate) fn close_writing_menu(&mut self, tx: &mut Tx) {
        if self.writing_menu().is_some() {
            self.set_overlay(None);
            tx.focus(EDITOR, false);
        }
    }

    pub(crate) fn run_writing_action(&mut self, action: WritingAction, tx: &mut Tx) {
        self.close_writing_menu(tx);
        match action {
            WritingAction::Alternatives => self.open_alternatives(tx),
            WritingAction::Suggest => self.open_and_suggest(tx),
            WritingAction::Ghost => self.toggle_ghost(self.draft.selection(), tx),
            WritingAction::Stash => self.stash(self.draft.selection(), tx),
        }
    }
}
