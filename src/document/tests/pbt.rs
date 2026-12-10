use std::collections::HashSet;
use std::ops::Range;

use ephyra::gens;
use ephyra::prelude::*;

use super::*;

fn char_boundary_at(text: &str, index: usize) -> usize {
    let boundaries: Vec<usize> = text
        .char_indices()
        .map(|(i, _)| i)
        .chain(std::iter::once(text.len()))
        .collect();
    boundaries[index % boundaries.len()]
}

fn pick_range(text: &str, a: usize, b: usize) -> Range<usize> {
    let x = char_boundary_at(text, a);
    let y = char_boundary_at(text, b);
    if x <= y { x..y } else { y..x }
}

fn unicode_char() -> impl Gen<Value = char> {
    gens::pick_from(vec![
        'a', 'e', 'i', 'o', 'u', 'h', 'n', 's', 't', 'A', 'E', ' ', '\t', '\n', '\r', '.', ',',
        '!', '?', 'é', 'ü', '—', '’', '🙂', '\u{0301}',
    ])
}

fn draft_text_gen() -> impl Gen<Value = String> {
    gens::frequency(vec![
        (
            3,
            gens::pick_from(vec![
                "A sketch, then a café.".to_owned(),
                "An hour at a university with an honest user.".to_owned(),
                "First line.\n\nSecond café line!\nThird 🙂 line.".to_owned(),
                "a a an A An hour one euro".to_owned(),
                "   ".to_owned(),
                String::new(),
            ])
            .boxed(),
        ),
        (5, gens::string_len(unicode_char(), 0..=48).boxed()),
        (2, gens::string_len(gens::char(), 0..=32).boxed()),
    ])
}

fn word_or_phrase_gen() -> impl Gen<Value = String> {
    gens::frequency(vec![
        (
            4,
            gens::pick_from(vec![
                "outline".to_owned(),
                "sketch".to_owned(),
                "hour".to_owned(),
                "honest".to_owned(),
                "user".to_owned(),
                "unicorn".to_owned(),
                "euro".to_owned(),
                "one".to_owned(),
                "café".to_owned(),
                "🙂 draft".to_owned(),
                "a".to_owned(),
                "an".to_owned(),
                "A".to_owned(),
                "An".to_owned(),
                "  padded  ".to_owned(),
                "line one\nline two".to_owned(),
                "   ".to_owned(),
                String::new(),
            ])
            .boxed(),
        ),
        (4, gens::string_len(unicode_char(), 0..=20).boxed()),
        (2, gens::string_len(gens::char(), 0..=16).boxed()),
    ])
}

#[derive(Clone, Copy, Debug, ephyra::Arbitrary)]
enum GenScope {
    Word,
    Sentence,
    Paragraph,
}

impl From<GenScope> for Scope {
    fn from(scope: GenScope) -> Self {
        match scope {
            GenScope::Word => Self::Word,
            GenScope::Sentence => Self::Sentence,
            GenScope::Paragraph => Self::Paragraph,
        }
    }
}

#[derive(Clone, Copy, Debug, ephyra::Arbitrary)]
enum GenSource {
    Writer,
    Suggestion,
    Ai,
}

impl From<GenSource> for ChoiceSource {
    fn from(source: GenSource) -> Self {
        match source {
            GenSource::Writer => Self::Writer,
            GenSource::Suggestion => Self::Suggestion,
            GenSource::Ai => Self::Ai,
        }
    }
}

