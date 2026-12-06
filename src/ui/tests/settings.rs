//! AI Settings.

use super::*;

#[test]
fn ai_setup_opens_from_settings_and_uses_the_official_install_guide() {
    let mut rt = runtime();
    command(&mut rt, ',', false, 0.01);
    assert!(rt.find("ai-setup-guide").is_some());
    click(&mut rt, "ai-install", 0.02);
    assert_eq!(
        rt.take_url_requests(),
        ["https://opencode.ai/docs/#install"]
    );
    rt.key(KeyEvent::from(Key::Escape));
    rt.frame(0.01);
    assert!(rt.find("ai-settings-dialog").is_none());
    assert_eq!(rt.state.draft.editor.text, SAMPLE);
    assert!(!rt.state.dirty());
}

#[test]
fn ai_model_picker_selects_an_override_and_keeps_settings_open() {
    let mut rt = runtime();
    command(&mut rt, ',', false, 0.01);
    rt.update(|s, _| {
        s.ai_panel_mut().unwrap().connection = Connection::Ready {
            catalog: crate::opencode::ModelCatalog {
                default: None,
                models: serde_json::from_value(serde_json::json!([{
                    "providerID": "ollama", "id": "test/model", "name": "Test Model",
                    "enabled": true, "capabilities": { "output": ["text"] }
                }]))
                .unwrap(),
            },
            test: ModelTest::Idle,
        };
    });
    click(&mut rt, "ai-model-trigger", 0.02);
    click(&mut rt, "ai-model-option-ollama/test/model", 0.02);
    assert_eq!(
        rt.state.opencode_model().unwrap().key(),
        "ollama/test/model"
    );
    assert!(rt.find("ai-settings-dialog").is_some());
    assert!(!rt.state.dirty());
}
