use std::{
    collections::{HashSet, VecDeque},
    hash::{DefaultHasher, Hasher},
    ops::Range,
    sync::Arc,
};

use rune::{MarkRange, TextEdit};
use serde::{Deserialize, Serialize};
use unicode_segmentation::UnicodeSegmentation;

pub const GHOST_INK: &str = "#625e6b";
const LEGACY_GHOST_INK: &str = "#66645e";
const DOCUMENT_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scope {
    #[default]
    Word,
    Sentence,
    Paragraph,
}

impl Scope {
    pub const ALL: [Self; 3] = [Self::Word, Self::Sentence, Self::Paragraph];

    pub fn label(self) -> &'static str {
        match self {
            Self::Word => "Word",
            Self::Sentence => "Sentence",
            Self::Paragraph => "Paragraph",
        }
    }

    pub fn at(self, text: &str, caret: usize) -> Range<usize> {
        let caret = text.floor_char_boundary(caret);
        let contains = |start: usize, len: usize| start <= caret && caret <= start + len;
        let found = match self {
            Self::Word => text
                .unicode_word_indices()
                .find(|(start, s)| contains(*start, s.len())),
            Self::Sentence => text
                .split_sentence_bound_indices()
                .find(|(start, s)| contains(*start, s.trim_end().len())),
            Self::Paragraph => text
                .split_inclusive('\n')
                .scan(0, |offset, line| {
                    let start = *offset;
                    *offset += line.len();
                    Some((start, line))
                })
                .find(|(start, s)| contains(*start, s.trim_end().len())),
        };
        found.map_or(caret..caret, |(start, value)| {
            let from = start + value.len() - value.trim_start().len();
            let to = start + value.trim_end().len();
            from.min(to)..to
        })
    }

    pub fn infer(text: &str) -> Self {
        if text.unicode_words().take(2).count() <= 1 {
            Self::Word
        } else if text.contains('\n') || text.unicode_sentences().take(2).count() > 1 {
            Self::Paragraph
        } else {
            Self::Sentence
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "StoredChoice", into = "StoredChoice")]
pub struct Choice {
    pub text: String,
    source: ChoiceSource,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChoiceSource {
    Writer,
    Suggestion,
    Ai,
}

impl Choice {
    fn new(text: &str, source: ChoiceSource) -> Self {
        Self {
            text: text.into(),
            source,
        }
    }