#[derive(Clone, Debug, ephyra::Arbitrary)]
enum DraftOp {
    Undo,
    Redo,
    UndoRemoval,
    RedoRemoval,
    SnapshotRestore,
    GroupAt {
        scope: GenScope,
        #[ephyra(gen = gens::int(0usize..=64))]
        caret: usize,
    },
    GroupRange {
        scope: GenScope,
        #[ephyra(gen = gens::int(0usize..=64))]
        a: usize,
        #[ephyra(gen = gens::int(0usize..=64))]
        b: usize,
    },
    AddChoice {
        #[ephyra(gen = gens::int(0usize..=8))]
        group_idx: usize,
        #[ephyra(gen = word_or_phrase_gen())]
        text: String,
        source: GenSource,
    },
    Choose {
        #[ephyra(gen = gens::int(0usize..=8))]
        group_idx: usize,
        #[ephyra(gen = gens::int(0usize..=8))]
        choice_idx: usize,
        keep_selection: bool,
    },
    MoveChoice {
        #[ephyra(gen = gens::int(0usize..=8))]
        group_idx: usize,
        #[ephyra(gen = gens::int(0usize..=8))]
        from: usize,
        #[ephyra(gen = gens::int(0usize..=8))]
        to: usize,
    },
    RemoveChoice {
        #[ephyra(gen = gens::int(0usize..=8))]
        group_idx: usize,
        #[ephyra(gen = gens::int(0usize..=8))]
        index: usize,
        #[ephyra(gen = gens::int(0usize..=8))]
        fallback: usize,
    },
    Replace {
        #[ephyra(gen = gens::int(0usize..=64))]
        a: usize,
        #[ephyra(gen = gens::int(0usize..=64))]
        b: usize,
        #[ephyra(gen = word_or_phrase_gen())]
        text: String,
    },
    BatchReplace {
        #[ephyra(gen = gens::vec((gens::int(0usize..=64), gens::int(0usize..=64), word_or_phrase_gen())).len(1..=4))]
        edits: Vec<(usize, usize, String)>,
    },
    DirectEdit {
        #[ephyra(gen = gens::int(0usize..=64))]
        a: usize,
        #[ephyra(gen = gens::int(0usize..=64))]
        b: usize,
        #[ephyra(gen = word_or_phrase_gen())]
        text: String,
    },
    ToggleGhost {
        #[ephyra(gen = gens::int(0usize..=64))]
        a: usize,
        #[ephyra(gen = gens::int(0usize..=64))]
        b: usize,
    },
    EditOverflow {
        #[ephyra(gen = word_or_phrase_gen())]
        text: String,
    },
}

fn assert_draft_invariants(draft: &Draft, step: &str) {
    let text = &draft.editor.text;
    assert_eq!(draft.last_text, *text, "{step}: last_text out of sync");
    assert!(
        text.is_char_boundary(draft.editor.anchor) && draft.editor.anchor <= text.len(),
        "{step}: invalid editor anchor {} for len {}",
        draft.editor.anchor,
        text.len()
    );
    assert!(
        text.is_char_boundary(draft.editor.focus) && draft.editor.focus <= text.len(),
        "{step}: invalid editor focus {} for len {}",
        draft.editor.focus,
        text.len()
    );

    let mut ids = HashSet::new();
    for group in draft.alternatives() {
        assert_ne!(group.id, 0, "{step}: alternative group has id 0");
        assert!(
            ids.insert(group.id),
            "{step}: duplicate alternative group id {}",
            group.id
        );
        assert!(
            valid_range(text, &group.range),
            "{step}: invalid range {:?} for text {:?}",
            group.range,
            text
        );
        assert!(
            !text[group.range.clone()].trim().is_empty(),
            "{step}: whitespace-only range {:?} in {:?}",
            group.range,
            text
        );
        assert!(
            !group.choices.is_empty(),
            "{step}: group {} has no choices",
            group.id
        );
        assert!(
            group.selected < group.choices.len(),
            "{step}: selected {} out of bounds for len {}",
            group.selected,
            group.choices.len()
        );
        assert_eq!(
            group.choices[group.selected].text,
            text[group.range.clone()],
            "{step}: selected choice text disagrees with draft text"
        );
        assert!(
            if group.original_removed {
                group.original_at == 0
            } else {
                group.original_at < group.choices.len()
            },
            "{step}: invalid original_at {} (removed={}) for len {}",
            group.original_at,
            group.original_removed,
            group.choices.len()
        );
        assert!(
            group.choices.iter().all(|c| !c.text.trim().is_empty()),
            "{step}: empty or whitespace-only choice in group {}: {:?}",
            group.id,
            group.choices
        );
        assert!(
            group
                .choices
                .iter()
                .enumerate()
                .all(|(i, c)| !group.choices[i + 1..].iter().any(|o| o.text == c.text)),
            "{step}: duplicate choices in group {}: {:?}",
            group.id,
            group.choices
        );
    }

    // Check lookup helpers at every group boundary.
    for group in draft.alternatives() {
        for byte in [group.range.start, group.range.end] {
            if let Some(found) = draft.at(byte, None) {
                let g = draft.find(found).expect("at() returned missing id");
                assert!(g.range.start <= byte && byte <= g.range.end);
            }
            if let Some(found) = draft.variant_at(byte) {
                let g = draft.find(found).expect("variant_at() returned missing id");
                assert!(g.range.start <= byte && byte <= g.range.end);
                assert!(g.choices.len() > 1);
            }
            if let Some(found) = draft.variant_ending_at(byte, Some(group.id)) {
                let g = draft
                    .find(found)
                    .expect("variant_ending_at() returned missing id");
                assert_eq!(g.range.end, byte);
                assert!(g.choices.len() > 1);
            }
        }
    }
}

