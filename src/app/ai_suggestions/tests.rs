use rune::{Env, Ime, Runtime};

use super::*;
use crate::{app::SAMPLE, application};

#[test]
fn two_committed_question_marks_request_ai_without_submitting_a_choice() {
    let mut rt = application(State::demo).headless_runtime((770.0, 490.0), Env::new(true, 1.0));
    rt.update(|s, tx| {
        // Exercise the real request path with a passage rejected before network is used.
        let passage = "á".repeat(opencode::PASSAGE_LIMIT);
        s.draft = crate::document::Draft::new(&passage);
        s.draft.editor.set_selection(0, passage.len());
        s.enable_opencode();
        s.open_alternatives(tx);
    });
    rt.frame(0.0);
    rt.ime(Ime::Commit("?".into()));
    rt.frame(0.01);
    assert_eq!(rt.state.ui.new_choice.text, "?");
    assert!(rt.state.opencode_notice().is_none());
    rt.ime(Ime::Commit("？".into()));
    rt.frame(0.01);
    assert!(rt.state.ui.new_choice.text.is_empty());
    assert!(matches!(
        rt.state.opencode_notice(),
        Some(AiNotice::Failure(SuggestError::PassageTooLong))
    ));
    let group = rt.state.draft.find(rt.state.ui.group.unwrap()).unwrap();
    assert_eq!(group.choices.len(), 1);
    assert!(!rt.state.dirty());

    rt.paste("What if??");
    rt.frame(0.01);
    assert_eq!(rt.state.ui.new_choice.text, "What if??");
}

#[test]
fn typing_the_trigger_during_a_request_keeps_that_request_running() {
    let (mut rt, cancel, _) = pending_suggestions();
    rt.paste("??");
    rt.frame(0.01);
    assert_eq!(cancel.check(), Ok(()));
    assert!(rt.state.opencode_pending());
    assert!(rt.state.ui.new_choice.text.is_empty());
}

fn pending_suggestions() -> (Runtime<State>, Cancellation, u64) {
    let mut rt = application(State::demo).headless_runtime((770.0, 490.0), Env::new(true, 1.0));
    let cancelled = Cancellation::default();
    let at = SAMPLE.find("different").unwrap();
    let id = rt.state.draft.at(at, Some(Scope::Word)).unwrap();
    rt.update(|s, tx| {
        s.enable_opencode();
        s.draft.editor.set_caret(at + 1);
        s.open_alternatives(tx);
        let target = Target::for_group(s, s.draft.find(id).unwrap()).unwrap();
        s.ai.status = Status::Waiting(target, cancelled.clone());
        tx.instant();
    });
    rt.frame(0.0);
    (rt, cancelled, id)
}

#[test]
fn the_waiting_indicator_dances_then_robot_choices_appear_in_place() {
    let (mut rt, _, id) = pending_suggestions();
    let question = "opencode-question-0";
    let still = rt.presented(question).unwrap();
    rt.frame(0.22);
    assert_ne!(rt.presented(question).unwrap(), still);
    let (rail, _) = rt.presented("alternatives-panel").unwrap();
    for key in ["commit-choice", "suggest"] {
        let (action, _) = rt.presented(key).unwrap();
        assert!(action[0] + action[2] <= rail[0] + rail[2], "{key} fits");
    }
    let selection = rt.state.draft.selection();
    rt.update(|s, tx| {
        s.finish_ai_suggestions(Ok(vec!["unexpected".into(), "unfamiliar".into()]), tx);
    });
    rt.frame(0.01);
    let choices = &rt.state.draft.find(id).unwrap().choices;
    assert_eq!(
        choices
            .iter()
            .filter(|c| c.source() == ChoiceSource::Ai)
            .count(),
        1
    );
    assert_eq!(choices.last().unwrap().text, "unfamiliar");
    assert_eq!(rt.state.draft.selection(), selection);
    assert_eq!(rt.state.draft.editor.text, SAMPLE);
    assert!(rt.state.dirty());
    assert!(rt.find("opencode-working").is_none());
    assert!(rt.find("ai-choice-marker").is_some());
}

