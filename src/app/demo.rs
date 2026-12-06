use rune::TextEdit;

use crate::{
    document::{ChoiceSource, Draft, Scope},
    lab::{Preview, Proposal, Review, TrimLevel},
};

use super::{Focus, Lab, LabPage, Origin, State};

pub const SAMPLE: &str = "The room to think

A good draft leaves room for a different thought. The first word that comes to mind is usually useful. Sometimes a quieter word says the same thing with less effort.

I like to keep an outline beside the page. It lets me carry an unfinished idea for a while, so I can see what the draft becomes without it. A sentence can wait there until the rest of the piece catches up.

The hardest part is deciding when a thought has done enough. We often keep a paragraph because we remember how hard it was to write. A reader only sees what it asks of them.

On a good day, revision feels like clearing a table. The objects are all still there. There is just a little more space between them.";

mod worst;

type Scene = (&'static str, fn(&mut State));

pub(crate) const SCENES: &[Scene] = &[
    ("blank", |s| {
        s.draft = Draft::new("");
        s.origin = Origin::Untitled;
        s.draft.editor.focused = true;
    }),
    ("alternatives", |s| {
        s.ui.show_alternatives = true;
        s.ui.group = sample_word(s);
    }),
    ("focus", |s| s.focus = Focus::On { hint: false }),
    ("marks", |s| s.ui.hover = sample_word(s)),
    ("overflow", |s| s.ui.show_overflow = true),
    ("lab", |s| {
        s.ui.lab = Lab::Open {
            page: LabPage::Menu,
            behind: None,
        };
    }),
    ("trim", |s| {
        s.ui.lab = Lab::Preview(sample_trim_preview(TrimLevel::Moderate));
    }),
    // Worst-case data: the longest, shortest and least Latin values the app meets.
    ("worst", worst::alternatives),
    ("worst-lab", worst::lab),
    ("worst-settings", worst::settings),
    ("worst-unsaved", worst::unsaved),
    ("one", worst::one),
];

pub(crate) fn sample_trim_preview(level: TrimLevel) -> Preview {
    let proposals = [
        "The first word that comes to mind is usually useful.",
        "There is just a little more space between them.",
    ]
    .map(|quote| Proposal {
        quote: quote.into(),
        replacement: None,
        reason: "The neighboring sentence carries the point.".into(),
    });
    Preview::from_proposals(
        Review::Trim(level),
        SAMPLE,
        0..SAMPLE.len(),
        proposals.into(),
    )
}

fn sample_word(state: &State) -> Option<u64> {
    let at = SAMPLE
        .find("different")
        .expect("sample includes the marked word");
    state.draft.at(at, Some(Scope::Word))
}

impl State {
    pub fn demo() -> Self {
        let mut state = Self::new(Draft::new(SAMPLE));
        state.origin = Origin::Sample;
        let examples = [
            (
                "The room to think",
                Scope::Paragraph,
                &["Space between thoughts", "Leave room on the page"][..],
            ),
            (
                "different",
                Scope::Word,
                &["unexpected", "new", "less obvious"][..],
            ),
            ("outline", Scope::Word, &["sketch", "map"][..]),
            (
                "A sentence can wait there until the rest of the piece catches up.",
                Scope::Sentence,
                &["Leave the sentence there until you know where it fits."][..],
            ),
            (
                "The hardest part is deciding when a thought has done enough. We often keep a paragraph because we remember how hard it was to write. A reader only sees what it asks of them.",
                Scope::Paragraph,
                &[
                    "The hardest part is deciding when a thought has done enough. We remember what it took to write a paragraph. A reader only knows what the paragraph gives them.",
                ][..],
            ),
        ];
        for (original, scope, choices) in examples {
            let at = SAMPLE.find(original).expect("sample includes each example");
            let id = state
                .draft
                .group(at..at + original.len(), scope)
                .expect("sample example is a valid alternative range");
            for choice in choices {
                state.draft.add_choice(id, choice, ChoiceSource::Writer);
            }
        }
        state.draft.overflow = TextEdit::new(
            "What changes when the reader already knows the story?\n\nPossible closing image\nA clean table with one good object on it.",
        );
        state
    }
}
