use std::ops::Range;

use rune::{
    Anim, Beat, Color, Cursor, Curve, Cx, Easing, El, Sequence, TextHighlight, Transition, Tx,
    canvas, el,
    shape::{LineCap, Path, Shape},
};
use unicode_segmentation::UnicodeSegmentation;

use crate::{
    app::{EDITOR, MarkPhase, SCROLLER, State, draft_choice_key},
    document::{Alternatives, Scope},
};

use super::{BODY, motion::EASE_OUT, palette::*};

const DOT: f32 = 2.3;
const DOT_GAP: f32 = 1.65;
const MAX_DOTS: usize = 9;
/// How long one line of a mark takes to draw itself in, left to right.
const DRAW: f32 = 0.46;
/// How far down the window the ripple of marks reaches before the last one starts.
const RIPPLE: f32 = 0.32;
/// Graphemes over which a ghost or revival blends from the old ink to the new.
const FEATHER: f32 = 6.0;
const SINK: &[Beat] = &[
    Beat::new(0.0),
    Beat::new(0.18)
        .translate(0.0, 1.6)
        .opacity(0.0)
        // Leaving starts at once, so the writer sees the marks go as Focus begins.
        .easing(EASE_OUT),
];

/// How an inline mark appears: at rest, drawing itself in after `delay` as Focus ends, or
/// sinking back into the text as Focus begins.
#[derive(Clone, Copy)]
enum Ink {
    Steady,
    Reveal(f32),
    Sink(f64),
}

impl Ink {
    fn key(self, id: u64, suffix: &str) -> String {
        let kind = if matches!(self, Self::Sink(_)) {
            "sink"
        } else {
            "ink"
        };
        format!("variant-{kind}-{id}{suffix}")
    }

    /// A live mark takes hover and opens Alternatives on its passage when clicked. A sinking
    /// mark is only a picture of the one that left: it takes neither.
    fn holder(self, mark: El, id: u64) -> El {
        match self {
            Self::Sink(delay) => mark.sequence(Sequence::new(SINK).delay(delay)),
            _ => mark
                .data(VariantMarker(id))
                .cursor(Cursor::Pointer)
                .on_background_press(move |s: &mut State, tx: &mut Tx| {
                    s.open_alternatives_at_mark(id, tx);
                })
                // The mark sits over its text, so it opens the same menu the draft would.
                .on_secondary_press_local(State::open_writing_menu),
        }
    }

    fn draw(self, stroke: El) -> El {
        match self {
            Self::Reveal(delay) => stroke
                .transition(Transition::draw())
                .transition_motion(Curve::tween(DRAW, Easing::DRAW_ON), Anim::INSTANT)
                .enter_delay(delay)
                .enter_in_instant()
                .animated_changes(),
            _ => stroke,
        }
    }

    fn pop(self, dot: El, index: usize) -> El {
        match self {
            Self::Reveal(delay) => dot
                .transition(Transition::scale(0.5).allow_small_scale())
                .transition_motion(Curve::tween(0.28, Easing::OVERSHOOT), Anim::INSTANT)
                .enter_delay(delay + DRAW * 0.7 + index as f32 * 0.035)
                .enter_in_instant()
                .animated_changes(),
            _ => dot,
        }
    }

    fn line(self, index: usize) -> Self {
        match self {
            Self::Reveal(delay) => Self::Reveal(delay + index as f32 * DRAW * 0.45),
            ink => ink,
        }
    }
}

pub(super) struct VariantMarker(pub u64);

#[derive(Default)]
pub(super) struct Marks {
    pub highlights: Vec<TextHighlight>,
    pub overlays: Vec<El>,
    pub has_context: bool,
    pub context: Option<Range<usize>>,
}

