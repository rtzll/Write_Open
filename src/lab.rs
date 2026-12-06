use std::ops::Range;

use crate::document::word_count;

mod ai;
pub(crate) use ai::Proposal;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrimLevel {
    Slight,
    Moderate,
    Substantial,
    Half,
}

impl TrimLevel {
    pub const ALL: [Self; 4] = [Self::Slight, Self::Moderate, Self::Substantial, Self::Half];

    pub fn details(self) -> (&'static str, usize) {
        match self {
            Self::Slight => ("Slight trim", 10),
            Self::Moderate => ("Tighten more", 20),
            Self::Substantial => ("Even sharper", 30),
            Self::Half => ("Cut in half", 50),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Review {
    Punctuation,
    Weak,
    Long,
    Convoluted,
    Tone,
    Filler,
    Trim(TrimLevel),
}

impl Review {
    pub fn label(self) -> &'static str {
        match self {
            Self::Punctuation => "Punctuation and typos",
            Self::Weak => "Weak sentences",
            Self::Long => "Long sentences",
            Self::Convoluted => "Convoluted sentences",
            Self::Tone => "Words that may stand out",
            Self::Filler => "Hedges and filler",
            Self::Trim(level) => level.details().0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Finding {
    pub range: Range<usize>,
    pub replacement: Option<String>,
    pub reason: String,
    pub keep: bool,
}

#[derive(Debug)]
pub struct Preview {
    pub review: Review,
    findings: Vec<Finding>,
    selected: Option<usize>,
    range: Range<usize>,
}

impl Preview {
    pub fn findings(&self) -> &[Finding] {
        &self.findings
    }

    pub fn selected(&self) -> Option<(usize, &Finding)> {
        let index = self.selected?;
        Some((index, self.findings.get(index)?))
    }

    pub fn step(&mut self, delta: isize) -> bool {
        let count = self.findings.len();
        if count == 0 {
            return false;
        }
        let first = if delta < 0 { count - 1 } else { 0 };
        self.selected = Some(self.selected.map_or(first, |index| {
            (index as isize + delta).rem_euclid(count as isize) as usize
        }));
        true
    }

    pub fn toggle_keep(&mut self, index: usize) {
        if let Some(finding) = self
            .findings
            .get_mut(index)
            .filter(|f| f.replacement.is_some())
        {
            finding.keep = !finding.keep;
        }
    }

    pub fn toggle_keep_at(&mut self, byte: usize) {
        if let Some(index) = self
            .findings
            .iter()
            .position(|f| f.range.contains(&byte) && f.replacement.is_some())
        {
            self.toggle_keep(index);
        }
    }

    pub fn patches(&self) -> impl DoubleEndedIterator<Item = (Range<usize>, &str)> + '_ {
        self.findings
            .iter()
            .filter(|f| !f.keep)
            .filter_map(|f| Some((f.range.clone(), f.replacement.as_deref()?)))
    }

    pub fn word_counts(&self, source: &str) -> (usize, usize) {
        let passage = &source[self.range.clone()];
        let mut projected = passage.to_owned();
        for (range, value) in self.patches().rev() {
            let start = range.start - self.range.start;
            let end = range.end - self.range.start;
            projected.replace_range(start..end, value);
        }
        (word_count(passage), word_count(&projected))
    }
}
