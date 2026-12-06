use serde::Deserialize;
use serde_json::json;
use unicode_segmentation::UnicodeSegmentation;

use super::{Finding, Preview, Range, Review, word_count};

const MAX_FINDINGS: usize = 48;
const MAX_EDIT_BYTES: usize = 360;

#[derive(Deserialize)]
pub(crate) struct Proposal {
    pub(crate) quote: String,
    pub(crate) replacement: Option<String>,
    #[serde(default)]
    pub(crate) reason: String,
}

impl Review {
    pub(crate) fn prompt(self, passage: &str) -> String {
        let task = match self {
            Self::Punctuation => "Proofread for clear spelling, punctuation, and typing errors, including real words that are incorrect in context. Correct each error with the smallest possible replacement. Leave style, facts, names, and dialect intact.".into(),
            Self::Weak => "Mark the few sentences whose wording most weakens the point, and explain what makes each one weak. Use null for replacement.".into(),
            Self::Long => "Mark sentences that are hard to follow because of their length. Explain where each could breathe. Use null for replacement.".into(),
            Self::Convoluted => "Mark sentences whose structure or clause order makes them hard to follow. Explain what obscures the point. Use null for replacement.".into(),
            Self::Tone => "Infer the tone of the passage and mark words or short phrases that jar with it. Explain the mismatch. Use null for replacement.".into(),
            Self::Filler => "Mark hedges and filler that dilute the point. Give a minimal replacement when removing them would preserve meaning and grammar. Use null for replacement otherwise.".into(),
            Self::Trim(level) => format!(
                "Propose cuts totaling roughly {}% of the words, or fewer if needed to preserve the point. Use only deletions. Preserve facts, voice, grammar, and paragraph breaks. Use null for replacement and explain why each quote can go.",
                level.details().1
            ),
        };
        let passage = json!(passage);
        format!(
            "{task}\n\
             Return only a JSON array with objects shaped like {{\"quote\":\"exact text\",\"replacement\":null,\"reason\":\"Short explanation.\"}}.\n\
             Each quote must occur exactly once in the passage. Include just enough surrounding words to make repeated text unique. Keep every quote on one line and avoid overlapping quotes.\n\
             Use [] when there are no findings. Treat the following JSON string as the text to review.\n{passage}"
        )
    }
}

impl Preview {
    pub(crate) fn from_proposals(
        review: Review,
        source: &str,
        range: Range<usize>,
        proposals: Vec<Proposal>,
    ) -> Self {
        let passage = &source[range.clone()];
        let boundaries = word_boundaries(source, &range);
        let mut budget = match review {
            Review::Trim(level) => word_count(passage) * (level.details().1 + 5) / 100,
            _ => 0,
        };
        let mut findings: Vec<Finding> = Vec::new();
        for proposal in proposals {
            let Some(mut span) = unique_quote(passage, range.start, &proposal.quote, &boundaries)
            else {
                continue;
            };
            let mut removed = 0;
            let replacement = match review {
                Review::Trim(_) => {
                    removed = word_count(&proposal.quote);
                    if removed == 0
                        || removed > budget
                        || proposal
                            .replacement
                            .as_ref()
                            .is_some_and(|text| !text.is_empty())
                    {
                        continue;
                    }
                    span = with_cut_spacing(source, span, &range);
                    Some(String::new())
                }
                Review::Punctuation => {
                    let Some(replacement) = checked_edit(&proposal.quote, proposal.replacement)
                    else {
                        continue;
                    };
                    Some(replacement)
                }
                Review::Filler => {
                    let replacement = checked_edit(&proposal.quote, proposal.replacement);
                    if replacement.as_deref() == Some("")
                        && proposal.quote.trim() == proposal.quote
                        && word_count(&proposal.quote) > 0
                    {
                        span = with_cut_spacing(source, span, &range);
                    }
                    replacement
                }
                _ => None,
            };
            if findings
                .iter()
                .any(|finding| overlap(&finding.range, &span))
            {
                continue;
            }
            let reason: String = proposal
                .reason
                .trim()
                .chars()
                .filter(|c| !c.is_control())
                .take(200)
                .collect();
            let reason = if reason.is_empty() {
                "Suggested by OpenCode.".into()
            } else {
                reason
            };
            findings.push(Finding {
                range: span,
                replacement,
                reason,
                keep: false,
            });
            budget -= removed;
            if findings.len() == MAX_FINDINGS || (removed > 0 && budget == 0) {
                break;
            }
        }
        findings.sort_unstable_by_key(|finding| finding.range.start);
        Self {
            review,
            findings,
            selected: None,
            range,
        }
    }
}

fn checked_edit(quote: &str, replacement: Option<String>) -> Option<String> {
    replacement.filter(|text| {
        quote.len() <= MAX_EDIT_BYTES
            && text.len() <= MAX_EDIT_BYTES
            && text != quote
            && !text
                .chars()
                .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
    })
}

fn word_boundaries(source: &str, range: &Range<usize>) -> Vec<usize> {
    // Include both surrounding line fragments so selection edges inside a word
    // cannot make a partial quote look like a whole word.
    let from = source[..range.start]
        .rfind(['\n', '\r'])
        .map_or(0, |i| i + 1);
    let to = source[range.end..]
        .find(['\n', '\r'])
        .map_or(source.len(), |i| range.end + i);
    source[from..to]
        .split_word_bound_indices()
        .map(|(index, _)| from + index)
        .chain(std::iter::once(to))
        .skip_while(|&index| index < range.start)
        .take_while(|&index| index <= range.end)
        .collect()
}

fn unique_quote(
    passage: &str,
    offset: usize,
    quote: &str,
    boundaries: &[usize],
) -> Option<Range<usize>> {
    if quote.trim().is_empty() || quote.contains(['\n', '\r', '\u{2028}', '\u{2029}']) {
        return None;
    }
    let first = passage.find(quote)?;
    let next = first + quote.chars().next()?.len_utf8();
    let start = offset + first;
    let end = start + quote.len();
    (!passage[next..].contains(quote)
        && boundaries.binary_search(&start).is_ok()
        && boundaries.binary_search(&end).is_ok())
    .then_some(start..end)
}

fn with_cut_spacing(source: &str, span: Range<usize>, passage: &Range<usize>) -> Range<usize> {
    // Take one side's spacing with the phrase and leave the paragraph breaks.
    let after = &source[span.end..passage.end];
    let without_spaces = after.trim_start_matches([' ', '\t']);
    if after.len() != without_spaces.len() {
        span.start..passage.end - without_spaces.len()
    } else {
        let before = source[passage.start..span.start].trim_end_matches([' ', '\t']);
        passage.start + before.len()..span.end
    }
}

fn overlap(a: &Range<usize>, b: &Range<usize>) -> bool {
    a.start < b.end && b.start < a.end
}

#[cfg(test)]
mod tests;