#[ephyra::test(gen = (draft_text_gen(), draft_text_gen()), tests = 2_000)]
fn changed_range_transforms_before_into_after(pair: (String, String)) {
    let (before, after) = pair;
    let (range, new_len) = changed_range(&before, &after);
    assert!(
        before.get(range.clone()).is_some(),
        "changed_range returned invalid range {range:?} for {before:?}"
    );
    let inserted = after
        .get(range.start..range.start + new_len)
        .expect("changed_range returned invalid inserted slice in after");
    let mut rebuilt = before.clone();
    rebuilt.replace_range(range, inserted);
    assert_eq!(rebuilt, after);
}

#[ephyra::test(gen = (draft_text_gen(), gens::int(0usize..=128), ephyra::any::<GenScope>()), tests = 2_000)]
fn scope_at_always_returns_valid_trimmed_utf8_range(case: (String, usize, GenScope)) {
    let (text, raw_caret, scope) = case;
    let caret = char_boundary_at(&text, raw_caret);
    let scope = Scope::from(scope);
    let range = scope.at(&text, caret);
    assert!(range.start <= range.end);
    let slice = text
        .get(range.clone())
        .expect("Scope::at returned non-UTF-8 or out-of-bounds range");
    assert_eq!(slice.trim(), slice, "Scope::at should return trimmed range");
    let _ = Scope::infer(&text);
}

