use rune::{
    Anim, Color, Drag, El, Key, Mods, Phase, ScrollSpec, TextStyle, Tx, auto_grow, col, el, row,
    text, text_input,
};
use rune_kit::{Button, ButtonVariant, ControlSize, Kit, SegmentedControl, SegmentedMetrics};

use crate::{
    app::{ADD, ALTERNATIVE_LIST, BurstOrigin, ChoiceDrag, State},
    document::{Alternatives, ChoiceSource, Scope},
    ui::{
        ALTERNATIVES_PANEL, Layout, RAIL_TEXT, SHORTCUT, TOOL_LABEL, button, icons, motion,
        palette::{ACCENT, ACCENT_BG, INK, LIGHT, MUTED, PANEL, PAPER, SOFT},
    },
};

use super::rail;

const ACTION_WIDTH: f32 = 20.0;
const DOT_SLOT: f32 = 8.0;
const LIST_GAP: f32 = 6.0;
const CHOICE_TEXT_INSET: f32 = DOT_SLOT + LIST_GAP;
const PASSAGE_TEXT: TextStyle = TextStyle::new(12.5, 400.0).lh(18.0);

pub(in crate::ui) fn alternatives(s: &State, kit: &Kit, layout: Layout, reduce_motion: bool) -> El {
    let mut quiet_kit = kit.clone();
    quiet_kit.ty.ui = TOOL_LABEL;
    quiet_kit.c.layer_01 = Color::TRANSPARENT;
    quiet_kit.c.border_base = Color::TRANSPARENT;
    quiet_kit.c.border_strong = Color::TRANSPARENT;
    quiet_kit.c.bg_base = Color::TRANSPARENT;
    quiet_kit.c.text_base = ACCENT;
    quiet_kit.c.text_muted = SOFT.mix(MUTED, 0.58);
    quiet_kit.c.hover = PANEL.mix(ACCENT_BG, 0.23);
    quiet_kit.c.pressed = PANEL.mix(ACCENT_BG, 0.46);
    quiet_kit.segments_fit_labels = true;
    let segments = SegmentedMetrics {
        height: 22.0,
        padding_x: 1.0,
        radius: 3.0,
        inset: 0.0,
        gap: 7.0,
    };
    quiet_kit.metrics.segmented = Some(segments);
    let labels = Scope::ALL.map(Scope::label);
    // Fit the group to its labels so the space between labels doesn't grow with the rail.
    let tab_width = labels
        .iter()
        .map(|label| rune::text::measure(label, &[], TOOL_LABEL, None).0 + 2.0 * segments.padding_x)
        .sum::<f32>()
        + segments.gap * (labels.len() - 1) as f32;
    let tabs = SegmentedControl::new(
        &labels,
        Scope::ALL.iter().position(|&scope| scope == s.scope),
    )
    .label("Alternative range")
    .width(Some(tab_width))
    .on_pick(|s: &mut State, i, tx| {
        s.set_scope(Scope::ALL[i]);
        tx.instant();
    })
    .build(&quiet_kit)
    .key("alternative-scope")
    .ml(CHOICE_TEXT_INSET - segments.padding_x);
    let panel = rail(layout)
        .fill(PAPER.mix(PANEL, 0.6))
        .gap(7.0)
        .key(ALTERNATIVES_PANEL)
        .role("group")
        .label("Alternatives")
        .child(tabs);
    let Some(group) = s.ui.group.and_then(|id| s.draft.find(id)) else {
        return panel.child(
            col()
                .w_full()
                .pl(CHOICE_TEXT_INSET)
                .items_start()
                .gap(4.0)
                .child(
                    text("Select draft text to compare versions.")
                        .key("selection-hint")
                        .font(SHORTCUT)
                        .color(MUTED)
                        .w_full()
                        .wrap(),
                )
                .child(
                    composer_action("Use selection", State::open_alternatives)
                        .disabled(s.draft.editor.text.is_empty())
                        .build(&quiet_kit)
                        .px(0.0)
                        .key("use-selection"),
                ),
        );
    };
    let held =
        s.ui.choice_drag
            .as_ref()
            .filter(|drag| drag.group == group.id);
    let choices = col()
        .key(ALTERNATIVE_LIST)
        .role("list")
        .label("Alternatives for selection")
        .focus_group()
        .w_full()
        .min_h(0.0)
        .shrink()
        .scroll(ScrollSpec::default())
        .scroll_edge_fade(8.0)
        .child(col().w_full().gap(2.0).children(
            (0..group.choices.len()).map(|index| choice_row(group, index, held, &quiet_kit)),
        ));
    panel
        .child(choices)
        .children(s.opencode_pending().then(|| {
            row()
                .key("opencode-working")
                .role("status")
                .label("Waiting for OpenCode alternatives")
                .gap(LIST_GAP)
                .child(marker_slot(
                    row_dot(MUTED.mix(PANEL, 0.38)),
                    RAIL_TEXT.line_px(),
                ))
                .child(motion::waiting_marks(RAIL_TEXT, reduce_motion))
        }))
        .children(s.opencode_notice().map(|notice| {
            col()
                .w_full()
                .pl(CHOICE_TEXT_INSET)
                .items_start()
                .gap(2.0)
                .child(
                    text(notice.message())
                        .key("opencode-notice")
                        .role("status")
                        .font(SHORTCUT)
                        .color(MUTED)
                        .w_full()
                        .wrap(),
                )
                .children(notice.settings_action().map(|label| {
                    composer_action(label, State::open_ai_settings)
                        .build(&quiet_kit)
                        .px(0.0)
                        .key("alternatives-ai-settings")
                }))
        }))
        .child(alternative_composer(s, &quiet_kit))
}

