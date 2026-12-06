use std::{cell::Cell, rc::Rc};

use rune::{Cursor, Cx, Drag, El, Live, Phase, ScrollSpec, Tx, col, el, row, text, text_input};
use rune_kit::Kit;

use crate::{
    app::{EDITOR, OVERFLOW, OverflowDrag, SCROLLER, State, shortcuts},
    ui::{
        Layout, RAIL_TEXT, SHORTCUT, TOOL_LABEL, icons,
        palette::{ACCENT, CHROME, INK, LIGHT, LINE, MUTED, SELECTION},
        quiet_button,
    },
};

use super::rail;

const DRAG_PREVIEW_SIZE: [f32; 2] = [224.0, 29.0];
const DRAG_THRESHOLD: f32 = 6.0;

pub(in crate::ui) fn overflow(s: &State, kit: &Kit, layout: Layout, cx: &Cx<State>) -> El {
    let window = cx.window_size();
    rail(layout)
        .key("overflow-panel")
        .child(text("Overflow").font(TOOL_LABEL).color(ACCENT))
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .scroll_edge_fade(10.0)
                .child(
                    text_input(&s.draft.overflow, RAIL_TEXT)
                        .key(OVERFLOW)
                        .label("Overflow notes")
                        .w_full()
                        .wrap_anywhere()
                        .min_h(160.0)
                        .color(INK)
                        .caret_color(ACCENT)
                        .selection_color(SELECTION)
                        .reveal_caret_on_focus(true)
                        .placeholder("Keep spare writing and notes here…", MUTED)
                        .on_edit(|s: &mut State| &mut s.draft.overflow)
                        .on_input_change(State::changed)
                        .on_submit(State::insert_overflow_newline)
                        .on_input_key(State::overflow_key)
                        .children(overflow_selection_targets(cx, window)),
                ),
        )
        .child(
            row()
                .w_full()
                .items_center()
                .child(
                    quiet_button("Insert into draft", false, MUTED, State::insert_overflow)
                        .label_with(|_, _| {
                            text(shortcuts::label(shortcuts::INSERT_OVERFLOW))
                                .font(SHORTCUT)
                                .color(MUTED)
                        })
                        .help("Insert selected notes at the draft caret")
                        .disabled(s.overflow_text().is_none())
                        .build(kit)
                        .key("insert-overflow")
                        .px(0.0),
                )
                .child(el().grow(1.0))
                .child(
                    row()
                        .items_center()
                        .gap(4.0)
                        .child(icons::glyph(icons::DIAGONAL_ARROW, 13.0, MUTED))
                        .child(text("Drag to draft").font(SHORTCUT).color(MUTED))
                        .py(5.0)
                        .px(2.0)
                        .key("overflow-drag")
                        .cursor(Cursor::Grab)
                        .keeps_text_selection()
                        .help("Drag selection or notes into the draft")
                        .on_drag(move |s, drag, tx| drag_overflow(s, drag, tx, window)),
                ),
        )
}

fn overflow_selection_targets(cx: &Cx<State>, window: (f32, f32)) -> Vec<El> {
    // Only a selection needs the field's place in the window, which moves with every scroll.
    let boxes = cx.field_selection_rects(OVERFLOW);
    if boxes.is_empty() {
        return Vec::new();
    }
    let Some([left, top, _, _]) = cx.window_layout(OVERFLOW) else {
        return Vec::new();
    };
    // Let Rune's text field handle presses everywhere except the selected line boxes.
    boxes
        .into_iter()
        .enumerate()
        .map(|(index, [x, y, w, h])| {
            el().key(format!("overflow-selection-{index}"))
                .absolute(x - left, y - top)
                .size(w, h)
                .a11y_hidden()
                .keeps_text_selection()
                .cursor(Cursor::Grab)
                .on_background_press_tx(place_overflow_caret)
                .on_drag(move |s: &mut State, drag, tx| {
                    if drag.phase != Phase::Down || !s.draft.overflow.selected().is_empty() {
                        drag_overflow(s, drag, tx, window);
                    }
                })
        })
        .collect()
}

fn place_overflow_caret(_: &mut State, tx: &mut Tx) {
    let Some(point) = tx.press_point() else {
        return;
    };
    let extend = tx.mods().shift;
    tx.text_offset_at(
        OVERFLOW,
        point.window_x,
        point.window_y,
        move |s: &mut State, byte, tx| {
            if let Some(byte) = byte {
                let edit = &mut s.draft.overflow;
                let anchor = if extend { edit.anchor } else { byte };
                edit.set_selection(anchor, byte);
                tx.instant();
            }
        },
    );
}

fn drag_overflow(s: &mut State, drag: &Drag, tx: &mut Tx, window: (f32, f32)) {
    let [x, y] = drag.window_point();
    match drag.phase {
        Phase::Down => {
            s.ui.overflow_drag = s.overflow_text().map(|text| OverflowDrag::Pressed {
                text: text.to_owned(),
            });
            return;
        }
        Phase::Move => {
            let position = [
                (x + 12.0).clamp(0.0, (window.0 - DRAG_PREVIEW_SIZE[0] - 8.0).max(0.0)),
                (y + 14.0).clamp(0.0, (window.1 - DRAG_PREVIEW_SIZE[1] - 8.0).max(0.0)),
            ];
            match &mut s.ui.overflow_drag {
                Some(OverflowDrag::Dragging { at, .. }) => {
                    at.set(position);
                    tx.live_only();
                }
                Some(OverflowDrag::Pressed { text })
                    if drag.dx.hypot(drag.dy) >= DRAG_THRESHOLD =>
                {
                    let text = std::mem::take(text);
                    s.ui.overflow_drag = Some(OverflowDrag::Dragging {
                        text,
                        at: Live::new(position),
                    });
                }
                _ => {}
            }
            return;
        }
        Phase::Up => {}
    }
    let Some(note) = s.ui.overflow_drag.take() else {
        return;
    };
    tx.instant();
    let OverflowDrag::Dragging { text, .. } = note else {
        return;
    };
    if drag.cancelled() {
        return;
    }
    // Drop only onto the draft's visible page. Rune answers both reads in order, this frame.
    let on_page = Rc::new(Cell::new(false));
    tx.read_layout(SCROLLER, {
        let on_page = on_page.clone();
        move |_: &mut State, page, _| {
            on_page.set(page.is_some_and(|[left, top, w, h]| {
                x >= left && x <= left + w && y >= top && y <= top + h
            }));
        }
    });
    tx.text_offset_at(EDITOR, x, y, move |s: &mut State, byte, tx| {
        if let Some(byte) = byte.filter(|_| on_page.get()) {
            s.insert_overflow_at(byte..byte, text, tx);
        }
    });
}

pub(in crate::ui) fn overflow_drag_preview(s: &State) -> Option<El> {
    let Some(OverflowDrag::Dragging { text: notes, at }) = &s.ui.overflow_drag else {
        return None;
    };
    if !s.overflow_visible() {
        return None;
    }
    let caption = notes.trim_start().lines().next().unwrap_or_default();
    Some(
        row()
            .key("overflow-drag-preview")
            .absolute(0.0, 0.0)
            .size(DRAG_PREVIEW_SIZE[0], DRAG_PREVIEW_SIZE[1])
            .live_offset(at)
            .items_center()
            .px(9.0)
            .radius(5.0)
            .fill(CHROME.alpha(0.95))
            .border(1.0, LINE)
            .a11y_hidden()
            .hover_passes_below()
            .child(
                text(caption)
                    .font(RAIL_TEXT)
                    .color(LIGHT)
                    .truncate()
                    .w_full(),
            ),
    )
}