#[ephyra::test(
    gen = (draft_text_gen(), gens::vec(ephyra::any::<DraftOp>()).len(0..=30)),
    tests = 1_000
)]
fn stateful_draft_preserves_invariants_across_operations(case: (String, Vec<DraftOp>)) {
    let (initial, ops) = case;
    let mut draft = Draft::new(&initial);
    let mut removal_undo: Vec<ChoiceRemoval> = Vec::new();
    let mut removal_redo: Vec<ChoiceRemoval> = Vec::new();
    assert_draft_invariants(&draft, "init");

    for (step_idx, op) in ops.into_iter().enumerate() {
        let label = format!("step {step_idx} ({op:?})");
        match op {
            DraftOp::GroupAt { scope, caret } => {
                let scope = Scope::from(scope);
                let byte = char_boundary_at(&draft.editor.text, caret);
                let range = scope.at(&draft.editor.text, byte);
                if draft.group(range, scope).is_some() {
                    removal_undo.clear();
                    removal_redo.clear();
                }
            }
            DraftOp::GroupRange { scope, a, b } => {
                let range = pick_range(&draft.editor.text, a, b);
                if draft.group(range, Scope::from(scope)).is_some() {
                    removal_undo.clear();
                    removal_redo.clear();
                }
            }
            DraftOp::AddChoice {
                group_idx,
                text,
                source,
            } => {
                if let Some(id) = draft
                    .alternatives()
                    .get(group_idx % draft.alternatives().len().max(1))
                    .map(|g| g.id)
                    && draft
                        .add_choice(id, &text, ChoiceSource::from(source))
                        .is_some()
                {
                    removal_undo.clear();
                    removal_redo.clear();
                }
            }
            DraftOp::Choose {
                group_idx,
                choice_idx,
                keep_selection,
            } => {
                if let Some(group) = draft
                    .alternatives()
                    .get(group_idx % draft.alternatives().len().max(1))
                {
                    let id = group.id;
                    let idx = choice_idx % group.choices.len();
                    if draft.choose(id, idx, keep_selection) {
                        removal_undo.clear();
                        removal_redo.clear();
                    }
                }
            }
            DraftOp::MoveChoice {
                group_idx,
                from,
                to,
            } => {
                if let Some(group) = draft
                    .alternatives()
                    .get(group_idx % draft.alternatives().len().max(1))
                {
                    let id = group.id;
                    let len = group.choices.len();
                    if draft.move_choice(id, from % len, to % len) {
                        removal_undo.clear();
                        removal_redo.clear();
                    }
                }
            }
            DraftOp::RemoveChoice {
                group_idx,
                index,
                fallback,
            } => {
                if let Some(group) = draft
                    .alternatives()
                    .get(group_idx % draft.alternatives().len().max(1))
                {
                    let id = group.id;
                    let len = group.choices.len();
                    if let Some(removal) = draft.remove_choice(id, index % len, fallback % len) {
                        removal_undo.push(removal);
                        removal_redo.clear();
                    }
                }
            }
            DraftOp::UndoRemoval => {
                if let Some(mut removal) = removal_undo.pop() {
                    draft.replay_choice_removal(&mut removal);
                    removal_redo.push(removal);
                }
            }
            DraftOp::RedoRemoval => {
                if let Some(mut removal) = removal_redo.pop() {
                    draft.replay_choice_removal(&mut removal);
                    removal_undo.push(removal);
                }
            }
            DraftOp::Replace { a, b, text } => {
                let range = pick_range(&draft.editor.text, a, b);
                if draft.replace(range, &text) {
                    removal_undo.clear();
                    removal_redo.clear();
                }
            }
            DraftOp::BatchReplace { edits } => {
                let mut pairs: Vec<(Range<usize>, String)> = edits
                    .into_iter()
                    .map(|(a, b, text)| (pick_range(&draft.editor.text, a, b), text))
                    .collect();
                pairs.sort_by_key(|(r, _)| (r.start, r.end));
                let mut non_overlapping: Vec<(Range<usize>, String)> = Vec::new();
                for (range, text) in pairs {
                    if non_overlapping
                        .last()
                        .is_none_or(|(prev, _)| prev.end <= range.start)
                    {
                        non_overlapping.push((range, text));
                    }
                }
                let replacements: Vec<Replacement<'_>> = non_overlapping
                    .iter()
                    .map(|(range, text)| Replacement::new(range.clone(), text))
                    .collect();
                if draft.apply_replacements(&replacements) {
                    removal_undo.clear();
                    removal_redo.clear();
                }
            }
            DraftOp::DirectEdit { a, b, text } => {
                let range = pick_range(&draft.editor.text, a, b);
                draft.editor.set_selection(range.start, range.end);
                draft.editor.insert(&text);
                draft.sync_input(false);
                removal_undo.clear();
                removal_redo.clear();
            }
            DraftOp::Undo => {
                draft.editor.undo();
                draft.sync_input(true);
                removal_undo.clear();
                removal_redo.clear();
            }
            DraftOp::Redo => {
                draft.editor.redo();
                draft.sync_input(true);
                removal_undo.clear();
                removal_redo.clear();
            }
            DraftOp::ToggleGhost { a, b } => {
                let range = pick_range(&draft.editor.text, a, b);
                if draft.toggle_ghost(range) {
                    removal_undo.clear();
                    removal_redo.clear();
                }
            }
            DraftOp::EditOverflow { text } => {
                draft.overflow.insert(&text);
                removal_undo.clear();
                removal_redo.clear();
            }
            DraftOp::SnapshotRestore => {
                let saved = serde_json::to_string(&draft.snapshot()).unwrap();
                let restored = Draft::restore(serde_json::from_str(&saved).unwrap())
                    .expect("snapshot must always restore");
                assert_draft_invariants(&restored, &format!("{label}: restored"));
                assert_eq!(restored.editor.text, draft.editor.text);
                assert_eq!(restored.overflow.text, draft.overflow.text);
                let expected_alts: Vec<_> = draft
                    .alternatives()
                    .iter()
                    .filter(|a| a.choices.len() > 1)
                    .cloned()
                    .collect();
                assert_eq!(restored.alternatives(), expected_alts.as_slice());
                let expected_ghosts: Vec<_> = draft.ghost_marks().map(MarkRange::range).collect();
                let restored_ghosts: Vec<_> =
                    restored.ghost_marks().map(MarkRange::range).collect();
                assert_eq!(restored_ghosts, expected_ghosts);
            }
        }
        assert_draft_invariants(&draft, &label);
    }
}

