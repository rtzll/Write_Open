//! Inline marks: how they draw, sink and ghost, and what a click on one does.

use super::*;

#[test]
fn wrapped_sentence_has_an_ink_stroke_on_each_visual_line() {
    let mut rt = runtime();
    let byte = SAMPLE.find("A sentence can wait").unwrap();
    let id = rt.state.draft.at(byte, Some(Scope::Sentence)).unwrap();
    let (first, _) = rt.presented(&format!("variant-ink-{id}-line-0")).unwrap();
    let (last, _) = rt.presented(&format!("variant-ink-{id}")).unwrap();
    assert!(last[1] > first[1]);
    assert!(first[0] > last[0]);
    rt.pointer_move(first[0] + first[2] / 2.0, first[1] + 2.0);
    rt.frame(0.01);
    rt.key(KeyEvent::from(Key::Down));
    rt.frame(0.02);
    assert_eq!(rt.state.draft.find(id).unwrap().selected, 1);
}

fn mark_dots(rt: &Runtime<State>, key: &str) -> Vec<(f32, f32)> {
    rt.elements()
        .into_iter()
        .filter(|e| e.path.contains(key) && e.target[2] < 3.0 && e.target[3] < 3.0)
        .map(|e| (e.opacity, e.scale))
        .collect()
}

#[test]
fn leaving_focus_draws_the_marks_in_and_entering_sinks_them_into_the_text() {
    let mut rt = runtime();
    let id = rt.state.draft.alternatives()[0].id;
    let ornament = format!("variant-ink-{id}");
    let sinking = format!("variant-sink-{id}");
    assert!(rt.find(&ornament).is_some());

    command(&mut rt, 'f', true, 1.0 / 60.0);
    assert!(rt.find(&ornament).is_none(), "the live mark leaves at once");
    let (_, start) = rt.presented(&sinking).expect("a picture of it sinks");
    rt.frame(0.12);
    let (_, during) = rt.presented(&sinking).unwrap();
    assert!(during < start, "the mark fades as it sinks");
    rt.frame(0.4);
    assert!(rt.find(&sinking).is_none());
    assert_eq!(rt.state.mark_phase(), None);

    rt.key(KeyEvent::from(Key::Escape));
    rt.frame(1.0 / 60.0);
    assert!(!rt.state.focus_mode());
    assert!(rt.find(&ornament).is_some());
    let dots = mark_dots(&rt, &ornament);
    assert!(!dots.is_empty());
    assert!(
        dots.iter().all(|&(opacity, _)| opacity < 1.0),
        "the dots wait for the line to draw: {dots:?}"
    );
    for _ in 0..80 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(rt.state.mark_phase(), None);
    assert!(
        mark_dots(&rt, &ornament)
            .iter()
            .all(|&(opacity, scale)| opacity == 1.0 && scale == 1.0)
    );
}

#[test]
fn reduced_motion_swaps_marks_with_focus_at_once() {
    let mut rt = runtime();
    rt.set_system_reduced_motion(true);
    rt.frame(0.0);
    let id = rt.state.draft.alternatives()[0].id;
    command(&mut rt, 'f', true, 1.0 / 60.0);
    assert!(rt.find(&format!("variant-sink-{id}")).is_none());
    rt.key(KeyEvent::from(Key::Escape));
    rt.frame(1.0 / 60.0);
    let dots = mark_dots(&rt, &format!("variant-ink-{id}"));
    assert!(!dots.is_empty());
    assert!(
        dots.iter()
            .all(|&(opacity, scale)| opacity == 1.0 && scale == 1.0)
    );
}

