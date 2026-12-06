use rune::Tx;

use crate::{
    document::Replacement,
    lab::{Preview, Review},
};

use super::{EDITOR, State};

mod ai;
pub(super) use ai::AiReview;
pub(crate) use ai::{LAB_REQUEST_BACK, ReviewStatus};

pub(crate) const LAB_GUIDE_OPEN: &str = "lab-guide-open";
pub(crate) const LAB_GUIDE_BACK: &str = "lab-guide-back";
pub(crate) const LAB_FINDING: &str = "lab-finding";
pub(crate) const LAB_TRIGGER: &str = "lab";

/// The Lab's card, and the preview of a review's findings in the draft.
#[derive(Default)]
pub enum Lab {
    #[default]
    Closed,
    /// A review's findings, previewed in the draft.
    Preview(Preview),
    /// The menu or the guide, over the preview it was opened from.
    Open {
        page: LabPage,
        behind: Option<Preview>,
    },
    /// A review sent to OpenCode: waiting for its answer, or showing why it has none.
    Request(Review, ReviewStatus),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabPage {
    Menu,
    Guide,
}

impl Lab {
    pub fn preview(&self) -> Option<&Preview> {
        match self {
            Self::Preview(preview)
            | Self::Open {
                behind: Some(preview),
                ..
            } => Some(preview),
            _ => None,
        }
    }

    fn preview_mut(&mut self) -> Option<&mut Preview> {
        match self {
            Self::Preview(preview)
            | Self::Open {
                behind: Some(preview),
                ..
            } => Some(preview),
            _ => None,
        }
    }

    /// Take the preview out, keeping a card that was over it.
    pub(super) fn take_preview(&mut self) -> Option<Preview> {
        match std::mem::take(self) {
            Self::Preview(preview) => Some(preview),
            Self::Open { page, behind } => {
                *self = Self::Open { page, behind: None };
                behind
            }
            lab => {
                *self = lab;
                None
            }
        }
    }

    /// Close the menu or the guide, back to the preview it was opened over.
    fn close_page(&mut self) {
        *self = match std::mem::take(self) {
            Self::Open { behind, .. } => behind.map_or(Self::Closed, Self::Preview),
            lab => lab,
        };
    }

    fn show_page(&mut self, page: LabPage) {
        match self {
            Self::Open { page: shown, .. } => *shown = page,
            _ => *self = Self::Open { page, behind: None },
        }
    }
}

impl Review {
    pub(crate) fn action_key(self) -> String {
        match self {
            Self::Trim(level) => format!("trim-{}", level as usize),
            _ => format!("check-{self:?}"),
        }
    }
}

impl State {
    pub fn toggle_lab(&mut self, tx: &mut Tx) {
        self.leave_focus(tx);
        if matches!(self.ui.lab, Lab::Request(..)) {
            self.cancel_lab_request();
            return;
        }
        self.ui.lab = match std::mem::take(&mut self.ui.lab) {
            Lab::Closed => Lab::Open {
                page: LabPage::Menu,
                behind: None,
            },
            Lab::Preview(preview) => Lab::Open {
                page: LabPage::Menu,
                behind: Some(preview),
            },
            Lab::Open { behind, .. } => behind.map_or(Lab::Closed, Lab::Preview),
            Lab::Request(..) => unreachable!("handled above"),
        };
        if matches!(self.ui.lab, Lab::Open { .. }) {
            self.warm_up_opencode();
        }
    }

    pub fn open_lab_guide(&mut self, tx: &mut Tx) {
        self.ui.lab.show_page(LabPage::Guide);
        tx.focus_when_shown(LAB_GUIDE_BACK, tx.press_point().is_none());
    }

    pub fn return_to_lab_menu(&mut self, tx: &mut Tx) {
        self.ui.lab.show_page(LabPage::Menu);
        tx.focus_when_shown(LAB_GUIDE_OPEN, tx.press_point().is_none());
    }

    pub fn lab_visible(&self) -> bool {
        !self.focus_mode() && !matches!(self.ui.lab, Lab::Closed)
    }

    pub fn dismiss_lab_surface(&mut self, tx: &mut Tx) {
        match &self.ui.lab {
            Lab::Open {
                page: LabPage::Guide,
                ..
            } => self.return_to_lab_menu(tx),
            Lab::Open {
                page: LabPage::Menu,
                ..
            } => {
                self.ui.lab.close_page();
                tx.focus(EDITOR, false);
            }
            // Closing the review cancels a request that is still waiting.
            Lab::Request(..) | Lab::Preview(_) | Lab::Closed => self.close_review(tx),
        }
        tx.instant();
    }

    pub fn close_review(&mut self, tx: &mut Tx) {
        self.cancel_lab_request();
        self.ui.lab = Lab::Closed;
        tx.focus(EDITOR, false);
    }

    pub fn next_finding(&mut self, delta: isize, tx: &mut Tx) {
        if let Some(preview) = self.ui.lab.preview_mut()
            && preview.step(delta)
        {
            tx.scroll_key_center_at(format!("{EDITOR}/{LAB_FINDING}"), 170.0);
        }
    }

    pub fn keep_finding_at(&mut self, byte: usize) {
        if let Some(preview) = self.ui.lab.preview_mut() {
            preview.toggle_keep_at(byte);
        }
    }

    pub fn keep_finding(&mut self, index: usize) {
        if let Some(preview) = self.ui.lab.preview_mut() {
            preview.toggle_keep(index);
        }
    }

    pub fn apply_review(&mut self, tx: &mut Tx) {
        if let Some(preview) = self.ui.lab.take_preview() {
            let changes: Vec<_> = preview
                .patches()
                .map(|(range, text)| Replacement::new(range, text))
                .collect();
            if self.draft.apply_replacements(&changes) {
                self.draft_changed(tx);
            }
        }
        tx.focus(EDITOR, false);
    }
}
