//! Worst-case data for the dev scenes: what real drafts, files and model lists look like at
//! their longest, shortest and least Latin. `--scene worst…` swaps it in where the demo loads.

use std::path::PathBuf;

use rune::TextEdit;

use crate::{
    app::{
        Lab, Origin, State,
        ai_settings::{AiPanel, Connection, ModelTest},
        files::{FileFlow, Transition},
        overlay::Overlay,
    },
    document::{ChoiceSource, Draft, Scope},
    lab::{Preview, Proposal, Review},
    opencode::{ModelCatalog, SuggestError},
};

const HEADING: &str = "Notes from the Q3 offsite: Aleksandra Wiśniewska-Kowalczyk on pricing, onboarding and the Benachrichtigungseinstellungen page";
const LINKS: &str = "Send the revised deck to bartholomew.fitzgerald@northwind-industries-holdings.example.com before Friday. The latest version lives at https://example.com/workspaces/northwind/projects/q3-launch/docs/9f8e7d6c5b4a?tab=comments&filter=unresolved and nobody can find it.";
const SCRIPTS: &str = "Đặng Thị Ngọc Hân asked whether the German build still cuts off Benachrichtigungseinstellungen in the sidebar. 王秀英说中文版本也有同样的问题，因为整段文字没有空格。 نور الهدى عبد الرحمن saw it in the Arabic build too. 👩🏽‍💻 Priya is on it.";
const LONG_WORD: &str = "Benachrichtigungseinstellungen";
const MISSING_FILE: &str = "/Users/aleksandra/Library/Mobile Documents/com~apple~CloudDocs/Writing/2026/Q3 Board Deck — FINAL (revised) v12 [approved by legal].md";
const UNBROKEN_FILE: &str = "/Users/aleksandra/Writing/Q3_Board_Deck_FINAL_revised_v12_approved_by_legal_IMG_20250914_183022.md";

/// A chapter-length draft whose first lines carry every hard string at once.
fn draft_text() -> String {
    // A long draft: the sample's body as the chapter that follows the notes, enough times to
    // pass a thousand words.
    let body = super::SAMPLE
        .split_once("\n\n")
        .map_or(super::SAMPLE, |(_, body)| body);
    let chapter = std::iter::repeat_n(body, 8)
        .collect::<Vec<_>>()
        .join("\n\n");
    format!("{HEADING}\n\n{LINKS}\n\n{SCRIPTS}\n\n{chapter}")
}

fn worst_draft(state: &mut State) -> u64 {
    let text = draft_text();
    state.draft = Draft::new(&text);
    state.origin = Origin::File(PathBuf::from(UNBROKEN_FILE));
    let at = text
        .find(LONG_WORD)
        .expect("the heading names the long word");
    let word = state
        .draft
        .group(at..at + LONG_WORD.len(), Scope::Word)
        .expect("the long word is a valid alternative range");
    let choices: [(&str, ChoiceSource); 13] = [
        ("notification settings", ChoiceSource::Writer),
        ("Mitteilungseinstellungen", ChoiceSource::Writer),
        (
            "https://example.com/settings/notifications?tab=email&digest=weekly",
            ChoiceSource::Writer,
        ),
        ("N", ChoiceSource::Writer),
        ("通知设置", ChoiceSource::Ai),
        ("إعدادات الإشعارات", ChoiceSource::Ai),
        ("🔔 settings", ChoiceSource::Ai),
        (
            "notification preferences for everyone in the workspace",
            ChoiceSource::Ai,
        ),
        ("alerts", ChoiceSource::Ai),
        ("Paramètres de notification", ChoiceSource::Ai),
        ("Đặt thông báo", ChoiceSource::Ai),
        ("prefs", ChoiceSource::Ai),
        ("Benachrichtigungseinstellungsübersicht", ChoiceSource::Ai),
    ];
    for (choice, source) in choices {
        state.draft.add_choice(word, choice, source);
    }
    let at = text.find(LINKS).expect("the draft holds the links");
    let sentence_end = at + LINKS.find(". ").expect("two sentences") + 1;
    let sentence = state
        .draft
        .group(at..sentence_end, Scope::Sentence)
        .expect("the first sentence is a valid alternative range");
    state.draft.add_choice(
        sentence,
        "Before Friday, send the deck to bartholomew.fitzgerald@northwind-industries-holdings.example.com.",
        ChoiceSource::Writer,
    );
    state.draft.overflow = TextEdit::new(
        "https://example.com/workspaces/northwind/projects/q3-launch/docs/9f8e7d6c5b4a?tab=comments&filter=unresolved\n\n王秀英：先把定价部分放在这里，等结构清楚了再放回去。\n\nJ",
    );
    state.revision.document += 1;
    word
}

