//! Change the text on both sides of a marked word while a Lab preview is open.
use rune::Tx;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tear_host::{Choice, Failure, HostCtx, expect_eq};

use super::Scenario;
use crate::{
    app::{Lab, State},
    document::{ChoiceSource, Draft, Scope},
    lab::{Preview, Proposal, Review},
};

const NOTE: &str = "Café.\n";

pub(super) struct Workspace {
    state: State,
    group: u64,
    prefix: bool,
    notes: usize,
    orange: bool,
    ghost: bool,
    corrected: bool,
    include_fix: Option<bool>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub(super) enum Action {
    Stash,
    Insert,
    Cycle,
    Ghost,
    Proofread,
    Keep,
    Apply,
    Retype,
    Reload,
}

impl Workspace {
    fn text(&self) -> String {
        let start = if self.prefix { NOTE } else { "" };
        let animal = if self.orange {
            "An orange fox"
        } else {
            "A red fox"
        };
        let noun = if self.corrected { "draft" } else { "dxraft" };
        format!("{start}{animal} keeps a {noun}.")
    }
}

impl Scenario for Workspace {
    const ID: &'static str = "workspace";
    const BUG: &'static str = "lost-note";
    type Action = Action;

    fn start(_: &HostCtx) -> Result<Self, Failure> {
        let mut state = State::new(Draft::new("Café.\nA red fox keeps a dxraft."));
        let at = NOTE.len() + 2;
        let group = state.draft.group(at..at + 3, Scope::Word).unwrap();
        state.draft.add_choice(group, "orange", ChoiceSource::Ai);
        Ok(Self {
            state,
            group,
            prefix: true,
            notes: 0,
            orange: false,
            ghost: false,
            corrected: false,
            include_fix: None,
        })
    }

    fn choices(&self) -> Vec<Choice<Action>> {
        use Action::*;
        let mut choices = vec![
            Choice::exact(Cycle),
            Choice::exact(Ghost),
            Choice::exact(Reload),
        ];
        choices.push(Choice::exact(if self.prefix { Stash } else { Insert }).weight(2));
        if self.include_fix.is_some() {
            choices.push(Choice::exact(Keep).weight(2));
            choices.push(Choice::exact(Apply).weight(4));
        } else {
            choices.push(Choice::exact(if self.corrected { Retype } else { Proofread }).weight(3));
        }
        choices
    }

    fn step(&mut self, action: Action, plant: bool) -> Result<(), Failure> {
        use Action::*;
        let expected = self.text();
        let s = &mut self.state;
        let tx = &mut Tx::default();
        match action {
            Stash => {
                s.stash(0..NOTE.len(), tx);
                self.prefix = false;
                self.notes += 1;
                if plant {
                    s.draft.overflow.clear();
                }
            }
            Insert => {
                s.draft.editor.set_caret(0);
                s.draft.overflow.set_selection(0, NOTE.len());
                s.insert_overflow(tx);
                self.prefix = true;
            }
            Cycle => {
                s.cycle(self.group, 1, tx);
                self.orange = !self.orange;
            }
            Ghost => {
                let at = expected.find("fox").unwrap();
                s.toggle_ghost(at..at + 3, tx);
                self.ghost = !self.ghost;
                return Ok(());
            }
            Proofread => {
                s.ui.lab = Lab::Preview(Preview::from_proposals(
                    Review::Punctuation,
                    &s.draft.editor.text,
                    0..expected.len(),
                    vec![Proposal {
                        quote: "dxraft".into(),
                        replacement: Some("draft".into()),
                        reason: "Typo".into(),
                    }],
                ));
                self.include_fix = Some(true);
                return Ok(());
            }
            Keep => {
                s.keep_finding(0);
                self.include_fix = self.include_fix.map(|include| !include);
                return Ok(());
            }
            Apply => {
                s.apply_review(tx);
                self.corrected = self.include_fix.unwrap();
            }
            Retype => {
                let at = expected.find("draft").unwrap();
                s.draft.editor.set_caret(at + 1);
                s.draft.editor.insert("x");
                s.input_changed(tx);
                self.corrected = false;
            }
            Reload => {
                let bytes = serde_json::to_vec(&s.draft.snapshot()).unwrap();
                let draft = Draft::restore(serde_json::from_slice(&bytes).unwrap())
                    .map_err(|why| Failure::assert("reopen", why))?;
                *s = State::new(draft);
            }
        }
        self.include_fix = None;
        Ok(())
    }

    fn check(&self) -> Result<(), Failure> {
        let s = &self.state;
        let d = &s.draft;
        let text = self.text();
        expect_eq!("workspace-text", d.editor.text, text);
        expect_eq!(
            "overflow-notes",
            d.overflow.text,
            vec![NOTE; self.notes].join("\n\n")
        );
        let group = d
            .find(self.group)
            .ok_or_else(|| Failure::assert("word", "lost variant group"))?;
        let word = if self.orange { "orange" } else { "red" };
        expect_eq!("word-anchor", text.get(group.range.clone()), word);
        expect_eq!("active-word", group.selected, usize::from(self.orange));
        expect_eq!(
            "ai-source",
            group
                .choices
                .get(1)
                .is_some_and(|c| c.source() == ChoiceSource::Ai),
            true
        );
        let ghosts: Vec<_> = d.ghost_marks().map(|m| text.get(m.range())).collect();
        expect_eq!(
            "ghost-anchor",
            ghosts,
            if self.ghost { vec!["fox"] } else { vec![] }
        );
        let preview = s.ui.lab.preview();
        expect_eq!(
            "preview-lifetime",
            preview.is_some(),
            self.include_fix.is_some()
        );
        if let Some(preview) = preview {
            expect_eq!(
                "typo-anchor",
                preview
                    .findings()
                    .first()
                    .and_then(|f| text.get(f.range.clone())),
                "dxraft"
            );
            expect_eq!(
                "include-fix",
                preview.patches().count(),
                usize::from(self.include_fix.unwrap())
            );
        }
        Ok(())
    }

    fn snapshot(&self) -> Value {
        json!({"draft": self.state.draft.snapshot(), "includeFix": self.include_fix})
    }
}
