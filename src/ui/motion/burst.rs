use rune::{
    Beat, Color, Easing, El, Sequence, canvas, el,
    shape::{Path, Shape},
    text,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::{
    app::{BurstOrigin, ChoiceBurst},
    ui::{
        BODY,
        palette::{ACCENT, LIGHT},
    },
};

use super::EASE_OUT;

const EMBER: Color = Color {
    r: 0.905,
    g: 0.328,
    b: 0.127,
    a: 1.0,
};
const FLARE: &[Beat] = &[
    Beat::new(0.0).opacity(0.65),
    Beat::new(0.055).easing(EASE_OUT),
    Beat::new(0.26).opacity(0.0).scale(1.32).easing(EASE_OUT),
];
const FLASH: &[Beat] = &[
    Beat::new(0.0).opacity(0.0).scale(0.90),
    Beat::new(0.042).easing(EASE_OUT),
    Beat::new(0.135)
        .opacity(0.92)
        .translate(0.0, -3.0)
        .scale(1.09),
    Beat::new(0.27)
        .opacity(0.0)
        .translate(0.0, -11.0)
        .scale(1.28)
        .easing(EASE_OUT),
];
const HOT_CORE: Color = Color {
    r: 1.0,
    g: 0.94,
    b: 0.64,
    a: 1.0,
};
const FIRE_ORANGE: Color = Color {
    r: 1.0,
    g: 0.23,
    b: 0.019,
    a: 1.0,
};
const FIRE_RED: Color = Color {
    r: 0.72,
    g: 0.035,
    b: 0.004,
    a: 1.0,
};

const fn break_away(x: f32, y: f32, turn: f32) -> [Beat; 3] {
    [
        Beat::new(0.0),
        Beat::new(0.044)
            .translate(x * 0.6, y * 0.6)
            .rotate(turn * 0.6)
            .easing(EASE_OUT),
        Beat::new(0.15)
            .translate(x, y)
            .rotate(turn)
            .scale(0.72)
            .opacity(0.0)
            .easing(Easing::LINEAR),
    ]
}

const FRAGMENTS: &[[Beat; 3]] = &[
    break_away(-13.0, -14.0, -0.5),
    break_away(-4.0, 10.0, 0.6),
    break_away(9.0, -16.0, 0.45),
    break_away(13.0, 11.0, -0.7),
    break_away(-9.0, -12.0, -0.9),
    break_away(7.0, 15.0, 0.55),
];

const fn scatter(x: f32, y: f32, turn: f32) -> [Beat; 3] {
    [
        Beat::new(0.0),
        Beat::new(0.085)
            .translate(x * 0.72, y * 0.74)
            .rotate(turn * 0.7)
            .scale(0.85)
            .opacity(0.88)
            .easing(EASE_OUT),
        Beat::new(ChoiceBurst::DURATION)
            .translate(x, y + 8.0)
            .rotate(turn)
            .scale(0.4)
            .opacity(0.0)
            .easing(Easing::LINEAR),
    ]
}

const SPARKS: &[[Beat; 3]] = &[
    scatter(-20.0, -13.0, -1.3),
    scatter(19.0, -17.0, 0.9),
    scatter(-10.0, 12.0, -1.7),
    scatter(32.0, -7.0, 1.4),
    scatter(-5.0, -22.0, 0.6),
    scatter(-29.0, 6.0, -0.5),
    scatter(23.0, 11.0, 1.9),
    scatter(6.0, -14.0, -0.8),
    scatter(13.0, 17.0, 1.2),
    scatter(-15.0, -5.0, -1.6),
    scatter(28.0, -2.0, 0.2),
    scatter(-2.0, 16.0, -1.9),
];

pub(in crate::ui) fn deletion_burst(burst: &ChoiceBurst, clip: [f32; 4]) -> El {
    let [left, top, area_width, area_height] = clip;
    let [x, y, width, line_height] = burst.rect;
    let x = x - left;
    let mid_y = y - top + line_height * 0.56;
    let flare_rx = width * 0.60 + 12.0;
    let flare = el()
        .key("flare")
        .size(2.0 * flare_rx, 40.0)
        .pin(
            Some(x + width * 0.5 - flare_rx),
            Some(mid_y - 20.0),
            None,
            None,
        )
        .radial_gradient(
            [0.5, 0.5],
            [flare_rx, 20.0],
            [
                (0.0, FIRE_ORANGE.alpha(0.76)),
                (0.29, FIRE_RED.alpha(0.53)),
                (0.68, FIRE_RED.alpha(0.14)),
                (1.0, Color::TRANSPARENT),
            ],
        )
        .sequence(Sequence::new(FLARE));
    let fragments = match &burst.origin {
        BurstOrigin::Rail => Vec::new(),
        BurstOrigin::Draft { outgoing, .. } => {
            let ink_top = mid_y - BODY.line_px() * 0.5;
            broken_text(outgoing, x, ink_top, width)
        }
    };
    let inline = matches!(burst.origin, BurstOrigin::Draft { .. });
    let fire = [
        (0.07, 0.78, -2.0),
        (0.32, 1.0, 1.0),
        (0.58, 0.9, -1.0),
        (0.85, 0.84, 2.0),
    ]
    .into_iter()
    .enumerate()
    .map(|(index, (position, scale, lean))| {
        let size = if inline { scale } else { scale * 0.82 };
        flame(index, x + width * position, mid_y + lean, size, lean)
    });
    let colors = [HOT_CORE, FIRE_ORANGE, LIGHT, EMBER, ACCENT];
    let count = ((width / 4.0).ceil() as usize).clamp(if inline { 24 } else { 12 }, 36);
    let particles = (0..count).map(|i| {
        // Start along the ink, with deterministic offsets for consecutive rows and replays.
        let spread = ((i * 13 + 7) % 37) as f32 / 36.0;
        let lift = ((i * 7) % 9) as f32 - 4.0;
        let size = 1.15 + ((i * 3) % 7) as f32 * 0.23;
        el().key(format!("spark-{i}"))
            .pin(Some(x + width * spread), Some(mid_y + lift), None, None)
            .size(size * 1.35, size)
            .radius(size * 0.36)
            .fill(colors[i % colors.len()])
            .sequence(Sequence::new(&SPARKS[i % SPARKS.len()]))
    });
    el().key("choice-burst")
        .pin(Some(left), Some(top), None, None)
        .size(area_width, area_height)
        .clip_rounded(0.0)
        .a11y_hidden()
        .child(
            el().key(burst.serial.to_string())
                .size(area_width, area_height)
                .child(flare)
                .children(fragments)
                .children(fire)
                .children(particles),
        )
}

fn flame(index: usize, x: f32, y: f32, scale: f32, lean: f32) -> El {
    let width = 46.0 * scale;
    let height = 42.0 * scale;
    let outline = Path::new()
        .move_to([6.0, 25.0])
        .cubic_to([1.0, 21.0], [4.0, 12.0], [9.0, 10.0])
        .cubic_to([9.0, 14.0], [13.0, 13.0], [13.0, 9.0])
        .cubic_to([13.0, 5.0], [18.0 + lean, 5.0], [20.0 + lean, 0.5])
        .cubic_to([24.0 + lean, 6.0], [20.0, 11.0], [23.0, 13.0])
        .cubic_to([26.0, 14.0], [28.0, 10.0], [28.0, 7.0])
        .cubic_to([34.0, 13.0], [35.0, 22.0], [28.0, 25.0])
        .cubic_to([23.0, 29.0], [11.0, 30.0], [6.0, 25.0])
        .close();
    let core = Path::new()
        .move_to([11.0, 24.0])
        .cubic_to([9.0, 20.0], [14.0, 19.0], [16.0, 16.0])
        .cubic_to([17.0, 13.0], [18.0, 11.0], [19.0 + lean, 8.0])
        .cubic_to([22.0, 13.0], [21.0, 17.0], [25.0, 19.0])
        .cubic_to([29.0, 23.0], [24.0, 27.0], [18.0, 27.0])
        .cubic_to([15.0, 27.0], [12.0, 26.0], [11.0, 24.0])
        .close();
    el().key(format!("hot-spot-{index}"))
        .pin(Some(x - width * 0.5), Some(y - height * 0.65), None, None)
        .size(width, height)
        .radial_gradient(
            [0.5, 0.65],
            [width * 0.5, height * 0.43],
            [
                (0.0, HOT_CORE),
                (0.25, FIRE_ORANGE.alpha(0.92)),
                (0.58, FIRE_RED.alpha(0.34)),
                (1.0, Color::TRANSPARENT),
            ],
        )
        .child(
            canvas(
                Shape::new()
                    .fill_path(&outline, FIRE_ORANGE.alpha(0.87))
                    .fill_path(&core, HOT_CORE),
            )
            .size(34.0, 30.0)
            .scale(scale)
            .absolute(width * 0.5 - 17.0, height * 0.64 - 23.0),
        )
        .sequence(Sequence::new(FLASH).delay(index as f64 * 0.011))
}

fn broken_text(outgoing: &str, x: f32, top: f32, width: f32) -> Vec<El> {
    let line: String = outgoing
        .graphemes(true)
        .take_while(|glyph| !glyph.contains('\n'))
        .take(32)
        .collect();
    let (line_width, _) = rune::text::measure(&line, &[], BODY, None);
    let visible = line_width.min(width);
    let count = ((visible / 7.0).ceil() as usize).clamp(2, 12);
    let piece_width = visible / count as f32;
    (0..count)
        .map(|index| {
            let offset = index as f32 * piece_width;
            el().key(format!("ink-fragment-{index}"))
                .pin(Some(x + offset), Some(top), None, None)
                .size(piece_width, BODY.line_px())
                .clip_rounded(0.0)
                // Shape the complete excerpt in each slice so a fracture can cross a glyph
                // without changing its shaping or splitting a Unicode grapheme.
                .child(
                    text(line.clone())
                        .font(BODY)
                        .color(LIGHT)
                        .size(line_width.ceil() + 1.0, BODY.line_px())
                        .pin(Some(-offset), Some(0.0), None, None),
                )
                .sequence(Sequence::new(&FRAGMENTS[index % FRAGMENTS.len()]))
        })
        .collect()
}
