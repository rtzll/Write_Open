use rune::{Anim, Beat, Curve, Easing, El, Sequence, TextStyle, Transition, Vec2, col, row, text};

use super::palette::ACCENT;

mod burst;
pub(super) use burst::deletion_burst;

// Shared easing for tools that appear in response to a pointer action.
pub(super) const EASE_OUT: Easing = Easing::cubic(0.23, 1.0, 0.32, 1.0);
const DRAWER: Curve = Curve::tween(0.22, EASE_OUT);
const DRAWER_EXIT: Curve = Curve::tween(0.16, EASE_OUT);
const POPOVER: Curve = Curve::tween(0.20, EASE_OUT);
const POPOVER_EXIT: Curve = Curve::tween(0.14, EASE_OUT);

pub(super) fn controls(kit: &mut rune_kit::Kit) {
    // Press feedback is immediate. The ink recedes on release, without scaling the label.
    kit.motion.press = Some((Anim::INSTANT, Curve::tween(0.12, EASE_OUT).into()));
}

/// A shallow reveal from the rail's edge. The document snaps to its new layout before the
/// rail appears, so the editor never slides away from the caret.
pub(super) fn rail(el: El, key: &str, from_x: f32, reduce_motion: bool) -> El {
    let transition = if reduce_motion {
        Transition::opacity()
    } else {
        Transition::offset(from_x, 0.0).combined(Transition::opacity())
    };
    presence(el, key, transition, DRAWER, DRAWER_EXIT)
}

pub(super) fn popover(body: El, reduce_motion: bool) -> El {
    let transition = if reduce_motion {
        Transition::opacity()
    } else {
        Transition::scale_anchor(0.95, Vec2::new(0.5, 1.0)).combined(Transition::offset(0.0, 4.0))
    };
    presence(
        col().child(body.instant_changes().transition(Transition::none())),
        "lab-surface",
        transition,
        POPOVER,
        POPOVER_EXIT,
    )
}

pub(super) fn waiting_marks(style: TextStyle, reduce_motion: bool) -> El {
    const BOUNCE: &[Beat] = &[
        Beat::new(0.0).opacity(0.65),
        Beat::new(0.26)
            .translate(0.0, -2.0)
            .easing(Easing::EASE_OUT),
        Beat::new(0.54).opacity(0.65).easing(Easing::EASE_IN_OUT),
        Beat::new(0.86).opacity(0.65),
    ];
    row().h(style.line_px()).children((0..2).map(|index| {
        let mark = text("?")
            .key(format!("opencode-question-{index}"))
            .font(style)
            .color(ACCENT)
            .a11y_hidden();
        if reduce_motion {
            mark
        } else {
            mark.sequence(
                Sequence::new(BOUNCE)
                    .delay(f64::from(index) * 0.1)
                    .repeating(),
            )
        }
    }))
}

fn presence(el: El, key: &str, transition: Transition, enter: Curve, exit: Curve) -> El {
    el.key(key)
        .animated_changes()
        .frame_motion(Anim::INSTANT)
        .transition(transition)
        .transition_motion(enter, exit)
}
