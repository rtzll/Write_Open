use rune::{Color, El, ScrollSpec, TextHighlight, TextStyle, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, Divider, Kit};

use crate::{
    app::{
        AiNotice, LAB_FINDING, LAB_GUIDE_BACK, LAB_GUIDE_OPEN, LAB_REQUEST_BACK, Lab, LabPage,
        State,
    },
    lab::{Preview, Review, TrimLevel},
};

use super::{
    SHORTCUT, button,
    chrome::{count, grouped},
    icons, motion,
    palette::{ACCENT, ACCENT_BG, FADED, INK, LIGHT, MUTED, SOFT, WORD_MARK},
    prose_mono,
};

const MENU_TEXT: TextStyle = prose_mono(13.0, 400.0, 19.0);
const PREVIEW_TITLE: TextStyle = prose_mono(13.0, 600.0, 19.0);
const PREVIEW_TEXT: TextStyle = prose_mono(12.0, 400.0, 18.0);
const CHECKS: [(Review, &str, &str); 6] = [
    (
        Review::Punctuation,
        "Fix punctuation and typos",
        "Suggests spelling and punctuation fixes using the surrounding text.",
    ),
    (
        Review::Weak,
        "Mark the weakest sentences",
        "Marks sentences whose wording weakens the point.",
    ),
    (
        Review::Long,
        "Mark sentences that run long",
        "Marks sentences that are hard to follow because of their length.",
    ),
    (
        Review::Convoluted,
        "Mark convoluted sentences",
        "Marks sentences whose structure makes the idea hard to follow.",
    ),
    (
        Review::Tone,
        "Mark words that don’t fit the tone",
        "Marks wording that jars with the passage’s voice.",
    ),
    (
        Review::Filler,
        "Mark hedges and filler",
        "Finds phrases that can make a point sound less direct.",
    ),
];

pub(super) fn card(state: &State, kit: &Kit, height: f32, reduce_motion: bool) -> Option<El> {
    let mut kit = kit.clone();
    kit.c.border_muted = kit.c.border_base;
    match &state.ui.lab {
        Lab::Open {
            page: LabPage::Menu,
            ..
        } => Some(lab_menu(state, &kit)),
        Lab::Open {
            page: LabPage::Guide,
            ..
        } => Some(lab_guide(&kit, height)),
        Lab::Request(review, status) => Some(request_status(
            &kit,
            *review,
            status.notice(),
            reduce_motion,
        )),
        Lab::Preview(preview) => Some(lab_preview(state, &kit, preview)),
        Lab::Closed => None,
    }
}

fn lab_menu(state: &State, kit: &Kit) -> El {
    let target = if state.draft.selection().is_empty() {
        "OpenCode · draft"
    } else {
        "OpenCode · selection"
    };
    let guide = button("The Lab guide", State::open_lab_guide)
        .label_with(move |_, _| {
            row()
                .w_full()
                .items_center()
                .child(text("The Lab guide…").font(MENU_TEXT).color(INK))
                .child(el().grow(1.0))
                .child(
                    row()
                        .items_center()
                        .gap(6.0)
                        .child(icons::robot(MUTED))
                        .child(text(target).font(SHORTCUT).color(MUTED)),
                )
        })
        .build(kit)
        .key(LAB_GUIDE_OPEN)
        .w_full()
        .justify_start()
        .h(32.0)
        .px(10.0)
        .radius(5.0);

    let can_review = can_review(state);
    let checks = col().w_full().children(CHECKS.map(|(check, label, _)| {
        button(label, move |s, tx| s.start_lab_review(check, tx))
            .disabled(!can_review)
            .label_with(move |_, _| text(label).font(MENU_TEXT).color(INK))
            .build(kit)
            .key(check.action_key())
            .w_full()
            .justify_start()
            .h(31.0)
            .px(10.0)
            .radius(5.0)
    }));

    col()
        .w_full()
        .gap(7.0)
        .padding(9.0)
        .key("lab-menu")
        .label("Lab")
        .child(guide)
        .child(Divider::horizontal().build(kit))
        .child(checks)
        .child(Divider::horizontal().build(kit))
        .child(trim_levels(state, kit))
}

fn can_review(state: &State) -> bool {
    let editor = &state.draft.editor;
    let selected = editor.selected();
    let passage = if selected.is_empty() {
        &editor.text
    } else {
        selected
    };
    !passage.trim().is_empty()
}

