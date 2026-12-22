use std::sync::Once;

use rune::{Align, Color, Cx, El, HelpLook, Side, TextStyle, Tx, col, el, row, text};
use rune_kit::{Button, ButtonVariant, Divider, Kit};

use crate::app::{BurstOrigin, LAB_TRIGGER, SCROLLER, State};

mod ai_settings;
mod annotations;
mod chrome;
mod editor;
mod icons;
mod motion;
mod palette;
mod rails;
mod review;
#[cfg(test)]
mod tests;
mod writing_menu;

use chrome::{dialog_top, footer, help, modal, titlebar, unsaved};
use editor::page;
use palette::*;
use rails::{alternatives, overflow, overflow_drag_preview};

const BODY: TextStyle = prose_mono(15.0, 400.0, 26.0);
const RAIL_TEXT: TextStyle = prose_mono(12.5, 400.0, 20.0);
const LABEL: TextStyle = TextStyle::new(11.5, 500.0).lh(16.0).tracking(0.10);
const TOOL_LABEL: TextStyle = prose_mono(11.0, 600.0, 16.0).tracking(-0.15);
const TOOL_TITLE: TextStyle = prose_mono(15.0, 600.0, 22.0).tracking(-0.2);
const SHORTCUT: TextStyle = prose_mono(11.0, 400.0, 16.0);
const CAPTION: TextStyle = prose_mono(10.5, 450.0, 15.0);
/// Sentences in dialogs and notices, in the same mono as the rest of the workspace.
const NOTE: TextStyle = prose_mono(12.5, 400.0, 19.0);
const PAGE_WIDTH: f32 = 572.0;
pub const TITLEBAR_HEIGHT: f32 = 40.0;
const FOOTER_HEIGHT: f32 = 40.0;
const LAB_GAP: f32 = 15.0;
const ALTERNATIVES_PANEL: &str = "alternatives-panel";

const fn prose_mono(size: f32, weight: f32, line_height: f32) -> TextStyle {
    TextStyle::new(size, weight)
        .mono()
        .lh(line_height)
        .features("'calt' 0")
}

pub fn register_fonts() {
    static REGISTER: Once = Once::new();
    REGISTER.call_once(|| {
        let faces: &[&[u8]] = &[
            include_bytes!("../assets/fonts/openmono/OpenMono-Regular.ttf"),
            include_bytes!("../assets/fonts/openmono/OpenMono-SemiBold.ttf"),
            include_bytes!("../assets/fonts/openmono-nerd/OpenMonoNerd-Regular.ttf"),
        ];
        for &face in faces {
            rune::text::add_font(face);
        }
    });
}

#[derive(Clone, Copy)]
struct Layout {
    page_top: f32,
    rail_top: f32,
    rail_width: f32,
    margin: f32,
}

impl Layout {
    fn new((width, height): (f32, f32)) -> Self {
        let page_top = (height * 0.19 - 22.0).clamp(58.0, 126.0);
        Self {
            page_top,
            rail_top: page_top - 3.0,
            rail_width: (width * 0.21).clamp(196.0, 222.0),
            margin: (width * 0.025).clamp(22.0, 34.0),
        }
    }

    fn balanced(self, width: f32) -> bool {
        width >= 2.0 * (self.rail_width + 1.0 + self.margin) + PAGE_WIDTH
    }
}

pub fn view(s: &State, cx: &mut Cx<State>) -> El {
    let kit = theme(cx.system_increased_contrast());
    cx.help_look(
        HelpLook::system(true)
            .fill(Color::TRANSPARENT)
            .ring(0.0, Color::TRANSPARENT)
            .padding(0.0, 0.0)
            .font(SHORTCUT)
            .ink(kit.c.text_faint)
            .side(Side::Top)
            .gap(6.0)
            .delay(0.45)
            .skip_delay(0.25)
            .fade(0.12, 0.0, 1.0),
    );
    let insets = cx.chrome_insets();
    let size = cx.window_size();
    let (width, height) = size;
    let layout = Layout::new(size);
    let reduce_motion = cx.system_reduced_motion();
    let mut root = col()
        .w_full()
        .h_full()
        .fill(PAPER)
        .instant_changes()
        .child(workbench(s, cx, &kit, layout, reduce_motion))
        .child(titlebar(s, &kit, insets.leading.max(76.0)).pin(
            Some(0.0),
            Some(0.0),
            Some(0.0),
            None,
        ))
        .child(footer(s, &kit).pin(Some(0.0), None, Some(0.0), Some(0.0)));

    if s.lab_visible()
        && let Some(card) = review::card(s, &kit, height, reduce_motion)
    {
        let card_width = (width - 48.0).min(616.0);
        root = root.child(
            motion::popover(card, reduce_motion)
                .w(card_width)
                .anchored_fit(LAB_TRIGGER, Side::Top, Align::Center, LAB_GAP)
                .anchored_round()
                .on_escape(State::dismiss_lab_surface)
                .radius(8.0)
                .fill(PAPER.mix(CHROME, 0.6))
                .border(1.0, kit.c.border_base)
                .shadow(7.0, 20.0, Color::BLACK.alpha(0.33)),
        );
    }

    if let Some(preview) = overflow_drag_preview(s) {
        root = root.child(preview);
    }
    if !reduce_motion
        && !s.focus_mode()
        && let Some(burst) = &s.ui.choice_burst
    {
        let surface = match burst.origin {
            BurstOrigin::Rail if !s.alternatives_visible() => None,
            BurstOrigin::Rail => Some(ALTERNATIVES_PANEL),
            BurstOrigin::Draft { .. } => Some(SCROLLER),
        };
        if let Some(clip) = surface.and_then(|key| cx.layout(key)) {
            root = root.child(motion::deletion_burst(burst, clip));
        }
    }
    root = root.children(writing_menu::overlays(s, &kit));
    if s.help_open() {
        root = root.child(modal(help(&kit, height), None, true, State::close_help));
    }
    root = root.children(ai_settings::overlays(s, &kit, height));
    if s.needs_save_confirmation() {
        root = root.child(modal(
            unsaved(s, &kit),
            Some(dialog_top(height)),
            false,
            State::cancel_transition,
        ));
    }
    root.on_drop_files(State::open_files)
}

