use rune::{Chord, ChordKey, ChordMod, Key, KeyEvent, KeyPlatform, Mods, Tx};

use super::{ADD, ALTERNATIVE_LIST, EDITOR, State, WritingAction};

pub(crate) const NEW_DRAFT: Chord = primary('n');
pub(crate) const OPEN_DRAFT: Chord = primary('o');
pub(crate) const SAVE: Chord = primary('s');
pub(crate) const SAVE_AS: Chord = primary_shift('s');
pub(crate) const TOGGLE_OVERFLOW: Chord = primary_shift('o');
pub(crate) const TOGGLE_LAB: Chord = primary_shift('l');
pub(crate) const TOGGLE_FOCUS: Chord = primary_shift('f');
pub(crate) const HELP: Chord = primary('/');
pub(crate) const AI_SETTINGS: Chord = primary(',');
pub(crate) const INSERT_OVERFLOW: Chord = Chord::new(ChordKey::Enter).with(ChordMod::Ctrl);

const fn primary(key: char) -> Chord {
    Chord::new(ChordKey::Char(key)).with(ChordMod::Primary)
}

const fn primary_shift(key: char) -> Chord {
    primary(key).with(ChordMod::Shift)
}

type Action = fn(&mut State, &mut Tx);

const WORKSPACE: &[(Chord, Action)] = &[
    (NEW_DRAFT, State::new_draft),
    (OPEN_DRAFT, State::open_draft),
    (SAVE, State::save_current),
    (SAVE_AS, State::save_as),
    (TOGGLE_OVERFLOW, State::toggle_overflow),
    (TOGGLE_LAB, State::toggle_lab),
    (TOGGLE_FOCUS, State::toggle_focus),
    (primary_shift('a'), |s, tx| {
        s.run_writing_action(WritingAction::Alternatives, tx)
    }),
    (primary_shift('g'), |s, tx| {
        s.run_writing_action(WritingAction::Ghost, tx)
    }),
    (primary_shift('j'), |s, tx| {
        s.run_writing_action(WritingAction::Stash, tx)
    }),
];

/// Use Rune's keycaps with readable modifier names for the app's plain-text hints.
pub(crate) fn label(chord: Chord) -> String {
    let mut keys = chord.keycaps_on(KeyPlatform::Mac);
    if let Some(command) = keys.iter().position(|key| key == "⌘") {
        keys[..=command].rotate_right(1);
    }
    keys.iter()
        .map(|key| match key.as_str() {
            "⌘" => "Cmd",
            "⌃" => "Ctrl",
            "⌥" => "Option",
            "⇧" => "Shift",
            "↩" => "Enter",
            other => other,
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// Backspace at the end of an alternative removes it. Held down, its repeats would go on to
/// delete the text the alternative left behind, so they are spent until the key is let go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Backspace {
    #[default]
    Free,
    HeldAfterRemoval,
}

impl Backspace {
    /// Whether to drop this key event. Any fresh press frees Backspace again.
    fn swallows(&mut self, backspace: bool, repeat: bool) -> bool {
        if !repeat {
            *self = Self::Free;
        }
        backspace && *self == Self::HeldAfterRemoval
    }
}

impl State {
    pub fn key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        let backspace = event.key == Key::Backspace && event.mods == Mods::default();
        if self.ui.backspace.swallows(backspace, tx.key_repeat()) {
            return true;
        }
        // Rune owns Undo and Redo. Remember the command so the input-change hook can
        // restore the alternative ranges associated with the resulting text.
        self.ui.undo_key = tx.focused() == Some(EDITOR) && event.is_command('z');

        if self.needs_save_confirmation() {
            return false;
        }
        if AI_SETTINGS.matches_tx(event, tx) {
            self.open_ai_settings(tx);
            return true;
        }
        if self.ai_panel().is_some() {
            return false;
        }
        if self.writing_menu().is_none() && HELP.matches_tx(event, tx) {
            if self.help_open() {
                self.close_help(tx);
            } else {
                self.open_help(tx);
            }
            tx.instant();
            return true;
        }
        if self.help_open() {
            return false;
        }
        if (tx.focused() == Some(EDITOR) || self.writing_menu().is_some())
            && let Some(action) = WritingAction::from_key(event, tx)
        {
            if action.enabled(self) {
                self.run_writing_action(action, tx);
                tx.instant();
            }
            return true;
        }
        if self.writing_menu().is_some() {
            return false;
        }
        if event.is_command('z')
            && (tx.focused() == Some(EDITOR) || tx.focus_within(ALTERNATIVE_LIST))
            && self.undo_alternative_removal(event.mods.shift, tx)
        {
            self.ui.undo_key = false;
            return true;
        }

        // Modal Escape belongs to Rune. This handles the workbench's non-modal tools.
        if event.key == Key::Escape {
            return !self.lab_visible() && self.dismiss_tool(tx);
        }
        if backspace
            && !tx.key_repeat()
            && !self.focus_mode()
            && tx.focused() == Some(EDITOR)
            && self.draft.selection().is_empty()
            && let Some(id) = self.draft.variant_ending_at(
                self.draft.editor.focus,
                self.ui.group.filter(|_| self.alternatives_visible()),
            )
            && self.remove_inline_alternative(id, tx)
        {
            self.ui.backspace = Backspace::HeldAfterRemoval;
            return true;
        }
        if let Some((id, direction)) = self.arrow_variant(event, tx)
            && self.cycle(id, direction, tx)
        {
            if tx.focused() != Some(EDITOR) && !tx.text_focused() {
                tx.focus(EDITOR, false);
            }
            tx.instant();
            return true;
        }
        let Some((_, action)) = WORKSPACE
            .iter()
            .find(|(chord, _)| chord.matches_tx(event, tx))
        else {
            return false;
        };
        action(self, tx);
        tx.instant();
        true
    }

    fn arrow_variant(&self, event: &KeyEvent, tx: &Tx) -> Option<(u64, isize)> {
        if self.focus_mode()
            || tx.focus_within(ALTERNATIVE_LIST)
            || event.mods.shift
            || event.mods.cmd
            || event.mods.ctrl
            || event.mods.logo
        {
            return None;
        }
        let (direction, vertical) = match event.key {
            Key::Left => (-1, false),
            Key::Right => (1, false),
            Key::Up => (-1, true),
            Key::Down => (1, true),
            _ => return None,
        };
        let id = if event.mods.alt {
            self.draft
                .variant_at(self.draft.editor.focus)
                .filter(|_| tx.focused() == Some(EDITOR))
        } else {
            self.ui.hover.or(self
                .ui
                .group
                .filter(|_| vertical && tx.focused() == Some(ADD)))
        }?;
        Some((id, direction))
    }
}

#[cfg(test)]
mod tests;