fn request_status(kit: &Kit, review: Review, status: Option<AiNotice>, reduce_motion: bool) -> El {
    col()
        .key("lab-review-request")
        .label(review.label())
        .w_full()
        .px(14.0)
        .py(11.0)
        .gap(7.0)
        .child(
            row()
                .items_center()
                .gap(10.0)
                .child(text(review.label()).font(PREVIEW_TITLE).color(LIGHT))
                .children(status.is_none().then(|| {
                    motion::waiting_marks(PREVIEW_TITLE, reduce_motion)
                        .key("lab-review-working")
                        .role("status")
                        .label("Waiting for OpenCode")
                })),
        )
        .children(status.map(|notice| {
            text(notice.message())
                .font(PREVIEW_TEXT)
                .color(SOFT)
                .role("status")
                .w_full()
                .wrap()
        }))
        .child(
            row()
                .w_full()
                .items_center()
                .gap(6.0)
                .child(
                    outline_button(
                        if status.is_some() { "Back" } else { "Cancel" },
                        INK,
                        State::return_from_lab_request,
                    )
                    .build(kit)
                    .key(LAB_REQUEST_BACK),
                )
                .children(
                    status
                        .and_then(|notice| notice.settings_action())
                        .map(|label| {
                            outline_button(label, ACCENT, State::open_ai_settings)
                                .build(kit)
                                .key("lab-ai-settings")
                        }),
                ),
        )
}

fn trim_levels(state: &State, kit: &Kit) -> El {
    let can_review = can_review(state);
    let current = state
        .ui
        .lab
        .preview()
        .and_then(|preview| match preview.review {
            Review::Trim(level) => Some(level),
            _ => None,
        });
    row().w_full().equal_columns(5).gap(4.0).children(
        std::iter::once(None)
            .chain(TrimLevel::ALL.map(Some))
            .enumerate()
            .map(|(index, level)| {
                let (label, caption, key) = match level {
                    Some(level) => {
                        let (label, percent) = level.details();
                        (
                            label,
                            format!("~{percent}%"),
                            Review::Trim(level).action_key(),
                        )
                    }
                    None => ("Original", String::new(), "trim-original".into()),
                };
                let selected = current == level;
                let select = move |s: &mut State, tx: &mut Tx| match level {
                    Some(level) => s.start_lab_review(Review::Trim(level), tx),
                    None => s.close_review(tx),
                };
                button(label, select)
                    .disabled(level.is_some() && !can_review)
                    .label_with(move |_, _| {
                        col()
                            .items_center()
                            .child(text(label).font(PREVIEW_TEXT).color(if selected {
                                ACCENT
                            } else {
                                INK
                            }))
                            .child(text(caption).font(SHORTCUT).color(MUTED).h(16.0))
                    })
                    .build(kit)
                    .checked(selected)
                    .key(key)
                    .grid_cell(index)
                    .h(44.0)
                    .px(4.0)
                    .radius(5.0)
                    .border(1.0, if selected { ACCENT } else { kit.c.border_base })
            }),
    )
}

fn lab_guide(kit: &Kit, height: f32) -> El {
    let back = outline_button("Back", INK, State::return_to_lab_menu);
    let entries = CHECKS
        .into_iter()
        .map(|(_, label, description)| guide_entry(label, description));
    let trim = guide_entry(
        "Trim levels",
        "Preview cuts at different lengths. Click crossed-out text to keep it, then choose Make the cuts when you’re ready.",
    );
    col()
        .key("lab-guide")
        .w_full()
        .gap(10.0)
        .px(15.0)
        .py(12.0)
        .label("The Lab guide")
        .child(
            row()
                .w_full()
                .items_center()
                .child(text("The Lab guide").font(PREVIEW_TITLE).color(LIGHT))
                .child(el().grow(1.0))
                .child(back.build(kit).key(LAB_GUIDE_BACK)),
        )
        .child(Divider::horizontal().build(kit))
        .child(
            col()
                .w_full()
                .max_h((height - 150.0).min(348.0))
                .scroll(ScrollSpec::default())
                .child(
                    col()
                        .w_full()
                        .gap(10.0)
                        .child(guide_entry(
                            "OpenCode",
                            "Lab sends the selection to OpenCode, or the draft when there’s no selection.",
                        ))
                        .children(entries)
                        .child(trim),
                ),
        )
}

fn guide_entry(label: &str, description: &str) -> El {
    col()
        .w_full()
        .gap(2.0)
        .child(text(label).font(PREVIEW_TITLE).color(INK))
        .child(text(description).font(PREVIEW_TEXT).color(MUTED).w_full())
}

fn outline_button(
    label: &str,
    ink: Color,
    action: impl Fn(&mut State, &mut Tx) + 'static,
) -> Button {
    let caption = label.to_owned();
    button(label, action)
        .variant(ButtonVariant::Outline)
        .control_size(ControlSize::Small)
        .label_with(move |_, _| text(caption).font(PREVIEW_TEXT).color(ink))
}

/// The ranges a trim preview would still remove.
pub(super) fn pending_cuts(preview: &Preview) -> impl Iterator<Item = std::ops::Range<usize>> + '_ {
    let trim = matches!(preview.review, Review::Trim(_));
    preview
        .findings()
        .iter()
        .filter(move |finding| trim && !finding.keep)
        .map(|finding| finding.range.clone())
}

