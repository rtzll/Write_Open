use std::path::{Path, PathBuf};

use rune::{AppHandle, CloseResponse, FileDialogOptions, PopupItem, PopupMenu, QuitResponse, Tx};

use crate::{
    document::Draft,
    store::{self, Session},
};

use super::file_worker::{DraftRevision, FileRequest, FileResult, FileWorker};
use super::{DraftUi, EDITOR, Focus, SCROLLER, State};

const SAVE_DELAY: f64 = 0.65;

/// Where the open draft came from, and so where Save writes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Origin {
    /// The draft Write_Open opens with before there is anything to recover.
    Sample,
    /// A new draft, or text imported from a file that isn't a draft.
    Untitled,
    File(PathBuf),
}

pub(super) struct Recovery {
    path: PathBuf,
    autosave: Autosave,
    saved: Option<RecoveredDraft>,
}

// Save As can change the file associated with an edit without changing the edit itself.
struct RecoveredDraft {
    revision: DraftRevision,
    path: Option<PathBuf>,
}

/// When the session file is next written. One write runs at a time; an edit made during it
/// waits its own delay and writes after it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Autosave {
    Idle,
    /// A write is due at this time on Rune's clock.
    Due(f64),
    /// A write is running. `then` is when the next one is due, if an edit came meanwhile.
    Writing {
        then: Option<f64>,
    },
}

impl Autosave {
    fn schedule(&mut self, at: f64) {
        *self = match *self {
            Self::Writing { .. } => Self::Writing { then: Some(at) },
            Self::Idle | Self::Due(_) => Self::Due(at),
        };
    }

    fn due(self) -> Option<f64> {
        match self {
            Self::Due(at) => Some(at),
            Self::Idle | Self::Writing { .. } => None,
        }
    }

    /// Start the write that is due, early or not.
    fn start(&mut self) -> bool {
        let due = self.due().is_some();
        if due {
            *self = Self::Writing { then: None };
        }
        due
    }

    /// The running write ended; returns when the next one is due.
    fn finish(&mut self) -> Option<f64> {
        let Self::Writing { then } = *self else {
            return None;
        };
        *self = then.map_or(Self::Idle, Self::Due);
        then
    }

    /// Drop pending writes; one already running still reports back.
    fn cancel(&mut self) {
        *self = match *self {
            Self::Writing { .. } => Self::Writing { then: None },
            Self::Idle | Self::Due(_) => Self::Idle,
        };
    }
}

/// Leaving the open draft, or closing: the step under way, if any.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) enum FileFlow {
    #[default]
    Idle,
    /// Asking whether to save the draft before `next`.
    Confirming(Transition),
    /// Saving the draft; `next` follows once it is saved.
    Saving(Transition),
    /// Reading `path` from disk for the draft at `revision`.
    Opening {
        path: PathBuf,
        serial: u64,
        revision: DraftRevision,
    },
}

