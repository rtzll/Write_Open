//! Alternatives: choosing, cycling, removing and undoing versions of a passage.

use super::*;

#[test]
fn exact_selection_of_a_multiword_variant_reopens_its_word_group() {
    let mut rt = runtime();
    let original = crate::app::SAMPLE.find("different").unwrap();
    let id = rt.state.draft.at(original, Some(Scope::Word)).unwrap();
    rt.update(|s, tx| {
        s.draft
            .editor
            .set_selection(original, original + "different".len());
        tx.focus(EDITOR, false);
    });
    rt.frame(0.01);
    command(&mut rt, 'a', true, 0.02);
    click(&mut rt, "choice-3", 0.03);
    assert!(
        rt.state
            .draft
            .editor
            .text
            .contains("a less obvious thought")
    );
    rt.update(|s, tx| {
        s.draft
            .editor
            .set_selection(original, original + "less obvious".len());
        tx.focus(EDITOR, false);
    });
    rt.frame(0.04);
    command(&mut rt, 'a', true, 0.05);
    assert_eq!(rt.state.ui.group, Some(id));
    assert_eq!(rt.state.scope, Scope::Word);
    assert_eq!(rt.state.draft.find(id).unwrap().selected, 3);
}

#[test]
fn arrows_cycle_an_alternative_under_the_pointer() {
    let mut rt = runtime();
    let byte = SAMPLE.find("different").unwrap();
    let id = rt.state.draft.at(byte, Some(Scope::Word)).unwrap();
    rt.update(|s, tx| {
        s.draft.editor.set_caret(3);
        tx.focus(EDITOR, false);
    });
    rt.frame(0.01);
    let (x, y) = rt.find(&format!("variant-{id}")).unwrap();
    rt.pointer_move(x, y);
    rt.frame(0.02);

    rt.key(KeyEvent::from(Key::Right));
    rt.frame(0.03);
    assert_eq!(rt.state.draft.find(id).unwrap().selected, 1);
    rt.key(KeyEvent::from(Key::Right));
    rt.frame(0.04);
    assert_eq!(rt.state.draft.find(id).unwrap().selected, 2);
    rt.key(KeyEvent::from(Key::Left));
    rt.frame(0.05);
    assert_eq!(rt.state.draft.find(id).unwrap().selected, 1);
    assert_eq!(rt.state.draft.editor.focus, 3);

    let (x, y) = rt.find("share").unwrap();
    rt.pointer_move(x, y);
    rt.frame(0.06);
    let caret = rt.state.draft.editor.focus;
    rt.key(KeyEvent::from(Key::Right));
    rt.frame(0.07);
    assert_eq!(rt.state.draft.find(id).unwrap().selected, 1);
    assert_ne!(rt.state.draft.editor.focus, caret);
}

#[test]
fn arrow_cycling_does_not_consume_modified_selection_keys() {
    let mut rt = runtime();
    let byte = SAMPLE.find("A sentence can wait").unwrap();
    let id = rt.state.draft.at(byte, Some(Scope::Sentence)).unwrap();
    rt.update(|s, tx| {
        s.draft.editor.set_caret(byte);
        tx.focus(EDITOR, false);
    });
    rt.frame(0.01);
    let (x, y) = rt.find(&format!("variant-ink-{id}")).unwrap();
    rt.pointer_move(x, y);
    rt.frame(0.02);
    rt.key(KeyEvent {
        key: Key::Right,
        mods: Mods {
            shift: true,
            ..Mods::default()
        },
    });
    rt.frame(0.01);
    assert_eq!(rt.state.draft.selection(), byte..byte + 1);
    assert_eq!(rt.state.draft.find(id).unwrap().selected, 0);

    rt.key(KeyEvent {
        key: Key::Right,
        mods: Mods {
            alt: true,
            ..Mods::default()
        },
    });
    rt.frame(0.01);
    assert_eq!(rt.state.draft.find(id).unwrap().selected, 1);
    assert_eq!(rt.state.draft.selection(), byte..byte + 1);
}

