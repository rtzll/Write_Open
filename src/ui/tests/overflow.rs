//! Overflow: stashing notes and moving them back into the draft.

use super::*;

#[test]
fn dragging_from_overflow_inserts_the_selected_text_at_the_drop_point() {
    let mut rt = runtime();
    click(&mut rt, "overflow", 0.01);
    let note = "Possible closing image";
    let start = rt.state.draft.overflow.text.find(note).unwrap();
    rt.update(|s, _| s.draft.overflow.set_selection(start, start + note.len()));
    rt.frame(0.02);
    rt.settle_all();
    rt.frame(0.0);
    let from = rt.find("overflow-drag").unwrap();
    let to = rt.find(EDITOR).unwrap();
    rt.pointer_move(from.0, from.1);
    rt.frame(0.0);
    rt.pointer_down(from.0, from.1);
    rt.pointer_move(to.0, to.1);
    rt.frame(0.03);
    let at = rt.text_offset_at(EDITOR, to.0, to.1).unwrap();
    rt.pointer_up(to.0, to.1);
    rt.frame(0.04);
    rt.frame(0.05);
    assert!(rt.state.draft.editor.text[at..].starts_with(note));
    assert!(rt.state.draft.overflow.text.contains(note));
}

#[test]
fn dragging_highlighted_overflow_text_copies_it_to_the_drop_point() {
    let mut rt = runtime();
    let selected = "Possible closing image\nA clean table";
    let notes = rt.state.draft.overflow.text.clone();
    let start = notes.find(selected).unwrap();
    click(&mut rt, "overflow", 0.01);
    rt.update(|s, _| {
        s.draft
            .overflow
            .set_selection(start, start + selected.len());
    });
    rt.settle_all();
    rt.frame(0.01);

    let [x, y, _, h] = rt.text_line(OVERFLOW, start + 2).unwrap().rect;
    let (x, y) = (x + 25.0, y + h / 2.0);
    let from = rt.text_offset_at(OVERFLOW, x, y).unwrap();
    assert!((start..start + selected.len()).contains(&from));
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.01);
    assert_eq!(rt.state.draft.overflow.focus, from);
    assert!(rt.state.draft.overflow.selected().is_empty());

    rt.update(|s, _| {
        s.draft
            .overflow
            .set_selection(start, start + selected.len());
    });
    rt.frame(0.01);
    let (drop_x, drop_y) = rt.find(EDITOR).unwrap();
    let drop_at = rt.text_offset_at(EDITOR, drop_x, drop_y).unwrap();
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.frame(0.01);
    assert_eq!(rt.state.draft.overflow.selected(), selected);
    assert!(rt.find("overflow-drag-preview").is_none());
    rt.pointer_move(drop_x + 30.0, drop_y + 20.0);
    rt.frame(0.01);
    let first = rt.presented("overflow-drag-preview").unwrap().0;
    rt.pointer_move(drop_x, drop_y);
    rt.frame(0.01);
    let next = rt.presented("overflow-drag-preview").unwrap().0;
    assert_eq!([first[0] - next[0], first[1] - next[1]], [30.0, 20.0]);
    assert_eq!(rt.state.draft.editor.text, SAMPLE);
    rt.pointer_up(drop_x, drop_y);
    rt.frame(0.01);

    let mut expected = SAMPLE.to_owned();
    expected.insert_str(drop_at, selected);
    assert_eq!(rt.state.draft.editor.text, expected);
    assert_eq!(rt.state.draft.overflow.text, notes);
    assert!(rt.find("overflow-drag-preview").is_none());
}

#[test]
fn overflow_notes_follow_the_pointer_only_once_pressed_past_the_threshold() {
    use crate::app::OverflowDrag;

    let mut rt = runtime();
    click(&mut rt, "overflow", 0.01);
    let (x, y) = rt.find("overflow-drag").unwrap();
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_move(x + 3.0, y);
    rt.frame(0.01);
    assert!(matches!(
        rt.state.ui.overflow_drag,
        Some(OverflowDrag::Pressed { .. })
    ));
    assert!(rt.find("overflow-drag-preview").is_none(), "still a click");

    rt.pointer_move(x + 3.0, y - 40.0);
    rt.frame(0.02);
    let Some(OverflowDrag::Dragging { text, .. }) = &rt.state.ui.overflow_drag else {
        panic!("a press past the threshold drags");
    };
    assert_eq!(text, &rt.state.draft.overflow.text);
    assert!(rt.find("overflow-drag-preview").is_some());

    rt.pointer_up(x, y);
    rt.frame(0.03);
    assert!(rt.state.ui.overflow_drag.is_none());
    assert!(rt.find("overflow-drag-preview").is_none());
    assert_eq!(rt.state.draft.editor.text, SAMPLE);
}

#[test]
fn dropping_overflow_notes_outside_the_page_leaves_the_draft_alone() {
    let mut rt = runtime();
    click(&mut rt, "overflow", 0.01);
    let (x, y) = rt.find("overflow-drag").unwrap();
    let (page_x, page_y) = rt.find(EDITOR).unwrap();
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_move(page_x, page_y);
    rt.frame(0.01);
    assert!(rt.find("overflow-drag-preview").is_some());

    rt.pointer_move(x, y - 60.0);
    rt.pointer_up(x, y - 60.0);
    rt.frame(0.01);
    assert!(rt.find("overflow-drag-preview").is_none());
    assert_eq!(rt.state.draft.editor.text, SAMPLE);
}

#[test]
fn escape_clears_the_overflow_drag_preview_without_inserting() {
    let mut rt = runtime();
    click(&mut rt, "overflow", 0.01);
    let (x, y) = rt.find("overflow-drag").unwrap();
    let (drop_x, drop_y) = rt.find(EDITOR).unwrap();
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_move(drop_x, drop_y);
    rt.frame(0.01);
    assert!(rt.find("overflow-drag-preview").is_some());

    rt.key(KeyEvent::from(Key::Escape));
    rt.frame(0.01);
    rt.pointer_up(drop_x, drop_y);
    rt.frame(0.01);
    assert!(rt.find("overflow-drag-preview").is_none());
    assert!(rt.state.ui.overflow_drag.is_none());
    assert!(rt.state.ui.show_overflow);
    assert_eq!(rt.state.draft.editor.text, SAMPLE);
}

#[test]
fn control_enter_in_overflow_inserts_the_selected_note_at_the_draft_caret() {
    let mut rt = runtime();
    click(&mut rt, "overflow", 0.01);
    let note = "Possible closing image";
    let start = rt.state.draft.overflow.text.find(note).unwrap();
    rt.update(|s, _| {
        s.draft.editor.set_caret(SAMPLE.len());
        s.draft.overflow.set_selection(start, start + note.len());
    });
    rt.frame(0.01);
    rt.key(KeyEvent {
        key: Key::Enter,
        mods: Mods {
            ctrl: true,
            ..Mods::default()
        },
    });
    rt.frame(0.01);
    assert_eq!(rt.state.draft.editor.text, format!("{SAMPLE}{note}"));
    assert!(rt.state.draft.overflow.text.contains(note));
    rt.update(|_, tx| assert_eq!(tx.focused(), Some(EDITOR)));
}
