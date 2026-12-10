use super::*;
use serde_json::json;

#[test]
fn catalog_uses_enabled_text_models_and_the_catalog_identifier() {
    let model = |id: &str, enabled, output| {
        json!({
            "providerID": "ollama", "id": id, "modelID": "upstream-name",
            "name": id, "enabled": enabled, "capabilities": { "output": [output] }
        })
    };
    let selected = model("example/model", true, "text");
    let models = serde_json::from_value(json!([
        selected,
        selected,
        model("disabled", false, "text"),
        model("image", true, "image")
    ]))
    .unwrap();
    let catalog = catalog(models, serde_json::from_value(selected).unwrap());
    assert_eq!(catalog.models.len(), 1);
    assert_eq!(catalog.models[0].reference.key(), "ollama/example/model");
    assert_eq!(
        catalog.default.unwrap().reference,
        catalog.models[0].reference
    );
}

mod pbt;
