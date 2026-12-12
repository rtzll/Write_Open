//! Drive both Rune Latest slots through the real request and poll paths. Only the
//! external provider is replaced. A wake is a barrier: the reply has landed, but
//! the UI hasn't polled it yet. Timeouts diagnose a stuck fixture, never order events.
use std::{
    sync::{Arc, mpsc},
    time::Duration,
};

use rune::Tx;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tear_host::{Choice, Failure, HostCtx, expect_eq};

use super::Scenario;
use crate::{
    app::{Lab, State, review::ReviewStatus},
    document::{ChoiceSource, Draft, Scope},
    lab::Review,
    opencode::{Cancellation, SuggestError},
};

const SOURCE: &str = "Clean dxraft.";
const TIMEOUT: Duration = Duration::from_secs(5);

type Reply = mpsc::Sender<Result<String, SuggestError>>;

struct Call {
    token: Cancellation,
    reply: Option<Reply>,
    answer: String,
    invalid: bool,
}

impl Call {
    fn ready(&self) -> bool {
        self.reply.is_none()
    }

    fn send(&mut self, invalid: bool) -> Result<(), Failure> {
        self.invalid = invalid;
        let body = if invalid {
            "malformed".to_owned()
        } else {
            self.answer.clone()
        };
        self.reply
            .take()
            .unwrap()
            .send(Ok(body))
            .map_err(|_| Failure::assert("reply", "worker disappeared"))
    }
}

pub(super) struct Ai {
    state: State,
    calls: mpsc::Receiver<(Cancellation, Reply)>,
    wakes: mpsc::Receiver<()>,
    suggest: Option<Call>,
    review: Option<Call>,
    late: Option<Call>,
    sequence: usize,
    expected: Vec<String>,
    text: String,
    preview: bool,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub(super) enum Action {
    Suggest,
    ReviewDraft,
    AnswerSuggest,
    AnswerReview,
    MalformedSuggest,
    MalformedReview,
    Poll,
    LateReply,
    CancelSuggest,
    CancelReview,
    ChangeScope,
    Focus,
    Edit,
    Note,
    SwitchDraft,
    Apply,
    Dismiss,
}

impl Ai {
    fn request(&self, answer: Value) -> Result<Call, Failure> {
        let (token, reply) = self
            .calls
            .recv_timeout(TIMEOUT)
            .map_err(|_| Failure::assert("dispatch", "provider never received the request"))?;
        Ok(Call {
            token,
            reply: Some(reply),
            answer: answer.to_string(),
            invalid: false,
        })
    }

    fn cancelled(&mut self, call: Option<Call>) -> Result<(), Failure> {
        if let Some(call) = call {
            expect_eq!(
                "cancelled-token",
                call.token.check() == Err(SuggestError::Cancelled),
                true
            );
            // Keep at most one old request on a worker; it may finish after a retry.
            if !call.ready() {
                self.late = Some(call);
            }
        }
        Ok(())
    }

    fn poll(&mut self, tx: &mut Tx) -> Result<(), Failure> {
        self.state.poll(0.0, tx);
        if self.suggest.as_ref().is_some_and(Call::ready) {
            let call = self.suggest.take().unwrap();
            expect_eq!(
                "suggest-notice",
                self.state.opencode_notice().is_some(),
                call.invalid
            );
            if !call.invalid {
                self.expected.push(format!("choice{}", self.sequence));
            }
        }
        if self.review.as_ref().is_some_and(Call::ready) {
            let call = self.review.take().unwrap();
            expect_eq!(
                "review-notice",
                matches!(self.state.ui.lab, Lab::Request(_, ReviewStatus::Notice(_))),
                call.invalid
            );
            self.preview = !call.invalid;
        }
        Ok(())
    }
}

impl Scenario for Ai {
    const ID: &'static str = "ai";
    const BUG: &'static str = "ignored-cancel";
    type Action = Action;

    fn start(_: &HostCtx) -> Result<Self, Failure> {
        let (provider, calls) = mpsc::channel();
        let (wake, wakes) = mpsc::channel();
        let mut state = State::new(Draft::new(SOURCE));
        state.ai.provider = Some(provider);
        state.setup(Arc::new(move || {
            let _ = wake.send(());
        }));
        state.enable_opencode();
        Ok(Self {
            state,
            calls,
            wakes,
            suggest: None,
            review: None,
            late: None,
            sequence: 0,
            expected: vec![],
            text: SOURCE.into(),
            preview: false,
        })
    }

