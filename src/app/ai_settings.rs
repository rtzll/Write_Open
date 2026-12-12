use std::{
    fs, io,
    path::{Path, PathBuf},
};

use rune::{Latest, Tx, Waker};
use rune_kit::ComboboxState;
use serde::{Deserialize, Serialize};

use crate::opencode::{self, Cancellation, ModelCatalog, ModelRef, SuggestError};

use super::{Overlay, State, file_worker::FileRequest};

pub(crate) const DEFAULT_MODEL: &str = "default";

#[derive(Default, Deserialize, Serialize)]
pub(super) struct Preferences {
    model: Option<ModelRef>,
}

#[derive(Default)]
pub(crate) struct AiSettings {
    preferences: Preferences,
    path: Option<PathBuf>,
    pub storage: Storage,
    latest: Latest<Reply>,
}

/// The saved model choice on disk.
#[derive(Default, Debug, PartialEq, Eq)]
pub(crate) enum Storage {
    #[default]
    Ready,
    /// A new choice is on its way to disk; another waits until it lands.
    Saving,
    Failed(&'static str),
}

/// The AI Settings dialog. Its one request, if any, is the connection check or the model test.
pub(crate) struct AiPanel {
    pub connection: Connection,
    pub picker: ComboboxState,
}

pub(crate) enum Connection {
    Checking(Cancellation),
    Failed(SuggestError),
    Ready {
        catalog: ModelCatalog,
        test: ModelTest,
    },
}

enum Reply {
    Catalog(Result<ModelCatalog, SuggestError>),
    Test(Result<(), SuggestError>),
}

#[derive(Default)]
pub(crate) enum ModelTest {
    #[default]
    Idle,
    Running(Cancellation),
    Finished(Result<(), SuggestError>),
}

impl AiPanel {
    pub(super) fn new(connection: Connection) -> Self {
        Self {
            connection,
            picker: ComboboxState::default(),
        }
    }

    pub(crate) fn catalog(&self) -> Option<&ModelCatalog> {
        match &self.connection {
            Connection::Ready { catalog, .. } => Some(catalog),
            _ => None,
        }
    }

    /// The request this panel waits for.
    fn request(&self) -> Option<&Cancellation> {
        match &self.connection {
            Connection::Checking(cancel)
            | Connection::Ready {
                test: ModelTest::Running(cancel),
                ..
            } => Some(cancel),
            _ => None,
        }
    }
}

impl AiSettings {
    pub(super) fn set_waker(&mut self, waker: Waker) {
        self.latest.set_waker(waker);
    }

    /// Stop the panel's request, so its answer never lands.
    pub(super) fn stop(&self, panel: &AiPanel) {
        if let Some(request) = panel.request() {
            request.cancel();
            self.latest.cancel();
        }
    }

    pub(crate) fn saving(&self) -> bool {
        self.storage == Storage::Saving
    }

    pub(crate) fn storage_error(&self) -> Option<&'static str> {
        match self.storage {
            Storage::Failed(message) => Some(message),
            _ => None,
        }
    }
}

/// The saved preferences, or the defaults when none were saved yet.
pub(super) fn read_preferences(path: &Path) -> io::Result<Preferences> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(io::Error::from),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Preferences::default()),
        Err(error) => Err(error),
    }
}

impl State {
    /// Read the saved model choice on the file worker, or here if it isn't running.
    pub fn load_ai_preferences(&mut self) {
        self.ai_settings.path =
            rune::dirs::AppDirs::new("Write_Open").map(|dirs| dirs.config().join("AI.json"));
        let Some(path) = self.ai_settings.path.clone() else {
            return;
        };
        let queued = self.file_worker.as_ref().is_some_and(|worker| {
            worker.submit(FileRequest::LoadAiPreferences { path: path.clone() })
        });
        if !queued {
            self.finish_loading_ai_preferences(read_preferences(&path));
        }
    }

    pub(super) fn finish_loading_ai_preferences(&mut self, result: io::Result<Preferences>) {
        match result {
            Ok(preferences) => self.ai_settings.preferences = preferences,
            Err(_) => {
                self.ai_settings.storage = Storage::Failed("Couldn’t read the saved model choice.");
            }
        }
    }

    pub(crate) fn opencode_model(&self) -> Option<&ModelRef> {
        self.ai_settings.preferences.model.as_ref()
    }

    pub fn open_ai_settings(&mut self, tx: &mut Tx) {
        if self.needs_save_confirmation() || self.ai_panel().is_some() {
            return;
        }
        let connection = self.check_connection();
        self.set_overlay(Some(Overlay::AiSettings(Box::new(AiPanel::new(
            connection,
        )))));
        tx.instant();
    }

    pub(crate) fn close_ai_settings(&mut self) {
        if self.ai_panel().is_some() {
            self.set_overlay(None);
        }
    }

    /// Ask OpenCode for its models, unless AI is off.
    fn check_connection(&self) -> Connection {
        if !self.opencode_enabled() {
            return Connection::Failed(SuggestError::Unavailable);
        }
        let cancel = Cancellation::default();
        self.ai_settings.latest.request(cancel.clone(), |cancel| {
            Reply::Catalog(opencode::load_models(&cancel))
        });
        Connection::Checking(cancel)
    }

