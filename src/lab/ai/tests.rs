use super::*;
use crate::lab::TrimLevel;

fn proposal(quote: &str, replacement: Option<&str>) -> Proposal {
    Proposal {
        quote: quote.into(),
        replacement: replacement.map(String::from),
        reason: "A fixture finding.".into(),
    }
}

#[test]
fn proofreading_maps_contextual_and_spelling_errors_without_guessing_ranges() {
    let source = "Café\n\nA goods dxraft leaves room. Other goods remain.";
    let start = source.find("A goods").unwrap();
    let end = source.find(" Other").unwrap();
    let preview = Preview::from_proposals(
        Review::Punctuation,
        source,
        start..end,
        vec![
            proposal("goods", Some("good")),
            proposal("dxraft", Some("draft")),
            proposal("goods dxraft", Some("good draft")),
            proposal("Other goods", Some("Other goods are here")),
            proposal("leaves room", None),
        ],
    );
    assert_eq!(preview.findings().len(), 2);
    let mut projected = source.to_owned();
    for (span, value) in preview.patches().rev() {
        projected.replace_range(span, value);
    }
    assert_eq!(
        projected,
        "Café\n\nA good draft leaves room. Other goods remain."
    );
}

#[test]
fn a_mark_cannot_replace_text_and_trim_levels_enforce_different_budgets() {
    let source =
        "A quiet draft really makes some room. A quiet draft can test unambiguous wording easily.";
    let mark = Preview::from_proposals(
        Review::Tone,
        source,
        0..source.len(),
        vec![
            proposal("unambiguous", Some("clear")),
            proposal("quiet", None),
        ],
    );
    assert_eq!(mark.findings().len(), 1);
    assert!(mark.patches().next().is_none());
    let trim = |level| {
        Preview::from_proposals(
            Review::Trim(level),
            source,
            0..source.len(),
            vec![
                proposal("really makes some room", None),
                proposal("easily", None),
            ],
        )
    };
    assert_eq!(trim(TrimLevel::Slight).word_counts(source), (15, 14));
    assert_eq!(trim(TrimLevel::Half).word_counts(source), (15, 10));
}

#[test]
fn a_selection_cannot_trim_part_of_a_word() {
    let source = "A delightful draft can make room for a different idea.";
    let start = source.find("lightful").unwrap();
    let end = source.find("different").unwrap() + "diff".len();
    let preview = Preview::from_proposals(
        Review::Trim(TrimLevel::Half),
        source,
        start..end,
        vec![proposal("lightful", None), proposal("diff", None)],
    );
    assert!(preview.patches().next().is_none());
}

mod pbt;