#[test]
fn hover_takes_priority_over_the_open_rail() {
    let mut rt = runtime();
    let word = SAMPLE.find("different").unwrap();
    let word_id = rt.state.draft.at(word, Some(Scope::Word)).unwrap();
    let title_id = rt.state.draft.at(0, Some(Scope::Paragraph)).unwrap();
    rt.update(|s, tx| {
        s.draft.editor.set_caret(word);
        s.open_alternatives(tx);
    });
    rt.frame(0.01);
    rt.update(|_, tx| assert_eq!(tx.focused(), Some(ADD)));

    let (x, y) = rt.find(&format!("variant-{title_id}")).unwrap();
    rt.pointer_move(x, y);
    rt.frame(0.02);
    rt.key(KeyEvent::from(Key::Down));
    rt.frame(0.03);
    assert_eq!(rt.state.draft.find(title_id).unwrap().selected, 1);
    assert_eq!(rt.state.draft.find(word_id).unwrap().selected, 0);
    assert!(
        rt.state
            .draft
            .editor
            .text
            .starts_with("Space between thoughts")
    );
}

#[test]
fn the_paragraph_indicator_can_be_hovered() {
    let mut rt = runtime();
    let byte = SAMPLE.find("The hardest part").unwrap();
    let id = rt.state.draft.at(byte, Some(Scope::Paragraph)).unwrap();
    rt.update(|s, tx| {
        s.draft.group(byte..byte + 3, Scope::Word).unwrap();
        tx.focus(EDITOR, false);
    });
    rt.frame(0.01);
    let (x, y) = rt.find(&format!("variant-ink-{id}")).unwrap();
    rt.pointer_move(x, y);
    rt.frame(0.02);

    rt.key(KeyEvent::from(Key::Down));
    rt.frame(0.03);
    assert_eq!(rt.state.draft.find(id).unwrap().selected, 1);
}

#[test]
fn alternatives_hint_wraps_and_aligns_with_the_scope_tabs() {
    let mut rt = runtime();
    rt.set_viewport((770.0, 490.0), 2.0);
    let passage = "same thing";
    let start = SAMPLE.find(passage).unwrap();
    rt.update(|s, tx| {
        s.ui.show_alternatives = true;
        s.draft.editor.set_selection(start, start + passage.len());
        s.selection_changed();
        tx.instant();
    });
    rt.frame(0.01);

    let elements = rt.elements();
    let first_tab = elements
        .iter()
        .find(|el| el.path.contains("alternative-scope") && el.key.as_deref() == Some("label"))
        .unwrap();
    let hint = elements
        .iter()
        .find(|el| el.key.as_deref() == Some("selection-hint"))
        .unwrap();
    let (action, _) = rt.presented("use-selection/label").unwrap();
    let (divider, _) = rt.presented("alternatives-divider").unwrap();
    assert!(hint.rect[3] > SHORTCUT.line_px());
    assert!(!hint.text_cut);
    assert!(hint.rect[0] + hint.rect[2] < divider[0]);
    for left in [hint.rect[0], action[0]] {
        assert!((left - first_tab.rect[0]).abs() < 0.5);
    }

    click(&mut rt, "use-selection", 0.02);
    let group = rt.state.draft.find(rt.state.ui.group.unwrap()).unwrap();
    assert_eq!(group.choices[0].text, passage);
}