pub(super) fn highlights(preview: &Preview) -> impl Iterator<Item = TextHighlight> + '_ {
    let selected = preview.selected().map(|(index, _)| index);
    let trim = matches!(preview.review, Review::Trim(_));
    preview
        .findings()
        .iter()
        .enumerate()
        .filter_map(move |(index, finding)| {
            let active = selected == Some(index);
            if finding.keep && !active {
                return None;
            }
            let fill = if active || !trim {
                ACCENT_BG
            } else {
                Color::TRANSPARENT
            };
            let ink = match (trim && !finding.keep, active) {
                (true, true) => SOFT,
                (true, false) => FADED,
                (false, _) => LIGHT,
            };
            let mut highlight = TextHighlight::new(finding.range.clone(), fill)
                .pad(1.0)
                .vpad(0.0)
                .radius(2.0)
                .color(ink);
            if active {
                highlight = highlight.key(LAB_FINDING).ring(WORD_MARK, 0.65);
            }
            Some(highlight)
        })
}

fn lab_preview(s: &State, kit: &Kit, preview: &Preview) -> El {
    let trim = matches!(preview.review, Review::Trim(_));
    let n = preview.findings().len();
    let summary = if trim {
        let (original, projected) = preview.word_counts(&s.draft.editor.text);
        let percent = (100.0 * original.saturating_sub(projected) as f64 / original.max(1) as f64)
            .round() as usize;
        format!(
            "{} → {} · −{percent}%",
            grouped(original),
            count(projected, "word", "words")
        )
    } else {
        count(n, "finding", "findings")
    };
    let selected = preview.selected();
    let detail =
        selected.map(|(index, finding)| format!("{} / {n}  {}", index + 1, finding.reason));
    let comparison = selected.and_then(|(_, finding)| {
        let replacement = finding.replacement.as_ref()?;
        let original = s.draft.editor.text.get(finding.range.clone())?;
        (!trim).then(|| {
            if replacement.is_empty() {
                format!("Remove “{original}”")
            } else {
                format!("“{original}” → “{replacement}”")
            }
        })
    });
    let hint = if n == 0 {
        "OpenCode found no suggestions for this passage."
    } else if trim {
        "Crossed-out text would go. Click a passage to keep it."
    } else if preview
        .findings()
        .iter()
        .any(|finding| finding.replacement.is_some())
    {
        "Walk through the proposed edits before applying them."
    } else {
        "Walk through the marked passages."
    };
    // Walking moves on the left and settling on the right, each in a place of its own, so a
    // button never slides under the pointer as the labels and the edits on offer change.
    let mut walk = row().gap(6.0).items_center();
    if n > 0 {
        walk = walk
            .child(
                icons::button("Previous finding", icons::PREVIOUS, MUTED, |s, tx| {
                    s.next_finding(-1, tx)
                })
                .disabled(selected.is_none())
                .build(kit)
                .key("previous-finding"),
            )
            .child(
                outline_button(
                    if selected.is_some() {
                        "Next"
                    } else {
                        "Walk through"
                    },
                    INK,
                    |s, tx| s.next_finding(1, tx),
                )
                .build(kit)
                .key("next-finding"),
            );
    }
    let mut settle = row().gap(6.0).items_center();
    if let Some((index, finding)) = selected.filter(|(_, finding)| finding.replacement.is_some()) {
        let label = if finding.keep {
            "Include edit"
        } else {
            "Keep original"
        };
        settle = settle.child(
            outline_button(label, INK, move |s, _| s.keep_finding(index))
                .build(kit)
                .key("keep-finding"),
        );
    }
    if preview.patches().next().is_some() {
        let label = if trim { "Make the cuts" } else { "Apply edits" };
        settle = settle.child(
            // The one step that changes the draft, so it carries the accent.
            outline_button(label, ACCENT, State::apply_review)
                .build(kit)
                .key("apply-review"),
        );
    }
    let actions = row()
        .w_full()
        .items_center()
        .child(walk)
        .child(el().grow(1.0))
        .child(
            settle.child(
                outline_button("Done", INK, State::close_review)
                    .build(kit)
                    .key("close-review"),
            ),
        );

    col()
        .w_full()
        .px(14.0)
        .py(11.0)
        .gap(7.0)
        .key("lab-preview")
        .label("Lab preview")
        .child(
            row()
                .w_full()
                .items_center()
                .gap(12.0)
                .child(
                    text(preview.review.label())
                        .font(PREVIEW_TITLE)
                        .color(LIGHT),
                )
                .child(
                    text(summary)
                        .key("review-summary")
                        .font(PREVIEW_TEXT)
                        .color(ACCENT),
                ),
        )
        .child(
            text(detail.as_deref().unwrap_or(hint))
                .font(PREVIEW_TEXT)
                .color(SOFT)
                .w_full()
                .wrap_anywhere(),
        )
        .children(comparison.map(|value| {
            text(value)
                .key("review-comparison")
                .font(PREVIEW_TEXT)
                .color(LIGHT)
                .w_full()
                .wrap_anywhere()
        }))
        .child(actions)
}
