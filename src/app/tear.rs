//! Exercise the same private commands as the desktop app from the unit-test binary.
//! Each trial owns its State, controlled inputs and independent expectations.
use std::marker::PhantomData;

use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;
use tear_host::{Choice, Failure, Host, HostCtx, Hosts, Test, TestInfo, World};

mod ai;
mod history;
mod workspace;

pub(super) trait Scenario: Sized + Send + 'static {
    const ID: &'static str;
    const BUG: &'static str;
    type Action: Serialize + DeserializeOwned + Send;

    fn start(ctx: &HostCtx) -> Result<Self, Failure>;
    fn choices(&self) -> Vec<Choice<Self::Action>>;
    fn step(&mut self, action: Self::Action, plant: bool) -> Result<(), Failure>;
    fn settle(&self) {}
    fn check(&self) -> Result<(), Failure>;
    fn snapshot(&self) -> Value;
}

struct Model<S>(PhantomData<fn() -> S>);

impl<S: Scenario> Host for Model<S> {
    type App = S;
    type Action = S::Action;
    type Reply = ();
    type Snap = Value;

    fn open(&self, ctx: &HostCtx) -> Result<S, Failure> {
        S::start(ctx)
    }

    fn act(&self, app: &mut S, action: S::Action, ctx: &HostCtx) -> Result<(), Failure> {
        app.step(action, ctx.bug.as_deref() == Some(S::BUG))
    }

    fn observe(&self, app: &S, _: &HostCtx) -> Option<Value> {
        Some(app.snapshot())
    }

    fn settle(&self, app: &mut S, _: &HostCtx) -> Result<(), String> {
        app.settle();
        Ok(())
    }
}

impl<S: Scenario> Test for Model<S> {
    type State = ();
    type Action = S::Action;

    fn info(&self) -> TestInfo {
        TestInfo {
            id: S::ID.into(),
            bug: Some(S::BUG.into()),
            max_steps: Some(40),
            ..TestInfo::default()
        }
    }

    fn hosts(&self) -> Hosts {
        Hosts::new().host("writer", Model::<S>(PhantomData))
    }

    fn state(&self) {}

    fn choices(&self, w: &World<'_, ()>) -> Vec<Choice<S::Action>> {
        w.app::<S>("writer").choices()
    }

    fn act(&self, w: &mut World<'_, ()>, action: S::Action) -> Result<(), Failure> {
        w.send("writer", action);
        Ok(())
    }

    fn check(&self, w: &World<'_, ()>) -> Result<(), Failure> {
        w.app::<S>("writer").check()
    }
}

#[test]
#[ignore = "Tear protocol host, run scripts/tear.sh"]
fn serve() {
    // Don't wait on stdin when someone runs all ignored Rust tests.
    if std::env::var_os("TEAR_CHANNEL_FDS").is_none()
        && std::env::var_os("TEAR_CHANNEL_ADDR").is_none()
    {
        return;
    }
    tear_host::serve_tests(vec![
        Box::new(Model::<super::files::tear::Files>(PhantomData)),
        Box::new(Model::<ai::Ai>(PhantomData)),
        Box::new(Model::<history::History>(PhantomData)),
        Box::new(Model::<workspace::Workspace>(PhantomData)),
    ])
    .unwrap();
}

// Keep a few representative paths active in cargo test even without the CLI.
fn exercise<S: Scenario>(actions: impl IntoIterator<Item = S::Action>) {
    let mut app = S::start(&HostCtx::default()).unwrap();
    app.check().unwrap();
    for action in actions {
        let label = serde_json::to_string(&action).unwrap();
        app.step(action, false)
            .unwrap_or_else(|e| panic!("{label}: {e}"));
        app.settle();
        app.check().unwrap_or_else(|e| panic!("{label}: {e}"));
    }
}

#[test]
fn recovery_follows_an_edit_during_a_save_and_a_failed_snapshot() {
    use super::files::tear::{Action::*, Files};
    exercise::<Files>([
        Type,
        Save,
        Note,
        FailAutosave,
        Type,
        Complete,
        Complete,
        EarlyPoll,
        Autosave,
        Quit,
    ]);
}

#[test]
fn a_cancelled_suggestion_can_finish_during_a_retry_and_a_review() {
    use ai::{Action::*, Ai};
    exercise::<Ai>([
        Suggest,
        CancelSuggest,
        ReviewDraft,
        Suggest,
        LateReply,
        AnswerSuggest,
        AnswerReview,
        Poll,
        Apply,
        SwitchDraft,
        ReviewDraft,
        AnswerReview,
        Edit,
        Poll,
    ]);
}

#[test]
fn editing_after_undo_starts_a_new_history_branch() {
    use history::{Action::*, History};
    exercise::<History>([
        Cycle,
        Reorder,
        RemoveCurrent,
        RemoveOther,
        UndoRemoval,
        UndoRemoval,
        RedoRemoval,
        Type,
        RedoRemoval,
        UndoText,
        RedoText,
        Add,
    ]);
}

#[test]
fn stashing_and_cycling_shift_marks_and_dismiss_stale_reviews() {
    use workspace::{Action::*, Workspace};
    exercise::<Workspace>([
        Ghost, Proofread, Stash, Cycle, Reload, Insert, Proofread, Keep, Apply, Proofread, Apply,
        Ghost, Reload,
    ]);
}

#[test]
fn model_selection_and_draft_switches_isolate_pending_ai_edits() {
    use ai::{Action::*, Ai};
    exercise::<Ai>([
        TestModel,
        AnswerTest,
        Poll,
        Suggest,
        SwitchModel,
        ReviewDraft,
        TestModel,
        SwitchModel,
        LateReply,
        AnswerSuggest,
        Poll,
        UseSuggestion,
        LateReply,
        ReviewDraft,
        AnswerReview,
        SwitchDraft,
        Poll,
    ]);
}