#[test]
fn reduced_motion_keeps_the_questions_still_and_switching_scope_discards_the_reply() {
    let (mut rt, cancelled, id) = pending_suggestions();
    rt.set_system_reduced_motion(true);
    rt.frame(0.01);
    let question = "opencode-question-0";
    let still = rt.presented(question).unwrap();
    rt.frame(0.22);
    assert_eq!(rt.presented(question).unwrap(), still);
    rt.update(|s, tx| {
        s.set_scope(Scope::Sentence);
        assert!(!s.finish_ai_suggestions(Ok(vec!["unfamiliar".into()]), tx));
    });
    rt.frame(0.01);
    assert_eq!(cancelled.check(), Err(SuggestError::Cancelled));
    assert!(rt.find("opencode-working").is_none());
    assert!(
        rt.state
            .draft
            .find(id)
            .unwrap()
            .choices
            .iter()
            .all(|c| c.source() != ChoiceSource::Ai)
    );
    assert!(!rt.state.dirty());
}

static WARM_UPS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

fn count_warm_up() {
    WARM_UPS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}

fn wait_for_warm_ups(count: usize) {
    let start = std::time::Instant::now();
    while WARM_UPS.load(std::sync::atomic::Ordering::SeqCst) < count {
        assert!(
            start.elapsed() < std::time::Duration::from_secs(5),
            "warm-up {count} never ran"
        );
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert_eq!(WARM_UPS.load(std::sync::atomic::Ordering::SeqCst), count);
}

fn warming(rt: &Runtime<State>) -> bool {
    rt.state.ai.warm_up.requests.is_pending()
}

#[test]
fn opencode_warms_up_at_launch_and_as_the_lab_or_alternatives_opens() {
    let mut rt = application(State::demo).headless_runtime((1080.0, 760.0), Env::new(true, 1.0));
    rt.update(|s, tx| {
        s.ai.warm_up.ask = count_warm_up;
        s.toggle_lab(tx);
    });
    assert!(!warming(&rt), "nothing warms up while AI is off");

    rt.update(|s, tx| {
        s.toggle_lab(tx);
        s.enable_opencode();
    });
    wait_for_warm_ups(1);

    rt.update(|s, tx| s.toggle_lab(tx));
    wait_for_warm_ups(2);
    rt.update(|s, tx| s.toggle_lab(tx));
    assert!(!warming(&rt), "closing the Lab doesn't");

    rt.update(|s, tx| s.toggle_alternatives(tx));
    wait_for_warm_ups(3);
    rt.update(|s, tx| s.open_alternatives(tx));
    assert!(!warming(&rt), "Alternatives is already open");

    // Focus hides Alternatives; bringing it back opens it again.
    rt.update(|s, tx| s.toggle_focus(tx));
    rt.update(|s, tx| s.open_alternatives(tx));
    wait_for_warm_ups(4);
    assert!(!rt.state.focus_mode());

    rt.update(|s, tx| s.toggle_alternatives(tx));
    assert!(!warming(&rt), "closing Alternatives doesn't");
}

#[test]
fn suggest_cancels_while_opencode_is_working() {
    let (mut rt, cancelled, _) = pending_suggestions();
    let (x, y) = rt.find("suggest").unwrap();
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.01);
    assert!(cancelled.check().is_err());
    assert!(!rt.state.opencode_pending());
}

#[test]
fn suggest_without_opencode_says_how_to_set_it_up() {
    let mut rt = application(State::demo).headless_runtime((1080.0, 760.0), Env::new(true, 1.0));
    let at = SAMPLE.find("different").unwrap();
    rt.update(|s, tx| {
        s.draft.editor.set_caret(at + 1);
        s.open_alternatives(tx);
    });
    rt.frame(0.0);
    let id = rt.state.ui.group.unwrap();
    let before = rt.state.draft.find(id).unwrap().choices.len();
    let (x, y) = rt.find("suggest").unwrap();
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(0.01);
    let notice = rt
        .state
        .opencode_notice()
        .expect("Suggest says why nothing came");
    assert_eq!(notice.message(), SuggestError::Unavailable.message());
    assert_eq!(notice.settings_action(), Some("Set up AI"));
    assert_eq!(rt.state.draft.find(id).unwrap().choices.len(), before);
}