#[test]
fn sentence_alternatives_wrap_inside_the_sidebar() {
    let mut rt = runtime();
    rt.set_viewport((770.0, 490.0), 2.0);
    let byte = SAMPLE.find("A sentence can wait").unwrap();
    rt.update(|s, tx| {
        s.draft.editor.set_caret(byte);
        s.open_alternatives(tx);
    });
    rt.frame(0.01);
    assert_eq!(rt.state.scope, Scope::Sentence);
    let elements = rt.elements();
    let scope_labels: Vec<_> = elements
        .iter()
        .filter(|el| el.path.contains("alternative-scope") && el.key.as_deref() == Some("label"))
        .collect();
    assert_eq!(scope_labels.len(), Scope::ALL.len());
    assert!(scope_labels.iter().all(|label| !label.text_cut));
    let (copy, _) = rt.presented("choice-1/choice-text").unwrap();
    let (remove, _) = rt.presented("remove-choice-1").unwrap();
    let (list, _) = rt.presented("alternative-list").unwrap();
    let (composer, _) = rt.presented(ADD).unwrap();
    let (add, _) = rt.presented("commit-choice/label").unwrap();
    for left in [scope_labels[0].rect[0], composer[0], add[0]] {
        assert!(
            (left - copy[0]).abs() < 0.5,
            "the rail shares one text edge"
        );
    }
    let [word, sentence, paragraph] = [
        scope_labels[0].rect,
        scope_labels[1].rect,
        scope_labels[2].rect,
    ];
    let first_gap = sentence[0] - (word[0] + word[2]);
    let second_gap = paragraph[0] - (sentence[0] + sentence[2]);
    assert!((first_gap - second_gap).abs() < 0.5, "tab spacing is even");
    assert!(copy[3] > 18.0, "the full sentence should wrap");
    assert!(copy[0] + copy[2] <= remove[0]);
    assert!(composer[1] - (list[1] + list[3]) < 25.0);
    click(&mut rt, "choice-1", 0.02);
    assert!(
        rt.state
            .draft
            .editor
            .text
            .contains("Leave the sentence there")
    );
    click(&mut rt, "remove-choice-1", 0.03);
    assert_eq!(rt.state.draft.editor.text, SAMPLE);
}

#[test]
fn hovering_an_alternative_does_not_cover_the_list_with_provenance() {
    let mut rt = runtime();
    rt.update(|s, tx| {
        s.draft.editor.set_caret(SAMPLE.find("outline").unwrap());
        s.open_alternatives(tx);
        let group = s.ui.group.unwrap();
        s.draft.add_choice(group, "plan", ChoiceSource::Suggestion);
        s.draft.add_choice(group, "draft plan", ChoiceSource::Ai);
    });
    rt.settle_all();
    rt.frame(0.0);
    for key in [
        "choice-1/choice-text",
        "choice-3/choice-text",
        "choice-4/choice-text",
    ] {
        let (x, y) = rt.find(key).unwrap();
        rt.pointer_move(x, y);
        rt.frame(0.01);
        rt.frame(0.6);
        assert!(rt.help_tooltip().is_none(), "{key} has a hover tooltip");
    }
}

#[test]
fn alternatives_roves_between_choices_and_keeps_remove_on_the_keyboard() {
    let mut rt = runtime();
    let start = SAMPLE.find("outline").unwrap();
    rt.update(|s, tx| {
        s.draft.editor.set_caret(start);
        s.open_alternatives(tx);
    });
    rt.frame(0.01);
    let id = rt.state.ui.group.unwrap();
    let (x, y) = rt.find(&format!("variant-ink-{id}")).unwrap();
    rt.pointer_move(x, y);
    rt.frame(0.01);
    rt.update(|_, tx| tx.focus("choice-0", true));
    rt.frame(0.01);

    rt.key(KeyEvent::from(Key::Down));
    rt.frame(0.01);
    rt.update(|_, tx| assert_eq!(tx.focused(), Some("choice-1")));
    assert_eq!(rt.state.draft.editor.text, SAMPLE);

    rt.key(KeyEvent::from(Key::Down));
    rt.frame(0.01);
    rt.update(|_, tx| assert_eq!(tx.focused(), Some("choice-2")));
    rt.key(KeyEvent::from(Key::Enter));
    rt.frame(0.01);
    assert!(rt.state.draft.editor.text.contains("keep a map"));

    rt.key(KeyEvent::from(Key::Backspace));
    rt.frame(0.01);
    rt.update(|_, tx| assert_eq!(tx.focused(), Some("choice-1")));
    assert_eq!(rt.state.draft.find(id).unwrap().choices.len(), 2);
    assert_eq!(rt.state.draft.editor.text, SAMPLE);

    command(&mut rt, 'z', false, 0.01);
    assert_eq!(rt.state.draft.find(id).unwrap().choices.len(), 3);
    assert!(rt.state.draft.editor.text.contains("keep a map"));
    command(&mut rt, 'z', true, 0.01);
    assert_eq!(rt.state.draft.find(id).unwrap().choices.len(), 2);
    assert_eq!(rt.state.draft.editor.text, SAMPLE);
}

