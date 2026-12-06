use rune::{Chord, Color, El, ScrollSpec, Side, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, Kit};

use crate::app::{Focus, LAB_TRIGGER, Lab, State, WritingAction, shortcuts};

use super::{
    CAPTION, FOOTER_HEIGHT, NOTE, SHORTCUT, TITLEBAR_HEIGHT, TOOL_LABEL, TOOL_TITLE, button, icons,
    palette::{ACCENT, CHROME, ERROR, INK, LINE, MUTED, PAPER, SOFT},
    prose_mono, quiet_button,
};

/// `n` with thousands separators: "1,284".
pub(super) fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut grouped = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    grouped
}

/// `n` and the noun that fits it: "1 word", "1,284 words".
pub(super) fn count(n: usize, one: &str, many: &str) -> String {
    format!("{} {}", grouped(n), if n == 1 { one } else { many })
}

fn shortcut_button(button: Button, kit: &Kit, chord: Chord) -> El {
    let shortcut = shortcuts::label(chord);
    button.build(kit).help(&shortcut).shortcut_hint(shortcut)
}

pub(super) fn titlebar(s: &State, kit: &Kit, leading: f32) -> El {
    let (words, characters) = s.counts();
    let words = count(words, "word", "words");
    let stats = format!("{words} · {}", count(characters, "char", "chars"));
    let caption = if s.alternatives_visible() {
        words
    } else {
        stats.clone()
    };
    let show_hint = s.focus == Focus::On { hint: true };
    let focus_action = if show_hint {
        "Show writing tools"
    } else if s.focus_mode() {
        "Exit Focus"
    } else {
        "Enter Focus"
    };
    let ink = if s.focus_mode() {
        MUTED.mix(PAPER, 0.4)
    } else {
        MUTED
    };
    let mut bar = row()
        .w_full()
        .h(TITLEBAR_HEIGHT)
        .items_center()
        .window_drag()
        .child(el().w(leading + 10.0))
        .child(
            shortcut_button(
                quiet_button(focus_action, false, ink, State::toggle_focus).label_with(
                    move |_, _| {
                        row()
                            .items_center()
                            .gap(10.0)
                            .child(text(caption).font(CAPTION).color(ink))
                            .children(show_hint.then(|| {
                                text("Click to show tools")
                                    .font(CAPTION)
                                    .color(MUTED)
                                    .key("focus-hint")
                                    .a11y_hidden()
                            }))
                    },
                ),
                kit,
                shortcuts::TOGGLE_FOCUS,
            )
            .description(stats)
            .help_side(Side::Bottom)
            .key("focus")
            .no_window_drag(),
        );

    if s.dirty() && !s.focus_mode() {
        bar = bar.child(
            el().size(3.0, 3.0)
                .radius(1.5)
                .fill(ACCENT)
                .label("Unsaved changes"),
        );
    }

    if !s.focus_mode() {
        let open = s.ui.show_alternatives;
        let toggle = quiet_button("Alternatives", open, MUTED, State::toggle_alternatives)
            .label_with(move |_, _| {
                let ink = if open { ACCENT } else { MUTED };
                row().gap(2.4).items_center().children((0..3).map(|i| {
                    el().size(3.2, 3.2)
                        .radius(1.6)
                        .border(0.75, ink)
                        .fill(if i == 1 { ink } else { Color::TRANSPARENT })
                }))
            });
        bar = bar.child(
            row()
                .w_full()
                .h_full()
                .center()
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .child(
                    shortcut_button(toggle, kit, WritingAction::Alternatives.chord())
                        .help_side(Side::Bottom)
                        .key("alternatives")
                        .no_window_drag(),
                ),
        );
    }

    bar.child(el().grow(1.0).h_full().window_drag()).child(
        shortcut_button(
            icons::button("Keyboard shortcuts", icons::KEYBOARD, ink, State::open_help),
            kit,
            shortcuts::HELP,
        )
        .help_side(Side::Bottom)
        .key("help")
        .no_window_drag()
        .mr(12.0),
    )
}

