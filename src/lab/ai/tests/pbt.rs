use ephyra::gens;
use ephyra::prelude::*;

use crate::document::{Draft, Replacement};
use crate::lab::TrimLevel;

use super::*;

fn char_boundary_at(text: &str, index: usize) -> usize {
    let boundaries: Vec<usize> = text
        .char_indices()
        .map(|(i, _)| i)
        .chain(std::iter::once(text.len()))
        .collect();
    boundaries[index % boundaries.len()]
}

fn source_char() -> impl Gen<Value = char> {
    gens::pick_from(vec![
        'a', 'b', 'c', 'e', 'i', 'o', 's', 't', ' ', '\t', '\n', '\r', '.', ',', 'é', '—', '🙂',
    ])
}

#[allow(clippy::ptr_arg)]
fn source_metrics(text: &String, _size: usize) -> Vec<(&'static str, f64)> {
    vec![
        ("bytes", text.len() as f64),
        ("words", word_count(text) as f64),
    ]
}

#[ephyra::generator(metrics = source_metrics)]
fn source_text_gen() -> impl Gen<Value = String> {
    gens::frequency(vec![
        (
            3,
            gens::pick_from(vec![
                String::new(),
                "   ".to_owned(),
                "word word\tword\nsecond line  with  spaces".to_owned(),
                "Café\n\nA goods dxraft leaves room. Other goods remain.".to_owned(),
                "A quiet draft really makes some room. A quiet draft can test unambiguous wording easily.".to_owned(),
            ])
            .boxed(),
        ),
        (5, gens::string_len(source_char(), 0..=80).boxed()),
        (2, gens::string_len(gens::char(), 0..=40).boxed()),
    ])
}

#[derive(Clone, Copy, Debug, ephyra::Arbitrary)]
enum GenReview {
    Punctuation,
    Weak,
    Long,
    Convoluted,
    Tone,
    Filler,
    TrimSlight,
    TrimModerate,
    TrimSubstantial,
    TrimHalf,
}

impl From<GenReview> for Review {
    fn from(review: GenReview) -> Self {
        match review {
            GenReview::Punctuation => Self::Punctuation,
            GenReview::Weak => Self::Weak,
            GenReview::Long => Self::Long,
            GenReview::Convoluted => Self::Convoluted,
            GenReview::Tone => Self::Tone,
            GenReview::Filler => Self::Filler,
            GenReview::TrimSlight => Self::Trim(TrimLevel::Slight),
            GenReview::TrimModerate => Self::Trim(TrimLevel::Moderate),
            GenReview::TrimSubstantial => Self::Trim(TrimLevel::Substantial),
            GenReview::TrimHalf => Self::Trim(TrimLevel::Half),
        }
    }
}