fn catalog() -> ModelCatalog {
    let names = [
        (
            "amazon-bedrock-us-east-1-cross-region",
            "anthropic.claude-opus-5-5-20261101-v1:0",
            "Claude Opus 5.5 (Thinking, 1M context) — Bedrock cross-region inference profile",
        ),
        ("ollama", "q", "Q"),
        (
            "openrouter",
            "meta-llama/llama-4-maverick-17b-128e-instruct:free",
            "Llama 4 Maverick 17B 128E Instruct (free)",
        ),
        (
            "lmstudio",
            "qwen3-30b-a3b-mlx-4bit",
            "qwen3-30b-a3b-mlx-4bit",
        ),
    ];
    let models = || {
        let list = names
            .iter()
            .map(|(provider, id, name)| {
                serde_json::json!({
                    "providerID": provider, "id": id, "name": name, "enabled": true,
                    "capabilities": { "output": ["text"] }
                })
            })
            .collect::<Vec<_>>();
        serde_json::from_value::<Vec<_>>(serde_json::Value::Array(list))
            .expect("the worst-case catalog is valid")
    };
    ModelCatalog {
        default: models().into_iter().next(),
        models: models(),
    }
}

pub(crate) fn alternatives(s: &mut State) {
    let word = worst_draft(s);
    s.ui.show_alternatives = true;
    s.ui.group = Some(word);
    s.ui.show_overflow = true;
    s.ui.new_choice = TextEdit::new(
        "Benachrichtigungseinstellungen-Übersichtsseite-für-Administratorinnen-und-Teamleiter",
    );
    s.error = Some(format!(
        "Couldn’t open {MISSING_FILE}. Operation not permitted (os error 1)"
    ));
}

pub(crate) fn lab(s: &mut State) {
    worst_draft(s);
    let text = s.draft.editor.text.clone();
    let quote = LINKS[..LINKS.find(". ").expect("two sentences") + 1].to_owned();
    let mut preview = Preview::from_proposals(
        Review::Punctuation,
        &text,
        0..text.len(),
        vec![
            Proposal {
                quote: quote.clone(),
                replacement: Some(format!("{quote} Ask Đặng Thị Ngọc Hân for the shortened link to https://example.com/workspaces/northwind/projects/q3-launch/docs/9f8e7d6c5b4a?tab=comments&filter=unresolved first.")),
                reason: "The sentence names a deadline but not who confirms it; the request reads as a suggestion rather than an instruction, so readers outside the offsite may not act on it before Friday.".into(),
            },
            Proposal {
                quote: "nobody can find it.".into(),
                replacement: Some("it is hard to find.".into()),
                reason: "Overstated.".into(),
            },
        ],
    );
    preview.step(1);
    s.ui.lab = Lab::Preview(preview);
}

pub(crate) fn settings(s: &mut State) {
    worst_draft(s);
    let mut panel = AiPanel::new(Connection::Ready {
        catalog: catalog(),
        test: ModelTest::Finished(Err(SuggestError::ProviderRejected)),
    });
    panel.picker = Default::default();
    s.overlay = Some(Overlay::AiSettings(Box::new(panel)));
}

pub(crate) fn unsaved(s: &mut State) {
    worst_draft(s);
    s.flow = FileFlow::Confirming(Transition::Quit);
    s.error = Some(format!(
        "Couldn’t save the draft. {UNBROKEN_FILE}: No space left on device (os error 28)"
    ));
}

pub(crate) fn one(s: &mut State) {
    s.draft = Draft::new("J");
    s.origin = Origin::File(PathBuf::from("/Users/jo/J.md"));
    s.ui.show_overflow = true;
    s.draft.overflow = TextEdit::new("J");
}