pub(super) fn build(
    s: &State,
    cx: &Cx<State>,
    heading_end: usize,
    hidden_choice: Option<u64>,
    motion: Option<MarkPhase>,
) -> Marks {
    let source = &s.draft.editor.text;
    let active =
        s.ui.group
            .filter(|_| s.alternatives_visible())
            .and_then(|id| s.draft.find(id));
    let mut marks = Marks {
        has_context: active.is_some(),
        ..Marks::default()
    };
    if let Some(group) = active {
        let context = context_range(source, &group.range);
        marks
            .highlights
            .push(text_mark(context.clone(), Color::TRANSPARENT).color(SOFT));
        marks.context = Some(context);
    }
    if heading_end > 0 && active.is_none() {
        marks
            .highlights
            .push(text_mark(0..heading_end, Color::TRANSPARENT).color(LIGHT));
    }

    // The probes stay in Focus, so the marks know where to draw the moment it ends.
    let sinking = s.focus_mode() && motion == Some(MarkPhase::Sink);
    let drawn = !s.focus_mode() || sinking;
    let ink = ink_timing(cx, s.focus_mode(), motion);
    {
        let field = cx.layout(EDITOR);
        for group in s
            .draft
            .alternatives()
            .iter()
            .filter(|a| a.choices.len() > 1)
        {
            let key = format!("variant-{}", group.id);
            let tail_key = format!("{key}-end");
            let hovered = s.ui.hover == Some(group.id);
            let selected = active.is_some_and(|a| a.id == group.id);
            let concealed = hidden_choice == Some(group.id);
            let mut range_highlight = text_mark(
                group.range.clone(),
                if hovered && !concealed {
                    ACCENT_BG
                } else {
                    Color::TRANSPARENT
                },
            )
            .key(&key);
            if hovered || selected {
                range_highlight = range_highlight.color(LIGHT);
            }
            marks.highlights.push(range_highlight);

            let Some(tail) = last_glyph(source, &group.range) else {
                continue;
            };
            marks
                .highlights
                .push(text_mark(tail, Color::TRANSPARENT).key(&tail_key));
            let (Some([left, top, _, _]), Some(bounds), Some(tail)) = (
                field,
                cx.layout_in(EDITOR, &key),
                cx.layout_in(EDITOR, &tail_key),
            ) else {
                continue;
            };

            let [x, y, _, h] = bounds;
            if !s.focus_mode() {
                marks.overlays.push(
                    el().key(draft_choice_key(group.id))
                        .size(bounds[2], BODY.line_px().min(h))
                        .absolute(x - left, y - top)
                        .a11y_hidden()
                        .hover_passes_below(),
                );
            }
            if concealed || !drawn {
                continue;
            }
            let wrapped = (tail[1] - y).abs() > 2.0;
            let emphatic = hovered || selected;
            let color = match group.scope {
                Scope::Word => WORD_MARK,
                Scope::Sentence => SENTENCE_MARK,
                Scope::Paragraph if wrapped => PARAGRAPH_MARK,
                Scope::Paragraph => SENTENCE_MARK,
            };
            let rule = color.mix(
                PAPER,
                if emphatic {
                    0.21
                } else if active.is_some() {
                    0.70
                } else {
                    0.51
                },
            );
            let indicator = color.mix(ACCENT, if emphatic { 0.65 } else { 0.20 });
            if group.scope == Scope::Paragraph && wrapped {
                marks.overlays.push(paragraph(
                    group,
                    x - left - 12.0,
                    y - top + 3.0,
                    h - 6.0,
                    rule,
                    indicator,
                    ink(y),
                ));
                continue;
            }

            let lines = if wrapped {
                wrapped_lines(
                    cx,
                    &mut marks.highlights,
                    source,
                    &group.range,
                    &key,
                    tail[3],
                )
            } else {
                vec![bounds]
            };
            for (index, [x, y, width, height]) in lines.iter().copied().enumerate() {
                marks.overlays.push(underline(
                    group,
                    [x - left, y - top + height - 4.5, width.max(3.0)],
                    index,
                    (index + 1 == lines.len()).then_some(indicator),
                    rule,
                    ink(bounds[1]).line(index),
                ));
            }
        }
    }

    // Keep ghosted text quiet even through the temporary paragraph and selection highlights.
    if active.is_some() {
        for ghost in s.draft.ghost_marks() {
            marks
                .highlights
                .push(text_mark(ghost.range(), Color::TRANSPARENT).color(GHOST));
        }
    }
    marks
}

/// When each mark starts to move: a ripple from the top of the window to the bottom, so the
/// marks arrive in reading order. `y` is where the mark's text sits in the editor's layout.
fn ink_timing(cx: &Cx<State>, focus: bool, motion: Option<MarkPhase>) -> impl Fn(f32) -> Ink {
    let field = motion.and_then(|_| Some((cx.layout(EDITOR)?, cx.window_layout(EDITOR)?)));
    let view = motion.and_then(|_| cx.window_layout(SCROLLER));
    move |y: f32| {
        let depth = match (field, view) {
            (Some(([_, top, _, _], [_, shown, _, _])), Some([_, view_top, _, height])) => {
                ((shown + y - top - view_top) / height.max(1.0)).clamp(0.0, 1.0)
            }
            _ => 0.0,
        };
        match motion {
            Some(MarkPhase::Reveal) if !focus => Ink::Reveal(0.05 + depth * RIPPLE),
            Some(MarkPhase::Sink) if focus => Ink::Sink(f64::from(depth) * 0.06),
            _ => Ink::Steady,
        }
    }
}

