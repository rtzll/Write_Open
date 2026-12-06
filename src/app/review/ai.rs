use std::ops::Range;

use rune::{Latest, Tx, Waker};

use crate::{
    lab::{Preview, Proposal, Review},
    opencode::{self, Cancellation, SuggestError},
};

use crate::app::AiNotice;

use super::{EDITOR, Lab, LabPage, State};

type LabResult = Result<Vec<Proposal>, SuggestError>;
pub(crate) const LAB_REQUEST_BACK: &str = "lab-request-back";

#[derive(Default)]
pub(in crate::app) struct AiReview {
    latest: Latest<LabResult>,
}

pub(crate) enum ReviewStatus {
    Waiting(ReviewRequest),
    Notice(AiNotice),
}

impl ReviewStatus {
    pub(crate) fn notice(&self) -> Option<AiNotice> {
        match self {
            Self::Waiting(_) => None,
            Self::Notice(notice) => Some(*notice),
        }
    }
}

pub(crate) struct ReviewRequest {
    document: u64,
    range: Range<usize>,
    passage: String,
    cancel: Cancellation,
}

impl State {
    pub(in crate::app) fn set_lab_waker(&mut self, waker: Waker) {
        self.ai_review.latest.set_waker(waker);
    }

    pub fn start_lab_review(&mut self, review: Review, tx: &mut Tx) {
        if !self.opencode_enabled()
            || !matches!(
                self.ui.lab,
                Lab::Open {
                    page: LabPage::Menu,
                    ..
                }
            )
        {
            return;
        }
        let text = &self.draft.editor.text;
        let selection = self.draft.selection();
        let range = if selection.is_empty() {
            0..text.len()
        } else {
            selection
        };
        let Some(passage) = text
            .get(range.clone())
            .filter(|text| !text.trim().is_empty())
        else {
            return;
        };
        let passage = passage.to_owned();
        let status = if passage.len() > opencode::REVIEW_LIMIT {
            ReviewStatus::Notice(AiNotice::Failure(SuggestError::PassageTooLong))
        } else {
            let cancel = Cancellation::default();
            let model = self.opencode_model().cloned();
            self.ai_review.latest.request(
                (passage.clone(), cancel.clone()),
                move |(passage, cancel)| {
                    opencode::generate_json(&review.prompt(&passage), model.as_ref(), &cancel)
                },
            );
            ReviewStatus::Waiting(ReviewRequest {
                document: self.revision.document,
                range,
                passage,
                cancel,
            })
        };
        // The request replaces any preview the menu was opened over.
        self.ui.lab = Lab::Request(review, status);
        tx.focus_when_shown(LAB_REQUEST_BACK, tx.press_point().is_none());
        tx.instant();
    }

    pub fn return_from_lab_request(&mut self, tx: &mut Tx) {
        let Lab::Request(review, _) = self.ui.lab else {
            return;
        };
        self.cancel_lab_request();
        self.ui.lab = Lab::Open {
            page: LabPage::Menu,
            behind: None,
        };
        tx.focus_when_shown(review.action_key(), tx.press_point().is_none());
        tx.instant();
    }

    pub(in crate::app) fn cancel_lab_request(&mut self) {
        let Lab::Request(_, status) = &self.ui.lab else {
            return;
        };
        if let ReviewStatus::Waiting(request) = status {
            request.cancel.cancel();
            self.ai_review.latest.cancel();
        }
        self.ui.lab = Lab::Closed;
    }

    pub(in crate::app) fn receive_lab_review(&mut self, tx: &mut Tx) -> bool {
        let Some(result) = self.ai_review.latest.take() else {
            return false;
        };
        self.finish_lab_review(result, tx)
    }

    fn finish_lab_review(&mut self, result: LabResult, tx: &mut Tx) -> bool {
        let (review, request) = match std::mem::take(&mut self.ui.lab) {
            Lab::Request(review, ReviewStatus::Waiting(request)) => (review, request),
            lab => {
                self.ui.lab = lab;
                return false;
            }
        };
        let text = &self.draft.editor.text;
        // A stale or cancelled answer only closes the request, which `take` already did.
        if self.revision.document == request.document
            && text.get(request.range.clone()) == Some(request.passage.as_str())
        {
            let notice = |notice| Lab::Request(review, ReviewStatus::Notice(notice));
            self.ui.lab = match result {
                Ok(proposals) => {
                    let had_proposals = !proposals.is_empty();
                    let preview = Preview::from_proposals(review, text, request.range, proposals);
                    if had_proposals && preview.findings().is_empty() {
                        notice(AiNotice::Message(
                            "OpenCode returned no usable suggestions for this passage.",
                        ))
                    } else {
                        tx.focus(EDITOR, false);
                        Lab::Preview(preview)
                    }
                }
                Err(SuggestError::Cancelled) => Lab::Closed,
                Err(error) => notice(AiNotice::Failure(error)),
            };
        }
        tx.instant();
        true
    }
}

#[cfg(test)]
mod tests;