fn row_dot(color: Color) -> El {
    el().size(3.4, 3.4).radius(1.7).fill(color)
}

fn marker_slot(marker: El, height: f32) -> El {
    el().w(DOT_SLOT)
        .min_w(DOT_SLOT)
        .h(height)
        .center()
        .child(marker)
}

fn choice_row(group: &Alternatives, index: usize, held: Option<&ChoiceDrag>, kit: &Kit) -> El {
    let id = group.id;
    let count = group.choices.len();
    let choice = &group.choices[index];
    let selected = group.selected == index;
    let source = choice.source();
    let origin = match source {
        _ if group.original_index() == Some(index) => "Original",
        ChoiceSource::Writer => "Your version",
        ChoiceSource::Suggestion => "Suggested",
        ChoiceSource::Ai => "AI suggestion",
    };
    let color = if selected {
        ACCENT
    } else {
        MUTED.mix(PANEL, 0.38)
    };
    let marker = if source == ChoiceSource::Ai {
        icons::robot(color).key("ai-choice-marker")
    } else {
        row_dot(color)
    };
    let value = choice.text.clone();
    let style = if group.scope == Scope::Word {
        RAIL_TEXT
    } else {
        PASSAGE_TEXT
    };
    let mut option = button(&choice.text, move |s, tx| s.choose(id, index, tx))
        .label_with(move |_, _| {
            row()
                .w_full()
                .min_w(0.0)
                .items_start()
                .gap(LIST_GAP)
                .child(marker_slot(marker, style.line_px()))
                .child(
                    text(value)
                        .key("choice-text")
                        .font(style)
                        .color(if selected { LIGHT } else { SOFT })
                        .wrap_anywhere()
                        .grow(1.0)
                        .min_w(0.0),
                )
        })
        .build(kit)
        .description(origin)
        .checked(selected)
        .focus_selected(selected)
        .no_focus_ring()
        .press_on_return()
        .key(format!("choice-{index}"))
        .grow(1.0)
        .min_w(0.0)
        .min_h(23.0)
        .h_fit()
        .px(0.0)
        .py(2.0)
        .radius(3.0);
    let remove = if group.choices.len() == 1 {
        el()
    } else {
        let next = index.min(group.choices.len() - 2);
        option = option
            .description(format!(
                "{origin}. Press Delete to remove, or Option+Up and Option+Down to move."
            ))
            .on_key(move |s: &mut State, event, tx| {
                let alt = Mods {
                    alt: true,
                    ..Mods::default()
                };
                match event.key {
                    Key::Up | Key::Down if event.mods == alt => {
                        let to = if event.key == Key::Up {
                            index.checked_sub(1)
                        } else {
                            Some(index + 1).filter(|&to| to < count)
                        };
                        if let Some(to) = to
                            && s.move_alternative(id, index, to, tx)
                        {
                            tx.focus(format!("choice-{to}"), true);
                        }
                        true
                    }
                    Key::Backspace | Key::Delete if event.mods == Mods::default() => {
                        if !tx.key_repeat() {
                            remove_choice(s, id, index, next, style, true, tx);
                        }
                        true
                    }
                    _ => false,
                }
            })
            .on_drag(move |s: &mut State, drag: &mut Drag, tx| {
                drag_choice(s, id, index, count, drag, tx);
            });
        icons::button("Remove alternative", icons::CLOSE, MUTED, move |s, tx| {
            remove_choice(s, id, index, next, style, false, tx);
        })
        .label_with(|_, _| icons::glyph(icons::CLOSE, 15.0, MUTED).group_opacity(0.0, 1.0))
        .control_size(ControlSize::Mini)
        .build(kit)
        .key(format!("remove-choice-{index}"))
        .focusable(false)
        .px(0.0)
        .h(23.0)
    };
    let row = row()
        .w_full()
        .min_w(0.0)
        .items_start()
        .hover_group()
        .gap(2.0)
        .child(option)
        .child(remove.w(ACTION_WIDTH).min_w(ACTION_WIDTH))
        .offset(0.0, held.map_or(0.0, |drag| drag.shift(index)));
    if held.is_some_and(|drag| drag.dragging && drag.from == index) {
        // Follows the pointer exactly, over its neighbours, opaque so they don't show through.
        row.raise()
            .offset_motion(Anim::INSTANT)
            .fill(PANEL.mix(ACCENT_BG, 0.46))
            .radius(3.0)
    } else {
        row
    }
}

