//! The Lab: its menu and guide, and previewing and applying cuts.

use super::*;

#[test]
fn lab_guide_returns_to_the_menu_and_original_clears_the_preview() {
    let mut rt = runtime();
    rt.set_viewport((770.0, 490.0), 2.0);
    rt.frame(0.0);
    click(&mut rt, "lab", 0.01);
    click(&mut rt, "lab-guide-open", 0.02);
    assert!(rt.find("lab-guide").is_some());

    rt.key(KeyEvent::from(Key::Escape));
    rt.frame(0.01);
    assert!(rt.find("lab-menu").is_some());
    rt.update(|s, tx| {
        s.ui.lab = Lab::Preview(sample_trim_preview(TrimLevel::Slight));
        tx.focus(EDITOR, false);
        tx.instant();
    });
    rt.frame(0.03);
    let preview = rt.state.ui.lab.preview().unwrap();
    assert_eq!(preview.review, Review::Trim(TrimLevel::Slight));
    let (count, projected) = preview.word_counts(SAMPLE);
    let summary = rt
        .elements()
        .into_iter()
        .find(|element| element.key.as_deref() == Some("review-summary"))
        .and_then(|element| element.text)
        .unwrap();
    assert!(summary.starts_with(&format!("{count} → {projected} words")));
    let (apply, _) = rt.find("apply-review").unwrap();
    let (walk, _) = rt.find("next-finding").unwrap();
    let (done, _) = rt.find("close-review").unwrap();
    assert!(
        walk < apply && apply < done,
        "walking on the left, settling on the right"
    );

    click(&mut rt, "lab", 0.04);
    click(&mut rt, "trim-original", 0.05);
    assert!(rt.state.ui.lab.preview().is_none());
    assert!(rt.find("lab-preview").is_none());
    assert_eq!(rt.state.draft.editor.text, SAMPLE);
}

#[test]
fn trim_cuts_are_struck_through_and_clicking_the_strike_keeps_the_passage() {
    let mut rt = runtime();
    rt.update(|s, tx| {
        s.ui.lab = Lab::Preview(sample_trim_preview(TrimLevel::Moderate));
        tx.instant();
    });
    let cut = SAMPLE
        .find("There is just a little more space")
        .expect("sample includes the second cut");
    let strike = format!("cut-{cut}-strike-0");
    rt.settle_all();
    rt.frame(0.01);
    let (x, y) = rt
        .find(&strike)
        .unwrap_or_else(|| panic!("Missing {strike}"));
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.02);
    let preview = rt.state.ui.lab.preview().unwrap();
    assert!(
        preview
            .findings()
            .iter()
            .any(|f| f.range.contains(&cut) && f.keep)
    );
    rt.frame(0.03);
    assert!(
        rt.find(&strike).is_none(),
        "a kept passage loses its strike"
    );
}

#[test]
fn the_lab_applies_selected_cuts_and_uses_the_editors_undo() {
    let mut rt = runtime();
    command(&mut rt, 'l', true, 0.01);
    rt.update(|s, tx| {
        s.ui.lab = Lab::Preview(sample_trim_preview(TrimLevel::Moderate));
        tx.focus(EDITOR, false);
        tx.instant();
    });
    rt.frame(0.02);
    assert!(
        rt.elements()
            .iter()
            .all(|e| e.key.as_deref() != Some("lab-menu")),
        "the menu should hand off to the preview in one frame"
    );
    click(&mut rt, "next-finding", 0.03);
    click(&mut rt, "lab-finding", 0.04);
    let n = rt.state.ui.lab.preview().unwrap();
    assert!(n.selected().unwrap().1.keep);
    let projected = n.word_counts(&rt.state.draft.editor.text).1;
    click(&mut rt, "apply-review", 0.05);
    assert_eq!(
        crate::document::word_count(&rt.state.draft.editor.text),
        projected
    );
    assert_ne!(rt.state.draft.editor.text, crate::app::SAMPLE);
    command(&mut rt, 'z', false, 0.06);
    assert_eq!(rt.state.draft.editor.text, crate::app::SAMPLE);
}

fn page(rt: &Runtime<State>) -> Option<LabPage> {
    match rt.state.ui.lab {
        Lab::Open { page, .. } => Some(page),
        _ => None,
    }
}

#[test]
fn the_menu_and_guide_open_over_a_preview_and_escape_steps_back_through_them() {
    let mut rt = runtime();
    rt.update(|s, tx| {
        s.ui.lab = Lab::Preview(sample_trim_preview(TrimLevel::Moderate));
        tx.instant();
    });
    rt.frame(0.01);
    assert!(rt.find("lab-preview").is_some());

    rt.update(|s, tx| s.toggle_lab(tx));
    rt.frame(0.02);
    assert_eq!(page(&rt), Some(LabPage::Menu));
    assert!(rt.state.visible_preview().is_some(), "the cuts stay marked");
    assert!(rt.find("lab-preview").is_none());

    rt.update(|s, tx| s.open_lab_guide(tx));
    assert_eq!(page(&rt), Some(LabPage::Guide));
    for expected in [Some(LabPage::Menu), None] {
        rt.update(|s, tx| s.dismiss_lab_surface(tx));
        assert_eq!(page(&rt), expected);
    }
    assert!(
        matches!(rt.state.ui.lab, Lab::Preview(_)),
        "back to the preview"
    );
    rt.update(|s, tx| s.dismiss_lab_surface(tx));
    assert!(matches!(rt.state.ui.lab, Lab::Closed));
}

#[test]
fn a_request_from_the_menu_replaces_the_preview_behind_it() {
    let mut rt = runtime();
    rt.update(|s, tx| {
        s.ui.lab = Lab::Preview(sample_trim_preview(TrimLevel::Moderate));
        s.toggle_lab(tx);
        // Longer than OpenCode accepts, so the request answers at once, without the network.
        s.draft = crate::document::Draft::new(&"word ".repeat(8_000));
        s.enable_opencode();
        s.start_lab_review(Review::Weak, tx);
    });
    let Lab::Request(Review::Weak, status) = &rt.state.ui.lab else {
        panic!("the request replaces the menu");
    };
    assert!(status.notice().is_some());
    assert!(rt.state.ui.lab.preview().is_none());

    rt.update(|s, tx| s.return_from_lab_request(tx));
    assert_eq!(page(&rt), Some(LabPage::Menu));
    assert!(
        rt.state.ui.lab.preview().is_none(),
        "the old preview doesn't come back"
    );
}

#[test]
fn editing_the_draft_drops_the_preview_but_keeps_the_open_menu() {
    let mut rt = runtime();
    rt.update(|s, tx| {
        s.ui.lab = Lab::Preview(sample_trim_preview(TrimLevel::Moderate));
        s.toggle_lab(tx);
        s.draft.editor.insert("New ");
        s.input_changed(tx);
    });
    assert_eq!(page(&rt), Some(LabPage::Menu));
    assert!(rt.state.ui.lab.preview().is_none());
    rt.update(|s, tx| s.toggle_lab(tx));
    assert!(matches!(rt.state.ui.lab, Lab::Closed));
}
