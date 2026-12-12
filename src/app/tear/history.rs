use rune::Tx;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tear_host::{Choice, Failure, HostCtx, expect_eq};

use super::Scenario;
use crate::{
    app::State,
    document::{ChoiceSource, Draft, Scope},
};

// A small independent editor: words have identities, no byte offsets or selected indices.
#[derive(Clone)]
struct Versions {
    prefix: String,
    words: Vec<String>,
    shown: String,
}

impl Versions {
    fn text(&self) -> String {
        let article = if self.shown == "owl" { "An" } else { "A" };
        format!("{}{article} {} sleeps.", self.prefix, self.shown)
    }
}

pub(super) struct History {
    state: State,
    group: u64,
    current: Versions,
    undo: Vec<Versions>,
    redo: Vec<Versions>,
    // Native text edits and choice removals have different undo commands.
    text_undo: Vec<Versions>,
    text_redo: Vec<Versions>,
    next: u32,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub(super) enum Action {
    Cycle,
    Reorder,
    Add,
    RemoveCurrent,
    RemoveOther,
    UndoRemoval,
    RedoRemoval,
    Type,
    UndoText,
    RedoText,
}

impl Scenario for History {
    const ID: &'static str = "history";
    const BUG: &'static str = "lost-undo";
    type Action = Action;

    fn start(_: &HostCtx) -> Result<Self, Failure> {
        let current = Versions {
            prefix: String::new(),
            words: ["fox", "owl", "lémur", "🐈"].map(String::from).into(),
            shown: "fox".into(),
        };
        let mut state = State::new(Draft::new(&current.text()));
        let group = state.draft.group(2..5, Scope::Word).unwrap();
        for word in &current.words[1..] {
            state.draft.add_choice(group, word, ChoiceSource::Writer);
        }
        Ok(Self {
            state,
            group,
            current,
            undo: vec![],
            redo: vec![],
            text_undo: vec![],
            text_redo: vec![],
            next: 0,
        })
    }

    fn choices(&self) -> Vec<Choice<Action>> {
        use Action::*;
        let mut actions = vec![Choice::exact(Add), Choice::exact(Type)];
        if self.current.words.len() > 1 {
            actions.extend([Cycle, Reorder, RemoveOther].map(Choice::exact));
            actions.push(Choice::exact(RemoveCurrent).weight(3));
        }
        if !self.text_undo.is_empty() {
            actions.push(Choice::exact(UndoText).weight(5));
        }
        if !self.text_redo.is_empty() {
            actions.push(Choice::exact(RedoText).weight(5));
        }
        for (stack, action) in [(&self.undo, UndoRemoval), (&self.redo, RedoRemoval)] {
            actions.push(Choice::exact(action).weight(if stack.is_empty() { 1 } else { 6 }));
        }
        actions
    }

    fn step(&mut self, action: Action, plant: bool) -> Result<(), Failure> {
        use Action::*;
        let tx = &mut Tx::default();
        let s = &mut self.state;
        let v = &mut self.current;
        let selected = v.words.iter().position(|w| *w == v.shown).unwrap();
        let n = v.words.len();
        if matches!(action, Type | Cycle | Add) {
            let mut before = v.clone();
            // The composer registers the new choice before switching the wording.
            if matches!(action, Add) {
                before.words.push(format!("kitten{}", self.next + 1));
            }
            if self.text_undo.len() == 32 {
                self.text_undo.remove(0);
            }
            self.text_undo.push(before);
            self.text_redo.clear();
        }
        match action {
            UndoRemoval | RedoRemoval => {
                let redo = matches!(action, RedoRemoval);
                let (from, to) = if redo {
                    (&mut self.redo, &mut self.undo)
                } else {
                    (&mut self.undo, &mut self.redo)
                };
                let applied = !(plant && !redo) && s.undo_alternative_removal(redo, tx);
                expect_eq!("removal-history", applied, !from.is_empty());
                if let Some(previous) = from.pop() {
                    to.push(std::mem::replace(v, previous));
                }
                return Ok(());
            }
            RemoveCurrent | RemoveOther => {
                self.text_undo.clear();
                self.text_redo.clear();
                self.undo.push(v.clone());
                if self.undo.len() > 16 {
                    self.undo.remove(0);
                }
                self.redo.clear();
                if matches!(action, RemoveCurrent) {
                    v.shown = v.words[selected.checked_sub(1).unwrap_or(1)].clone();
                    v.words.remove(selected);
                    expect_eq!(
                        "inline-removal",
                        s.remove_inline_alternative(self.group, tx),
                        true
                    );
                } else {
                    let other = (selected + 1) % n;
                    v.words.remove(other);
                    expect_eq!(
                        "rail-removal",
                        s.remove_alternative(self.group, other, selected, tx),
                        true
                    );
                }
                return Ok(());
            }
            Cycle => {
                s.cycle(self.group, 1, tx);
                v.shown = v.words[(selected + 1) % n].clone();
            }
            Reorder => {
                s.move_alternative(self.group, 0, n - 1, tx);
                v.words.rotate_left(1);
            }
            Add => {
                self.next += 1;
                v.shown = format!("kitten{}", self.next);
                v.words.push(v.shown.clone());
                s.ui.group = Some(self.group);
                s.ui.new_choice.insert(&v.shown);
                s.add_alternative(tx);
            }
            Type => {
                s.draft.editor.undo_group(|e| {
                    e.set_caret(0);
                    e.insert("雪 ");
                });
                s.input_changed(tx);
                v.prefix.push_str("雪 ");
            }
            UndoText | RedoText => {
                let (from, to) = if matches!(action, UndoText) {
                    s.draft.editor.undo();
                    (&mut self.text_undo, &mut self.text_redo)
                } else {
                    s.draft.editor.redo();
                    (&mut self.text_redo, &mut self.text_undo)
                };
                s.ui.undo_key = true;
                s.input_changed(tx);
                to.push(std::mem::replace(v, from.pop().unwrap()));
            }
        }
        if matches!(action, Reorder) {
            self.text_undo.clear();
            self.text_redo.clear();
        }
        self.undo.clear();
        self.redo.clear();
        Ok(())
    }

    fn check(&self) -> Result<(), Failure> {
        let draft = &self.state.draft;
        let group = draft
            .find(self.group)
            .ok_or_else(|| Failure::assert("group", "lost the marked word"))?;
        let words: Vec<_> = group.choices.iter().map(|c| &c.text).collect();
        expect_eq!("draft-text", draft.editor.text, self.current.text());
        expect_eq!("choice-order", words, self.current.words);
        expect_eq!(
            "marked-word",
            draft.editor.text.get(group.range.clone()),
            self.current.shown
        );
        expect_eq!("selection", words.get(group.selected), self.current.shown);
        expect_eq!(
            "original",
            group.original_index(),
            self.current.words.iter().position(|w| w == "fox")
        );
        Ok(())
    }

    fn snapshot(&self) -> Value {
        json!({"text": self.state.draft.editor.text, "alternatives": self.state.draft.alternatives(),
               "undo": self.undo.len(), "redo": self.redo.len(),
               "textUndo": self.text_undo.len(), "textRedo": self.text_redo.len()})
    }
}
