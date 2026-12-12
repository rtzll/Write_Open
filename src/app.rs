use rune::{TextEdit, Tx};

use crate::{
    document::{Draft, Scope, word_count},
    lab::Preview,
    opencode::SuggestError,
};

mod ai_settings;
mod ai_suggestions;
mod alternatives;
mod demo;
mod file_worker;
mod files;
mod ink;
mod overflow;
mod overlay;
mod review;
pub(crate) mod shortcuts;
mod sounds;
mod writing;

use ai_settings::AiSettings;
pub(crate) use ai_settings::{Connection, DEFAULT_MODEL, ModelTest};
use ai_suggestions::AiSuggestions;
use alternatives::RemovalHistory;
pub(crate) use alternatives::{BurstOrigin, ChoiceBurst, ChoiceDrag, draft_choice_key};
pub(crate) use demo::SCENES;
#[cfg(test)]
pub(crate) use demo::{SAMPLE, sample_trim_preview};
use file_worker::{DraftRevision, FileWorker};
pub(crate) use files::Origin;
use files::{FileFlow, Recovery};
pub(crate) use ink::MarkPhase;
use ink::{GhostWipe, MarkMotion};
pub(crate) use overflow::OverflowDrag;
pub(crate) use overlay::Overlay;
use review::AiReview;
pub(crate) use review::{
    LAB_FINDING, LAB_GUIDE_BACK, LAB_GUIDE_OPEN, LAB_REQUEST_BACK, LAB_TRIGGER, Lab, LabPage,
};
use shortcuts::Backspace;
use sounds::SoundEffects;
pub(crate) use writing::WritingAction;

pub const EDITOR: &str = "draft-editor";
pub const SCROLLER: &str = "draft-scroll";
pub const OVERFLOW: &str = "overflow-editor";
pub const ADD: &str = "add-alternative";
pub const ALTERNATIVE_LIST: &str = "alternative-list";

#[derive(Clone, Copy)]
pub(crate) enum AiNotice {
    Message(&'static str),
    Failure(SuggestError),
}

impl AiNotice {
    pub fn message(self) -> &'static str {
        match self {
            Self::Message(message) => message,
            Self::Failure(error) => error.message(),
        }
    }

    pub fn settings_action(self) -> Option<&'static str> {
        match self {
            Self::Failure(SuggestError::Unavailable | SuggestError::Unsupported) => {
                Some("Set up AI")
            }
            Self::Failure(
                SuggestError::ModelUnavailable
                | SuggestError::ProviderDenied
                | SuggestError::ProviderRejected
                | SuggestError::RateLimited,
            ) => Some("Choose model"),
            Self::Failure(SuggestError::RequestFailed | SuggestError::InvalidResponse) => {
                Some("AI Settings")
            }
            _ => None,
        }
    }
}

/// Focus hides the tools around the page. On a first launch it also says how to bring them
/// back, until the writer does anything.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Focus {
    #[default]
    Off,
    On {
        hint: bool,
    },
}

impl Focus {
    pub fn on(self) -> bool {
        matches!(self, Self::On { .. })
    }

    fn drop_hint(&mut self) {
        if let Self::On { hint } = self {
            *hint = false;
        }
    }
}

pub struct State {
    pub draft: Draft,
    pub origin: Origin,
    /// The revision the draft's file holds, if any does: the draft is dirty past it.
    saved: Option<DraftRevision>,
    pub ui: DraftUi,
    pub overlay: Option<Overlay>,
    pub focus: Focus,
    pub scope: Scope,
    mark_motion: Option<MarkMotion>,
    pub(crate) ai_settings: AiSettings,
    ai: AiSuggestions,
    ai_review: AiReview,
    sounds: SoundEffects,
    flow: FileFlow,
    pub error: Option<String>,
    recovery: Option<Recovery>,
    file_worker: Option<FileWorker>,
    open_serial: u64,
    revision: DraftRevision,
}

/// What the workspace shows and remembers about the open draft. Installing another draft
/// starts it afresh.
pub struct DraftUi {
    pub show_alternatives: bool,
    pub show_overflow: bool,
    pub overflow_drag: Option<OverflowDrag>,
    pub lab: Lab,
    pub group: Option<u64>,
    pub hover: Option<u64>,
    pub new_choice: TextEdit,
    pub(crate) choice_burst: Option<ChoiceBurst>,
    pub(crate) choice_drag: Option<ChoiceDrag>,
    pub(crate) ghost_wipe: Option<GhostWipe>,
    removal_history: RemovalHistory,
    backspace: Backspace,
    undo_key: bool,
}

