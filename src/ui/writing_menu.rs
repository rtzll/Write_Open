use rune::El;
use rune_kit::{Kit, Menu, MenuItem, PopupRowMetrics};

use crate::app::{State, WritingAction};

use super::{RAIL_TEXT, palette::CHROME, prose_mono};

pub(super) fn overlays(state: &State, kit: &Kit) -> Vec<El> {
    let Some(point) = state.writing_menu() else {
        return Vec::new();
    };

    let mut kit = kit.clone();
    kit.ty.ui_compact = RAIL_TEXT;
    kit.ty.small_medium = prose_mono(11.5, 400.0, 15.0);
    kit.c.std_border = kit.c.border_base;
    kit.metrics.popup_row = Some(PopupRowMetrics {
        height: 30.0,
        radius: 5.0,
        selected_fill: None,
    });

    let mut menu = Menu::new("draft-context")
        .at(point.x, point.y)
        .open(true)
        .label("Writing actions")
        .min_width(336.0)
        .padding(4.0)
        .inner_border(1.0)
        .surface_fill(CHROME)
        .modal_secondary_repost(true)
        .modal_wheel_outside(true)
        .on_close_tx(State::close_writing_menu);

    for action in WritingAction::ALL {
        let label = if matches!(action, WritingAction::Ghost) && state.ghost_targeted() {
            "Revive it"
        } else {
            action.label()
        };
        menu = menu.item(
            MenuItem::new(label)
                .key(action.id())
                .shortcut(action.shortcut_label())
                .disabled(!action.enabled(state))
                .on_select_tx(move |s: &mut State, tx| s.run_writing_action(action, tx)),
        );
    }

    let mut layer = Vec::new();
    menu.build(&kit, &mut layer);
    layer
}