pub(super) fn footer(s: &State, kit: &Kit) -> El {
    let base = row().w_full().h(FOOTER_HEIGHT).px(12.0).items_center();
    if s.focus_mode() {
        return base;
    }

    let lab_active = !matches!(s.ui.lab, Lab::Closed);

    base.child(
        row()
            .gap(1.0)
            .child(
                shortcut_button(
                    icons::button(
                        "Save",
                        icons::SAVE,
                        if s.dirty() { ACCENT } else { MUTED },
                        State::save_current,
                    ),
                    kit,
                    shortcuts::SAVE,
                )
                .key("save"),
            )
            .child(
                shortcut_button(
                    icons::button("Open", icons::OPEN_FOLDER, MUTED, State::open_draft),
                    kit,
                    shortcuts::OPEN_DRAFT,
                )
                .key("open"),
            )
            .child(
                shortcut_button(
                    icons::button("New draft", icons::NEW_FILE, MUTED, State::new_draft),
                    kit,
                    shortcuts::NEW_DRAFT,
                )
                .key("new"),
            )
            .child(
                icons::button("Share", icons::SHARE, MUTED, State::share)
                    .build(kit)
                    .key("share"),
            ),
    )
    .child(el().grow(1.0))
    .child(
        row()
            .w_full()
            .h_full()
            .center()
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .child(
                shortcut_button(
                    quiet_button("Lab", lab_active, MUTED, State::toggle_lab)
                        .label_with(move |_, _| {
                            text("Lab").font(TOOL_LABEL).color(if lab_active {
                                ACCENT
                            } else {
                                MUTED
                            })
                        })
                        .pressed(lab_active),
                    kit,
                    shortcuts::TOGGLE_LAB,
                )
                .key(LAB_TRIGGER),
            ),
    )
    .child(el().grow(1.0))
    .child(
        shortcut_button(
            quiet_button(
                "Overflow",
                s.ui.show_overflow,
                MUTED,
                State::toggle_overflow,
            )
            .label_with({
                let ink = if s.ui.show_overflow { ACCENT } else { MUTED };
                move |_, _| {
                    row()
                        .w(24.0)
                        .h(16.0)
                        .center()
                        .radius(3.0)
                        .border(1.0, ink)
                        .child(text("XYZ").font(prose_mono(9.0, 600.0, 12.0)).color(ink))
                }
            }),
            kit,
            shortcuts::TOGGLE_OVERFLOW,
        )
        .key("overflow"),
    )
}

/// Where a dialog whose content can change while it is open hangs from: a fixed top, so what
/// arrives (a model list, an error) grows it downward and leaves its controls where they were.
pub(super) fn dialog_top(window_height: f32) -> f32 {
    (window_height * 0.12).clamp(TITLEBAR_HEIGHT, 120.0)
}

/// A dialog over a dimmed workspace: centered, or hung from `top` when its content can change.
pub(super) fn modal(
    content: El,
    top: Option<f32>,
    click_outside: bool,
    dismiss: impl Fn(&mut State, &mut Tx) + 'static,
) -> El {
    let backdrop = col().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0));
    let backdrop = match top {
        Some(top) => backdrop.items_center().justify_start().pt(top),
        None => backdrop.center(),
    };
    backdrop.fill(Color::BLACK.alpha(0.65)).child(
        content
            .modal_tx(click_outside, dismiss)
            .role("dialog")
            .padding(22.0)
            .radius(9.0)
            .fill(CHROME)
            .border(1.0, LINE),
    )
}