#[test]
fn ghosting_and_reviving_spread_through_the_passage_in_reading_order() {
    let mut rt = runtime();
    let start = SAMPLE.find("a quieter word").unwrap();
    let range = start..start + "a quieter word".len();
    rt.update(|s, tx| {
        s.draft.editor.set_selection(range.start, range.end);
        tx.focus(EDITOR, false);
    });
    rt.frame(0.01);
    command(&mut rt, 'g', true, 1.0 / 60.0);
    rt.frame(0.1);
    let wipe = rt.state.ui.ghost_wipe.as_ref().expect("the ghost spreads");
    assert_eq!(wipe.range, range);
    assert!(wipe.ghosting);
    assert!(0.0 < wipe.progress && wipe.progress < 1.0);
    for _ in 0..60 {
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.state.ui.ghost_wipe.is_none());

    rt.update(|s, tx| {
        s.draft.editor.set_caret(range.start + 3);
        tx.focus(EDITOR, false);
    });
    rt.frame(0.01);
    command(&mut rt, 'g', true, 1.0 / 60.0);
    let wipe = rt
        .state
        .ui
        .ghost_wipe
        .as_ref()
        .expect("the revival spreads");
    assert_eq!(wipe.range, range);
    assert!(!wipe.ghosting);
    assert_eq!(rt.state.draft.ghost_marks().count(), 0);

    rt.paste("!");
    rt.frame(0.01);
    assert!(rt.state.ui.ghost_wipe.is_none(), "an edit ends the wipe");
}

#[test]
fn the_ghost_wipe_keeps_the_old_ink_ahead_of_its_feathered_edge() {
    let source = "ab cdefghij";
    let range = 0..source.len();
    let old = palette::INK;
    let colors = |progress| -> Vec<_> {
        annotations::ghost_wipe(source, &range, true, progress, |_| old)
            .into_iter()
            .map(|h| (h.start as usize..h.end as usize, h.fg))
            .collect()
    };
    assert_eq!(colors(0.0), [(range.clone(), Some(old))]);
    assert!(colors(1.0).is_empty());
    let middle = colors(0.5);
    let (last, color) = middle.last().unwrap();
    assert_eq!((last.end, *color), (source.len(), Some(old)));
    assert!(
        middle[0].0.start > 0,
        "the start of the passage is already ghosted"
    );
    assert!(middle.len() > 2, "the edge blends over several graphemes");
}

#[test]
fn clicking_a_mark_opens_alternatives_and_keeps_writing_in_the_draft() {
    for scope in [Scope::Word, Scope::Paragraph] {
        let mut rt = runtime();
        let group = rt
            .state
            .draft
            .alternatives()
            .iter()
            .find(|a| a.scope == scope && a.choices.len() > 1)
            .unwrap();
        let (id, range) = (group.id, group.range.clone());
        assert!(!rt.state.ui.show_alternatives);

        click(&mut rt, &format!("variant-ink-{id}"), 0.02);
        assert!(rt.state.ui.show_alternatives, "{scope:?}");
        assert_eq!(rt.state.ui.group, Some(id));
        assert_eq!(rt.state.scope, scope);
        let caret = rt.state.draft.selection();
        assert!(caret.is_empty());
        assert!(range.start <= caret.start && caret.start < range.end);
        rt.update(|_, tx| assert_eq!(tx.focused(), Some(EDITOR)));
        assert_eq!(rt.state.draft.editor.text, SAMPLE);
        assert!(!rt.state.dirty());
    }
}

/// A point on the draft's words, clear of every mark, whose byte passes `wanted`.
fn point_in_text(rt: &Runtime<State>, wanted: impl Fn(&State, usize) -> bool) -> (f32, f32) {
    let marks: Vec<[f32; 4]> = rt
        .state
        .draft
        .alternatives()
        .iter()
        .flat_map(|group| {
            (0..12)
                .map(move |line| format!("variant-ink-{}-line-{line}", group.id))
                .chain([format!("variant-ink-{}", group.id)])
        })
        .filter_map(|key| rt.presented(&key).map(|(rect, _)| rect))
        .collect();
    let clear = |x: f32, y: f32| {
        marks.iter().all(|[left, top, w, h]| {
            x < left - 2.0 || x > left + w + 2.0 || y < top - 2.0 || y > top + h + 2.0
        })
    };
    let ([left, top, w, h], _) = rt.presented(EDITOR).unwrap();
    (0..(h / 3.0) as usize)
        .flat_map(|row| (0..(w / 6.0) as usize).map(move |column| (row, column)))
        .map(|(row, column)| (left + column as f32 * 6.0, top + row as f32 * 3.0))
        .find(|&(x, y)| {
            clear(x, y)
                && rt.text_offset_at(EDITOR, x, y).is_some_and(|byte| {
                    wanted(&rt.state, byte) && byte < rt.state.draft.editor.text.len()
                })
        })
        .expect("no such point in the draft")
}

fn press(rt: &mut Runtime<State>, (x, y): (f32, f32), time: f64) {
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(time);
}