    fn choices(&self) -> Vec<Choice<Action>> {
        use Action::*;
        let mut actions = vec![Choice::exact(Poll).weight(3)];
        actions.extend([Focus, Edit, Note, SwitchDraft].map(Choice::exact));
        if self.late.is_some() {
            actions.push(Choice::exact(LateReply).weight(3));
        }
        if let Some(call) = &self.suggest {
            actions.extend([CancelSuggest, ChangeScope].map(Choice::exact));
            if !call.ready() {
                actions.push(Choice::exact(AnswerSuggest).weight(5));
                actions.push(Choice::exact(MalformedSuggest));
            }
        } else {
            actions.push(Choice::exact(Suggest).weight(5));
        }
        if let Some(call) = &self.review {
            actions.push(Choice::exact(CancelReview));
            if !call.ready() {
                actions.push(Choice::exact(AnswerReview).weight(5));
                actions.push(Choice::exact(MalformedReview));
            }
        } else if self.preview {
            actions.push(Choice::exact(Apply).weight(4));
            actions.push(Choice::exact(Dismiss));
        } else if self.text.contains("dxraft") {
            actions.push(Choice::exact(ReviewDraft).weight(5));
        }
        actions
    }

    fn step(&mut self, action: Action, plant: bool) -> Result<(), Failure> {
        use Action::*;
        let tx = &mut Tx::default();
        let s = &mut self.state;
        match action {
            Suggest => {
                self.sequence += 1;
                s.draft.editor.set_caret(1);
                s.open_alternatives(tx);
                s.set_scope(Scope::Word);
                s.toggle_opencode_suggestions(tx);
                let word = format!("choice{}", self.sequence);
                self.suggest = Some(self.request(json!([word, word, "Clean"]))?);
            }
            ReviewDraft => {
                s.close_review(tx);
                s.toggle_lab(tx);
                s.start_lab_review(Review::Punctuation, tx);
                self.review =
                    Some(self.request(json!([{"quote":"dxraft","replacement":"draft"}]))?);
            }
            AnswerSuggest | MalformedSuggest | AnswerReview | MalformedReview => {
                let call = if matches!(action, AnswerSuggest | MalformedSuggest) {
                    self.suggest.as_mut()
                } else {
                    self.review.as_mut()
                }
                .unwrap();
                call.send(matches!(action, MalformedSuggest | MalformedReview))?;
                self.wakes
                    .recv_timeout(TIMEOUT)
                    .map_err(|_| Failure::assert("wake", "reply did not wake the UI"))?;
            }
            Poll => self.poll(tx)?,
            LateReply => {
                self.late.take().unwrap().send(false)?;
                self.poll(tx)?;
            }
            CancelSuggest => {
                if !plant {
                    s.toggle_opencode_suggestions(tx);
                }
            }
            ChangeScope => s.set_scope(Scope::Sentence),
            CancelReview => s.dismiss_lab_surface(tx),
            Focus => s.toggle_focus(tx),
            Edit => {
                s.draft.editor.set_caret(self.text.len());
                s.draft.editor.insert("!");
                s.input_changed(tx);
                s.selection_changed();
                self.text.push('!');
                self.preview = false;
            }
            Note => {
                s.draft.overflow.insert("note");
                s.changed(tx);
            }
            SwitchDraft => {
                s.new_draft(tx);
                if s.needs_save_confirmation() {
                    s.discard_changes(tx);
                }
                s.draft.editor.insert(SOURCE);
                s.input_changed(tx);
                self.expected.clear();
                self.text = SOURCE.into();
                self.preview = false;
            }
            Apply => {
                s.apply_review(tx);
                self.text = self.text.replace("dxraft", "draft");
                self.preview = false;
            }
            Dismiss => {
                s.close_review(tx);
                self.preview = false;
            }
        }
        if matches!(
            action,
            CancelSuggest | ChangeScope | Focus | Edit | SwitchDraft | Apply
        ) {
            let call = self.suggest.take();
            self.cancelled(call)?;
        }
        if matches!(action, CancelReview | Focus | Edit | SwitchDraft) {
            let call = self.review.take();
            self.cancelled(call)?;
        }
        Ok(())
    }

    fn check(&self) -> Result<(), Failure> {
        let s = &self.state;
        expect_eq!(
            "suggest-active",
            s.opencode_pending(),
            self.suggest.is_some()
        );
        expect_eq!(
            "review-active",
            matches!(s.ui.lab, Lab::Request(_, ReviewStatus::Waiting(_))),
            self.review.is_some()
        );
        expect_eq!("review-preview", s.ui.lab.preview().is_some(), self.preview);
        expect_eq!("writer-text", s.draft.editor.text, self.text);
        let choices: Vec<_> = s
            .draft
            .alternatives()
            .iter()
            .flat_map(|group| &group.choices)
            .filter(|choice| choice.source() == ChoiceSource::Ai)
            .map(|choice| &choice.text)
            .collect();
        expect_eq!("accepted-suggestions", choices, self.expected);
        for call in self.suggest.iter().chain(&self.review) {
            expect_eq!("live-token", call.token.check().is_ok(), true);
        }
        Ok(())
    }

    fn snapshot(&self) -> Value {
        json!({"text": self.state.draft.editor.text, "alternatives": self.state.draft.alternatives(),
               "suggestReady": self.suggest.as_ref().map(Call::ready),
               "reviewReady": self.review.as_ref().map(Call::ready), "late": self.late.is_some(),
               "preview": self.state.ui.lab.preview().is_some()})
    }
}
