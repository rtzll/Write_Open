use std::time::{Duration, Instant};

use rune::{Env, Runtime};

use super::*;

fn runtime() -> Runtime<State> {
    let mut rt =
        crate::application(State::demo).headless_runtime((1080.0, 760.0), Env::new(true, 1.0));
    rt.frame(0.0);
    rt
}

fn catalog() -> ModelCatalog {
    let models = || {
        serde_json::from_value::<Vec<_>>(serde_json::json!([
            { "providerID": "ollama", "id": "one", "name": "One",
              "enabled": true, "capabilities": { "output": ["text"] } },
            { "providerID": "ollama", "id": "two", "name": "Two",
              "enabled": true, "capabilities": { "output": ["text"] } }
        ]))
        .unwrap()
    };
    ModelCatalog {
        default: models().into_iter().next(),
        models: models(),
    }
}

/// AI Settings, open and connected. AI is off in tests, so nothing reaches OpenCode.
fn connected(test: ModelTest) -> Runtime<State> {
    let mut rt = runtime();
    rt.update(|s, tx| s.open_ai_settings(tx));
    rt.state.ai_panel_mut().unwrap().connection = Connection::Ready {
        catalog: catalog(),
        test,
    };
    rt
}

fn test(s: &State) -> &ModelTest {
    match &s.ai_panel().unwrap().connection {
        Connection::Ready { test, .. } => test,
        _ => panic!("AI Settings isn't connected"),
    }
}

fn receive(rt: &mut Runtime<State>) -> bool {
    let mut applied = false;
    rt.update(|s, tx| applied = s.receive_ai_settings(tx));
    applied
}

/// Land `reply` as if a request had just answered.
fn answer(s: &State, reply: Reply) {
    s.ai_settings.latest.request((), move |()| reply);
    let start = Instant::now();
    while s.ai_settings.latest.is_pending() {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "the answer never landed"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn closing_settings_stops_a_running_model_test() {
    let cancel = Cancellation::default();
    let mut rt = connected(ModelTest::Running(cancel.clone()));
    rt.state
        .ai_settings
        .latest
        .request((), |()| Reply::Test(Ok(())));
    rt.update(|s, _| s.close_ai_settings());
    assert!(rt.state.ai_panel().is_none());
    assert!(cancel.check().is_err(), "the test request is cancelled");
    assert!(
        rt.state.ai_settings.latest.take().is_none() && !rt.state.ai_settings.latest.is_pending(),
        "its answer never lands"
    );
}

#[test]
fn refreshing_stops_the_model_test_and_checks_the_connection_again() {
    let cancel = Cancellation::default();
    let mut rt = connected(ModelTest::Running(cancel.clone()));
    rt.update(|s, tx| s.refresh_ai_models(tx));
    assert!(cancel.check().is_err());
    assert!(matches!(
        rt.state.ai_panel().unwrap().connection,
        Connection::Failed(SuggestError::Unavailable)
    ));
}

#[test]
fn an_answer_applies_only_to_the_request_the_panel_waits_for() {
    let mut rt = runtime();
    rt.update(|s, tx| s.open_ai_settings(tx));
    rt.state.ai_panel_mut().unwrap().connection = Connection::Checking(Cancellation::default());

    answer(&rt.state, Reply::Test(Ok(())));
    assert!(!receive(&mut rt));
    assert!(matches!(
        rt.state.ai_panel().unwrap().connection,
        Connection::Checking(_)
    ));

    answer(&rt.state, Reply::Catalog(Ok(catalog())));
    assert!(receive(&mut rt));
    assert!(matches!(test(&rt.state), ModelTest::Idle));

    answer(&rt.state, Reply::Test(Ok(())));
    assert!(!receive(&mut rt), "no test is running");
    assert!(matches!(test(&rt.state), ModelTest::Idle));

    answer(&rt.state, Reply::Catalog(Err(SuggestError::Unavailable)));
    assert!(!receive(&mut rt), "the connection was already checked");

    if let Connection::Ready { test, .. } = &mut rt.state.ai_panel_mut().unwrap().connection {
        *test = ModelTest::Running(Cancellation::default());
    }
    answer(&rt.state, Reply::Test(Err(SuggestError::Unavailable)));
    assert!(receive(&mut rt));
    assert!(matches!(
        test(&rt.state),
        ModelTest::Finished(Err(SuggestError::Unavailable))
    ));
}

#[test]
fn a_model_choice_saves_one_at_a_time_and_reports_failures() {
    let cancel = Cancellation::default();
    let mut rt = connected(ModelTest::Running(cancel.clone()));
    rt.state.ai_settings.storage = Storage::Saving;
    assert!(
        !rt.state.can_test_ai_model(),
        "no test while a choice is saving"
    );
    rt.update(|s, tx| s.pick_ai_model("ollama/two", tx));
    assert!(
        rt.state.opencode_model().is_none(),
        "a second choice waits for the first"
    );
    assert!(cancel.check().is_ok());

    rt.update(|s, _| s.finish_ai_preferences(Err("disk full".into())));
    assert_eq!(
        rt.state.ai_settings.storage_error(),
        Some("Couldn’t save the model choice.")
    );

    // With nowhere to save, the choice applies at once.
    rt.update(|s, tx| s.pick_ai_model("ollama/two", tx));
    assert_eq!(rt.state.opencode_model().unwrap().key(), "ollama/two");
    assert_eq!(rt.state.ai_settings.storage, Storage::Ready);
    assert!(
        cancel.check().is_err() && matches!(test(&rt.state), ModelTest::Idle),
        "a new choice stops the test of the old one"
    );
    assert!(rt.state.can_test_ai_model());

    rt.update(|s, tx| s.pick_ai_model("ollama/missing", tx));
    assert_eq!(rt.state.opencode_model().unwrap().key(), "ollama/two");
}

#[test]
fn choosing_opencodes_current_model_keeps_that_model() {
    let mut rt = connected(ModelTest::Idle);
    rt.update(|s, tx| s.pick_ai_model(DEFAULT_MODEL, tx));
    assert_eq!(
        rt.state.opencode_model().unwrap().key(),
        "ollama/one",
        "the choice stays put when OpenCode's default moves on"
    );
}

#[test]
fn a_passing_test_of_the_default_keeps_the_model_it_passed_with() {
    let passed = |saved: Option<&str>, result: Result<(), SuggestError>| {
        let mut rt = connected(ModelTest::Running(Cancellation::default()));
        if let Some(key) = saved {
            rt.update(|s, tx| s.pick_ai_model(key, tx));
            if let Connection::Ready { test, .. } = &mut rt.state.ai_panel_mut().unwrap().connection
            {
                *test = ModelTest::Running(Cancellation::default());
            }
        }
        answer(&rt.state, Reply::Test(result));
        assert!(receive(&mut rt));
        rt.state.opencode_model().map(ModelRef::key)
    };

    assert_eq!(passed(None, Ok(())), Some("ollama/one".into()));
    assert_eq!(
        passed(Some("ollama/two"), Ok(())),
        Some("ollama/two".into()),
        "a model the writer chose stays"
    );
    assert_eq!(
        passed(None, Err(SuggestError::ModelUnavailable)),
        None,
        "a failed test keeps nothing"
    );
}