    pub fn source(&self) -> ChoiceSource {
        self.source
    }
}

/// How a choice is saved: older drafts only knew `suggested`, so AI provenance is a second flag.
#[derive(Serialize, Deserialize)]
struct StoredChoice {
    text: String,
    #[serde(default)]
    suggested: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    ai_generated: bool,
}

impl From<StoredChoice> for Choice {
    fn from(stored: StoredChoice) -> Self {
        let source = if stored.ai_generated {
            ChoiceSource::Ai
        } else if stored.suggested {
            ChoiceSource::Suggestion
        } else {
            ChoiceSource::Writer
        };
        Self {
            text: stored.text,
            source,
        }
    }
}

impl From<Choice> for StoredChoice {
    fn from(choice: Choice) -> Self {
        Self {
            text: choice.text,
            suggested: choice.source != ChoiceSource::Writer,
            ai_generated: choice.source == ChoiceSource::Ai,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Alternatives {
    pub id: u64,
    pub range: Range<usize>,
    pub scope: Scope,
    pub choices: Vec<Choice>,
    pub selected: usize,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    original_removed: bool,
    /// Where the original sits once the writer has reordered the choices.
    #[serde(default, skip_serializing_if = "is_zero")]
    original_at: usize,
}

fn is_zero(index: &usize) -> bool {
    *index == 0
}

/// Where the choice at `index` lands when the one at `from` moves to `to`.
fn moved(index: usize, from: usize, to: usize) -> usize {
    if index == from {
        to
    } else if from < index && index <= to {
        index - 1
    } else if to <= index && index < from {
        index + 1
    } else {
        index
    }
}

impl Alternatives {
    fn new(id: u64, range: Range<usize>, scope: Scope, original: &str) -> Self {
        Self {
            id,
            range,
            scope,
            choices: vec![Choice::new(original, ChoiceSource::Writer)],
            selected: 0,
            original_removed: false,
            original_at: 0,
        }
    }

    fn matches_text(&self, text: &str) -> bool {
        self.choices
            .get(self.selected)
            .is_some_and(|choice| text.get(self.range.clone()) == Some(choice.text.as_str()))
    }

    #[cfg(test)]
    pub fn original(&self) -> Option<&Choice> {
        self.original_index().map(|index| &self.choices[index])
    }

    /// Where the original sits in the list, unless the writer removed it.
    pub fn original_index(&self) -> Option<usize> {
        (!self.original_removed && self.original_at < self.choices.len())
            .then_some(self.original_at)
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct FileDocument {
    version: u32,
    text: String,
    #[serde(default)]
    html: String,
    #[serde(default)]
    ghosts: Vec<Range<usize>>,
    #[serde(default)]
    overflow: String,
    #[serde(default)]
    alternatives: Vec<Alternatives>,
}

struct Revision {
    fingerprint: u64,
    alternatives: Vec<Alternatives>,
}

// Rune already stores the text changes. Use this only to find the end of a
// coalesced edit, then verify every selected passage against the restored text.
fn fingerprint(text: &str) -> u64 {
    let mut hash = DefaultHasher::new();
    hash.write(text.as_bytes());
    hash.finish()
}

// Rune owns the text history. Keep metadata on the matching side of the cursor:
// the same text can occur on either side with different choices (or none).
#[derive(Clone, Default)]
struct Revisions {
    undo: VecDeque<Arc<Revision>>,
    redo: VecDeque<Arc<Revision>>,
    rune_redo: usize,
}

pub(crate) struct ChoiceRemoval {
    alternatives: Vec<Alternatives>,
    editor: Option<Box<(TextEdit, Revisions)>>,
}

pub struct Replacement<'a> {
    range: Range<usize>,
    text: &'a str,
    keep_group: Option<u64>,
}

impl<'a> Replacement<'a> {
    pub fn new(range: Range<usize>, text: &'a str) -> Self {
        Self {
            range,
            text,
            keep_group: None,
        }
    }

    fn remap_offset(&self, byte: usize) -> usize {
        if byte <= self.range.start {
            byte
        } else if byte >= self.range.end {
            byte - self.range.len() + self.text.len()
        } else {
            self.range.start + self.text.floor_char_boundary(byte - self.range.start)
        }
    }
}

pub struct Draft {
    pub editor: TextEdit,
    pub overflow: TextEdit,
    alternatives: Vec<Alternatives>,
    last_text: String,
    revisions: Revisions,
    next_id: u64,
}

impl Draft {
    pub fn new(text: &str) -> Self {
        let mut editor = TextEdit::new(text).rich().allow_color(true);
        editor.set_caret(0);
        Self {
            editor,
            overflow: TextEdit::new(""),
            alternatives: Vec::new(),
            last_text: text.into(),
            revisions: Revisions::default(),
            next_id: 1,
        }
    }

    pub fn restore(file: FileDocument) -> Result<Self, &'static str> {
        if file.version != DOCUMENT_VERSION {
            return Err("This document was created by a different version of Write_Open.");
        }
        let mut draft = Self::new(&file.text);
        let rich = TextEdit::from_html_with_color(&file.html);
        if rich.text == file.text {
            draft.editor = rich;
        }
        // HTML serializes inline marks per paragraph, so replay ghost ranges to preserve
        // marks that span or sit on newline boundaries.
        for range in file.ghosts {
            if valid_range(&file.text, &range) {
                draft.editor.set_selection(range.start, range.end);
                draft.editor.set_color(Some(GHOST_INK));
            }
        }
        draft.editor.clear_history();
        draft.editor.set_caret(0);
        draft.overflow = TextEdit::new(file.overflow);
        let mut ids = HashSet::new();
        draft.alternatives = file
            .alternatives
            .into_iter()
            .filter_map(|mut a| {
                if !valid_range(&file.text, &a.range)
                    || file.text[a.range.clone()].trim().is_empty()
                    || !a.matches_text(&file.text)
                    || a.id == 0
                    || !ids.insert(a.id)
                {
                    return None;
                }
                let mut choices: Vec<Choice> = Vec::with_capacity(a.choices.len());
                let mut selected = None;
                let mut original_at = None;
                for (index, choice) in a.choices.into_iter().enumerate() {
                    if choice.text.trim().is_empty() {
                        continue;
                    }
                    let kept = if let Some(pos) = choices
                        .iter()
                        .position(|existing| existing.text == choice.text)
                    {
                        if index == a.selected {
                            choices[pos] = choice;
                        }
                        pos
                    } else {
                        let pos = choices.len();
                        choices.push(choice);
                        pos
                    };
                    if index == a.selected {
                        selected = Some(kept);
                    }
                    if !a.original_removed && index == a.original_at {
                        original_at = Some(kept);
                    }
                }
                a.choices = choices;
                a.selected = selected?;
                match original_at {
                    Some(index) => a.original_at = index,
                    None => {
                        a.original_at = 0;
                        a.original_removed = true;
                    }
                }
                Some(a)
            })
            .collect();
        draft.next_id = ids.into_iter().max().unwrap_or(0).wrapping_add(1).max(1);
        Ok(draft)
    }

    pub fn snapshot(&self) -> FileDocument {
        FileDocument {
            version: DOCUMENT_VERSION,
            text: self.editor.text.clone(),
            html: self.editor.to_html(),
            ghosts: self.ghost_marks().map(MarkRange::range).collect(),
            overflow: self.overflow.text.clone(),
            alternatives: self
                .alternatives
                .iter()
                .filter(|a| a.choices.len() > 1)
                .cloned()
                .collect(),
        }
    }

    pub fn selection(&self) -> Range<usize> {
        let (start, end) = self.editor.range();
        start..end
    }

    pub fn alternatives(&self) -> &[Alternatives] {
        &self.alternatives
    }

    pub fn find(&self, id: u64) -> Option<&Alternatives> {
        self.alternatives.iter().find(|a| a.id == id)
    }

    pub fn at(&self, byte: usize, scope: Option<Scope>) -> Option<u64> {
        self.groups_at(byte)
            .filter(|a| scope.is_none_or(|scope| scope == a.scope))
            .min_by_key(|a| a.range.len())
            .map(|a| a.id)
    }

    pub fn variant_at(&self, byte: usize) -> Option<u64> {
        self.groups_at(byte)
            .filter(|a| a.choices.len() > 1)
            .min_by_key(|a| a.range.len())
            .map(|a| a.id)
    }

    pub fn variant_ending_at(&self, byte: usize, preferred: Option<u64>) -> Option<u64> {
        self.groups_at(byte)
            .filter(|a| a.range.end == byte && a.choices.len() > 1)
            .min_by_key(|a| (Some(a.id) != preferred, a.range.len()))
            .map(|a| a.id)
    }

    fn groups_at(&self, byte: usize) -> impl Iterator<Item = &Alternatives> {
        self.alternatives
            .iter()
            .filter(move |a| a.range.start <= byte && byte <= a.range.end)
    }

    pub fn group(&mut self, range: Range<usize>, scope: Scope) -> Option<u64> {
        if !valid_range(&self.editor.text, &range)
            || self.editor.text[range.clone()].trim().is_empty()
        {
            return None;
        }
        self.alternatives
            .retain(|a| a.choices.len() > 1 || (a.range == range && a.scope == scope));
        if let Some(group) = self
            .alternatives
            .iter()
            .find(|a| a.range == range && a.scope == scope)
        {
            return Some(group.id);
        }
        while self.find(self.next_id).is_some() {
            self.next_id = self.next_id.wrapping_add(1).max(1);
        }
        let id = self.next_id;
        self.next_id = id.wrapping_add(1).max(1);
        let group = Alternatives::new(id, range.clone(), scope, &self.editor.text[range]);
        self.alternatives.push(group);
        Some(id)
    }

    pub fn add_choice(&mut self, id: u64, value: &str, source: ChoiceSource) -> Option<usize> {
        let value = value.trim();
        if value.is_empty() {
            return None;
        }
        let group = self.alternatives.iter_mut().find(|a| a.id == id)?;
        if let Some(index) = group.choices.iter().position(|v| v.text == value) {
            return Some(index);
        }
        group.choices.push(Choice::new(value, source));
        Some(group.choices.len() - 1)
    }

    pub fn choose(&mut self, id: u64, index: usize, keep_selection: bool) -> bool {
        let Some(group) = self.find(id) else {
            return false;
        };
        let Some(choice) = group.choices.get(index) else {
            return false;
        };
        if group.selected == index {
            return false;
        }
        let range = group.range.clone();
        let value = choice.text.clone();
        let article = (group.scope == Scope::Word)
            .then(|| article_edit(&self.editor.text, range.start, &value))
            .flatten();

        let mut edits = Vec::with_capacity(2);
        if let Some((article_range, article)) = &article {
            edits.push(Replacement::new(article_range.clone(), article));
        }
        edits.push(Replacement {
            keep_group: Some(id),
            ..Replacement::new(range, &value)
        });
        let selection = keep_selection.then(|| {
            edits.iter().rev().fold(
                (self.editor.anchor, self.editor.focus),
                |(anchor, focus), edit| (edit.remap_offset(anchor), edit.remap_offset(focus)),
            )
        });
        if !self.apply_replacements(&edits) {
            return false;
        }
        if let Some((anchor, focus)) = selection {
            self.editor.set_selection(anchor, focus);
        } else if let Some(group) = self.find(id) {
            self.editor.set_caret(group.range.end);
        }
        true
    }

    pub fn remove_choice(
        &mut self,
        id: u64,
        index: usize,
        fallback: usize,
    ) -> Option<ChoiceRemoval> {
        let group = self.find(id).filter(|a| {
            index < a.choices.len() && fallback < a.choices.len() && index != fallback
        })?;
        let removal = ChoiceRemoval {
            alternatives: self.alternatives.clone(),
            editor: (group.selected == index)
                .then(|| Box::new((self.editor.clone(), self.revisions.clone()))),
        };
        if removal.editor.is_some() && !self.choose(id, fallback, true) {
            return None;
        }
        if let Some(group) = self.alternatives.iter_mut().find(|a| a.id == id) {
            group.choices.remove(index);
            if !group.original_removed {
                if index == group.original_at {
                    group.original_removed = true;
                    group.original_at = 0;
                } else if group.original_at > index {
                    group.original_at -= 1;
                }
            }
            if group.selected > index {
                group.selected -= 1;
            }
        }
        Some(removal)
    }

    /// Move the choice at `from` to `to` in its list. The draft keeps the version it shows.
    pub fn move_choice(&mut self, id: u64, from: usize, to: usize) -> bool {
        let Some(group) = self.alternatives.iter_mut().find(|a| a.id == id) else {
            return false;
        };
        let count = group.choices.len();
        if from == to || from >= count || to >= count {
            return false;
        }
        let choice = group.choices.remove(from);
        group.choices.insert(to, choice);
        group.selected = moved(group.selected, from, to);
        if !group.original_removed {
            group.original_at = moved(group.original_at, from, to);
        }
        true
    }

    pub fn replay_choice_removal(&mut self, removal: &mut ChoiceRemoval) {
        if let Some(editor) = &mut removal.editor {
            // Swap Rune's history with its text so a new branch cannot replay a stale removal.
            std::mem::swap(&mut self.editor, &mut editor.0);
            std::mem::swap(&mut self.revisions, &mut editor.1);
            self.last_text.clone_from(&self.editor.text);
        }
        std::mem::swap(&mut self.alternatives, &mut removal.alternatives);
    }

    pub fn ghost_marks(&self) -> impl Iterator<Item = &MarkRange> {
        self.editor
            .marks()
            .iter()
            .filter(|m| matches!(m.mark.color_hex(), Some(GHOST_INK | LEGACY_GHOST_INK)))
    }

    pub fn ghost_at(&self, target: &Range<usize>) -> Option<Range<usize>> {
        self.ghost_marks()
            .find(|mark| {
                if target.is_empty() {
                    mark.start <= target.start && target.start < mark.end
                } else {
                    mark.start < target.end && target.start < mark.end
                }
            })
            .map(MarkRange::range)
    }

    /// The passage [`Self::toggle_ghost`] changes for `target`, and whether it ghosts it (or
    /// revives it).
    pub fn ghost_target(&self, target: Range<usize>) -> (Range<usize>, bool) {
        let ghost = self.ghost_at(&target);
        let ghosting = ghost.is_none();
        if target.is_empty() {
            (ghost.unwrap_or(target), ghosting)
        } else {
            (target, ghosting)
        }
    }

    pub fn toggle_ghost(&mut self, target: Range<usize>) -> bool {
        let (range, ghosting) = self.ghost_target(target);
        if !valid_range(&self.editor.text, &range) {
            return false;
        }
        self.editor.set_selection(range.start, range.end);
        self.editor
            .set_color(if ghosting { Some(GHOST_INK) } else { None });
        self.sync_input(false);
        self.editor.set_caret(range.end);
        true
    }

    pub fn replace(&mut self, range: Range<usize>, text: &str) -> bool {
        self.apply_replacements(&[Replacement::new(range, text)])
    }

    /// Apply ordered, non-overlapping edits as a single Rune undo step.
    pub fn apply_replacements(&mut self, edits: &[Replacement<'_>]) -> bool {
        if edits
            .windows(2)
            .any(|pair| pair[0].range.end > pair[1].range.start)
        {
            return false;
        }
        // Validate the entire batch before touching Rune. Replacing an unchanged
        // passage would discard its nested alternatives without an undo step.
        let mut changes = Vec::new();
        for edit in edits.iter().rev() {
            let Some(current) = self.editor.text.get(edit.range.clone()) else {
                return false;
            };
            if current != edit.text {
                changes.push(edit);
            }
        }
        if changes.is_empty() {
            return false;
        }

        self.editor.undo_group(|editor| {
            // Editing from the end keeps all earlier byte offsets valid.
            for edit in &changes {
                editor.set_selection(edit.range.start, edit.range.end);
                editor.insert(edit.text);
            }
        });
        self.track_history(false);
        for edit in changes {
            self.remap(edit.range.clone(), edit.text.len(), edit.keep_group);
        }
        self.last_text.clone_from(&self.editor.text);
        self.refresh_choices();
        true
    }

    pub fn sync_input(&mut self, undoing: bool) {
        let restored = self.track_history(undoing);
        if self.last_text == self.editor.text {
            return;
        }
        if let Some(alternatives) = restored {
            self.alternatives = alternatives;
        } else {
            let caret =
                (!undoing && self.editor.anchor == self.editor.focus).then_some(self.editor.focus);
            let (range, len) = changed_range(&self.last_text, &self.editor.text, caret);
            self.remap(range, len, None);
            self.refresh_choices();
        }
        self.last_text.clone_from(&self.editor.text);
    }

    fn track_history(&mut self, undoing: bool) -> Option<Vec<Alternatives>> {
        let history = &mut self.revisions;
        let redo = self.editor.history_len().1;
        let previous = std::mem::replace(&mut history.rune_redo, redo);
        let undo = redo > previous;
        let replay = undo || (undoing && redo < previous);
        if !replay && redo == 0 {
            history.redo.clear();
        }
        // A formatting-only step can move Rune's cursor without changing any ranges.
        if self.editor.text == self.last_text {
            return None;
        }
        if self.alternatives.is_empty() && history.undo.is_empty() && history.redo.is_empty() {
            return None;
        }
        let (from, to) = if undo {
            (&mut history.undo, &mut history.redo)
        } else {
            (&mut history.redo, &mut history.undo)
        };
        // One native undo can consume several coalesced keystrokes.
        let mut restored = None;
        if replay {
            let target = fingerprint(&self.editor.text);
            while let Some(step) = from.pop_back() {
                if step.fingerprint == target
                    && step
                        .alternatives
                        .iter()
                        .all(|a| a.matches_text(&self.editor.text))
                {
                    restored = Some(step.alternatives.clone());
                    break;
                }
            }
        }
        if to.len() == 32 {
            to.pop_front();
        }
        to.push_back(Arc::new(Revision {
            fingerprint: fingerprint(&self.last_text),
            alternatives: self.alternatives.clone(),
        }));
        restored
    }

    fn remap(&mut self, change: Range<usize>, new_len: usize, preserve: Option<u64>) {
        let delta = new_len as isize - change.len() as isize;
        self.alternatives.retain_mut(|a| {
            if Some(a.id) == preserve {
                a.range.end = a.range.start + new_len;
            } else if a.range.end <= change.start {
                return true;
            } else if a.range.start >= change.end {
                a.range.start = a.range.start.saturating_add_signed(delta);
                a.range.end = a.range.end.saturating_add_signed(delta);
            } else if a.range.start <= change.start
                && a.range.end >= change.end
                && (new_len > 0 || (a.range.start < change.start && a.range.end > change.end))
            {
                a.range.end = a.range.end.saturating_add_signed(delta);
            } else {
                return false;
            }
            !a.range.is_empty()
        });
    }

    fn refresh_choices(&mut self) {
        let text = &self.editor.text;
        self.alternatives.retain_mut(|a| {
            if !valid_range(text, &a.range) || text[a.range.clone()].trim().is_empty() {
                return false;
            }
            let current = &text[a.range.clone()];
            if let Some(index) = a.choices.iter().position(|v| v.text == current) {
                a.selected = index;
            } else {
                // The writer typed over this version, so it is now theirs.
                a.choices[a.selected] = Choice::new(current, ChoiceSource::Writer);
            }
            true
        });
    }
}

fn valid_range(text: &str, range: &Range<usize>) -> bool {
    range.start < range.end && text.get(range.clone()).is_some()
}

fn changed_range(before: &str, after: &str, caret: Option<usize>) -> (Range<usize>, usize) {
    // Pasting or deleting a repeated passage can give several equally short diffs.
    // Prefer the one ending at the caret if it explains the entire edit.
    if let Some(at) = caret
        && let Some(suffix) = after.get(at..)
        && let Some(head) = before.strip_suffix(suffix)
    {
        let start = at.min(head.len());
        if before.as_bytes()[..start] == after.as_bytes()[..start] {
            return (start..head.len(), at - start);
        }
    }
    let prefix = before
        .chars()
        .zip(after.chars())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum::<usize>();
    let suffix = before[prefix..]
        .chars()
        .rev()
        .zip(after[prefix..].chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum::<usize>();
    (prefix..before.len() - suffix, after.len() - prefix - suffix)
}

fn article_edit(text: &str, start: usize, replacement: &str) -> Option<(Range<usize>, String)> {
    let preceding = text[..start].trim_end_matches([' ', '\t']);
    if preceding.len() == start {
        return None;
    }
    let (at, article) = preceding.unicode_word_indices().next_back()?;
    if at + article.len() != preceding.len() || !matches!(article, "a" | "an" | "A" | "An") {
        return None;
    }
    let word = replacement
        .trim_start_matches(|c: char| !c.is_alphabetic())
        .to_lowercase();
    let vowel_sound = ["hour", "honest", "honor", "heir"]
        .iter()
        .any(|w| word.starts_with(w))
        || (word.starts_with(['a', 'e', 'i', 'o', 'u'])
            && !["uni", "use", "user", "euro", "one", "ufo"]
                .iter()
                .any(|w| word.starts_with(w)));
    let next = match (article.starts_with('A'), vowel_sound) {
        (true, true) => "An",
        (true, false) => "A",
        (false, true) => "an",
        (false, false) => "a",
    };
    (next != article).then(|| (at..preceding.len(), next.into()))
}

pub fn word_count(text: &str) -> usize {
    text.unicode_words().count()
}

#[cfg(test)]
mod tests;
