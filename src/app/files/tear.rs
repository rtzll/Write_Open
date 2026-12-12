//! Run real queued disk operations. The worker's barrier lets us choose when the UI
//! sees each completion without sleeps, while preserving the worker's FIFO order.
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tear_host::{Choice, Failure, HostCtx, expect_eq};

use super::*;
use crate::app::tear::Scenario;

pub(in crate::app) struct Files {
    state: State,
    dir: tempfile::TempDir,
    edits: usize,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub(in crate::app) enum Action {
    Type,
    Note,
    Save,
    FailSave,
    EarlyPoll,
    Autosave,
    FailAutosave,
    Complete,
    New,
    Open,
    Cancel,
    Discard,
    SaveBeforeLeaving,
    Flush,
    Close,
    Quit,
    Restart,
}

fn io_failure(error: impl ToString) -> Failure {
    Failure::assert("fixture-io", error.to_string())
}

impl Files {
    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn session(&self) -> Result<Option<Session>, Failure> {
        store::load_session(&self.path("session.json")).map_err(io_failure)
    }

    fn check_session(&self) -> Result<(), Failure> {
        let session = self
            .session()?
            .ok_or_else(|| Failure::assert("recovery", "no session"))?;
        let s = &self.state;
        let recovered = Draft::restore(session.document).map_err(io_failure)?;
        expect_eq!("recovered-draft", recovered.snapshot(), s.draft.snapshot());
        expect_eq!(
            "recovered-path",
            session.path.as_deref().and_then(Path::file_name),
            s.path().and_then(Path::file_name)
        );
        expect_eq!("recovered-dirty", session.dirty, s.dirty());
        Ok(())
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        // Do not race TempDir cleanup on a failed or shortened trial.
        self.settle();
    }
}

impl Scenario for Files {
    const ID: &'static str = "files";
    const BUG: &'static str = "stale-save";
    type Action = Action;

    fn start(_: &HostCtx) -> Result<Self, Failure> {
        let dir = tempfile::tempdir().map_err(io_failure)?;
        // A directory in place of a file forces a real, deterministic rename error.
        std::fs::create_dir(dir.path().join("blocked.writeopen")).map_err(io_failure)?;
        let mut state = State::new(Draft::new("First draft"));
        state
            .restore_session(dir.path().join("session.json"))
            .map_err(io_failure)?;
        state.start_file_worker(crate::application(State::demo).handle());
        if let Some(error) = &state.error {
            return Err(io_failure(error));
        }
        let path = dir.path().join("draft.writeopen");
        store::save(&path, &state.draft.snapshot()).map_err(io_failure)?;
        state.origin = Origin::File(path);
        store::save(
            &dir.path().join("other.writeopen"),
            &Draft::new("Other draft").snapshot(),
        )
        .map_err(io_failure)?;
        Ok(Self {
            state,
            dir,
            edits: 0,
        })
    }

    fn choices(&self) -> Vec<Choice<Action>> {
        use Action::*;
        let s = &self.state;
        let mut actions = vec![Choice::exact(Complete).weight(4)];
        if s.needs_save_confirmation() {
            actions.extend([Cancel, Discard].map(Choice::exact));
            if s.path().is_some() && matches!(s.flow, FileFlow::Confirming(_)) {
                actions.push(Choice::exact(SaveBeforeLeaving).weight(3));
            }
        } else {
            actions.extend([Note, FailSave, New, Open, Flush, Close, Quit].map(Choice::exact));
            actions.push(Choice::exact(Type).weight(5));
            actions.push(Choice::exact(Save).weight(3));
        }
        if s.recovery.as_ref().unwrap().autosave.due().is_some() {
            actions.extend([EarlyPoll, FailAutosave].map(Choice::exact));
            actions.push(Choice::exact(Autosave).weight(3));
        }
        if self.path("session.json").exists() {
            actions.push(Choice::exact(Restart).weight(2));
        }
        actions
    }