#[derive(Clone, Debug, ephyra::Arbitrary)]
struct AdversarialAlt {
    #[ephyra(gen = gens::pick_from(vec![0, 1, 2, u64::MAX]))]
    id: u64,
    use_valid_slice: bool,
    match_selected_text: bool,
    #[ephyra(gen = gens::int(0usize..=64))]
    start: usize,
    #[ephyra(gen = gens::int(0usize..=64))]
    end: usize,
    scope: GenScope,
    #[ephyra(gen = gens::vec(word_or_phrase_gen()).len(0..=4))]
    choices: Vec<String>,
    #[ephyra(gen = gens::int(0usize..=5))]
    selected: usize,
    original_removed: bool,
    #[ephyra(gen = gens::int(0usize..=5))]
    original_at: usize,
}

#[derive(Clone, Debug, ephyra::Arbitrary)]
struct AdversarialFile {
    #[ephyra(gen = gens::pick_from(vec![0, 1, 2]))]
    version: u32,
    #[ephyra(gen = draft_text_gen())]
    text: String,
    #[ephyra(gen = gens::frequency(vec![
        (1, gens::constant(String::new()).boxed()),
        (2, gens::string_len(gens::ascii_char(), 0..=40).boxed()),
        (1, gens::constant("<span style=\"color:#625e6b\">broken".to_owned()).boxed()),
    ]))]
    html: String,
    #[ephyra(gen = gens::vec((gens::int(0usize..=64), gens::int(0usize..=64))).len(0..=5))]
    ghosts: Vec<(usize, usize)>,
    #[ephyra(gen = word_or_phrase_gen())]
    overflow: String,
    #[ephyra(gen = gens::vec(ephyra::any::<AdversarialAlt>()).len(0..=6))]
    alternatives: Vec<AdversarialAlt>,
}

#[ephyra::test(gen = ephyra::any::<AdversarialFile>(), tests = 2_000)]
fn restore_never_panics_and_produces_valid_draft(spec: AdversarialFile) {
    let text = spec.text;
    let file = FileDocument {
        version: spec.version,
        text: text.clone(),
        html: spec.html,
        ghosts: spec.ghosts.into_iter().map(|(s, e)| s..e).collect(),
        overflow: spec.overflow,
        alternatives: spec
            .alternatives
            .into_iter()
            .map(|a| {
                let range = if a.use_valid_slice {
                    pick_range(&text, a.start, a.end)
                } else {
                    a.start..a.end
                };
                let mut choices: Vec<Choice> = a
                    .choices
                    .into_iter()
                    .map(|t| Choice::new(&t, ChoiceSource::Writer))
                    .collect();
                let mut selected = a.selected;
                if a.match_selected_text
                    && let Some(slice) = text.get(range.clone())
                {
                    if choices.is_empty() {
                        choices.push(Choice::new(slice, ChoiceSource::Writer));
                        selected = 0;
                    } else {
                        selected %= choices.len();
                        choices[selected] = Choice::new(slice, ChoiceSource::Writer);
                    }
                }
                Alternatives {
                    id: a.id,
                    range,
                    scope: Scope::from(a.scope),
                    choices,
                    selected,
                    original_removed: a.original_removed,
                    original_at: a.original_at,
                }
            })
            .collect(),
    };

    if spec.version != DOCUMENT_VERSION {
        assert!(Draft::restore(file).is_err());
        return;
    }

    let draft = Draft::restore(file).expect("version 1 file must restore");
    assert_draft_invariants(&draft, "adversarial restore");
}