    pub(crate) fn refresh_ai_models(&mut self, tx: &mut Tx) {
        let Some(panel) = self.ai_panel() else {
            return;
        };
        self.ai_settings.stop(panel);
        let connection = self.check_connection();
        if let Some(panel) = self.ai_panel_mut() {
            panel.picker.close();
            panel.connection = connection;
        }
        tx.instant();
    }

    pub(crate) fn pick_ai_model(&mut self, key: &str, tx: &mut Tx) {
        if self.ai_settings.saving() {
            return;
        }
        let Some(catalog) = self.ai_panel().and_then(AiPanel::catalog) else {
            return;
        };
        let model = if key == DEFAULT_MODEL {
            // OpenCode's default is the model last used in OpenCode, so keep the one it is now.
            catalog
                .default
                .as_ref()
                .map(|model| model.reference.clone())
        } else {
            let Some(model) = catalog
                .models
                .iter()
                .find(|model| model.reference.key() == key)
            else {
                return;
            };
            Some(model.reference.clone())
        };
        self.cancel_model_test(tx);
        self.save_ai_model(model, tx);
    }

    fn save_ai_model(&mut self, model: Option<ModelRef>, tx: &mut Tx) {
        let preferences = Preferences { model };
        if let Some(path) = self.ai_settings.path.clone() {
            self.ai_settings.storage = Storage::Saving;
            self.queue_file(FileRequest::SaveAiPreferences { path, preferences }, tx);
        } else {
            self.finish_ai_preferences(Ok(preferences));
        }
    }

    pub(super) fn finish_ai_preferences(&mut self, result: Result<Preferences, String>) {
        self.ai_settings.storage = match result {
            Ok(preferences) => {
                self.ai_settings.preferences = preferences;
                Storage::Ready
            }
            Err(_) => Storage::Failed("Couldn’t save the model choice."),
        };
    }

    pub(crate) fn can_test_ai_model(&self) -> bool {
        if self.ai_settings.saving() {
            return false;
        }
        let Some(catalog) = self.ai_panel().and_then(AiPanel::catalog) else {
            return false;
        };
        match self.opencode_model() {
            Some(selected) => catalog
                .models
                .iter()
                .any(|model| &model.reference == selected),
            None => catalog.default.is_some(),
        }
    }

    pub(crate) fn start_model_test(&mut self, tx: &mut Tx) {
        if !self.opencode_enabled() || !self.can_test_ai_model() {
            return;
        }
        let model = self.opencode_model().cloned();
        let cancel = self.generation_token();
        let Some(Overlay::AiSettings(panel)) = &mut self.overlay else {
            return;
        };
        let Connection::Ready { test, .. } = &mut panel.connection else {
            return;
        };
        if matches!(test, ModelTest::Running(_)) {
            return;
        }
        self.ai_settings
            .latest
            .request(cancel.clone(), move |cancel| {
                Reply::Test(opencode::test_model(model.as_ref(), &cancel))
            });
        *test = ModelTest::Running(cancel);
        tx.instant();
    }

    /// Stop a running test and clear the last result.
    pub(crate) fn cancel_model_test(&mut self, tx: &mut Tx) {
        let Some(Overlay::AiSettings(panel)) = &mut self.overlay else {
            return;
        };
        let Connection::Ready { test, .. } = &mut panel.connection else {
            return;
        };
        if let ModelTest::Running(cancel) = std::mem::take(test) {
            cancel.cancel();
            self.ai_settings.latest.cancel();
        }
        tx.instant();
    }

    /// Apply the answer the panel waits for. Its request is cancelled whenever it changes, so
    /// an answer always belongs to the panel's current state.
    pub(super) fn receive_ai_settings(&mut self, tx: &mut Tx) -> bool {
        let Some(reply) = self.ai_settings.latest.take() else {
            return false;
        };
        let Some(panel) = self.ai_panel_mut() else {
            return false;
        };
        match (reply, &mut panel.connection) {
            (Reply::Catalog(result), connection @ Connection::Checking(_)) => {
                *connection = match result {
                    Ok(catalog) => Connection::Ready {
                        catalog,
                        test: ModelTest::Idle,
                    },
                    Err(error) => Connection::Failed(error),
                };
            }
            (
                Reply::Test(result),
                Connection::Ready {
                    catalog,
                    test: test @ ModelTest::Running(_),
                },
            ) => {
                // A test of OpenCode's default keeps the model it passed with, so Write_Open
                // doesn't follow OpenCode to whichever model it uses next.
                let passed = catalog.default.as_ref().filter(|_| result.is_ok());
                let keep = passed.map(|model| model.reference.clone());
                *test = ModelTest::Finished(result);
                if let Some(model) = keep
                    && self.opencode_model().is_none()
                    && !self.ai_settings.saving()
                {
                    self.save_ai_model(Some(model), tx);
                }
            }
            _ => return false,
        }
        tx.instant();
        true
    }
}

#[cfg(test)]
mod tests;