#[derive(Clone, Debug, ephyra::Arbitrary)]
enum QuoteSpec {
    Slice {
        #[ephyra(gen = gens::int(0usize..=96))]
        a: usize,
        #[ephyra(gen = gens::int(0usize..=96))]
        b: usize,
    },
    Literal(#[ephyra(gen = gens::string_len(gens::char(), 0..=24))] String),
}

#[derive(Clone, Debug, ephyra::Arbitrary)]
enum ReplacementSpec {
    None,
    Empty,
    SameAsQuote,
    Text(#[ephyra(gen = gens::string_len(gens::char(), 0..=32))] String),
    WithControl,
    WithLineSeparator,
    Oversized,
}

#[derive(Clone, Debug, ephyra::Arbitrary)]
struct ProposalSpec {
    quote: QuoteSpec,
    replacement: ReplacementSpec,
    #[ephyra(gen = gens::string_len(gens::char(), 0..=32))]
    reason: String,
}

#[derive(Clone, Debug, ephyra::Arbitrary)]
struct LabCase {
    review: GenReview,
    #[ephyra(gen = source_text_gen())]
    source: String,
    #[ephyra(gen = gens::int(0usize..=96))]
    range_a: usize,
    #[ephyra(gen = gens::int(0usize..=96))]
    range_b: usize,
    #[ephyra(gen = gens::vec(ephyra::any::<ProposalSpec>()).len(0..=16))]
    proposals: Vec<ProposalSpec>,
    #[ephyra(gen = gens::vec(gens::int(0usize..=96)).len(0..=6))]
    toggle_bytes: Vec<usize>,
}

#[ephyra::test(gen = ephyra::any::<LabCase>(), tests = 2_000)]
fn lab_preview_produces_sorted_non_overlapping_applicable_patches(case: LabCase) {
    let a = char_boundary_at(&case.source, case.range_a);
    let b = char_boundary_at(&case.source, case.range_b);
    let range = if a <= b { a..b } else { b..a };
    let passage = &case.source[range.clone()];

    let proposals: Vec<Proposal> = case
        .proposals
        .into_iter()
        .map(|spec| {
            let quote = match spec.quote {
                QuoteSpec::Slice { a, b } => {
                    let x = char_boundary_at(passage, a);
                    let y = char_boundary_at(passage, b);
                    let (lo, hi) = if x <= y { (x, y) } else { (y, x) };
                    passage[lo..hi].to_owned()
                }
                QuoteSpec::Literal(s) => s,
            };
            let replacement = match spec.replacement {
                ReplacementSpec::None => None,
                ReplacementSpec::Empty => Some(String::new()),
                ReplacementSpec::SameAsQuote => Some(quote.clone()),
                ReplacementSpec::Text(s) => Some(s),
                ReplacementSpec::WithControl => Some("bad\x07edit".to_owned()),
                ReplacementSpec::WithLineSeparator => Some("bad\u{2028}edit".to_owned()),
                ReplacementSpec::Oversized => Some("x".repeat(MAX_EDIT_BYTES + 1)),
            };
            Proposal {
                quote,
                replacement,
                reason: spec.reason,
            }
        })
        .collect();

    let review = Review::from(case.review);
    let mut preview = Preview::from_proposals(review, &case.source, range.clone(), proposals);

    assert!(preview.findings().len() <= MAX_FINDINGS);

    for finding in preview.findings() {
        assert!(
            !finding.range.is_empty(),
            "finding range must be non-empty: {:?}",
            finding.range
        );
        assert!(
            range.start <= finding.range.start && finding.range.end <= range.end,
            "finding range {:?} escaped passage range {:?}",
            finding.range,
            range
        );
        assert!(
            case.source.get(finding.range.clone()).is_some(),
            "finding range {:?} is not on UTF-8 char boundaries",
            finding.range
        );
        assert!(!finding.reason.is_empty());
        assert!(!finding.reason.chars().any(char::is_control));

        match review {
            Review::Weak | Review::Long | Review::Convoluted | Review::Tone => {
                assert!(finding.replacement.is_none());
            }
            Review::Punctuation | Review::Trim(_) => {
                assert!(finding.replacement.is_some());
            }
            Review::Filler => {}
        }
    }

    for pair in preview.findings().windows(2) {
        assert!(
            pair[0].range.end <= pair[1].range.start,
            "findings must be sorted and non-overlapping: {:?} vs {:?}",
            pair[0].range,
            pair[1].range
        );
    }

    let _ = preview.word_counts(&case.source);
    let _ = preview.step(1);
    let _ = preview.selected();
    let _ = preview.step(-1);
    let _ = preview.selected();
    for byte in case.toggle_bytes {
        preview.toggle_keep_at(byte);
    }
    let _ = preview.word_counts(&case.source);

    let replacements: Vec<_> = preview
        .patches()
        .map(|(span, text)| Replacement::new(span, text))
        .collect();
    if !replacements.is_empty() {
        let mut draft = Draft::new(&case.source);
        assert!(
            draft.apply_replacements(&replacements),
            "Preview::patches must always be accepted by Draft::apply_replacements"
        );
    }
}

#[ephyra::test(gen = (ephyra::any::<GenReview>(), gens::int(49usize..=72)), tests = 200)]
fn lab_preview_caps_findings_at_max_findings(review: GenReview, count: usize) {
    let words: Vec<String> = (0..count).map(|i| format!("token{i:03}")).collect();
    let source = words.join(" ");
    let proposals: Vec<Proposal> = words
        .iter()
        .enumerate()
        .map(|(i, w)| Proposal {
            quote: w.clone(),
            replacement: match Review::from(review) {
                Review::Trim(_) => None,
                Review::Punctuation | Review::Filler => Some(format!("fix{i:03}")),
                _ => None,
            },
            reason: "excess finding".into(),
        })
        .collect();
    let preview =
        Preview::from_proposals(Review::from(review), &source, 0..source.len(), proposals);
    assert!(preview.findings().len() <= MAX_FINDINGS);
}