/// Press a choice and drag it up or down the list to move it. A press that doesn't travel
/// past the slop is still a click that chooses it.
fn drag_choice(s: &mut State, id: u64, index: usize, count: usize, drag: &Drag, tx: &mut Tx) {
    match drag.phase {
        Phase::Down => {
            s.ui.choice_drag = Some(ChoiceDrag {
                group: id,
                from: index,
                rows: vec![(0.0, 0.0); count],
                dy: 0.0,
                dragging: false,
            });
            for row in 0..count {
                tx.read_layout(format!("choice-{row}"), move |s: &mut State, rect, _| {
                    if let (Some(held), Some([_, top, _, height])) = (&mut s.ui.choice_drag, rect)
                        && let Some(slot) = held.rows.get_mut(row)
                    {
                        *slot = (top, height);
                    }
                });
            }
        }
        Phase::Move => {
            let Some(held) =
                s.ui.choice_drag
                    .as_mut()
                    .filter(|held| held.group == id && held.from == index)
            else {
                return;
            };
            held.dy = drag.dy;
            if held.dragging || drag.dy.abs() >= ChoiceDrag::SLOP {
                held.dragging = true;
                // The rows it passes glide aside; the held one follows the pointer exactly.
                tx.animated();
            }
        }
        Phase::Up => {
            let Some(held) = s.ui.choice_drag.take() else {
                return;
            };
            let to = held.target();
            if held.dragging && !drag.cancelled() && s.move_alternative(id, index, to, tx) {
                tx.focus(format!("choice-{to}"), false);
            } else {
                // Dropped in place or cancelled: the rows glide back.
                tx.animated();
            }
        }
    }
}

fn remove_choice(
    s: &mut State,
    id: u64,
    index: usize,
    next: usize,
    style: TextStyle,
    by_keys: bool,
    tx: &mut Tx,
) {
    let width = s
        .draft
        .find(id)
        .and_then(|group| group.choices.get(index))
        .and_then(|choice| choice.text.lines().next())
        .map_or(0.0, |line| rune::text::measure(line, &[], style, None).0);
    if s.remove_alternative(id, index, usize::from(index == 0), tx) {
        tx.focus_when_shown(format!("choice-{next}"), by_keys);
        // Rune reads the last painted label before the shorter list commits.
        s.burst_choice(
            format!("choice-{index}/choice-text"),
            BurstOrigin::Rail,
            (width, style.line_px()),
            tx,
        );
    }
}

fn alternative_composer(s: &State, kit: &Kit) -> El {
    let (label, help) = if s.opencode_pending() {
        ("Cancel", "Stop waiting for OpenCode")
    } else {
        ("Suggest", "Ask OpenCode for alternatives, or type ??")
    };
    let suggest = composer_action(label, State::toggle_opencode_suggestions)
        .help(help)
        .build(kit)
        .px(0.0)
        .key("suggest");
    col()
        .w_full()
        .gap(2.0)
        .child(
            row()
                .w_full()
                .items_start()
                .gap(LIST_GAP)
                .child(
                    marker_slot(row_dot(ACCENT.mix(PANEL, 0.43)), RAIL_TEXT.line_px())
                        .a11y_hidden(),
                )
                .child(
                    auto_grow(
                        text_input(&s.ui.new_choice, RAIL_TEXT)
                            .key(ADD)
                            .label("Add your version")
                            .w_full()
                            .wrap_anywhere()
                            .padding(0.0)
                            .color(INK)
                            .caret_color(ACCENT)
                            .placeholder("Add your version…", MUTED)
                            .on_edit(|s: &mut State| &mut s.ui.new_choice)
                            .on_input_change(State::alternative_input_changed)
                            .on_input_key(|s: &mut State, event, tx| {
                                if event.key == rune::Key::Enter && !event.mods.shift {
                                    s.add_alternative(tx);
                                    true
                                } else {
                                    false
                                }
                            }),
                        1,
                        4,
                    )
                    .grow(1.0)
                    .min_w(0.0),
                ),
        )
        .child(
            row()
                .w_full()
                .items_center()
                .pl(CHOICE_TEXT_INSET)
                .gap(11.0)
                .child(
                    composer_action("Add", State::add_alternative)
                        .disabled(s.ui.new_choice.text.trim().is_empty())
                        .build(kit)
                        .px(0.0)
                        .key("commit-choice"),
                )
                .child(suggest),
        )
}

fn composer_action(label: &'static str, action: impl Fn(&mut State, &mut Tx) + 'static) -> Button {
    button(label, action)
        .variant(ButtonVariant::GhostMuted)
        .control_size(ControlSize::Mini)
        .label_with(move |_, ink| text(label).font(TOOL_LABEL).color(ink).key("label"))
}