/// Ghosting and reviving spread through the passage in reading order, like ink drying: the
/// text the wipe has not reached yet keeps the colour it had before the toggle.
pub(super) fn ghost_wipe(
    source: &str,
    range: &Range<usize>,
    ghosting: bool,
    progress: f32,
    ink: impl Fn(usize) -> Color,
) -> Vec<TextHighlight> {
    let Some(passage) = source.get(range.clone()) else {
        return Vec::new();
    };
    let glyphs: Vec<_> = passage.grapheme_indices(true).collect();
    let head = progress * (glyphs.len() as f32 + FEATHER);
    let mut runs: Vec<(Range<usize>, Color)> = Vec::new();
    for (index, (offset, glyph)) in glyphs.into_iter().enumerate() {
        let reached = ((head - index as f32) / FEATHER).clamp(0.0, 1.0);
        if reached >= 1.0 {
            continue;
        }
        let at = range.start + offset;
        let (from, to) = if ghosting {
            (ink(at), GHOST)
        } else {
            (GHOST, ink(at))
        };
        let color = from.mix(to, reached);
        match runs.last_mut() {
            Some((run, last)) if *last == color && run.end == at => run.end = at + glyph.len(),
            _ => runs.push((at..at + glyph.len(), color)),
        }
    }
    runs.into_iter()
        .map(|(range, color)| text_mark(range, Color::TRANSPARENT).color(color))
        .collect()
}

/// Strike through passages a trim preview would cut, so they read differently from ghosted
/// text, which also stays faded but remains in the draft.
pub(super) fn strikes(
    cx: &Cx<State>,
    highlights: &mut Vec<TextHighlight>,
    source: &str,
    cuts: impl Iterator<Item = Range<usize>>,
) -> Vec<El> {
    let field = cx.layout(EDITOR);
    let mut overlays = Vec::new();
    for cut in cuts {
        let Some(value) = source.get(cut.clone()) else {
            continue;
        };
        let start = cut.start + value.len() - value.trim_start().len();
        let range = start..cut.start + value.trim_end().len();
        let Some(tail) = last_glyph(source, &range) else {
            continue;
        };
        let key = format!("cut-{}", range.start);
        let tail_key = format!("{key}-end");
        highlights.push(text_mark(range.clone(), Color::TRANSPARENT).key(&key));
        highlights.push(text_mark(tail, Color::TRANSPARENT).key(&tail_key));
        let (Some([left, top, _, _]), Some(bounds), Some(tail)) = (
            field,
            cx.layout_in(EDITOR, &key),
            cx.layout_in(EDITOR, &tail_key),
        ) else {
            continue;
        };
        let lines = if (tail[1] - bounds[1]).abs() > 2.0 {
            wrapped_lines(cx, highlights, source, &range, &key, tail[3])
        } else {
            vec![bounds]
        };
        for (index, [x, y, width, height]) in lines.into_iter().enumerate() {
            overlays.push(
                el().size(width, 1.0)
                    .absolute(x - left, y - top + height * 0.56)
                    .fill(FADED)
                    .key(format!("{key}-strike-{index}"))
                    .a11y_hidden()
                    .hover_passes_below(),
            );
        }
    }
    overlays
}

fn text_mark(range: Range<usize>, fill: Color) -> TextHighlight {
    TextHighlight::new(range, fill)
        .pad(0.0)
        .vpad(0.0)
        .radius(2.0)
}

// Rune measures the transparent probes in the actual editor, including reflow. Use word
// boundaries for ordinary text and fall back to graphemes only for tokens split across lines.
fn wrapped_lines(
    cx: &Cx<State>,
    highlights: &mut Vec<TextHighlight>,
    source: &str,
    range: &Range<usize>,
    key: &str,
    line_height: f32,
) -> Vec<[f32; 4]> {
    let mut lines = Vec::new();
    for (offset, token) in source[range.clone()].split_word_bound_indices() {
        if token.trim().is_empty() {
            continue;
        }
        let start = range.start + offset;
        let probe = format!("{key}-token-{offset}");
        let rect = cx.layout_in(EDITOR, &probe);
        highlights.push(text_mark(start..start + token.len(), Color::TRANSPARENT).key(probe));
        if let Some(rect) = rect {
            if rect[3] <= line_height + 2.0 {
                add_line_fragment(&mut lines, rect);
            } else {
                for (offset, glyph) in token.grapheme_indices(true) {
                    let at = start + offset;
                    let probe = format!("{key}-glyph-{at}");
                    if let Some(rect) = cx.layout_in(EDITOR, &probe) {
                        add_line_fragment(&mut lines, rect);
                    }
                    highlights.push(text_mark(at..at + glyph.len(), Color::TRANSPARENT).key(probe));
                }
            }
        }
    }
    lines
}

