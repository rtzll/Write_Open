use rune::{El, col};

use super::{FOOTER_HEIGHT, Layout, TITLEBAR_HEIGHT, palette::PANEL};

mod alternatives;
mod overflow;

pub(super) use alternatives::alternatives;
pub(super) use overflow::{overflow, overflow_drag_preview};

const PANEL_PADDING: f32 = 13.0;

fn rail(layout: Layout) -> El {
    col()
        .w(layout.rail_width)
        .min_w(layout.rail_width)
        .h_full()
        .fill(PANEL)
        .px(PANEL_PADDING)
        .pt(TITLEBAR_HEIGHT + layout.rail_top)
        .pb(FOOTER_HEIGHT + 12.0)
        .gap(9.0)
        .instant_changes()
}