pub(super) fn help(kit: &Kit, height: f32) -> El {
    fn shortcuts(
        title: &str,
        entries: impl IntoIterator<Item = (&'static str, impl Into<String>)>,
    ) -> El {
        col()
            .gap(4.0)
            .child(text(title).font(TOOL_LABEL).color(MUTED))
            .children(entries.into_iter().map(|(label, key)| {
                row()
                    .w_full()
                    .items_center()
                    .child(text(label).font(SHORTCUT).color(INK))
                    .child(el().grow(1.0))
                    .child(text(key.into()).font(SHORTCUT).color(ACCENT))
            }))
    }
    col()
        .w(426.0)
        .gap(14.0)
        .label("Keyboard shortcuts")
        .key("shortcuts-overlay")
        .child(
            row()
                .w_full()
                .items_center()
                .child(text("Keyboard shortcuts").font(TOOL_TITLE).color(INK))
                .child(el().grow(1.0))
                .child(
                    quiet_button("Done", false, MUTED, State::close_help)
                        .label_with(|_, _| text("Done").font(TOOL_LABEL).color(SOFT))
                        .build(kit)
                        .key("help-done"),
                ),
        )
        .child(
            col()
                .w_full()
                .max_h((height - 114.0).min(450.0))
                .scroll(ScrollSpec::default())
                .child(
                    col()
                        .w_full()
                        .pr(4.0)
                        .gap(10.0)
                        .child(shortcuts(
                            "Compare wording",
                            [
                                ("Hover a word or sentence", "Left / Right"),
                                ("Hover a paragraph", "Up / Down"),
                                ("Compare at the caret", "Option+Arrow"),
                                ("Remove an alternative", "Backspace at its end"),
                                ("Move an alternative", "Drag, or Option+Up/Down"),
                                ("Ask OpenCode in Alternatives", "??"),
                            ],
                        ))
                        .child(shortcuts(
                            "Writing actions",
                            WritingAction::ALL
                                .map(|action| (action.label(), action.shortcut_label())),
                        ))
                        .child(shortcuts(
                            "Workspace",
                            [
                                (
                                    "Insert from Overflow",
                                    shortcuts::label(shortcuts::INSERT_OVERFLOW),
                                ),
                                (
                                    "Toggle Overflow",
                                    shortcuts::label(shortcuts::TOGGLE_OVERFLOW),
                                ),
                                ("Toggle Lab", shortcuts::label(shortcuts::TOGGLE_LAB)),
                                ("Toggle Focus", shortcuts::label(shortcuts::TOGGLE_FOCUS)),
                                ("AI Settings", shortcuts::label(shortcuts::AI_SETTINGS)),
                                ("Keyboard shortcuts", shortcuts::label(shortcuts::HELP)),
                                ("Dismiss the current tool", "Esc".into()),
                                (
                                    "New / Open / Save",
                                    [shortcuts::NEW_DRAFT, shortcuts::OPEN_DRAFT, shortcuts::SAVE]
                                        .map(shortcuts::label)
                                        .join(" / "),
                                ),
                                ("Save As", shortcuts::label(shortcuts::SAVE_AS)),
                            ],
                        )),
                ),
        )
}

/// The kit for dialog controls: their labels in the workspace's mono, like every other tool.
pub(super) fn dialog_kit(kit: &Kit) -> Kit {
    let mut kit = kit.clone();
    kit.ty.ui = SHORTCUT;
    kit.ty.ui_medium = TOOL_LABEL;
    kit
}

pub(super) fn unsaved(s: &State, kit: &Kit) -> El {
    let kit = &dialog_kit(kit);
    let title = s.title();
    let message = if s.needs_exit_confirmation() {
        format!("Session recovery is unavailable. Save the changes to “{title}” before closing.")
    } else {
        format!("Save the changes to “{title}” before leaving this draft.")
    };
    col()
        .w(350.0)
        .gap(14.0)
        .label("Save changes")
        .child(text("Save changes?").font(TOOL_TITLE).color(INK))
        .child(
            text(message)
                .w_full()
                .wrap_anywhere()
                .font(NOTE)
                .color(SOFT),
        )
        .child(
            row()
                .gap(6.0)
                .items_center()
                .child(
                    button("Discard", State::discard_changes)
                        .variant(ButtonVariant::Danger)
                        .build(kit)
                        .key("discard"),
                )
                .child(el().grow(1.0))
                .child(
                    button("Cancel", State::cancel_transition)
                        .build(kit)
                        .key("cancel"),
                )
                .child(
                    button("Save", State::save_before_leaving)
                        .variant(ButtonVariant::Neutral)
                        .build(kit)
                        .key("save-changes"),
                ),
        )
        // Under the buttons, so a failed save never moves the one the writer just pressed.
        .children(s.error.as_ref().map(|error| {
            text(error)
                .w_full()
                .wrap_anywhere()
                .font(NOTE)
                .color(ERROR)
                .role("alert")
                .key("save-error")
        }))
}