fn add_line_fragment(lines: &mut Vec<[f32; 4]>, [x, y, width, height]: [f32; 4]) {
    if let Some(line) = lines.last_mut().filter(|line| (line[1] - y).abs() < 1.0) {
        let right = (line[0] + line[2]).max(x + width);
        line[0] = line[0].min(x);
        line[2] = right - line[0];
    } else {
        lines.push([x, y, width, height]);
    }
}

fn context_range(source: &str, range: &Range<usize>) -> Range<usize> {
    let start = source[..range.start].rfind("\n\n").map_or(0, |at| at + 2);
    let end = source[range.end..]
        .find("\n\n")
        .map_or(source.len(), |at| range.end + at);
    start..end
}

fn last_glyph(source: &str, range: &Range<usize>) -> Option<Range<usize>> {
    let value = source.get(range.clone())?.trim_end();
    let (at, glyph) = value.grapheme_indices(true).next_back()?;
    Some(range.start + at..range.start + at + glyph.len())
}

fn dots(group: &Alternatives, color: Color, vertical: bool, ink: Ink) -> (El, f32) {
    let count = group.choices.len().min(MAX_DOTS);
    let start = group
        .selected
        .saturating_sub(count / 2)
        .min(group.choices.len() - count);
    let extent = count as f32 * (DOT + DOT_GAP) - DOT_GAP;
    let strip = if vertical { rune::col() } else { rune::row() };
    let mut strip = strip.gap(DOT_GAP).a11y_hidden();
    for index in start..start + count {
        let on = index == group.selected;
        strip = strip.child(
            ink.pop(
                el().size(DOT, DOT)
                    .radius(DOT / 2.0)
                    .fill(if on { color } else { Color::TRANSPARENT })
                    .border(0.5, if on { color } else { color.mix(PAPER, 0.53) }),
                index - start,
            ),
        );
    }
    (strip, extent)
}

fn underline(
    group: &Alternatives,
    [x, y, width]: [f32; 3],
    line: usize,
    indicator: Option<Color>,
    rule: Color,
    ink: Ink,
) -> El {
    let mut mark = ink
        .holder(el(), group.id)
        .size(width, 7.0)
        .absolute(x, y)
        .key(ink.key(group.id, &format!("-line-{line}")))
        .a11y_hidden()
        .hover_passes_below();
    let mut line_width = width;
    if let Some(color) = indicator {
        let (dots, dots_width) = dots(group, color, false, ink);
        let below = group.scope == Scope::Word || width < dots_width + 14.0;
        let [dots_x, dots_y] = if below {
            [(width - dots_width) * 0.5, 3.8]
        } else {
            line_width = width - dots_width - 4.0;
            [width - dots_width, 0.75]
        };
        mark = mark
            .key(ink.key(group.id, ""))
            .child(dots.absolute(dots_x, dots_y).hover_passes_below());
    }
    let amplitude = if group.scope == Scope::Word {
        0.76
    } else {
        1.36
    };
    mark.child(
        ink.draw(canvas(Shape::new().stroke_path(
            &wave(line_width, amplitude),
            0.73,
            LineCap::Round,
            rule,
        )))
        .size(line_width, 4.0)
        .absolute(0.0, 0.0)
        .a11y_hidden()
        .hover_passes_below(),
    )
}

fn wave(width: f32, amplitude: f32) -> Path {
    let half_waves = 2 * (width / 82.0).round().clamp(1.0, 6.0) as usize;
    let step = width / half_waves as f32;
    let baseline = 1.9;
    let mut path = Path::new().move_to([0.0, baseline]);
    for index in 0..half_waves {
        let x = index as f32 * step;
        let bend = if index % 2 == 0 {
            -amplitude
        } else {
            amplitude * 0.67
        };
        path = path.cubic_to(
            [x + step * 0.26, baseline + bend],
            [x + step * 0.73, baseline + bend],
            [x + step, baseline],
        );
    }
    path
}

fn paragraph(
    group: &Alternatives,
    x: f32,
    y: f32,
    height: f32,
    rule: Color,
    indicator: Color,
    ink: Ink,
) -> El {
    let (dots, extent) = dots(group, indicator, true, ink);
    let path = Path::new().move_to([6.0, 0.25]).cubic_to(
        [5.45, height * 0.31],
        [6.45, height * 0.69],
        [5.9, height - 0.25],
    );
    let stroke = ink.draw(canvas(Shape::new().stroke_path(
        &path,
        0.7,
        LineCap::Round,
        rule,
    )));
    ink.holder(stroke, group.id)
        .size(8.0, height)
        .absolute(x, y)
        .key(ink.key(group.id, ""))
        .a11y_hidden()
        .hover_passes_below()
        .child(
            dots.absolute(0.0, (height - extent).max(0.0) * 0.5)
                .hover_passes_below(),
        )
}