#[test]
fn removing_an_inactive_choice_bursts_at_its_ink_and_can_be_undone() {
    let mut rt = runtime();
    rt.update(|s, tx| {
        s.draft.editor.set_caret(SAMPLE.find("different").unwrap());
        s.open_alternatives(tx);
    });
    rt.frame(0.0);
    rt.frame(0.3);
    let id = rt.state.ui.group.unwrap();
    let (label, _) = rt.presented("choice-1/choice-text").unwrap();
    click(&mut rt, "remove-choice-1", 0.01);
    assert_eq!(rt.state.draft.find(id).unwrap().choices[1].text, "new");
    let burst = rt.state.ui.choice_burst.as_ref().unwrap();
    assert_eq!(burst.rect[..2], label[..2]);
    assert_eq!(rt.state.draft.editor.text, SAMPLE);
    let spark = "spark-0";
    let first = rt.presented(spark).unwrap();
    rt.frame(0.075);
    let later = rt.presented(spark).unwrap();
    assert_ne!(first.0, later.0);
    assert!(
        rt.presented("hot-spot-0").is_some(),
        "sidebar removals also ignite"
    );
    rt.frame(0.38);
    assert!(rt.state.ui.choice_burst.is_none());
    assert!(rt.presented(spark).is_none());

    command(&mut rt, 'z', false, 0.01);
    assert_eq!(
        rt.state.draft.find(id).unwrap().choices[1].text,
        "unexpected"
    );
    rt.set_system_reduced_motion(true);
    click(&mut rt, "remove-choice-1", 0.01);
    assert!(rt.presented(spark).is_none());
    assert!(rt.presented("hot-spot-0").is_none());
    assert_eq!(rt.state.draft.find(id).unwrap().choices[1].text, "new");
}

#[test]
fn backspace_at_the_end_after_hover_cycling_restores_the_previous_version() {
    let mut rt = runtime();
    let at = SAMPLE.find("different").unwrap();
    let id = rt.state.draft.at(at, Some(Scope::Word)).unwrap();
    rt.update(|s, tx| {
        s.draft.editor.set_caret(at + "different".len());
        tx.focus(EDITOR, false);
    });
    rt.frame(0.01);
    let (x, y) = rt.find(&format!("variant-{id}")).unwrap();
    rt.pointer_move(x, y);
    rt.frame(0.01);
    for _ in 0..2 {
        rt.key(KeyEvent::from(Key::Right));
        rt.frame(0.01);
    }
    assert!(rt.state.draft.editor.text.contains("a new thought"));
    let (label, _) = rt.presented(&crate::app::draft_choice_key(id)).unwrap();
    rt.key(KeyEvent::from(Key::Backspace));
    rt.frame(0.01);
    assert!(rt.state.draft.editor.text.contains("an unexpected thought"));
    assert_eq!(
        rt.state.draft.find(id).unwrap().choices[2].text,
        "less obvious"
    );
    let burst = rt.state.ui.choice_burst.as_ref().unwrap();
    assert!(
        matches!(&burst.origin, crate::app::BurstOrigin::Draft { outgoing, .. } if outgoing == "new")
    );
    assert_eq!(burst.rect[..2], label[..2]);
    assert_eq!(burst.hidden_choice(), Some(id));
    assert!(rt.presented("ink-fragment-0").is_some());
    assert!(rt.presented("hot-spot-0").is_some());
    rt.frame(0.20);
    assert_eq!(
        rt.state.ui.choice_burst.as_ref().unwrap().hidden_choice(),
        None
    );

    rt.frame(0.5);
    rt.repeat_key(KeyEvent::from(Key::Backspace));
    rt.frame(0.01);
    assert!(rt.state.draft.editor.text.starts_with("The room"));
    assert!(rt.state.draft.editor.text.contains("an unexpected thought"));

    command(&mut rt, 'z', false, 0.01);
    assert!(rt.state.draft.editor.text.contains("a new thought"));
    assert_eq!(rt.state.draft.find(id).unwrap().choices[2].text, "new");

    rt.update(|s, _| s.draft.editor.set_caret("The".len()));
    rt.frame(0.01);
    rt.key(KeyEvent::from(Key::Backspace));
    rt.frame(0.01);
    assert!(rt.state.draft.editor.text.starts_with("Th room"));
    assert_eq!(rt.state.draft.find(id).unwrap().choices[2].text, "new");
}

