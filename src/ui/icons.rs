use rune::{Color, El, Family, TextStyle, Tx, text};
use rune_kit::{Button, ButtonVariant, ControlSize};

use crate::app::State;

use super::button as action_button;

// Codicons from the Nerd Fonts 3.5.1 glyph map, with Material Design and Octicons glyphs.
pub(super) const NEW_FILE: &str = "\u{ea7f}";
pub(super) const OPEN_FOLDER: &str = "\u{eaf7}";
pub(super) const SAVE: &str = "\u{eb4b}";
pub(super) const SHARE: &str = "\u{ebac}";
pub(super) const KEYBOARD: &str = "\u{f097b}";
pub(super) const CLOSE: &str = "\u{ea76}";
pub(super) const PREVIOUS: &str = "\u{eab5}";
pub(super) const DIAGONAL_ARROW: &str = "\u{f46c}";

pub(super) fn glyph(icon: &'static str, size: f32, ink: Color) -> El {
    text(icon)
        .font(TextStyle::new(size, 400.0).family(Family::Named("OpenMono Nerd")))
        .color(ink)
        .a11y_hidden()
}

pub(super) fn robot(ink: Color) -> El {
    // Material Design Icons' robot outline, bundled in OpenMono Nerd.
    glyph("\u{f167a}", 15.0, ink)
}

pub(super) fn button(
    label: &str,
    icon: &'static str,
    ink: Color,
    action: impl Fn(&mut State, &mut Tx) + 'static,
) -> Button {
    action_button(label, action)
        .variant(ButtonVariant::GhostMuted)
        .control_size(ControlSize::Small)
        .label_with(move |_, _| glyph(icon, 19.0, ink))
        .help(label)
}
