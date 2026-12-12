use std::ops::Range;

use rune::{Latest, Tx, Waker};

use crate::{
    document::{Alternatives, ChoiceSource, Scope},
    opencode::{self, Cancellation, Rewrite, SuggestError},
};

use super::{AiNotice, State};

type Suggestions = Result<Vec<String>, SuggestError>;

#[derive(Default)]
pub(super) struct AiSuggestions {
    enabled: bool,
    #[cfg(test)]
    pub(super) provider: Option<opencode::TestProvider>,
    latest: Latest<Suggestions>,
    status: Status,
    warm_up: WarmUp,
}

/// Readies OpenCode before the writer asks it for anything, off the main thread.
struct WarmUp {
    requests: Latest<()>,
    ask: fn(),
}

impl Default for WarmUp {
    fn default() -> Self {
        Self {
            requests: Latest::default(),
            // Tests never reach the OpenCode running on this machine.
            ask: if cfg!(test) { || {} } else { opencode::warm_up },
        }
    }
}

#[derive(Default)]
enum Status {
    #[default]
    Idle,
    Waiting(Target, Cancellation),
    Notice(Target, AiNotice),
}

struct Target {
    document: u64,
    group: u64,
    scope: Scope,
    range: Range<usize>,
    rewrite: Rewrite,
}

impl Target {
    fn for_group(state: &State, group: &Alternatives) -> Option<Self> {
        let rewrite = Rewrite::from_draft(&state.draft.editor.text, group.range.clone())?;
        Some(Self {
            document: state.revision.document,
            group: group.id,
            scope: group.scope,
            range: group.range.clone(),
            rewrite,
        })
    }

    fn is_current(&self, state: &State) -> bool {
        state.alternatives_visible()
            && state.revision.document == self.document
            && state.ui.group == Some(self.group)
            && state.draft.find(self.group).is_some_and(|group| {
                group.scope == self.scope
                    && group.range == self.range
                    && self
                        .rewrite
                        .matches(&state.draft.editor.text, group.range.clone())
            })
    }
}

impl State {
    pub(super) fn generation_token(&self) -> Cancellation {
        #[cfg(test)]
        if let Some(provider) = &self.ai.provider {
            return Cancellation::for_provider(provider.clone());
        }
        Cancellation::default()
    }

    pub fn enable_opencode(&mut self) {
        self.ai.enabled = true;
        self.warm_up_opencode();
    }

    /// Ready OpenCode for a request the writer may make soon: at launch, and as the Lab or
    /// Alternatives opens. Nothing lands, so nothing redraws.
    pub(super) fn warm_up_opencode(&self) {
        if self.ai.enabled {
            let ask = self.ai.warm_up.ask;
            self.ai.warm_up.requests.request_opt((), move |()| {
                ask();
                None
            });
        }
    }

    pub fn setup(&mut self, waker: Waker) {
        self.set_lab_waker(waker.clone());
        self.ai_settings.set_waker(waker.clone());
        self.ai.latest.set_waker(waker);
    }

    pub fn poll(&mut self, clock: f64, tx: &mut Tx) -> bool {
        let suggestions_changed = self.receive_ai_suggestions(tx);
        let review_changed = self.receive_lab_review(tx);
        let settings_changed = self.receive_ai_settings(tx);
        let burst_expired = self.poll_choice_burst(clock, tx);
        let ink_moved = self.poll_ink(clock, tx);
        self.poll_recovery(clock, tx)
            || ink_moved
            || suggestions_changed
            || review_changed
            || settings_changed
            || burst_expired
    }

    pub fn opencode_enabled(&self) -> bool {
        self.ai.enabled
    }

    pub fn opencode_pending(&self) -> bool {
        matches!(self.ai.status, Status::Waiting(..))
    }

    pub(crate) fn opencode_notice(&self) -> Option<AiNotice> {
        match self.ai.status {
            Status::Notice(_, message) => Some(message),
            _ => None,
        }
    }

    pub fn toggle_opencode_suggestions(&mut self, tx: &mut Tx) {
        if self.opencode_pending() {
            self.cancel_ai_suggestions();
            tx.instant();
        } else {
            self.request_opencode_suggestions(tx);
        }
    }

    /// Ask OpenCode for alternatives to the passage in Alternatives. Without OpenCode, say so,
    /// so Suggest never does nothing.
    pub(super) fn request_opencode_suggestions(&mut self, tx: &mut Tx) {
        if self.opencode_pending() || !self.alternatives_visible() {
            return;
        }
        let Some(target) = self
            .ensure_group()
            .and_then(|id| self.draft.find(id))
            .and_then(|group| Target::for_group(self, group))
        else {
            return;
        };
        if !self.ai.enabled {
            self.ai.status = Status::Notice(target, AiNotice::Failure(SuggestError::Unavailable));
        } else if target.rewrite.passage.len() > opencode::PASSAGE_LIMIT {
            self.ai.status =
                Status::Notice(target, AiNotice::Failure(SuggestError::PassageTooLong));
        } else {
            let cancel = self.generation_token();
            let model = self.opencode_model().cloned();
            self.ai.latest.request(
                (target.scope, target.rewrite.clone(), cancel.clone()),
                move |(scope, rewrite, cancel)| {
                    opencode::suggest(scope, &rewrite, model.as_ref(), &cancel)
                },
            );
            self.ai.status = Status::Waiting(target, cancel);
        }
        tx.instant();
    }

    pub(super) fn reconcile_ai_suggestions(&mut self) {
        let target = match &self.ai.status {
            Status::Idle => return,
            Status::Waiting(target, _) | Status::Notice(target, _) => target,
        };
        if !target.is_current(self) {
            self.cancel_ai_suggestions();
        }
    }

    pub(super) fn cancel_ai_suggestions(&mut self) {
        if let Status::Waiting(_, cancel) = std::mem::take(&mut self.ai.status) {
            cancel.cancel();
            self.ai.latest.cancel();
        }
    }

    fn receive_ai_suggestions(&mut self, tx: &mut Tx) -> bool {
        let Some(result) = self.ai.latest.take() else {
            return false;
        };
        self.finish_ai_suggestions(result, tx)
    }

    fn finish_ai_suggestions(&mut self, result: Suggestions, tx: &mut Tx) -> bool {
        let Status::Waiting(target, _) = std::mem::take(&mut self.ai.status) else {
            return false;
        };
        if target.is_current(self) {
            match result {
                Ok(choices) => {
                    if self.append_ai_choices(target.group, choices) {
                        self.changed(tx);
                    } else {
                        self.ai.status = Status::Notice(
                            target,
                            AiNotice::Message("No new alternatives from OpenCode."),
                        );
                    }
                }
                Err(SuggestError::Cancelled) => {}
                Err(error) => self.ai.status = Status::Notice(target, AiNotice::Failure(error)),
            }
        }
        tx.instant();
        true
    }

    fn append_ai_choices(&mut self, id: u64, choices: Vec<String>) -> bool {
        let Some(count) = self.draft.find(id).map(|group| group.choices.len()) else {
            return false;
        };
        for choice in choices {
            self.draft.add_choice(id, &choice, ChoiceSource::Ai);
        }
        self.draft
            .find(id)
            .is_some_and(|group| group.choices.len() > count)
    }

    pub fn shutdown(&mut self, tx: &mut Tx) {
        self.cancel_ai_suggestions();
        self.cancel_lab_request();
        self.close_ai_settings();
        self.finish_writes(tx);
    }
}

#[cfg(test)]
mod tests;