#[test]
fn backspace_removes_an_existing_alternative_without_hover_or_cycling() {
    for (scope, passage) in [
        (Scope::Word, "different"),
        (Scope::Sentence, "A sentence can wait"),
        (Scope::Paragraph, "The hardest part"),
    ] {
        let mut rt = runtime();
        let at = SAMPLE.find(passage).unwrap();
        let id = rt.state.draft.at(at, Some(scope)).unwrap();
        let original = rt.state.draft.find(id).unwrap().choices[0].text.clone();
        rt.update(|s, tx| {
            assert!(s.draft.choose(id, 1, false));
            tx.focus(EDITOR, false);
        });
        rt.frame(0.01);
        let chosen = rt.state.draft.find(id).unwrap().choices[1].text.clone();
        assert!(rt.state.ui.hover.is_none());
        assert_eq!(
            rt.state.draft.editor.focus,
            rt.state.draft.find(id).unwrap().range.end
        );

        rt.key(KeyEvent::from(Key::Backspace));
        rt.frame(0.01);
        let group = rt.state.draft.find(id).unwrap();
        assert_eq!(group.selected, 0);
        assert_eq!(&rt.state.draft.editor.text[group.range.clone()], &original);
        assert_eq!(rt.state.draft.editor.focus, group.range.end);
        assert!(!group.choices.iter().any(|c| c.text == chosen));
        assert!(rt.presented("ink-fragment-0").is_some());

        command(&mut rt, 'z', false, 0.01);
        let group = rt.state.draft.find(id).unwrap();
        assert_eq!(group.selected, 1);
        assert_eq!(&rt.state.draft.editor.text[group.range.clone()], &chosen);
        assert_eq!(group.choices[1].text, chosen);
        assert!(rt.presented("ink-fragment-0").is_none());
    }
}

#[test]
fn removing_the_original_in_the_draft_bursts_and_keeps_the_other_versions() {
    let mut rt = runtime();
    let at = SAMPLE.find("different").unwrap();
    let id = rt.state.draft.at(at, Some(Scope::Word)).unwrap();
    let choices = rt.state.draft.find(id).unwrap().choices.clone();
    rt.update(|s, tx| {
        s.draft.editor.set_caret(at + "different".len());
        tx.focus(EDITOR, false);
    });
    rt.frame(0.01);
    rt.key(KeyEvent::from(Key::Backspace));
    rt.frame(0.01);

    let group = rt.state.draft.find(id).unwrap();
    assert_eq!(group.choices, choices[1..]);
    assert!(group.original().is_none());
    assert!(rt.state.draft.editor.text.contains("an unexpected thought"));
    assert_eq!(rt.state.draft.editor.focus, group.range.end);
    assert!(rt.presented("ink-fragment-0").is_some());
    assert!(rt.presented("hot-spot-0").is_some());

    command(&mut rt, 'z', false, 0.01);
    let group = rt.state.draft.find(id).unwrap();
    assert_eq!(rt.state.draft.editor.text, SAMPLE);
    assert_eq!(group.choices, choices);
    assert_eq!(group.original().unwrap().text, "different");

    command(&mut rt, 'z', true, 0.01);
    let group = rt.state.draft.find(id).unwrap();
    assert_eq!(group.choices, choices[1..]);
    assert!(group.original().is_none());
    assert!(rt.state.draft.editor.text.contains("an unexpected thought"));
}