impl Default for DraftUi {
    fn default() -> Self {
        Self {
            show_alternatives: false,
            show_overflow: false,
            overflow_drag: None,
            lab: Lab::Closed,
            group: None,
            hover: None,
            // An empty `TextEdit::default()` has no paragraph to type into.
            new_choice: TextEdit::new(""),
            choice_burst: None,
            choice_drag: None,
            ghost_wipe: None,
            removal_history: RemovalHistory::default(),
            backspace: Backspace::Free,
            undo_key: false,
        }
    }
}

impl State {
    fn new(draft: Draft) -> Self {
        Self {
            draft,
            origin: Origin::Untitled,
            saved: Some(DraftRevision::default()),
            ui: DraftUi::default(),
            overlay: None,
            focus: Focus::Off,
            scope: Scope::Word,
            mark_motion: None,
            ai_settings: AiSettings::default(),
            ai: AiSuggestions::default(),
            ai_review: AiReview::default(),
            sounds: SoundEffects::default(),
            flow: FileFlow::Idle,
            error: None,
            recovery: None,
            file_worker: None,
            open_serial: 0,
            revision: DraftRevision::default(),
        }
    }

    pub fn changed(&mut self, tx: &mut Tx) {
        self.ui.removal_history = RemovalHistory::default();
        self.record_change(tx);
    }

    fn record_change(&mut self, tx: &mut Tx) {
        self.focus.drop_hint();
        self.revision.edit = self.revision.edit.wrapping_add(1);
        self.error = None;
        self.schedule_save(tx);
    }

    fn draft_changed(&mut self, tx: &mut Tx) {
        self.ui.removal_history = RemovalHistory::default();
        self.record_draft_change(tx);
    }

    fn record_draft_change(&mut self, tx: &mut Tx) {
        self.ui.choice_burst = None;
        self.ui.ghost_wipe = None;
        self.ui.lab.take_preview();
        self.cancel_lab_request();
        self.reconcile_ai_suggestions();
        self.record_change(tx);
    }

    pub fn input_changed(&mut self, tx: &mut Tx) {
        let undoing = std::mem::take(&mut self.ui.undo_key);
        self.draft.sync_input(undoing);
        self.draft_changed(tx);
    }

    pub fn insert_draft_newline(&mut self, tx: &mut Tx) {
        self.draft.editor.insert("\n");
        self.input_changed(tx);
        self.selection_changed();
        tx.instant();
    }

    pub fn focus_mode(&self) -> bool {
        self.focus.on()
    }

    pub fn alternatives_visible(&self) -> bool {
        self.ui.show_alternatives && !self.focus_mode()
    }

    pub fn overflow_visible(&self) -> bool {
        self.ui.show_overflow && !self.focus_mode()
    }

    pub fn visible_preview(&self) -> Option<&Preview> {
        self.ui.lab.preview().filter(|_| !self.focus_mode())
    }

    pub fn toggle_focus(&mut self, tx: &mut Tx) {
        self.focus = match self.focus {
            Focus::Off => Focus::On { hint: false },
            Focus::On { .. } => Focus::Off,
        };
        if self.focus_mode() {
            self.ui.hover = None;
            self.ui.choice_burst = None;
            self.cancel_ai_suggestions();
            self.cancel_lab_request();
        }
        self.animate_marks(
            if self.focus_mode() {
                MarkPhase::Sink
            } else {
                MarkPhase::Reveal
            },
            tx,
        );
        // The workspace lands at once; only the marks move, on their own entrances.
        tx.instant();
        tx.focus(EDITOR, false);
    }

    fn dismiss_tool(&mut self, tx: &mut Tx) -> bool {
        if self.focus_mode() {
            self.toggle_focus(tx);
            return true;
        }
        let dismissed = std::mem::take(&mut self.ui.show_alternatives)
            || std::mem::take(&mut self.ui.show_overflow);
        if dismissed {
            self.reconcile_ai_suggestions();
            tx.instant();
            tx.focus(EDITOR, false);
        }
        dismissed
    }

    pub fn counts(&self) -> (usize, usize) {
        (
            word_count(&self.draft.editor.text),
            self.draft.editor.text.chars().count(),
        )
    }
}

#[cfg(test)]
mod tear;
