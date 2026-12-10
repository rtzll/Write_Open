use std::collections::BTreeSet;

use ephyra::gens;

use super::*;

#[derive(Clone, Debug, ephyra::Arbitrary)]
struct GenModel {
    #[ephyra(gen = gens::pick_from(vec!["anthropic".to_owned(), "ollama".to_owned(), "openai".to_owned(), "local".to_owned()]))]
    provider: String,
    #[ephyra(gen = gens::pick_from(vec!["alpha".to_owned(), "beta".to_owned(), "gamma".to_owned(), "delta".to_owned()]))]
    id: String,
    #[ephyra(gen = gens::string_len(gens::ascii_char(), 0..=16))]
    name: String,
    enabled: bool,
    #[ephyra(gen = gens::vec(gens::pick_from(vec!["text".to_owned(), "image".to_owned(), "audio".to_owned()])).len(0..=3))]
    outputs: Vec<String>,
}

impl GenModel {
    fn into_model(self) -> Model {
        Model {
            reference: ModelRef {
                provider: self.provider,
                id: self.id,
            },
            name: self.name,
            enabled: self.enabled,
            capabilities: Capabilities {
                output: self.outputs,
            },
        }
    }
}

#[ephyra::test(
    gen = (
        gens::vec(ephyra::any::<GenModel>()).len(0..=20),
        gens::option(ephyra::any::<GenModel>()),
    ),
    tests = 2_000
)]
fn catalog_filters_sorts_and_deduplicates_text_models(
    specs: Vec<GenModel>,
    default_spec: Option<GenModel>,
) {
    let expected_keys: BTreeSet<(String, String)> = specs
        .iter()
        .filter(|m| m.enabled && m.outputs.iter().any(|o| o == "text"))
        .map(|m| (m.provider.clone(), m.id.clone()))
        .collect();
    let expected_default = default_spec
        .as_ref()
        .filter(|m| m.enabled && m.outputs.iter().any(|o| o == "text"))
        .map(|m| ModelRef {
            provider: m.provider.clone(),
            id: m.id.clone(),
        });

    let models: Vec<Model> = specs.into_iter().map(GenModel::into_model).collect();
    let default = default_spec.map(GenModel::into_model);

    let built = catalog(models, default);
    assert_eq!(
        built.default.as_ref().map(|m| m.reference.clone()),
        expected_default
    );

    let actual_keys: Vec<(String, String)> = built
        .models
        .iter()
        .map(|m| {
            assert!(m.supports_text());
            let _ = m.reference.key();
            let _ = m.label();
            (m.reference.provider.clone(), m.reference.id.clone())
        })
        .collect();

    for pair in actual_keys.windows(2) {
        assert!(
            pair[0] < pair[1],
            "catalog must be strictly sorted and unique"
        );
    }
    let expected_sorted: Vec<_> = expected_keys.into_iter().collect();
    assert_eq!(actual_keys, expected_sorted);
}
