//! The workspace: rails, Focus, dialogs, file sheets and motion.

use super::*;

#[test]
fn rails_span_the_window_and_shortcuts_overlay_is_available_in_focus() {
    let mut rt = runtime();
    assert!(!rt.state.focus_mode());
    rt.update(|s, tx| {
        s.ui.show_alternatives = true;
        s.ui.show_overflow = true;
        tx.instant();
    });
    rt.frame(0.01);
    for key in ["alternatives-divider", "overflow-divider"] {
        let ([_, top, _, height], _) = rt.presented(key).unwrap();
        assert_eq!((top, height), (0.0, 760.0));
    }

    click(&mut rt, "focus", 0.02);
    assert!(rt.state.focus_mode());
    click(&mut rt, "help", 0.03);
    assert!(rt.find("shortcuts-overlay").is_some());
    rt.key(KeyEvent::from(Key::Escape));
    rt.frame(0.01);
    assert!(rt.find("shortcuts-overlay").is_none());
    assert!(rt.state.focus_mode());
    click(&mut rt, "focus", 0.04);
    assert!(!rt.state.focus_mode());
}

#[test]
fn toolbar_hover_shows_the_shortcut_on_the_page_side_of_the_control() {
    let mut rt = runtime();
    for (key, shortcut, above) in [("save", "Cmd+S", true), ("help", "Cmd+/", false)] {
        let (x, y) = rt.find(key).unwrap();
        let ([_, top, _, height], _) = rt.presented(key).unwrap();
        rt.pointer_move(x, y);
        rt.frame(0.01);
        assert!(rt.help_tooltip().is_none());
        rt.frame(0.55);
        let (label, [_, tip_top, _, tip_height]) = rt.help_tooltip().unwrap();
        assert_eq!(label, shortcut);
        if above {
            assert!(tip_top + tip_height < top);
        } else {
            assert!(tip_top > top + height);
        }

        rt.pointer_move(4.0, 100.0);
        rt.frame(0.4);
        assert!(rt.help_tooltip().is_none());
    }
}

#[test]
fn clicking_the_shortcuts_backdrop_dismisses_without_activating_the_workspace() {
    let mut rt = runtime();
    let (x, y) = rt.find("focus").unwrap();
    click(&mut rt, "help", 0.01);
    click(&mut rt, "shortcuts-overlay", 0.02);
    assert!(rt.state.help_open());

    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.01);
    assert!(!rt.state.help_open());
    assert!(!rt.state.focus_mode());
    rt.update(|_, tx| assert_eq!(tx.focused(), Some(EDITOR)));
}

#[test]
fn escape_dismisses_the_top_dialog_before_the_workspace() {
    let mut rt = runtime();
    command(&mut rt, 'f', true, 0.01);
    command(&mut rt, '/', false, 0.01);
    rt.update(|s, tx| {
        s.changed(tx);
        s.new_draft(tx);
    });
    rt.frame(0.01);
    assert!(rt.state.needs_save_confirmation());
    assert!(rt.state.help_open());

    rt.key(KeyEvent::from(Key::Escape));
    rt.frame(0.01);
    assert!(!rt.state.needs_save_confirmation());
    assert!(rt.state.help_open());

    rt.key(KeyEvent::from(Key::Escape));
    rt.frame(0.01);
    assert!(!rt.state.help_open());
    assert!(rt.state.focus_mode());
    assert!(rt.state.dirty());
    assert_eq!(rt.state.draft.editor.text, SAMPLE);
    rt.update(|_, tx| assert_eq!(tx.focused(), Some(EDITOR)));
}