#[test]
fn the_original_can_also_be_removed_from_the_sidebar() {
    let mut rt = runtime();
    rt.update(|s, tx| {
        s.draft.editor.set_caret(SAMPLE.find("different").unwrap());
        s.open_alternatives(tx);
    });
    let id = rt.state.ui.group.unwrap();
    click(&mut rt, "remove-choice-0", 0.01);
    assert!(rt.state.draft.find(id).unwrap().original().is_none());
    assert!(rt.state.draft.editor.text.contains("an unexpected thought"));
    assert!(rt.presented("hot-spot-0").is_some());
}

#[test]
fn backspace_inside_an_alternative_still_edits_a_character() {
    let mut rt = runtime();
    let at = SAMPLE.find("different").unwrap();
    let id = rt.state.draft.at(at, Some(Scope::Word)).unwrap();
    rt.update(|s, tx| {
        assert!(s.draft.choose(id, 2, false));
        let start = s.draft.find(id).unwrap().range.start;
        s.draft.editor.set_caret(start + 2);
        tx.focus(EDITOR, false);
    });
    rt.frame(0.01);
    rt.key(KeyEvent::from(Key::Backspace));
    rt.frame(0.01);
    assert!(rt.state.draft.editor.text.contains("a nw thought"));
    assert!(rt.presented("ink-fragment-0").is_none());
}

#[test]
fn the_removal_burst_plays_after_the_window_sat_idle() {
    let mut rt = runtime();
    let at = SAMPLE.find("different").unwrap();
    let id = rt.state.draft.at(at, Some(Scope::Word)).unwrap();
    rt.update(|s, tx| {
        s.draft.editor.set_caret(at + "different".len());
        tx.focus(EDITOR, false);
    });
    rt.frame(0.01);
    let (x, y) = rt.find(&format!("variant-{id}")).unwrap();
    rt.pointer_move(x, y);
    rt.frame(0.01);
    rt.key(KeyEvent::from(Key::Right));
    rt.frame(0.01);

    // Nothing draws while the writer pauses, so the last frame's clock grows old before the
    // key that removes the version arrives.
    rt.key(KeyEvent::from(Key::Backspace));
    rt.frame(30.0);
    assert!(
        rt.state.ui.choice_burst.is_some(),
        "the burst outlives the idle gap"
    );
    assert!(rt.presented("ink-fragment-0").is_some());
    rt.frame(crate::app::ChoiceBurst::DURATION);
    assert!(rt.state.ui.choice_burst.is_none());
}

/// Alternatives open on the sample's "different", whose choices are the original and three
/// versions of the writer's.
fn word_alternatives() -> (Runtime<State>, u64) {
    let mut rt = runtime();
    let id = rt
        .state
        .draft
        .at(SAMPLE.find("different").unwrap(), Some(Scope::Word))
        .unwrap();
    rt.update(|s, tx| {
        s.ui.show_alternatives = true;
        s.ui.group = Some(id);
        tx.instant();
    });
    rt.settle_all();
    rt.frame(0.0);
    (rt, id)
}

fn order(rt: &Runtime<State>, id: u64) -> Vec<String> {
    let group = rt.state.draft.find(id).unwrap();
    group.choices.iter().map(|c| c.text.clone()).collect()
}

