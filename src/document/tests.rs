use super::*;

#[test]
fn ai_origin_survives_reload_and_legacy_suggestions_remain_readable() {
    let legacy: Choice = serde_json::from_str(r#"{"text":"draft","suggested":true}"#).unwrap();
    assert_eq!(legacy.source(), ChoiceSource::Suggestion);
    for (source, stored) in [
        (ChoiceSource::Writer, r#"{"text":"a","suggested":false}"#),
        (ChoiceSource::Suggestion, r#"{"text":"a","suggested":true}"#),
        (
            ChoiceSource::Ai,
            r#"{"text":"a","suggested":true,"ai_generated":true}"#,
        ),
    ] {
        assert_eq!(
            serde_json::to_string(&Choice::new("a", source)).unwrap(),
            stored
        );
    }

    let mut draft = Draft::new("A sketch.");
    let id = draft.group(2..8, Scope::Word).unwrap();
    draft.add_choice(id, "outline", ChoiceSource::Ai);
    let serialized = serde_json::to_string(&draft.snapshot()).unwrap();
    let restored = Draft::restore(serde_json::from_str(&serialized).unwrap()).unwrap();
    let group = restored.find(id).unwrap();
    assert_eq!(group.original().unwrap().source(), ChoiceSource::Writer);
    assert_eq!(group.choices[1].source(), ChoiceSource::Ai);
}

#[test]
fn removing_an_inactive_original_preserves_choice_sources_across_reload() {
    let mut draft = Draft::new("A sketch.");
    let id = draft.group(2..8, Scope::Word).unwrap();
    draft.add_choice(id, "outline", ChoiceSource::Ai);
    draft.add_choice(id, "plan", ChoiceSource::Suggestion);
    assert!(draft.choose(id, 2, false));
    draft.remove_choice(id, 0, 1).unwrap();
    assert_eq!(draft.editor.text, "A plan.");

    let saved = serde_json::to_string(&draft.snapshot()).unwrap();
    let mut restored = Draft::restore(serde_json::from_str(&saved).unwrap()).unwrap();
    let group = restored.find(id).unwrap();
    assert!(group.original().is_none());
    assert_eq!(group.selected, 1);
    assert_eq!(group.choices[0].source(), ChoiceSource::Ai);
    assert_eq!(group.choices[1].source(), ChoiceSource::Suggestion);

    restored.remove_choice(id, 0, 1).unwrap();
    assert!(restored.remove_choice(id, 0, 1).is_none());
    assert_eq!(restored.editor.text, "A plan.");
}

#[test]
fn editing_an_ai_version_makes_it_the_writers() {
    let mut draft = Draft::new("A sketch.");
    let id = draft.group(2..8, Scope::Word).unwrap();
    draft.add_choice(id, "outline", ChoiceSource::Ai);
    assert!(draft.choose(id, 1, false));
    assert_eq!(draft.editor.text, "An outline.");
    draft.editor.set_selection(6, 10);
    draft.editor.insert("look");
    draft.sync_input(false);
    let choice = &draft.find(id).unwrap().choices[1];
    assert_eq!(choice.text, "outlook");
    assert_eq!(choice.source(), ChoiceSource::Writer);
}

#[test]
fn variant_shifts_other_ranges_and_fixes_indefinite_article_with_undo() {
    let mut draft = Draft::new("A sketch, then a café.");
    let sketch = draft.group(2..8, Scope::Word).unwrap();
    draft.add_choice(sketch, "outline", ChoiceSource::Writer);
    let cafe = draft.group(17..22, Scope::Word).unwrap();
    draft.add_choice(cafe, "bistro", ChoiceSource::Writer);
    assert!(draft.choose(sketch, 1, false));
    assert_eq!(draft.editor.text, "An outline, then a café.");
    assert_eq!(draft.find(cafe).unwrap().range, 19..24);
    draft.editor.undo();
    draft.sync_input(true);
    assert_eq!(draft.editor.text, "A sketch, then a café.");
    assert_eq!(draft.find(sketch).unwrap().selected, 0);
    draft.editor.redo();
    draft.sync_input(true);
    assert_eq!(draft.find(sketch).unwrap().selected, 1);
}

#[test]
fn large_drafts_keep_alternatives_across_article_changes_and_undo() {
    let tail = "A fox.";
    for size in [128 * 1024 - 1, 128 * 1024, 128 * 1024 + 1, 1024 * 1024] {
        let text = format!("{}\n{tail}", "x".repeat(size - tail.len() - 1));
        let mut draft = Draft::new(&text);
        let word = draft.group(size - 4..size - 1, Scope::Word).unwrap();
        draft.add_choice(word, "otter", ChoiceSource::Ai);
        let before = draft.alternatives.clone();
        assert!(draft.choose(word, 1, false));
        assert!(draft.editor.text.ends_with("An otter."));
        let after = draft.alternatives.clone();
        draft.editor.undo();
        draft.sync_input(true);
        assert!(draft.editor.text == text);
        assert_eq!(draft.alternatives, before, "undo for {size} bytes");
        draft.editor.redo();
        draft.sync_input(true);
        assert_eq!(draft.alternatives, after, "redo for {size} bytes");
    }
}

#[test]
fn ghost_and_variants_round_trip_with_whitespace_and_unicode() {
    let mut draft = Draft::new("\nSketch\n\nA café.\n\n");
    let id = draft.group(1..7, Scope::Word).unwrap();
    draft.add_choice(id, "Draft", ChoiceSource::Writer);
    draft.toggle_ghost(10..17);
    draft.overflow.insert("A spare line.");
    let file = serde_json::to_string(&draft.snapshot()).unwrap();
    let reopened = Draft::restore(serde_json::from_str(&file).unwrap()).unwrap();
    assert_eq!(reopened.editor.text, draft.editor.text);
    assert_eq!(reopened.alternatives, draft.alternatives);
    assert_eq!(reopened.ghost_marks().count(), 1);
    assert_eq!(reopened.overflow.text, "A spare line.");
}

#[test]
fn restored_group_ids_are_unique_even_when_the_counter_wraps() {
    let mut draft = Draft::new("one two three");
    let first = draft.group(0..3, Scope::Word).unwrap();
    draft.add_choice(first, "one more", ChoiceSource::Writer);
    let second = draft.group(4..7, Scope::Word).unwrap();
    draft.add_choice(second, "two more", ChoiceSource::Writer);

    let mut file = draft.snapshot();
    file.alternatives[1].id = u64::MAX;
    file.alternatives.push(file.alternatives[0].clone());

    let mut reopened = Draft::restore(file).unwrap();
    assert_eq!(reopened.alternatives().len(), 2);
    assert!(reopened.find(u64::MAX).is_some());
    assert_eq!(reopened.group(8..13, Scope::Word), Some(2));
}

#[test]
fn an_invalid_range_rejects_the_entire_edit_batch() {
    let mut draft = Draft::new("a café");
    let changes = [Replacement::new(0..1, "the"), Replacement::new(6..7, "e")];

    assert!(!draft.apply_replacements(&changes));
    assert_eq!(draft.editor.text, "a café");
}

#[test]
fn multiline_edits_preserve_nested_annotations_on_unchanged_passages() {
    let line = "Café 👩‍💻";
    let text = format!("{line}\nCold rain.");
    let mut draft = Draft::new(&text);
    let outer = draft.group(0..text.len(), Scope::Paragraph).unwrap();
    draft.add_choice(outer, "An afternoon.", ChoiceSource::Writer);
    let cafe = draft.group(0.."Café".len(), Scope::Word).unwrap();
    draft.add_choice(cafe, "Bistro", ChoiceSource::Ai);
    let rain = draft
        .group(text.len() - 5..text.len() - 1, Scope::Word)
        .unwrap();
    draft.add_choice(rain, "mist", ChoiceSource::Writer);
    draft.toggle_ghost(0.."Café".len());
    let initial = draft.alternatives.clone();
    let history = draft.editor.history_len();
    let unchanged = || Replacement::new(0..line.len(), line);
    assert!(!draft.apply_replacements(&[unchanged(), Replacement::new(0..5, "Tea")]));
    assert!(!draft.apply_replacements(&[unchanged()]));
    assert_eq!(draft.editor.history_len(), history);
    assert_eq!(draft.alternatives, initial);

    assert!(draft.apply_replacements(&[
        unchanged(),
        Replacement::new(line.len() + 1..text.len(), "雪。\nWarm tea."),
    ]));
    let expected = format!("{line}\n雪。\nWarm tea.");
    assert_eq!(draft.editor.text, expected);
    assert_eq!(draft.find(outer).unwrap().choices[0].text, expected);
    assert_eq!(draft.find(cafe), Some(&initial[1]));
    assert!(draft.find(rain).is_none());
    assert_eq!(draft.ghost_marks().next().unwrap().range(), 0.."Café".len());
    let edited = draft.alternatives.clone();
    draft.editor.undo();
    draft.sync_input(true);
    assert_eq!(draft.editor.text, text);
    assert_eq!(draft.alternatives, initial);
    draft.editor.redo();
    draft.sync_input(true);
    assert_eq!(draft.alternatives, edited);
}

#[test]
fn moving_a_choice_keeps_the_shown_version_and_the_original_across_reload() {
    let mut draft = Draft::new("A sketch.");
    let id = draft.group(2..8, Scope::Word).unwrap();
    for choice in ["outline", "plan", "map"] {
        draft.add_choice(id, choice, ChoiceSource::Writer);
    }
    assert!(draft.choose(id, 2, false));
    assert_eq!(draft.editor.text, "A plan.");

    assert!(draft.move_choice(id, 0, 3));
    let texts = |draft: &Draft| {
        let group = draft.find(id).unwrap();
        group
            .choices
            .iter()
            .map(|c| c.text.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(texts(&draft), ["outline", "plan", "map", "sketch"]);
    let group = draft.find(id).unwrap();
    assert_eq!(group.selected, 1, "the draft still shows plan");
    assert_eq!(group.original_index(), Some(3));
    assert_eq!(draft.editor.text, "A plan.");

    assert!(draft.move_choice(id, 2, 0));
    assert_eq!(texts(&draft), ["map", "outline", "plan", "sketch"]);
    assert_eq!(draft.find(id).unwrap().selected, 2);
    assert!(!draft.move_choice(id, 1, 1));
    assert!(!draft.move_choice(id, 0, 4));

    let saved = serde_json::to_string(&draft.snapshot()).unwrap();
    let mut restored = Draft::restore(serde_json::from_str(&saved).unwrap()).unwrap();
    assert_eq!(texts(&restored), ["map", "outline", "plan", "sketch"]);
    assert_eq!(
        restored.find(id).unwrap().original().unwrap().text,
        "sketch"
    );

    // Removing a choice above the original keeps pointing at it; removing it forgets it.
    restored.remove_choice(id, 0, 1).unwrap();
    assert_eq!(restored.find(id).unwrap().original_index(), Some(2));
    restored.remove_choice(id, 2, 1).unwrap();
    assert!(restored.find(id).unwrap().original().is_none());
}

#[test]
fn ghost_marks_spanning_newlines_survive_snapshot_and_restore() {
    for (text, range) in [
        ("\n", 0..1),
        ("First paragraph.\nSecond paragraph.", 0..34),
        ("Lead\n\nMiddle\nTail", 4..13),
    ] {
        let mut draft = Draft::new(text);
        assert!(draft.toggle_ghost(range.clone()));
        let expected: Vec<_> = draft.ghost_marks().map(MarkRange::range).collect();
        assert_eq!(expected, vec![range]);

        let saved = serde_json::to_string(&draft.snapshot()).unwrap();
        let restored = Draft::restore(serde_json::from_str(&saved).unwrap()).unwrap();
        let actual: Vec<_> = restored.ghost_marks().map(MarkRange::range).collect();
        assert_eq!(actual, expected, "ghost lost or split on {text:?}");
    }
}

#[test]
fn restore_rejects_whitespace_groups_and_sanitizes_choices() {
    let file = FileDocument {
        version: DOCUMENT_VERSION,
        text: " alpha ".into(),
        html: String::new(),
        ghosts: Vec::new(),
        overflow: String::new(),
        alternatives: vec![
            Alternatives {
                id: 1,
                range: 0..1,
                scope: Scope::Word,
                choices: vec![
                    Choice::new(" ", ChoiceSource::Writer),
                    Choice::new("x", ChoiceSource::Writer),
                ],
                selected: 0,
                original_removed: false,
                original_at: 0,
            },
            Alternatives {
                id: 2,
                range: 1..6,
                scope: Scope::Word,
                choices: vec![
                    Choice::new("   ", ChoiceSource::Writer),
                    Choice::new("beta", ChoiceSource::Suggestion),
                    Choice::new("beta", ChoiceSource::Ai),
                    Choice::new("alpha", ChoiceSource::Ai),
                    Choice::new("alpha", ChoiceSource::Writer),
                ],
                selected: 3,
                original_removed: false,
                original_at: 0,
            },
        ],
    };

    let restored = Draft::restore(file).unwrap();
    assert!(
        restored.find(1).is_none(),
        "whitespace-only group must be dropped"
    );
    let group = restored.find(2).expect("valid group should remain");
    let texts: Vec<_> = group.choices.iter().map(|c| c.text.as_str()).collect();
    assert_eq!(texts, ["beta", "alpha"]);
    assert_eq!(group.selected, 1);
    assert_eq!(group.choices[group.selected].source(), ChoiceSource::Ai);
    assert!(
        group.original().is_none(),
        "dropped whitespace original must be marked removed"
    );
}

#[test]
fn moving_choices_after_removing_original_keeps_original_at_normalized() {
    let mut draft = Draft::new("a");
    let id = draft.group(0..1, Scope::Word).unwrap();
    draft.add_choice(id, "b", ChoiceSource::Writer);
    draft.add_choice(id, "c", ChoiceSource::Ai);
    draft.remove_choice(id, 0, 1).unwrap();
    assert!(draft.move_choice(id, 1, 0));

    let saved = serde_json::to_string(&draft.snapshot()).unwrap();
    let restored = Draft::restore(serde_json::from_str(&saved).unwrap()).unwrap();
    assert_eq!(restored.alternatives(), draft.alternatives());
}

mod pbt;

#[test]
fn repeated_wording_uses_the_choices_at_that_undo_step() {
    let mut draft = Draft::new("fox");
    let id = draft.group(0..3, Scope::Word).unwrap();
    draft.add_choice(id, "wolf", ChoiceSource::Writer);
    let initial = draft.alternatives.clone();
    assert!(draft.choose(id, 1, false));
    assert!(draft.choose(id, 0, false));
    draft.add_choice(id, "hare", ChoiceSource::Ai);
    let later = draft.alternatives.clone();
    assert!(draft.choose(id, 2, false));
    for _ in 0..3 {
        draft.editor.undo();
        draft.sync_input(true);
    }
    assert_eq!(draft.editor.text, "fox");
    assert_eq!(draft.alternatives, initial);
    for _ in 0..2 {
        draft.editor.redo();
        draft.sync_input(true);
    }
    assert_eq!(draft.editor.text, "fox");
    assert_eq!(draft.alternatives, later);
}

#[test]
fn undo_does_not_resurrect_a_deleted_group_with_the_same_text() {
    let mut draft = Draft::new("red fox");
    let old = draft.group(4..7, Scope::Word).unwrap();
    draft.add_choice(old, "wolf", ChoiceSource::Writer);
    draft.replace(0..0, "a ");
    draft.replace(0..9, "plain");
    draft.replace(0..5, "red fox");
    draft.replace(7..7, "!");
    draft.editor.undo();
    draft.sync_input(true);
    assert_eq!(draft.editor.text, "red fox");
    assert!(draft.alternatives.is_empty());
}