impl FileFlow {
    /// The step the unsaved-changes prompt is about.
    fn asking(&self) -> Option<&Transition> {
        match self {
            Self::Confirming(next) | Self::Saving(next) => Some(next),
            Self::Idle | Self::Opening { .. } => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Transition {
    New,
    PickOpen,
    Open(PathBuf),
    Close,
    Quit,
}

impl Transition {
    fn exits(&self) -> bool {
        matches!(self, Self::Close | Self::Quit)
    }
}

impl State {
    pub fn launch() -> Self {
        let mut state = Self::demo();
        if let Some(path) = store::session_path()
            && let Err(error) = state.restore_session(path)
        {
            state.error = Some(format!("Couldn’t recover the last session. {error}"));
        }
        state.focus = Focus::On {
            hint: store::first_launch() && state.is_sample() && state.error.is_none(),
        };
        state.draft.editor.focused = true;
        state
    }

    fn restore_session(&mut self, path: PathBuf) -> Result<(), String> {
        let session = store::load_session(&path)?;
        let saved = session.as_ref().map(|session| RecoveredDraft {
            revision: self.revision,
            path: session.path.clone(),
        });
        if let Some(session) = session {
            // A save can reach disk before its completion updates the session.
            // The file is authoritative only when recovery has no unsaved edits.
            let snapshot = Draft::restore(session.document)?;
            self.draft = if !session.dirty
                && let Some(file) = &session.path
                && file
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("writeopen"))
                && file.is_file()
                && let Ok((latest, _)) = store::open(file)
            {
                latest
            } else {
                snapshot
            };
            self.origin = session.path.map_or(Origin::Untitled, Origin::File);
            self.saved = (!session.dirty).then_some(self.revision);
        }
        // Only schedule future writes after reading the existing session successfully.
        self.recovery = Some(Recovery {
            path,
            autosave: Autosave::Idle,
            saved,
        });
        Ok(())
    }

    pub fn title(&self) -> String {
        match &self.origin {
            Origin::Sample => "Sample draft".into(),
            Origin::File(path) if let Some(name) = path.file_stem() => {
                name.to_string_lossy().into_owned()
            }
            Origin::Untitled | Origin::File(_) => "Untitled".into(),
        }
    }

    /// Whether the draft has changes its file doesn't hold.
    pub fn dirty(&self) -> bool {
        self.saved != Some(self.revision)
    }

    pub fn path(&self) -> Option<&Path> {
        match &self.origin {
            Origin::File(path) => Some(path),
            Origin::Sample | Origin::Untitled => None,
        }
    }

    pub fn is_sample(&self) -> bool {
        self.origin == Origin::Sample
    }

    pub(super) fn schedule_save(&mut self, tx: &mut Tx) {
        if let Some(recovery) = &mut self.recovery {
            let deadline = tx.clock() + SAVE_DELAY;
            recovery.autosave.schedule(deadline);
            tx.wake_at(deadline);
        }
    }

    pub fn start_file_worker(&mut self, app: AppHandle<Self>) {
        match FileWorker::start(app) {
            Ok(writer) => self.file_worker = Some(writer),
            Err(error) => self.error = Some(format!("Couldn’t start background saves. {error}")),
        }
    }

    fn write_recovery(&mut self, tx: &mut Tx) -> bool {
        let Some(recovery) = &mut self.recovery else {
            return false;
        };
        if !recovery.autosave.start() {
            return false;
        }
        let path = recovery.path.clone();
        let session = Session {
            document: self.draft.snapshot(),
            path: self.path().map(Path::to_owned),
            dirty: self.dirty(),
        };
        self.queue_file(
            FileRequest::Recovery {
                path,
                session,
                revision: self.revision,
            },
            tx,
        )
    }

    pub fn poll_recovery(&mut self, clock: f64, tx: &mut Tx) -> bool {
        let Some(deadline) = self
            .recovery
            .as_ref()
            .and_then(|recovery| recovery.autosave.due())
        else {
            return false;
        };
        if clock < deadline {
            tx.wake_at(deadline);
            return false;
        }
        self.write_recovery(tx)
    }

    pub fn finish_writes(&mut self, tx: &mut Tx) {
        self.drain_file_worker(tx);
        self.write_recovery(tx);
        self.drain_file_worker(tx);
    }

    pub fn request_close(&mut self, tx: &mut Tx) -> CloseResponse {
        if self.defer_unrecovered_exit(Transition::Close, tx) {
            CloseResponse::Defer
        } else {
            CloseResponse::Close
        }
    }

    pub fn request_quit(&mut self, tx: &mut Tx) -> QuitResponse {
        if self.defer_unrecovered_exit(Transition::Quit, tx) {
            QuitResponse::Defer
        } else {
            QuitResponse::Quit
        }
    }

    fn defer_unrecovered_exit(&mut self, next: Transition, tx: &mut Tx) -> bool {
        if !self.dirty() {
            return false;
        }
        // Flush the latest edit before Rune accepts the native close or quit request.
        self.finish_writes(tx);
        let recovered = self
            .recovery
            .as_ref()
            .and_then(|recovery| recovery.saved.as_ref())
            .is_some_and(|saved| {
                saved.revision == self.revision && saved.path.as_deref() == self.path()
            });
        if !self.dirty() || recovered {
            return false;
        }
        self.flow = FileFlow::Confirming(next);
        tx.instant();
        true
    }

    fn drain_file_worker(&mut self, tx: &mut Tx) {
        if let Some(writer) = &self.file_worker {
            writer.drain();
            self.collect_file_results(tx, false);
        }
    }

    pub fn receive_file_results(&mut self, tx: &mut Tx) -> bool {
        self.collect_file_results(tx, true)
    }

    fn collect_file_results(&mut self, tx: &mut Tx, proceed: bool) -> bool {
        let mut changed = false;
        while let Some(result) = self.file_worker.as_ref().and_then(FileWorker::next_result) {
            changed |= self.apply_file_result(result, tx, proceed);
        }
        changed
    }

    pub(super) fn queue_file(&mut self, request: FileRequest, tx: &mut Tx) -> bool {
        let Some(writer) = &self.file_worker else {
            // Fixtures can drive the same commands without coordinating with a worker thread.
            return self.apply_file_result(request.run(), tx, true);
        };
        let recovery = matches!(&request, FileRequest::Recovery { .. });
        let ai_preferences = matches!(&request, FileRequest::SaveAiPreferences { .. });
        if writer.submit(request) {
            return false;
        }
        if recovery && let Some(recovery) = &mut self.recovery {
            recovery.autosave.finish();
        }
        if ai_preferences {
            self.finish_ai_preferences(Err("File writer is unavailable.".into()));
            return true;
        }
        self.error = Some("Couldn’t reach the background file worker.".into());
        true
    }

    fn apply_file_result(&mut self, result: FileResult, tx: &mut Tx, proceed: bool) -> bool {
        let error = match result {
            FileResult::Opened {
                path,
                serial,
                result,
            } => {
                let revision = match &self.flow {
                    FileFlow::Opening {
                        serial: active,
                        revision,
                        ..
                    } if *active == serial => *revision,
                    // A second read of the same path can have a save between the reads.
                    _ => return false,
                };
                self.flow = FileFlow::Idle;
                if self.revision != revision {
                    // The writer kept going while the file loaded: ask again before replacing it.
                    self.transition(Transition::Open(path), tx);
                    return true;
                }
                match *result {
                    Ok((draft, saved_path)) => {
                        // Plain text opens unsaved: saving is what makes it a draft.
                        let saved = saved_path.is_some();
                        let origin = saved_path.map_or(Origin::Untitled, Origin::File);
                        self.install(draft, origin, saved, tx);
                        return true;
                    }
                    Err(error) => format!("Couldn’t open {}. {error}", path.display()),
                }
            }
            FileResult::Draft { path, revision } => {
                if self.revision.document != revision.document {
                    return false;
                }
                match path {
                    Ok(path) => {
                        self.origin = Origin::File(path);
                        self.saved = Some(revision);
                        self.error = None;
                        self.schedule_save(tx);
                        if proceed
                            && !self.dirty()
                            && let FileFlow::Saving(next) = &self.flow
                        {
                            self.proceed(next.clone(), tx);
                        }
                        return true;
                    }
                    Err(error) => {
                        self.stop_saving();
                        format!("Couldn’t save the draft. {error}")
                    }
                }
            }
            FileResult::Recovery {
                result,
                revision,
                draft_path,
            } => {
                if let Some(recovery) = &mut self.recovery {
                    if result.is_ok() {
                        recovery.saved = Some(RecoveredDraft {
                            revision,
                            path: draft_path,
                        });
                    }
                    if let Some(deadline) = recovery.autosave.finish() {
                        tx.wake_at(deadline);
                    }
                }
                match result {
                    Ok(()) => return false,
                    Err(error) => format!("Couldn’t autosave this session. {error}"),
                }
            }
            FileResult::Export(result) => match result {
                Ok(()) => return false,
                Err(error) => format!("Couldn’t export the text. {error}"),
            },
            FileResult::AiPreferencesLoaded(result) => {
                self.finish_loading_ai_preferences(result);
                return true;
            }
            FileResult::AiPreferencesSaved(result) => {
                self.finish_ai_preferences(result);
                return true;
            }
        };
        self.error = Some(error);
        true
    }

    pub fn new_draft(&mut self, tx: &mut Tx) {
        self.transition(Transition::New, tx);
    }

    pub fn open_draft(&mut self, tx: &mut Tx) {
        self.transition(Transition::PickOpen, tx);
    }

    pub fn open_files(&mut self, paths: &[PathBuf], tx: &mut Tx) {
        if let Some(path) = paths.first() {
            self.transition(Transition::Open(path.clone()), tx);
        }
    }

    pub fn needs_save_confirmation(&self) -> bool {
        self.flow.asking().is_some()
    }

    pub fn needs_exit_confirmation(&self) -> bool {
        self.flow.asking().is_some_and(Transition::exits)
    }

    pub fn discard_changes(&mut self, tx: &mut Tx) {
        if let Some(next) = self.flow.asking().cloned() {
            if next.exits()
                && let Some(recovery) = &mut self.recovery
            {
                recovery.autosave.cancel();
            }
            self.proceed(next, tx);
        }
    }

    /// Stay on this draft. A save already running finishes as an ordinary save.
    pub fn cancel_transition(&mut self, tx: &mut Tx) {
        if self.flow.asking().is_some() {
            self.flow = FileFlow::Idle;
        }
        tx.focus(EDITOR, false);
    }

    pub fn save_before_leaving(&mut self, tx: &mut Tx) {
        if let Some(next) = self.flow.asking().cloned() {
            self.flow = FileFlow::Saving(next);
            self.save(tx);
        }
    }

    /// A save before leaving didn't happen: ask again.
    fn stop_saving(&mut self) {
        if let FileFlow::Saving(next) = &self.flow {
            self.flow = FileFlow::Confirming(next.clone());
        }
    }

    fn transition(&mut self, next: Transition, tx: &mut Tx) {
        if self.dirty() {
            self.flow = FileFlow::Confirming(next);
        } else {
            self.proceed(next, tx);
        }
    }

    fn proceed(&mut self, next: Transition, tx: &mut Tx) {
        self.flow = FileFlow::Idle;
        match next {
            Transition::Close => tx.close_window(),
            Transition::Quit => tx.quit(),
            Transition::New => self.install(Draft::new(""), Origin::Untitled, true, tx),
            Transition::Open(path) => {
                self.open_serial = self.open_serial.wrapping_add(1);
                let serial = self.open_serial;
                self.flow = FileFlow::Opening {
                    path: path.clone(),
                    serial,
                    revision: self.revision,
                };
                self.queue_file(FileRequest::Open { path, serial }, tx);
            }
            Transition::PickOpen => {
                let options = FileDialogOptions {
                    title: "Open a draft".into(),
                    ..Default::default()
                }
                .filter("Drafts and text", &["writeopen", "txt", "md", "markdown"]);
                tx.open_file(options, |s: &mut State, result, tx| match result {
                    Ok(Some(path)) => s.proceed(Transition::Open(path), tx),
                    Ok(None) => {}
                    Err(error) => s.error = Some(format!("Couldn’t open the file picker. {error}")),
                });
            }
        }
    }

    /// Show `draft` from `origin`; `saved` says whether a draft file already holds it.
    fn install(&mut self, draft: Draft, origin: Origin, saved: bool, tx: &mut Tx) {
        self.cancel_ai_suggestions();
        self.cancel_lab_request();
        self.revision.document = self.revision.document.wrapping_add(1);
        self.revision.edit = 0;
        if self.writing_menu().is_some() {
            self.set_overlay(None);
        }
        self.draft = draft;
        self.ui = DraftUi::default();
        self.saved = saved.then_some(self.revision);
        self.origin = origin;
        self.focus.drop_hint();
        self.error = None;
        self.schedule_save(tx);
        tx.scroll_to_instant(SCROLLER, 0.0, 0.0);
        tx.focus(EDITOR, false);
    }

    pub fn save_current(&mut self, tx: &mut Tx) {
        self.save(tx);
    }

    pub fn save_as(&mut self, tx: &mut Tx) {
        self.pick_save_path(tx);
    }

    fn save(&mut self, tx: &mut Tx) {
        if let Some(path) = self.path().map(Path::to_owned) {
            self.save_to(path, tx);
        } else {
            self.pick_save_path(tx);
        }
    }

    fn pick_save_path(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: "Save draft".into(),
            file_name: Some(format!("{}.writeopen", self.title())),
            ..Default::default()
        }
        .filter("Write_Open draft", &["writeopen"]);
        tx.save_file(options, move |s: &mut State, result, tx| match result {
            Ok(Some(path)) => s.save_to(path, tx),
            Ok(None) => s.stop_saving(),
            Err(error) => {
                s.stop_saving();
                s.error = Some(format!("Couldn’t open the save dialog. {error}"));
            }
        });
    }

    fn save_to(&mut self, path: PathBuf, tx: &mut Tx) {
        // A pending reload read the file before this save. Installing it would mark
        // the older text clean and detach the draft from the save's completion.
        if matches!(&self.flow, FileFlow::Opening { path: opening, .. } if opening == &path) {
            self.flow = FileFlow::Idle;
        }
        self.queue_file(
            FileRequest::Draft {
                path,
                snapshot: self.draft.snapshot(),
                revision: self.revision,
            },
            tx,
        );
    }

    pub fn export_text(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions {
            title: "Export as text or Markdown".into(),
            file_name: Some(format!("{}.txt", self.title())),
            ..Default::default()
        }
        .filter("Plain text or Markdown", &["txt", "md", "markdown"]);
        let content = self.draft.editor.text.clone();
        tx.save_file(options, move |s: &mut State, result, tx| match result {
            Ok(Some(path)) => {
                s.queue_file(
                    FileRequest::Export {
                        path,
                        text: content,
                    },
                    tx,
                );
            }
            Ok(None) => {}
            Err(error) => s.error = Some(format!("Couldn’t open the export dialog. {error}")),
        });
    }

    pub fn share(&mut self, tx: &mut Tx) {
        tx.popup_menu(
            PopupMenu::new()
                .item(PopupItem::new("copy-draft", "Copy draft text").symbol("doc.on.doc"))
                .item(
                    PopupItem::new("export", "Export as text or Markdown…")
                        .symbol("square.and.arrow.up"),
                )
                .separator()
                .item(
                    PopupItem::new("x", "Copy text and open X composer").symbol("arrow.up.right"),
                ),
            "share",
            |s: &mut State, id, tx| match id {
                Some("copy-draft") => tx.copy(s.draft.editor.text.clone()),
                Some("export") => s.export_text(tx),
                Some("x") => {
                    tx.copy(s.draft.editor.text.clone());
                    if let Err(error) = tx.open_url("https://x.com/compose/post") {
                        s.error = Some(format!("Couldn’t open the composer. {error}"));
                    }
                }
                _ => {}
            },
        );
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
pub(super) mod tear;
