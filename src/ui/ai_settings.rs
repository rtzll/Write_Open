use rune::{El, col, row, text};
use rune_kit::{
    ButtonVariant, Combobox, ComboboxOption, ComboboxState, Dialog, DialogMetrics, Divider, Kit,
};

use crate::{
    app::{Connection, DEFAULT_MODEL, ModelTest, State},
    opencode::{ModelCatalog, SuggestError},
};

use super::{
    RAIL_TEXT, SHORTCUT, TOOL_LABEL, TOOL_TITLE, button,
    chrome::{dialog_kit, dialog_top},
    palette::*,
};

const WIDTH: f32 = 456.0;
const INSET: f32 = 18.0;
const INSTALL_GUIDE: &str = "https://opencode.ai/docs/#install";
const PROVIDER_GUIDE: &str = "https://opencode.ai/docs/providers/#setup";

pub(super) fn overlays(state: &State, kit: &Kit, window_height: f32) -> Vec<El> {
    let Some(panel) = state.ai_panel() else {
        return Vec::new();
    };
    let mut kit = dialog_kit(kit);
    // The model picker reads like the writing menu: in the workspace's mono.
    kit.ty.ui_compact = RAIL_TEXT;
    kit.metrics.dialog = Some(DialogMetrics {
        padding: INSET,
        title: Some(TOOL_TITLE),
        ..DialogMetrics::kit(&kit)
    });

    let mut picker_layer = Vec::new();
    let (content, test) = match &panel.connection {
        Connection::Ready { catalog, test } => (
            model_picker(state, catalog, &panel.picker, &kit, &mut picker_layer),
            Some(test),
        ),
        Connection::Failed(error) => (connection_help(*error, &kit), None),
        Connection::Checking(_) => (note("Checking OpenCode…").role("status"), None),
    };
    let connected = test.is_some();
    let mut layer = Vec::new();
    Dialog::new("ai-settings", "AI Settings")
        .open(true)
        .fit()
        .width(WIDTH)
        .on_close(State::close_ai_settings)
        .child(
            col()
                .w_full()
                .px(INSET)
                .pb(INSET)
                .gap(12.0)
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .child(
                            text(if connected { "OpenCode connected" } else { "OpenCode" })
                                .font(TOOL_LABEL)
                                .color(INK)
                                .role("status"),
                        )
                        .child(
                            button(
                                if connected { "Refresh" } else { "Check connection" },
                                State::refresh_ai_models,
                            )
                                .disabled(matches!(panel.connection, Connection::Checking(_)))
                                .build(&kit)
                                .key("ai-refresh"),
                        ),
                )
                .child(Divider::horizontal().build(&kit))
                .child(content)
                .children(test.map(|test| model_test(state, test, &kit)))
                .children(
                    state
                        .ai_settings
                        .storage_error()
                        .map(|message| note(message).color(ERROR).role("alert")),
                )
                .child(Divider::horizontal().build(&kit))
                .child(note("AI actions send a passage to OpenCode, which may pass it to your model provider. Lab uses the whole draft when there’s no selection.")),
        )
        .build(&kit, &mut layer);
    // Hang the dialog from a fixed top: the models and test results arrive after it opens, and
    // a centered dialog would move its header and buttons each time.
    if let Some(dialog) = layer.last_mut() {
        dialog.set_justify_start().set_pt(dialog_top(window_height));
    }
    layer.extend(picker_layer);
    layer
}