#[test]
fn clicking_the_words_of_a_marked_passage_opens_its_alternatives() {
    let mut rt = runtime();
    let variants: Vec<u64> = rt
        .state
        .draft
        .alternatives()
        .iter()
        .filter(|group| group.choices.len() > 1)
        .map(|group| group.id)
        .collect();
    let (first, second) = (variants[0], variants[1]);
    let in_passage = |rt: &Runtime<State>, id: u64| {
        point_in_text(rt, |s, byte| s.draft.variant_at(byte) == Some(id))
    };

    let plain = point_in_text(&rt, |s, byte| s.draft.variant_at(byte).is_none());
    press(&mut rt, plain, 0.01);
    assert!(
        !rt.state.ui.show_alternatives,
        "text without alternatives leaves the sidebar shut"
    );

    let point = in_passage(&rt, first);
    press(&mut rt, point, 0.02);
    assert!(rt.state.alternatives_visible());
    assert_eq!(rt.state.ui.group, Some(first));
    rt.update(|_, tx| assert_eq!(tx.focused(), Some(EDITOR)));

    let point = in_passage(&rt, second);
    press(&mut rt, point, 0.03);
    assert_eq!(
        rt.state.ui.group,
        Some(second),
        "the sidebar follows the click"
    );
    assert_eq!(rt.state.draft.editor.text, SAMPLE);
}

#[test]
fn clicking_marked_words_in_focus_keeps_focus() {
    let mut rt = runtime();
    let id = rt
        .state
        .draft
        .alternatives()
        .iter()
        .find(|group| group.choices.len() > 1)
        .unwrap()
        .id;
    let point = point_in_text(&rt, |s, byte| s.draft.variant_at(byte) == Some(id));
    click(&mut rt, "focus", 0.01);
    rt.frame(1.0);
    press(&mut rt, point, 1.01);
    assert!(rt.state.focus_mode());
    assert!(!rt.state.ui.show_alternatives);
}

/// Nothing draws while the writer pauses, so a handler's clock can be far behind the frame
/// that first shows its effect. Each effect still plays in full from that frame.
#[test]
fn ink_effects_play_in_full_after_the_window_sat_idle() {
    let mut rt = runtime();
    rt.frame(0.01);
    rt.update(|s, tx| s.toggle_focus(tx));
    rt.frame(30.0);
    assert_eq!(
        rt.state.mark_phase(),
        Some(crate::app::MarkPhase::Sink),
        "the marks still sink"
    );
    rt.frame(1.0);
    assert_eq!(rt.state.mark_phase(), None);
    rt.update(|s, tx| s.toggle_focus(tx));
    rt.frame(30.0);
    assert_eq!(
        rt.state.mark_phase(),
        Some(crate::app::MarkPhase::Reveal),
        "the marks still draw in"
    );
    rt.frame(2.0);

    let start = SAMPLE.find("a quieter word").unwrap();
    rt.update(|s, tx| {
        s.draft
            .editor
            .set_selection(start, start + "a quieter word".len());
        tx.focus(EDITOR, false);
    });
    rt.frame(0.01);
    command(&mut rt, 'g', true, 30.0);
    rt.frame(0.1);
    let wipe = rt
        .state
        .ui
        .ghost_wipe
        .as_ref()
        .expect("the ghost still spreads");
    assert!(0.0 < wipe.progress && wipe.progress < 1.0);
}

/// Ghosting is a keyboard action repeated while revising: even a whole paragraph's wipe is
/// over in under half a second.
#[test]
fn ghosting_a_long_passage_settles_quickly() {
    let mut rt = runtime();
    let paragraph = SAMPLE.find("I like to keep an outline").unwrap();
    let end = SAMPLE[paragraph..].find("\n\n").unwrap() + paragraph;
    rt.update(|s, tx| {
        s.draft.editor.set_selection(paragraph, end);
        tx.focus(EDITOR, false);
    });
    rt.frame(0.01);
    command(&mut rt, 'g', true, 0.01);
    assert!(rt.state.ui.ghost_wipe.is_some());
    rt.frame(0.3);
    assert!(
        rt.state.ui.ghost_wipe.is_some(),
        "the wipe is still travelling"
    );
    rt.frame(0.11);
    assert!(
        rt.state.ui.ghost_wipe.is_none(),
        "the wipe settles by 0.41s"
    );
}