    fn step(&mut self, action: Action, plant: bool) -> Result<(), Failure> {
        use Action::*;
        let blocked = self.path("blocked.writeopen");
        let draft = self.path("draft.writeopen");
        let other = self.path("other.writeopen");
        let tx = &mut Tx::default();
        let s = &mut self.state;
        let before = s.draft.snapshot();
        let revision = s.revision;
        let dirty = s.dirty();
        match action {
            Restart => {
                // Discard the UI and queued completions without running the quit hook.
                // settle() has finished disk I/O, including any unacknowledged save.
                let path = self.path("session.json");
                let mut fresh = State::new(Draft::new(""));
                fresh.restore_session(path).map_err(io_failure)?;
                fresh.start_file_worker(crate::application(State::demo).handle());
                if let Some(error) = &fresh.error {
                    return Err(io_failure(error));
                }
                self.state = fresh;
                let durable = self.session()?.unwrap();
                expect_eq!("restored-dirty", self.state.dirty(), durable.dirty);
                if durable.dirty {
                    self.check_session()?;
                }
                return Ok(());
            }
            Type | Note => {
                self.edits += 1;
                let text = format!(" 🌱{}", self.edits);
                if matches!(action, Type) {
                    s.draft.editor.insert(&text);
                    s.input_changed(tx);
                } else {
                    s.draft.overflow.insert(&text);
                    s.changed(tx);
                }
                expect_eq!("edit-dirty", s.dirty(), true);
                return Ok(());
            }
            Save => s.save_to(s.path().map(Path::to_owned).unwrap_or(draft), tx),
            FailSave => s.save_to(blocked, tx),
            EarlyPoll => {
                s.poll_recovery(0.649, tx);
                expect_eq!(
                    "debounce",
                    s.recovery.as_ref().unwrap().autosave.due(),
                    Some(0.65)
                );
            }
            Autosave | FailAutosave => {
                let path = s.recovery.as_ref().unwrap().path.clone();
                if matches!(action, FailAutosave) {
                    s.recovery.as_mut().unwrap().path = blocked;
                }
                s.poll_recovery(0.65, tx);
                let recovery = s.recovery.as_mut().unwrap();
                recovery.path = path;
                expect_eq!(
                    "started-recovery",
                    matches!(recovery.autosave, super::Autosave::Writing { .. }),
                    true
                );
            }
            Complete => {
                let worker = s.file_worker.as_ref().unwrap();
                worker.drain();
                let Some(result) = worker.next_result() else {
                    return Ok(());
                };
                let stale_save = matches!(&result, FileResult::Draft {revision: saved, path: Ok(_)} if *saved != revision);
                let failed = matches!(&result, FileResult::Draft { path: Err(_), .. });
                // Only an authorized open or a successful save of *this exact edit*
                // before New can replace unsaved text on a completion.
                let can_replace = match (&s.flow, &result) {
                    (
                        FileFlow::Opening {
                            serial,
                            revision: opened,
                            ..
                        },
                        FileResult::Opened {
                            serial: read,
                            result,
                            ..
                        },
                    ) => serial == read && revision == *opened && result.is_ok(),
                    (
                        FileFlow::Saving(Transition::New),
                        FileResult::Draft {
                            revision: saved,
                            path: Ok(_),
                        },
                    ) => *saved == revision,
                    _ => false,
                };
                s.apply_file_result(result, tx, true);
                if plant && stale_save {
                    s.saved = Some(revision);
                }
                if (stale_save || failed) && dirty {
                    expect_eq!("stale-save-dirty", s.dirty(), true);
                }
                expect_eq!(
                    "authorized-switch",
                    s.revision.document != revision.document,
                    can_replace
                );
            }
            New => s.new_draft(tx),
            Open => s.open_files(&[other], tx),
            Cancel => s.cancel_transition(tx),
            Discard => {
                s.discard_changes(tx);
                return Ok(());
            }
            SaveBeforeLeaving => s.save_before_leaving(tx),
            Flush => {
                let pending = s.recovery.as_ref().unwrap().autosave.due().is_some()
                    || matches!(
                        s.recovery.as_ref().unwrap().autosave,
                        super::Autosave::Writing { then: Some(_) }
                    );
                s.finish_writes(tx);
                if pending && s.revision == revision {
                    self.check_session()?;
                }
                return Ok(());
            }
            Close | Quit => {
                let accepted = if matches!(action, Close) {
                    s.request_close(tx) == CloseResponse::Close
                } else {
                    s.request_quit(tx) == QuitResponse::Quit
                };
                if !accepted {
                    expect_eq!("exit-prompt", s.needs_exit_confirmation(), true);
                    s.cancel_transition(tx);
                } else if s.dirty() {
                    self.check_session()?;
                }
                return Ok(());
            }
        }
        if dirty && matches!(action, New | Open) {
            expect_eq!("ask-before-replacing", s.needs_save_confirmation(), true);
        }
        if s.revision.document == revision.document {
            expect_eq!("preserved-draft", s.draft.snapshot(), before);
        }
        Ok(())
    }

    fn check(&self) -> Result<(), Failure> {
        let s = &self.state;
        // A clean file-backed draft must actually exist on disk with all its text and notes.
        if !s.dirty()
            && let Some(path) = s.path()
        {
            let (on_disk, _) = store::open(path).map_err(io_failure)?;
            expect_eq!("clean-file", on_disk.snapshot(), s.draft.snapshot());
        }
        Ok(())
    }

    fn settle(&self) {
        // All disk changes are visible to check(), but results stay queued for the UI.
        self.state.file_worker.as_ref().unwrap().drain();
    }

    fn snapshot(&self) -> Value {
        let s = &self.state;
        json!({"text": s.draft.editor.text, "notes": s.draft.overflow.text,
               "file": s.title(), "dirty": s.dirty(), "confirm": s.needs_save_confirmation(),
               "document": s.revision.document, "edit": s.revision.edit,
               "recovery": format!("{:?}", s.recovery.as_ref().unwrap().autosave)})
    }
}