fn workbench(s: &State, cx: &mut Cx<State>, kit: &Kit, layout: Layout, reduce_motion: bool) -> El {
    let left = s.alternatives_visible();
    let right = s.overflow_visible();
    let balance = (left || right) && layout.balanced(cx.window_size().0);
    let mut workbench = row().w_full().grow(1.0).min_h(0.0);
    if left {
        let panel = row()
            .h_full()
            .child(alternatives(s, kit, layout, reduce_motion))
            .child(
                Divider::vertical()
                    .build(kit)
                    .instant_changes()
                    .key("alternatives-divider"),
            );
        workbench = workbench.child(motion::rail(
            panel,
            "alternatives-rail",
            -6.0,
            reduce_motion,
        ));
    } else if balance {
        workbench = workbench.child(rail_space(layout));
    }
    workbench = workbench.child(
        col()
            .grow(1.0)
            .h_full()
            .min_w(0.0)
            .pt(TITLEBAR_HEIGHT)
            .pb(FOOTER_HEIGHT)
            .child(page(s, cx, layout))
            .children(error_banner(s)),
    );
    if right {
        let panel = row()
            .h_full()
            .child(
                Divider::vertical()
                    .build(kit)
                    .instant_changes()
                    .key("overflow-divider"),
            )
            .child(overflow(s, kit, layout, cx));
        workbench = workbench.child(motion::rail(panel, "overflow-rail", 6.0, reduce_motion));
    } else if balance {
        workbench = workbench.child(rail_space(layout));
    }
    workbench
}

/// The error, wrapped in its own band under the page. The page's viewport gives up the room, so
/// the text stays where it was, and the rails beside it never move or hide under it.
fn error_banner(s: &State) -> Option<El> {
    let error = s.error.as_ref().filter(|_| !s.needs_save_confirmation())?;
    Some(
        row()
            .w_full()
            .px(18.0)
            .py(7.0)
            .fill(CHROME)
            .role("alert")
            .key("error-banner")
            .child(text(error).font(NOTE).color(ERROR).w_full().wrap_anywhere()),
    )
}

fn theme(increased_contrast: bool) -> Kit {
    let mut kit = Kit::neutral(true);
    kit.c.text_base = INK;
    kit.c.text_muted = SOFT;
    kit.c.text_faint = MUTED;
    kit.c.text_accent = ACCENT;
    kit.c.icon_muted = MUTED;
    kit.c.border_base = if increased_contrast {
        LINE.mix(MUTED, 0.55)
    } else {
        LINE
    };
    kit.c.border_focus = ACCENT;
    kit.c.bg_base = CHROME;
    kit.c.bg_button_neutral = ACCENT_BG;
    kit.c.bg_contrast = ACCENT;
    kit.c.layer_01 = PANEL;
    kit.c.hover = ACCENT_BG;
    kit.c.pressed = SELECTION;
    kit.ty.ui = LABEL;
    motion::controls(&mut kit);
    kit
}

fn rail_space(layout: Layout) -> El {
    let width = layout.rail_width + 1.0;
    el().w(width).min_w(width)
}

fn button(label: &str, action: impl Fn(&mut State, &mut Tx) + 'static) -> Button {
    Button::new(label)
        .variant(ButtonVariant::Ghost)
        .on_press(move |s: &mut State, tx: &mut Tx| {
            action(s, tx);
            if tx.press_point().is_none() {
                tx.instant();
            }
        })
}

fn quiet_button(
    label: &str,
    active: bool,
    ink: Color,
    action: impl Fn(&mut State, &mut Tx) + 'static,
) -> Button {
    let caption = label.to_owned();
    button(label, action)
        .variant(ButtonVariant::GhostMuted)
        .control_size(rune_kit::ControlSize::Small)
        .label_with(move |_, _| {
            text(caption)
                .font(LABEL)
                .color(if active { ACCENT } else { ink })
        })
}
