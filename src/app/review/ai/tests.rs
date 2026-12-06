use rune::{Env, Key, KeyEvent};

use super::*;
use crate::{application, document::Draft};

const PASSAGE: &str = "A goods dxraft leaves room.";
const EXTRA: &str = "\n\nThe other paragraph really should stay as written.";

fn stage(state: &mut State, review: Review, range: Range<usize>) -> Cancellation {
    let cancel = Cancellation::default();
    let request = ReviewRequest {
        document: state.revision.document,
        passage: state.draft.editor.text[range.clone()].to_owned(),
        range,
        cancel: cancel.clone(),
    };
    state.ui.lab = Lab::Request(review, ReviewStatus::Waiting(request));
    cancel
}

#[test]
fn ai_proofreading_reviews_the_selection_and_uses_the_existing_apply_path() {
    let mut rt = application(State::demo).headless_runtime((770.0, 490.0), Env::new(true, 1.0));
    let source = format!("{PASSAGE}{EXTRA}");
    rt.update(|s, _| {
        s.draft = Draft::new(&source);
        stage(s, Review::Punctuation, 0..PASSAGE.len());
    });
    rt.frame(0.01);
    assert!(rt.find("lab-review-working").is_some());
    rt.update(|s, tx| {
        assert!(s.finish_lab_review(
            Ok(vec![
                Proposal {
                    quote: "goods".into(),
                    replacement: Some("good".into()),
                    reason: "Use the adjective.".into()
                },
                Proposal {
                    quote: "dxraft".into(),
                    replacement: Some("draft".into()),
                    reason: "Correct the spelling.".into()
                },
            ]),
            tx
        ));
    });
    rt.frame(0.01);
    assert!(rt.find("lab-preview").is_some());
    assert_eq!(rt.state.draft.editor.text, source);
    assert!(!rt.state.dirty());
    rt.update(|s, tx| s.apply_review(tx));
    assert_eq!(
        rt.state.draft.editor.text,
        format!("A good draft leaves room.{EXTRA}")
    );
    assert!(rt.state.dirty());
}

#[test]
fn lab_escape_cancels_the_open_request_and_discards_a_late_result() {
    let mut rt = application(State::demo).headless_runtime((770.0, 490.0), Env::new(true, 1.0));
    let mut cancel = Cancellation::default();
    rt.update(|s, _| cancel = stage(s, Review::Weak, 0..s.draft.editor.text.len()));
    rt.frame(0.0);
    rt.key(KeyEvent::from(Key::Escape));
    rt.frame(0.01);
    rt.update(|s, tx| assert!(!s.finish_lab_review(Ok(Vec::new()), tx)));
    assert_eq!(cancel.check(), Err(SuggestError::Cancelled));
    assert!(rt.find("lab-review-working").is_none());
    assert!(rt.state.ui.lab.preview().is_none());
    assert!(!rt.state.dirty());
}
