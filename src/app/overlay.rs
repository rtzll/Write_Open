//! The one floating surface over the workspace: Help, the writing menu or AI Settings.

use rune::{PointerPress, Tx};

use super::{EDITOR, State, ai_settings::AiPanel};

pub(crate) enum Overlay {
    Help,
    /// The context menu, opened where the writer pressed.
    WritingMenu(PointerPress),
    AiSettings(Box<AiPanel>),
}

impl State {
    /// Replace the overlay. Leaving AI Settings stops the requests it started.
    pub(super) fn set_overlay(&mut self, overlay: Option<Overlay>) {
        if let Some(panel) = self.ai_panel() {
            self.ai_settings.stop(panel);
        }
        self.overlay = overlay;
    }

    pub fn help_open(&self) -> bool {
        matches!(self.overlay, Some(Overlay::Help))
    }

    pub fn open_help(&mut self, _: &mut Tx) {
        self.set_overlay(Some(Overlay::Help));
    }

    pub fn close_help(&mut self, tx: &mut Tx) {
        if self.help_open() {
            self.set_overlay(None);
        }
        tx.focus(EDITOR, false);
    }

    pub(crate) fn writing_menu(&self) -> Option<PointerPress> {
        match self.overlay {
            Some(Overlay::WritingMenu(point)) => Some(point),
            _ => None,
        }
    }

    pub(crate) fn ai_panel(&self) -> Option<&AiPanel> {
        match &self.overlay {
            Some(Overlay::AiSettings(panel)) => Some(&**panel),
            _ => None,
        }
    }

    pub(crate) fn ai_panel_mut(&mut self) -> Option<&mut AiPanel> {
        match &mut self.overlay {
            Some(Overlay::AiSettings(panel)) => Some(&mut **panel),
            _ => None,
        }
    }
}
