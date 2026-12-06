use rune::{Cx, El, PointerButton, ScrollSpec, Span, TextHighlight, col, text_input};

use crate::app::{ChoiceBurst, EDITOR, SCROLLER, State};

use super::{
    BODY, Layout, PAGE_WIDTH, annotations,
    palette::{ACCENT, DIMMED, INK, LIGHT, MUTED, SELECTION, SOFT},
    review,
};

pub(super) fn page(s: &State, cx: &mut Cx<State>, layout: Layout) -> El {
    let source = &s.draft.editor.text;
    let heading_end = source.find('\n').unwrap_or(source.len());
    let heading: Vec<_> = (heading_end > 0)
        .then(|| Span::new(0, heading_end).weight(650.0))
        .into_iter()
        .collect();
    let hidden_choice =
        s.ui.choice_burst
            .as_ref()
            .and_then(ChoiceBurst::hidden_choice)
            .filter(|_| !cx.system_reduced_motion());
    let reduce_motion = cx.system_reduced_motion();
    let motion = s.mark_phase().filter(|_| !reduce_motion);
    let marks = annotations::build(s, cx, heading_end, hidden_choice, motion);
    let preview = s.visible_preview();
    let mut highlights = marks.highlights;
    if let Some(wipe) = s.ui.ghost_wipe.as_ref().filter(|_| !reduce_motion) {
        let context = marks.context.clone();
        let has_context = marks.has_context;
        highlights.extend(annotations::ghost_wipe(
            source,
            &wipe.range,
            wipe.ghosting,
            wipe.progress,
            |at| {
                if context.as_ref().is_some_and(|c| c.contains(&at)) {
                    SOFT
                } else if has_context {
                    DIMMED
                } else if at < heading_end {
                    LIGHT
                } else {
                    INK
                }
            },
        ));
    }
    let mut overlays = marks.overlays;
    if let Some(preview) = preview {
        highlights.extend(review::highlights(preview));
        overlays.extend(annotations::strikes(
            cx,
            &mut highlights,
            source,
            review::pending_cuts(preview),
        ));
    }
    let selection = s.draft.selection();
    if s.writing_menu().is_some() && !selection.is_empty() {
        // Keep the draft selection visible while the context menu owns focus.
        highlights.push(TextHighlight::new(selection, SELECTION).color(LIGHT));
    }
    if let Some(group) = hidden_choice.and_then(|id| s.draft.find(id)) {
        highlights.push(
            TextHighlight::new(group.range.clone(), rune::Color::TRANSPARENT)
                .color(rune::Color::TRANSPARENT),
        );
    }
    let ink = if marks.has_context { DIMMED } else { INK };
    let field = text_input(&s.draft.editor, BODY)
        .key(EDITOR)
        .label("Draft")
        .w_full()
        .wrap_anywhere()
        .min_h(190.0)
        .color(ink)
        .caret_color(ACCENT)
        .selection_color(SELECTION)
        .placeholder("Start writing…", MUTED)
        .decorations(heading)
        .text_highlights(highlights)
        .scroll_margin(35.0)
        .reveal_caret_on_focus(true)
        .on_edit(|s: &mut State| &mut s.draft.editor)
        .on_input_change(State::input_changed)
        .on_input_selection(|s: &mut State, _| s.selection_changed())
        .on_submit(State::insert_draft_newline)
        .on_secondary_press_local(State::open_writing_menu)
        .on_any_press(|s: &mut State, button, p, tx| {
            if button != PointerButton::Primary || !tx.is_hovered(EDITOR) {
                return;
            }
            let previewing = s.visible_preview().is_some();
            let closed = !s.alternatives_visible();
            if previewing || closed {
                let (x, y) = (p.window_x, p.window_y);
                tx.text_offset_at(EDITOR, x, y, move |s: &mut State, byte, tx| {
                    let Some(byte) = byte else {
                        return;
                    };
                    if previewing {
                        s.keep_finding_at(byte);
                    }
                    if closed {
                        s.open_alternatives_in_text(byte, tx);
                    }
                });
            }
        });
    col()
        .key(SCROLLER)
        .grow(1.0)
        .min_h(0.0)
        .min_w(0.0)
        .h_full()
        .scroll(ScrollSpec::default())
        .scroll_edge_fade(30.0)
        .on_pointer_move_local(|s: &mut State, p, tx| {
            if s.focus_mode() {
                return;
            }
            let (x, y) = (p.window_x, p.window_y);
            if tx.is_hovered(EDITOR) {
                tx.text_offset_at(EDITOR, x, y, |s: &mut State, offset, _| {
                    s.ui.hover = offset.and_then(|byte| s.draft.variant_at(byte));
                });
            } else {
                s.ui.hover = None;
            }
            // Rune resolves both reads in order. A visible indicator wins over the nearest
            // text offset, which can point to a different passage beside or below the mark.
            tx.elements_at_in(SCROLLER, x, y, |s: &mut State, hits, _| {
                if let Some(marker) = hits
                    .iter()
                    .find_map(|hit| hit.data::<annotations::VariantMarker>())
                {
                    s.ui.hover = Some(marker.0);
                }
            });
        })
        .on_hover_change(|s: &mut State, inside, _| {
            if !inside {
                s.ui.hover = None;
            }
        })
        .child(
            col()
                .w_full()
                .items_center()
                .px(layout.margin)
                .pt(layout.page_top)
                .pb(if preview.is_some() { 175.0 } else { 132.0 })
                .child(
                    col()
                        .w_full()
                        .max_w(PAGE_WIDTH)
                        .instant_changes()
                        .child(field)
                        .children(overlays),
                ),
        )
}
