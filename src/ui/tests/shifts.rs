//! Layout shift: what arrives on its own, an answer from OpenCode, a failed save, an error,
//! leaves the control the writer is about to press where it was.

use super::*;
use crate::opencode::{Cancellation, ModelCatalog, SuggestError};

/// Where `key` sits once everything has settled: its left, top, right and bottom edges.
fn edges(rt: &mut Runtime<State>, key: &str) -> [f32; 4] {
    rt.settle_all();
    rt.frame(0.0);
    let ([x, y, w, h], _) = rt.presented(key).unwrap_or_else(|| panic!("missing {key}"));
    [x, y, x + w, y + h]
}

fn catalog() -> ModelCatalog {
    let models = || {
        serde_json::from_value::<Vec<_>>(serde_json::json!([
            { "providerID": "amazon-bedrock-us-east-1-cross-region",
              "id": "anthropic.claude-opus-5-5-20261101-v1:0",
              "name": "Claude Opus 5.5 (Thinking, 1M context) — Bedrock cross-region inference profile",
              "enabled": true, "capabilities": { "output": ["text"] } },
            { "providerID": "ollama", "id": "q", "name": "Q",
              "enabled": true, "capabilities": { "output": ["text"] } }
        ]))
        .unwrap()
    };
    ModelCatalog {
        default: models().into_iter().next(),
        models: models(),
    }
}

#[test]
fn ai_settings_stays_put_as_opencode_answers() {
    let mut rt = runtime();
    command(&mut rt, ',', false, 0.01);
    rt.update(|s, _| {
        s.ai_panel_mut().unwrap().connection = Connection::Checking(Cancellation::default());
    });
    let checking = edges(&mut rt, "ai-refresh");
    let close = edges(&mut rt, "ai-settings-dialog/header/close");

    rt.update(|s, _| {
        s.ai_panel_mut().unwrap().connection = Connection::Ready {
            catalog: catalog(),
            test: ModelTest::Idle,
        };
    });
    let ready = edges(&mut rt, "ai-refresh");
    assert_eq!(
        (ready[1], ready[2]),
        (checking[1], checking[2]),
        "Refresh holds its place as the models arrive"
    );
    assert_eq!(edges(&mut rt, "ai-settings-dialog/header/close"), close);
    let test = edges(&mut rt, "ai-test");

    rt.update(|s, _| {
        s.ai_panel_mut().unwrap().connection = Connection::Ready {
            catalog: catalog(),
            test: ModelTest::Finished(Err(SuggestError::ProviderRejected)),
        };
    });
    assert_eq!(
        edges(&mut rt, "ai-test"),
        test,
        "the test result lands below"
    );
    assert_eq!(edges(&mut rt, "ai-settings-dialog/header/close"), close);
}

#[test]
fn a_failed_save_leaves_the_save_dialogs_buttons_in_place() {
    let mut rt = runtime();
    rt.update(|s, tx| {
        s.changed(tx);
        s.new_draft(tx);
    });
    assert!(rt.state.needs_save_confirmation());
    let buttons = ["discard", "cancel", "save-changes"].map(|key| edges(&mut rt, key));
    rt.update(|s, _| {
        s.error = Some(
            "Couldn’t save the draft. /Users/aleksandra/Writing/Q3 Board Deck — FINAL (revised) v12.md: No space left on device (os error 28)"
                .into(),
        );
    });
    let after = ["discard", "cancel", "save-changes"].map(|key| edges(&mut rt, key));
    assert!(rt.find("save-error").is_some());
    assert_eq!(after, buttons);
}

#[test]
fn walking_through_findings_keeps_each_button_under_the_pointer() {
    let mut rt = runtime();
    let quotes = [
        "The first word that comes to mind is usually useful.",
        "There is just a little more space between them.",
    ];
    rt.update(|s, tx| {
        let proposals = quotes
            .map(|quote| crate::lab::Proposal {
                quote: quote.into(),
                replacement: Some(quote.replace('.', "!")),
                reason: "A longer reason that takes the line to its end and wraps once more."
                    .into(),
            })
            .into();
        s.ui.lab = Lab::Preview(crate::lab::Preview::from_proposals(
            Review::Punctuation,
            SAMPLE,
            0..SAMPLE.len(),
            proposals,
        ));
        tx.instant();
    });
    let keys = ["apply-review", "next-finding", "close-review"];
    let before = keys.map(|key| edges(&mut rt, key));

    click(&mut rt, "next-finding", 0.01);
    assert!(rt.state.ui.lab.preview().unwrap().selected().is_some());
    let walking = keys.map(|key| edges(&mut rt, key));
    assert_eq!(walking[0], before[0], "Apply edits stays");
    assert_eq!(
        walking[1][..2],
        before[1][..2],
        "Next starts where Walk through did"
    );
    assert_eq!(walking[2], before[2], "Done stays");

    click(&mut rt, "keep-finding", 0.02);
    let keep = edges(&mut rt, "keep-finding");
    assert_eq!(keys.map(|key| edges(&mut rt, key)), walking);
    click(&mut rt, "next-finding", 0.03);
    assert_eq!(keys.map(|key| edges(&mut rt, key)), walking);
    assert_eq!(edges(&mut rt, "keep-finding")[2], keep[2]);
}

/// An error that lands while the writer works on Alternatives leaves its controls alone.
#[test]
fn an_error_leaves_the_rails_where_they_were() {
    let mut rt = runtime();
    rt.set_viewport((770.0, 490.0), 2.0);
    rt.update(|s, tx| {
        (crate::app::SCENES
            .iter()
            .find(|(name, _)| *name == "worst")
            .unwrap()
            .1)(s);
        s.error = None;
        tx.instant();
    });
    let keys = [
        "commit-choice",
        "suggest",
        "insert-overflow",
        "overflow-drag",
    ];
    let before = keys.map(|key| edges(&mut rt, key));
    rt.update(|s, _| {
        s.error =
            Some("Couldn’t autosave this session. Operation not permitted (os error 1)".into())
    });
    let after = keys.map(|key| edges(&mut rt, key));
    assert!(rt.find("error-banner").is_some());
    assert_eq!(after, before);
}