#[test]
fn focus_hides_tools_and_inline_marks_then_restores_the_workspace() {
    let mut rt = runtime();
    let mark = rt.state.draft.alternatives()[0].id;
    let ornament = format!("variant-ink-{mark}");
    rt.update(|s, _| {
        s.ui.show_alternatives = true;
        s.ui.show_overflow = true;
        s.ui.lab = Lab::Preview(sample_trim_preview(TrimLevel::Moderate));
    });
    rt.frame(0.02);
    assert!(rt.find(&ornament).is_some());
    assert!(rt.find("lab-preview").is_some());
    let draft_text = rt.state.draft.editor.text.clone();

    command(&mut rt, 'f', true, 0.02);
    assert!(rt.state.focus_mode());
    assert!(rt.find("focus").is_some());
    assert!(rt.find(EDITOR).is_some());
    for hidden in [
        "alternatives-panel",
        "overflow-panel",
        "lab-preview",
        "save",
        &ornament,
    ] {
        assert!(
            rt.find(hidden).is_none(),
            "{hidden} should leave the Focus view"
        );
    }

    rt.key(KeyEvent::from(Key::Escape));
    rt.frame(0.02);
    assert!(!rt.state.focus_mode());
    for restored in [
        "alternatives-panel",
        "overflow-panel",
        "lab-preview",
        &ornament,
    ] {
        assert!(
            rt.find(restored).is_some(),
            "{restored} should return from Focus"
        );
    }
    assert_eq!(rt.state.draft.editor.text, draft_text);
}

#[test]
fn pointer_tools_reveal_in_place_and_keyboard_tools_land_immediately() {
    let mut rt = runtime();
    let before = rt.presented(EDITOR).unwrap().0;
    click(&mut rt, "overflow", 1.0 / 60.0);
    let rail = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("overflow-rail"))
        .unwrap();
    assert!(
        rail.rect[0] > rail.target[0],
        "the rail starts at its window edge"
    );
    assert!(rail.opacity < 1.0, "the rail fades as it travels");
    assert_eq!(
        rt.presented(EDITOR).unwrap().0,
        before,
        "the page stays centered"
    );

    command(&mut rt, 'o', true, 1.0 / 60.0);
    assert!(
        rt.elements()
            .iter()
            .all(|e| e.key.as_deref() != Some("overflow-rail")),
        "a keyboard close also removes an interrupted pointer entrance"
    );
    command(&mut rt, 'o', true, 1.0 / 60.0);
    let rail = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("overflow-rail"))
        .unwrap();
    assert_eq!(rail.rect, rail.target);
    assert_eq!(rail.opacity, 1.0);
}

#[test]
fn reduced_motion_uses_a_fade_without_surface_travel() {
    let mut rt = runtime();
    rt.set_system_reduced_motion(true);
    rt.frame(0.0);
    click(&mut rt, "lab", 1.0 / 60.0);
    let surface = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("lab-surface"))
        .unwrap();
    assert_eq!(surface.rect, surface.target);
    assert_eq!(surface.scale, 1.0);
    assert!(surface.opacity < 1.0);
}

#[test]
fn open_save_sheets_round_trip_the_workbench() {
    let mut rt = runtime();
    let path = std::env::temp_dir().join(format!(
        "write-open-{}-workflow.writeopen",
        std::process::id()
    ));
    let start = crate::app::SAMPLE.find("a quieter word").unwrap();
    rt.update(|s, tx| {
        s.draft
            .editor
            .set_selection(start, start + "a quieter word".len());
        tx.focus(EDITOR, false);
    });
    rt.frame(0.01);
    command(&mut rt, 'g', true, 0.02);
    assert_eq!(rt.state.draft.ghost_marks().count(), 1);
    click(&mut rt, "save", 0.03);
    assert_eq!(
        rt.file_dialog().map(|(kind, _)| kind),
        Some(FileDialogKind::Save)
    );
    rt.resolve_file_dialog(Some(path.clone())).unwrap();
    rt.frame(0.04);
    assert_eq!(rt.state.path(), Some(path.as_path()));
    click(&mut rt, "new", 0.05);
    assert!(rt.state.draft.editor.text.is_empty());
    click(&mut rt, "open", 0.06);
    assert_eq!(
        rt.file_dialog().map(|(kind, _)| kind),
        Some(FileDialogKind::Open)
    );
    rt.resolve_file_dialog(Some(path.clone())).unwrap();
    rt.frame(0.07);
    let _ = std::fs::remove_file(path);
    assert_eq!(rt.state.draft.editor.text, crate::app::SAMPLE);
    assert_eq!(rt.state.draft.ghost_marks().count(), 1);
    assert!(
        rt.state
            .draft
            .overflow
            .text
            .contains("Possible closing image")
    );
    assert_eq!(rt.state.draft.alternatives().len(), 5);
}

