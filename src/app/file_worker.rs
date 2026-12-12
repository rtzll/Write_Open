use std::{io, path::PathBuf, sync::mpsc, thread};

use rune::AppHandle;

use crate::{
    document::{Draft, FileDocument},
    store::{self, Session},
};

use super::{
    State,
    ai_settings::{self, Preferences},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct DraftRevision {
    pub document: u64,
    pub edit: u64,
}

/// File work that runs off the UI thread, in the order it was asked for.
pub(super) enum FileRequest {
    Open {
        path: PathBuf,
        serial: u64,
    },
    Draft {
        path: PathBuf,
        snapshot: FileDocument,
        revision: DraftRevision,
    },
    Recovery {
        path: PathBuf,
        session: Session,
        revision: DraftRevision,
    },
    Export {
        path: PathBuf,
        text: String,
    },
    LoadAiPreferences {
        path: PathBuf,
    },
    SaveAiPreferences {
        path: PathBuf,
        preferences: Preferences,
    },
}

pub(super) enum FileResult {
    Opened {
        path: PathBuf,
        serial: u64,
        result: Box<Result<(Draft, Option<PathBuf>), String>>,
    },
    Draft {
        path: Result<PathBuf, String>,
        revision: DraftRevision,
    },
    Recovery {
        result: Result<(), String>,
        revision: DraftRevision,
        draft_path: Option<PathBuf>,
    },
    Export(Result<(), io::Error>),
    AiPreferencesLoaded(io::Result<Preferences>),
    AiPreferencesSaved(Result<Preferences, String>),
}

impl FileRequest {
    pub fn run(self) -> FileResult {
        match self {
            Self::Open { path, serial } => FileResult::Opened {
                serial,
                result: Box::new(store::open(&path)),
                path,
            },
            Self::Draft {
                path,
                snapshot,
                revision,
            } => FileResult::Draft {
                path: store::save(&path, &snapshot),
                revision,
            },
            Self::Recovery {
                path,
                session,
                revision,
            } => FileResult::Recovery {
                result: store::json(&path, &session),
                revision,
                draft_path: session.path,
            },
            Self::Export { path, text } => FileResult::Export(store::write(&path, text.as_bytes())),
            Self::LoadAiPreferences { path } => {
                FileResult::AiPreferencesLoaded(ai_settings::read_preferences(&path))
            }
            Self::SaveAiPreferences { path, preferences } => FileResult::AiPreferencesSaved(
                store::json(&path, &preferences).map(|()| preferences),
            ),
        }
    }
}

enum Job {
    Run(Box<FileRequest>),
    Barrier(mpsc::Sender<()>),
}

pub(super) struct FileWorker {
    jobs: mpsc::Sender<Job>,
    completed: mpsc::Receiver<FileResult>,
}

impl FileWorker {
    pub fn start(app: AppHandle<State>) -> io::Result<Self> {
        let (jobs, queued) = mpsc::channel();
        let (finished, completed) = mpsc::channel();
        thread::Builder::new()
            .name("write-open-files".into())
            .spawn(move || {
                while let Ok(job) = queued.recv() {
                    match job {
                        Job::Run(request) => {
                            if finished.send(request.run()).is_err() {
                                break;
                            }
                            app.update_if(State::receive_file_results);
                        }
                        Job::Barrier(done) => {
                            let _ = done.send(());
                        }
                    }
                }
            })?;
        Ok(Self { jobs, completed })
    }

    pub fn submit(&self, request: FileRequest) -> bool {
        self.jobs.send(Job::Run(Box::new(request))).is_ok()
    }

    pub fn next_result(&self) -> Option<FileResult> {
        self.completed.try_recv().ok()
    }

    // At shutdown, wait until the worker has sent the results of every queued write.
    pub fn drain(&self) {
        let (done, ready) = mpsc::channel();
        if self.jobs.send(Job::Barrier(done)).is_ok() {
            let _ = ready.recv();
        }
    }
}
