//! Writing: Return, the writing menu and its shortcuts.

use super::*;

#[test]
fn return_splits_the_draft_at_the_caret_and_undo_restores_the_marks() {
    let mut rt = runtime();
    let at = SAMPLE.find(" leaves room").unwrap();
    let word = SAMPLE.find("different").unwrap();
    let id = rt.state.draft.at(word, Some(Scope::Word)).unwrap();
    let range = rt.state.draft.find(id).unwrap().range.clone();
    rt.update(|s, tx| {
        s.draft.editor.set_caret(at);
        tx.focus(EDITOR, false);
    });
    rt.frame(0.01);
    rt.key(KeyEvent::from(Key::Enter));
    rt.frame(0.01);

    let mut expected = SAMPLE.to_owned();
    expected.insert(at, '\n');
    assert_eq!(rt.state.draft.editor.text, expected);
    assert_eq!(rt.state.draft.selection(), at + 1..at + 1);
    assert_eq!(
        rt.state.draft.find(id).unwrap().range,
        range.start + 1..range.end + 1
    );
    assert!(rt.state.dirty());

    command(&mut rt, 'z', false, 0.01);
    assert_eq!(rt.state.draft.editor.text, SAMPLE);
    assert_eq!(rt.state.draft.find(id).unwrap().range, range);
}

#[test]
fn return_in_overflow_starts_a_new_line() {
    let mut rt = runtime();
    click(&mut rt, "overflow", 0.01);
    let notes = rt.state.draft.overflow.text.clone();
    rt.update(|s, tx| {
        s.draft.overflow.set_caret(notes.len());
        assert_eq!(tx.focused(), Some(OVERFLOW));
    });
    rt.frame(0.01);
    rt.key(KeyEvent::from(Key::Enter));
    rt.frame(0.01);
    assert_eq!(rt.state.draft.overflow.text, format!("{notes}\n"));
    assert_eq!(rt.state.draft.editor.text, SAMPLE);
    assert!(rt.state.dirty());
}

#[test]
fn writing_menu_preserves_selection_and_supports_keyboard_activation() {
    let mut rt = runtime();
    let passage = "A sentence can wait there until the rest of the piece catches up.";
    let start = SAMPLE.find(passage).unwrap();
    let range = start..start + passage.len();
    let id = rt.state.draft.at(start, Some(Scope::Sentence)).unwrap();
    rt.update(|s, tx| {
        s.draft.editor.set_selection(range.start, range.end);
        tx.focus(EDITOR, false);
    });
    rt.frame(0.01);
    rt.key(KeyEvent::from(Key::ContextMenu));
    rt.frame(0.02);
    assert!(rt.find("draft-context-menu").is_some());
    rt.key(KeyEvent::from(Key::Escape));
    rt.frame(0.03);
    assert!(rt.state.writing_menu().is_none());
    assert_eq!(rt.state.draft.selection(), range);
    rt.update(|_, tx| assert_eq!(tx.focused(), Some(EDITOR)));

    let (x, y) = rt.find(&format!("variant-ink-{id}")).unwrap();
    rt.secondary_down(x, y);
    rt.secondary_up(x, y);
    rt.frame(0.04);

    assert_eq!(rt.state.draft.selection(), range);
    assert!(rt.find("draft-context-menu").is_some());
    for action in crate::app::WritingAction::ALL {
        assert!(rt.find(action.id()).is_some());
    }

    rt.key(KeyEvent::from(Key::Down));
    rt.frame(0.05);
    rt.key(KeyEvent::from(Key::Enter));
    rt.frame(0.06);
    assert!(rt.state.ui.show_alternatives);
    assert_eq!(rt.state.ui.group, Some(id));
    assert!(rt.state.writing_menu().is_none());
    rt.update(|_, tx| assert_eq!(tx.focused(), Some(ADD)));
}

#[test]
fn keyboard_context_menu_keeps_an_unselected_caret_in_place() {
    let mut rt = runtime();
    let caret = SAMPLE.find("quieter").unwrap();
    rt.update(|s, tx| {
        s.draft.editor.set_caret(caret);
        tx.focus(EDITOR, false);
    });
    rt.frame(0.01);

    rt.key(KeyEvent::from(Key::ContextMenu));
    rt.frame(0.01);
    assert!(rt.find("draft-context-menu").is_some());
    assert_eq!(rt.state.draft.selection(), caret..caret);
}

#[test]
fn control_shortcuts_dispatch_the_four_writing_actions() {
    use crate::app::WritingAction;

    let keys = ['a', 'g', '/', 'x'];
    let hints = ["Ctrl+Shift+A", "Ctrl+Shift+G", "Ctrl+/", "Ctrl+Shift+X"];
    for ((action, key), hint) in WritingAction::ALL.into_iter().zip(keys).zip(hints) {
        assert_eq!(action.shortcut_label(), hint);
        let phrase = "different";
        let start = SAMPLE.find(phrase).unwrap();
        let mut rt = runtime();
        rt.update(|s, tx| {
            s.draft.editor.set_selection(start, start + phrase.len());
            tx.focus(EDITOR, false);
        });
        rt.frame(0.0);
        rt.key(KeyEvent {
            key: Key::Text(key.to_ascii_uppercase().to_string()),
            mods: Mods {
                ctrl: true,
                shift: key != '/',
                ..Mods::default()
            },
        });
        rt.frame(0.01);

        match action {
            WritingAction::Alternatives => assert!(rt.state.ui.show_alternatives),
            WritingAction::Suggest => {
                // AI is off in tests, so Suggest opens Alternatives and asks to set OpenCode up.
                assert!(rt.state.ui.show_alternatives);
                assert!(rt.state.opencode_notice().is_some());
            }
            WritingAction::Ghost => assert_eq!(rt.state.draft.ghost_marks().count(), 1),
            WritingAction::Stash => {
                assert!(rt.state.ui.show_overflow);
                assert!(rt.state.draft.overflow.text.ends_with(phrase));
                assert!(!rt.state.draft.editor.text.contains(phrase));
            }
        }
    }
}