#[test]
fn the_first_launch_hint_shows_in_focus_until_the_writer_does_anything() {
    fn hinted(rt: &mut Runtime<State>) {
        rt.update(|s, tx| {
            s.focus = Focus::On { hint: true };
            tx.instant();
        });
        rt.frame(0.01);
        assert!(rt.find("focus-hint").is_some());
    }

    let mut rt = runtime();
    hinted(&mut rt);
    rt.update(|s, tx| {
        s.draft.overflow.insert("A note");
        s.changed(tx);
    });
    rt.frame(0.02);
    assert!(rt.find("focus-hint").is_none(), "an edit drops the hint");
    assert_eq!(rt.state.focus, Focus::On { hint: false });

    hinted(&mut rt);
    click(&mut rt, "focus", 0.03);
    click(&mut rt, "focus", 0.04);
    assert!(rt.state.focus_mode());
    assert!(
        rt.find("focus-hint").is_none(),
        "back in Focus, the hint has done its job"
    );

    let mut rt = runtime();
    hinted(&mut rt);
    rt.update(|s, tx| s.new_draft(tx));
    rt.frame(0.05);
    assert!(!rt.state.is_sample());
    assert_eq!(
        rt.state.focus,
        Focus::On { hint: false },
        "a new draft stays in Focus without the sample's hint"
    );
}

fn scene(name: &str, size: (f32, f32)) -> Runtime<State> {
    let mut rt = crate::application(State::demo).headless_runtime(size, Env::new(true, 1.0));
    let (_, apply) = crate::app::SCENES
        .iter()
        .find(|(scene, _)| *scene == name)
        .unwrap_or_else(|| panic!("no scene {name}"));
    rt.update(|s, tx| {
        apply(s);
        tx.instant();
    });
    rt.settle_all();
    rt.frame(0.0);
    rt
}

#[test]
fn every_scene_renders_at_the_smallest_window() {
    for (name, _) in crate::app::SCENES {
        let rt = scene(name, (770.0, 490.0));
        assert!(rt.presented("draft-editor").is_some(), "{name}");
    }
}

/// A long error wraps in its own band under the page, above the footer and clear of the
/// rails' controls.
#[test]
fn an_error_banner_leaves_the_rails_controls_in_reach() {
    let rt = scene("worst", (770.0, 490.0));
    let ([left, top, width, height], _) = rt.presented("error-banner").unwrap();
    assert!(height > 40.0, "the long path wraps onto a second line");
    assert!(top + height <= 490.0 - 40.0, "the footer stays clear");
    for key in [
        "commit-choice",
        "suggest",
        "insert-overflow",
        "overflow-drag",
    ] {
        let ([x, y, w, h], _) = rt.presented(key).unwrap();
        let apart = x + w <= left || x >= left + width || y + h <= top || y >= top + height;
        assert!(apart, "{key} is clear of the banner");
        assert!(x + w <= 770.0 && y + h <= 490.0, "{key} fits in the window");
    }
}

#[test]
fn counts_read_as_words() {
    use crate::ui::chrome::count;
    assert_eq!(count(1, "word", "words"), "1 word");
    assert_eq!(count(0, "word", "words"), "0 words");
    assert_eq!(count(999, "word", "words"), "999 words");
    assert_eq!(count(1284, "word", "words"), "1,284 words");
    assert_eq!(count(1_000_000, "char", "chars"), "1,000,000 chars");
}