fn connection_help(error: SuggestError, kit: &Kit) -> El {
    let offline = error == SuggestError::Unavailable;
    let guidance = match error {
        SuggestError::Unavailable => {
            "Install and open OpenCode V2. In OpenCode, run /connect to set up a provider or choose a local model. Then check the connection here."
        }
        SuggestError::Unsupported => {
            "Update to OpenCode V2 with text generation, open it, then check the connection here."
        }
        _ => "Check that OpenCode is running, then try the connection again.",
    };
    col()
        .w_full()
        .items_start()
        .gap(8.0)
        .key("ai-setup-guide")
        .child(note(error.message()).color(INK).role("status"))
        .child(note(guidance))
        .children(matches!(error, SuggestError::Unavailable | SuggestError::Unsupported).then(|| {
            row()
                .items_center()
                .gap(6.0)
                .child(guide_link("Install OpenCode", INSTALL_GUIDE, kit).key("ai-install"))
                .children(offline.then(|| {
                    guide_link("Provider setup", PROVIDER_GUIDE, kit).key("ai-provider-setup")
                }))
        }))
        .children(offline.then(|| {
            note("Already installed? If opening OpenCode doesn’t start the service, run \"opencode service start\" in Terminal.")
        }))
}

fn guide_link(label: &str, url: &'static str, kit: &Kit) -> El {
    button(label, move |_, tx| {
        let _ = tx.open_url(url);
    })
    .variant(ButtonVariant::Outline)
    .build(kit)
}

fn model_picker(
    state: &State,
    catalog: &ModelCatalog,
    picker: &ComboboxState,
    kit: &Kit,
    layer: &mut Vec<El>,
) -> El {
    let selected = state.opencode_model().map(|model| model.key());
    let current = catalog.default.as_ref().map_or_else(
        || "Use OpenCode default".to_owned(),
        |model| format!("Use OpenCode’s current model ({})", model.name),
    );
    let mut options = vec![ComboboxOption::new(DEFAULT_MODEL, current)];
    options.extend(
        catalog
            .models
            .iter()
            .map(|model| ComboboxOption::new(model.reference.key(), model.label())),
    );
    let missing = selected
        .as_deref()
        .filter(|key| !options.iter().any(|option| option.id == *key));
    if let Some(key) = missing {
        let mut option = ComboboxOption::new(key, key);
        option.disabled = true;
        options.push(option);
    }

    col()
        .w_full()
        .gap(6.0)
        .child(text("Model").font(TOOL_LABEL).color(INK))
        .child(
            Combobox::new("ai-model", picker, &options, |s: &mut State| {
                &mut s.ai_panel_mut().expect("settings picker is shown").picker
            })
            .label("Model")
            .current(Some(selected.as_deref().unwrap_or(DEFAULT_MODEL)))
            .search_placeholder("Find a model…")
            .width(WIDTH - 2.0 * INSET)
            .disabled(state.ai_settings.saving())
            .on_choose(State::pick_ai_model)
            .build(kit, layer),
        )
        .children(match (selected.as_ref(), missing, &catalog.default) {
            (_, Some(_), _) => Some(note("The saved model is unavailable. Choose a model.")),
            (None, _, Some(model)) => Some(note(&format!(
                "Following OpenCode’s last-used model · {}. Choose or test a model to keep it.",
                model.label()
            ))),
            (None, _, None) => Some(note(
                "OpenCode has no default text model. Pick one above or connect a provider.",
            )),
            _ => None,
        })
        .children(
            (catalog.models.is_empty() && catalog.default.is_none()).then(|| {
                row().child(
                    guide_link("Provider setup", PROVIDER_GUIDE, kit).key("ai-provider-setup"),
                )
            }),
        )
}

fn model_test(state: &State, test: &ModelTest, kit: &Kit) -> El {
    let button = if matches!(test, ModelTest::Running(_)) {
        button("Cancel", State::cancel_model_test)
    } else {
        button("Test model", State::start_model_test).disabled(!state.can_test_ai_model())
    }
    .variant(ButtonVariant::Outline)
    .build(kit)
    .key("ai-test");
    let status = match test {
        ModelTest::Idle => "The test sends a short sample.",
        ModelTest::Running(_) => "Testing model…",
        ModelTest::Finished(Ok(())) => "Model test passed.",
        ModelTest::Finished(Err(error)) => error.message(),
    };
    col()
        .w_full()
        .items_start()
        .gap(4.0)
        .child(button)
        .child(note(status).role("status").key("ai-test-result"))
}

fn note(message: &str) -> El {
    text(message).w_full().wrap().font(SHORTCUT).color(SOFT)
}
