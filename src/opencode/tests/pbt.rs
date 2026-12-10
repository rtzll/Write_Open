use ephyra::gens;

use crate::document::Scope;

use super::*;

#[derive(Clone, Copy, Debug, ephyra::Arbitrary)]
enum GenScope {
    Word,
    Sentence,
    Paragraph,
}

impl From<GenScope> for Scope {
    fn from(scope: GenScope) -> Self {
        match scope {
            GenScope::Word => Self::Word,
            GenScope::Sentence => Self::Sentence,
            GenScope::Paragraph => Self::Paragraph,
        }
    }
}

#[ephyra::test(
    gen = (
        gens::string_len(gens::char(), 0..=120),
        gens::int(0usize..=140),
        gens::int(0usize..=140),
    ),
    tests = 2_000
)]
fn rewrite_from_draft_handles_any_range_and_matches_itself(case: (String, usize, usize)) {
    let (text, start, end) = case;
    let range = start..end;
    match Rewrite::from_draft(&text, range.clone()) {
        None => {
            assert!(
                text.get(range).is_none(),
                "valid UTF-8 range should construct a Rewrite"
            );
        }
        Some(rewrite) => {
            assert_eq!(Some(rewrite.passage.as_str()), text.get(range.clone()));
            assert!(rewrite.matches(&text, range));
            assert!(rewrite.before.len() <= CONTEXT_LIMIT);
            assert!(rewrite.after.len() <= CONTEXT_LIMIT);
            assert!(!rewrite.before.contains('\n'));
            assert!(!rewrite.after.contains('\n'));
        }
    }
}

#[ephyra::test(
    gen = (
        ephyra::any::<GenScope>(),
        gens::string_len(gens::char(), 0..=40),
        gens::vec(gens::string_len(gens::char(), 0..=40)).len(0..=10),
        gens::bool(),
    ),
    tests = 2_000
)]
fn decode_choices_enforces_uniqueness_limits_and_control_filtering(
    case: (GenScope, String, Vec<String>, bool),
) {
    let (scope, passage, options, fenced) = case;
    let scope = Scope::from(scope);
    let json = serde_json::to_string(&options).unwrap();
    let answer = if fenced {
        format!("```json\n{json}\n```")
    } else {
        json
    };

    let choices = decode_choices(scope, &passage, &answer).expect("valid JSON array must decode");
    assert!(choices.len() <= 5);
    for (i, choice) in choices.iter().enumerate() {
        assert!(!choice.is_empty());
        assert_eq!(choice.trim(), choice);
        assert!(choice.len() <= 3000);
        assert_ne!(choice, passage.trim());
        assert!(
            !choice
                .chars()
                .any(|c| c.is_control() && !(c == '\n' && scope == Scope::Paragraph))
        );
        assert!(
            !choices[i + 1..].contains(choice),
            "decoded choices must be deduplicated"
        );
    }
}

#[ephyra::test(
    gen = (
        gens::int(1usize..=600),
        gens::int(1usize..=600),
        gens::pick_from(vec!["a", "é", "—", "🙂", "a\n", "🙂\n"]),
        gens::pick_from(vec!["b", "ü", "—", "🙂", "\nb", "\n🙂"]),
        gens::string_len(gens::char(), 1..=32),
    ),
    tests = 1_000
)]
fn rewrite_truncates_multibyte_context_safely_at_context_limit(
    before_reps: usize,
    after_reps: usize,
    before_unit: &'static str,
    after_unit: &'static str,
    passage: String,
) {
    let prefix = before_unit.repeat(before_reps);
    let suffix = after_unit.repeat(after_reps);
    let text = format!("{prefix}{passage}{suffix}");
    let range = prefix.len()..prefix.len() + passage.len();

    let rewrite = Rewrite::from_draft(&text, range.clone()).expect("valid range must succeed");
    assert_eq!(rewrite.passage, passage);
    assert!(rewrite.matches(&text, range));
    assert!(rewrite.before.len() <= CONTEXT_LIMIT);
    assert!(rewrite.after.len() <= CONTEXT_LIMIT);
    assert!(!rewrite.before.contains('\n'));
    assert!(!rewrite.after.contains('\n'));
}

#[ephyra::test(
    gen = (
        gens::pick_from(vec![200u16, 400, 401, 403, 404, 429, 500, 503]),
        gens::string_len(gens::char(), 0..=80),
        gens::bool(),
    ),
    tests = 1_000
)]
fn generated_text_decodes_ok_payloads_and_never_panics_on_errors(
    code: u16,
    payload: String,
    wrap_valid_json: bool,
) {
    let status = StatusCode::from_u16(code).unwrap();
    let body = if wrap_valid_json {
        serde_json::to_vec(&json!({ "data": { "text": payload } })).unwrap()
    } else {
        payload.as_bytes().to_vec()
    };

    let result = generated_text(status, &body);
    if status.is_success() && wrap_valid_json {
        assert_eq!(result, Ok(payload));
    } else if !status.is_success() {
        assert!(result.is_err());
    }
}