#[test]
fn dragging_a_choice_moves_it_and_keeps_the_draft() {
    let (mut rt, id) = word_alternatives();
    assert_eq!(
        order(&rt, id),
        ["different", "unexpected", "new", "less obvious"]
    );
    let ([_, first, _, _], _) = rt.presented("choice-0").unwrap();
    let (x, y) = rt.find("choice-3").unwrap();

    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(0.01);
    for step in 1..=10 {
        let y = y - (y - first) * step as f32 / 10.0;
        rt.pointer_move(x, y);
        rt.frame(0.01);
    }
    assert!(rt.state.ui.choice_drag.as_ref().unwrap().dragging);
    let ([_, held, _, _], _) = rt.presented("choice-3").unwrap();
    assert!(held < first + 4.0, "the held row follows the pointer");
    let ([_, pushed, _, _], _) = rt.presented("choice-0").unwrap();
    assert!(pushed > first, "the rows it passes step aside");
    rt.pointer_up(x, first);
    rt.frame(0.01);

    assert_eq!(
        order(&rt, id),
        ["less obvious", "different", "unexpected", "new"]
    );
    let group = rt.state.draft.find(id).unwrap();
    assert_eq!(group.selected, 1, "the draft still shows the original");
    assert_eq!(group.original_index(), Some(1));
    assert_eq!(rt.state.draft.editor.text, SAMPLE);
    assert!(rt.state.dirty());
    assert!(rt.state.ui.choice_drag.is_none());
    let label = |rt: &Runtime<State>, key: &str| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .and_then(|e| e.description)
            .unwrap_or_default()
    };
    assert!(label(&rt, "choice-1").starts_with("Original"));
}

#[test]
fn a_press_that_barely_moves_still_chooses() {
    let (mut rt, id) = word_alternatives();
    let (x, y) = rt.find("choice-2").unwrap();
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(0.01);
    rt.pointer_move(x, y + 2.0);
    rt.frame(0.01);
    rt.pointer_up(x, y + 2.0);
    rt.frame(0.01);
    assert_eq!(rt.state.draft.find(id).unwrap().selected, 2);
    assert_eq!(
        order(&rt, id),
        ["different", "unexpected", "new", "less obvious"]
    );
}

#[test]
fn a_choice_dropped_where_it_started_stays() {
    let (mut rt, id) = word_alternatives();
    let (x, y) = rt.find("choice-1").unwrap();
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(0.01);
    rt.pointer_move(x, y + 8.0);
    rt.frame(0.01);
    rt.pointer_move(x, y + 1.0);
    rt.frame(0.01);
    rt.pointer_up(x, y + 1.0);
    rt.frame(0.01);
    let group = rt.state.draft.find(id).unwrap();
    assert_eq!(group.selected, 0, "a drag is not a click");
    assert_eq!(
        order(&rt, id),
        ["different", "unexpected", "new", "less obvious"]
    );
}

#[test]
fn option_arrows_move_the_focused_choice() {
    let (mut rt, id) = word_alternatives();
    rt.update(|_, tx| tx.focus("choice-1", true));
    rt.frame(0.01);
    let option = |key| KeyEvent {
        key,
        mods: Mods {
            alt: true,
            ..Mods::default()
        },
    };
    rt.key(option(Key::Down));
    rt.frame(0.01);
    assert_eq!(
        order(&rt, id),
        ["different", "new", "unexpected", "less obvious"]
    );
    rt.update(|_, tx| assert_eq!(tx.focused(), Some("choice-2")));
    rt.key(option(Key::Up));
    rt.key(option(Key::Up));
    rt.frame(0.01);
    assert_eq!(
        order(&rt, id),
        ["unexpected", "different", "new", "less obvious"]
    );
    rt.key(option(Key::Up));
    rt.frame(0.01);
    assert_eq!(order(&rt, id)[0], "unexpected", "the top stays the top");
    assert_eq!(rt.state.draft.editor.text, SAMPLE);
}
