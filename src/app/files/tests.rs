use rune::Env;

use super::*;

fn path(label: &str, extension: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "write-open-{}-{label}.{extension}",
        std::process::id()
    ))
}

#[test]
fn an_edit_during_an_autosave_writes_again_after_it() {
    let mut autosave = Autosave::Idle;
    assert!(!autosave.start(), "nothing is due");
    autosave.schedule(1.0);
    autosave.schedule(2.0);
    assert_eq!(
        autosave.due(),
        Some(2.0),
        "the latest edit sets the deadline"
    );
    assert!(autosave.start());
    assert!(!autosave.start(), "one write at a time");
    autosave.schedule(3.0);
    assert_eq!(autosave.due(), None, "the next write waits for this one");
    assert_eq!(autosave.finish(), Some(3.0));
    assert_eq!(autosave, Autosave::Due(3.0));
    autosave.cancel();
    assert_eq!(autosave, Autosave::Idle);
}

#[test]
fn recovery_waits_for_the_latest_deadline_on_runes_clock() {
    let path = path("recovery-clock", "json");
    let mut rt =
        crate::application(State::demo).headless_runtime((1080.0, 760.0), Env::new(true, 1.0));
    rt.update(|s, tx| {
        s.restore_session(path.clone()).unwrap();
        s.draft.overflow.insert("First ");
        s.changed(tx);
    });
    rt.frame(0.4);
    assert!(!path.exists());

    rt.update(|s, tx| {
        s.draft.overflow.insert("second");
        s.changed(tx);
    });
    rt.frame(0.5);
    assert!(!path.exists(), "the second edit postpones the write");
    rt.frame(0.2);

    let snapshot = store::load_session(&path).unwrap().unwrap();
    let draft = Draft::restore(snapshot.document).unwrap();
    assert!(draft.overflow.text.contains("First second"));
    assert!(snapshot.dirty);
    std::fs::remove_file(path).unwrap();
}

#[test]
fn a_background_save_keeps_newer_edits_dirty_and_shutdown_recovers_them() {
    let draft_path = path("background-save", "writeopen");
    let session_path = path("background-recovery", "json");
    let app = crate::application(State::demo);
    let handle = app.handle();
    let mut rt = app.headless_runtime((1080.0, 760.0), Env::new(true, 1.0));

    rt.update(|s, tx| {
        s.restore_session(session_path.clone()).unwrap();
        s.start_file_worker(handle);
        assert!(s.file_worker.is_some());
        s.draft.overflow.insert("Saved note");
        s.changed(tx);
        s.save_to(draft_path.clone(), tx);
        assert!(
            s.path().is_none(),
            "the save is still running off the UI thread"
        );
        s.draft.overflow.insert(" plus a newer edit");
        s.changed(tx);
        s.finish_writes(tx);
    });

    let (saved, _) = store::open(&draft_path).unwrap();
    let recovered = store::load_session(&session_path).unwrap().unwrap();
    assert!(saved.overflow.text.contains("Saved note"));
    assert!(!saved.overflow.text.contains("plus a newer edit"));
    assert!(recovered.dirty);
    assert_eq!(recovered.path.as_ref(), Some(&draft_path));
    assert!(
        Draft::restore(recovered.document)
            .unwrap()
            .overflow
            .text
            .contains("Saved note plus a newer edit")
    );
    assert!(rt.state.dirty());
    std::fs::remove_file(draft_path).unwrap();
    std::fs::remove_file(session_path).unwrap();
}

#[test]
fn closing_flushes_the_latest_edit_and_prompts_if_only_an_older_revision_was_recovered() {
    let session_path = path("close-recovery", "json");
    let mut rt =
        crate::application(State::demo).headless_runtime((1080.0, 760.0), Env::new(true, 1.0));

    rt.update(|s, tx| {
        s.restore_session(session_path.clone()).unwrap();
        s.draft.overflow.insert("First edit");
        s.changed(tx);
        assert_eq!(s.request_close(tx), CloseResponse::Close);
        assert!(!s.needs_save_confirmation());
    });
    let recovered = store::load_session(&session_path).unwrap().unwrap();
    assert!(
        Draft::restore(recovered.document)
            .unwrap()
            .overflow
            .text
            .contains("First edit")
    );

    std::fs::remove_file(&session_path).unwrap();
    std::fs::create_dir(&session_path).unwrap();
    rt.update(|s, tx| {
        s.draft.overflow.insert(" and a later edit");
        s.changed(tx);
        assert_eq!(s.request_close(tx), CloseResponse::Defer);
    });
    rt.frame(0.01);
    assert!(rt.find("save-changes").is_some());
    assert!(rt.find("discard").is_some());
    assert!(rt.find("cancel").is_some());
    rt.update(|s, tx| s.cancel_transition(tx));
    assert!(rt.state.dirty());
    assert!(!rt.state.needs_save_confirmation());
    assert!(rt.state.draft.overflow.text.contains("and a later edit"));

    std::fs::remove_dir(session_path).unwrap();
}

#[test]
fn quitting_with_broken_recovery_waits_for_a_successful_save() {
    let session_path = path("broken-session", "json");
    let failed_path = path("blocked-save", "writeopen");
    let saved_path = path("saved-before-quit", "writeopen");
    std::fs::write(&session_path, "invalid session").unwrap();
    std::fs::create_dir(&failed_path).unwrap();
    let mut rt =
        crate::application(State::demo).headless_runtime((1080.0, 760.0), Env::new(true, 1.0));
    rt.update(|s, tx| {
        assert!(s.restore_session(session_path.clone()).is_err());
        assert_eq!(s.request_quit(tx), QuitResponse::Quit);
        s.draft.overflow.insert("Recover me");
        s.changed(tx);
        assert_eq!(s.request_quit(tx), QuitResponse::Defer);
        s.save_before_leaving(tx);
    });
    rt.resolve_file_dialog(Some(failed_path.clone())).unwrap();
    rt.frame(0.01);
    assert!(rt.state.needs_exit_confirmation());
    assert!(rt.state.dirty());
    assert!(
        rt.state
            .error
            .as_deref()
            .unwrap()
            .starts_with("Couldn’t save the draft.")
    );

    rt.update(|s, tx| s.save_before_leaving(tx));
    rt.resolve_file_dialog(Some(saved_path.clone())).unwrap();
    rt.frame(0.01);
    assert!(!rt.state.needs_save_confirmation());
    assert!(!rt.state.dirty());
    let (saved, _) = store::open(&saved_path).unwrap();
    assert!(saved.overflow.text.contains("Recover me"));
    assert_eq!(
        std::fs::read_to_string(&session_path).unwrap(),
        "invalid session"
    );

    std::fs::remove_dir(failed_path).unwrap();
    std::fs::remove_file(saved_path).unwrap();
    std::fs::remove_file(session_path).unwrap();
}

#[test]
fn opening_reads_the_file_off_the_ui_thread_and_asks_first_if_the_writer_kept_typing() {
    let draft_path = path("background-open", "writeopen");
    store::save(&draft_path, &Draft::new("Opened from disk.").snapshot()).unwrap();
    let app = crate::application(State::demo);
    let handle = app.handle();
    let mut rt = app.headless_runtime((1080.0, 760.0), Env::new(true, 1.0));

    rt.update(|s, tx| {
        s.start_file_worker(handle);
        s.open_files(std::slice::from_ref(&draft_path), tx);
        assert_eq!(s.draft.editor.text, crate::app::SAMPLE, "still reading");
        s.drain_file_worker(tx);
        assert_eq!(s.draft.editor.text, "Opened from disk.");
        assert!(!s.dirty());

        s.open_files(std::slice::from_ref(&draft_path), tx);
        s.draft.editor.insert(" More.");
        s.input_changed(tx);
        s.drain_file_worker(tx);
        assert!(s.draft.editor.text.contains(" More."), "the edit survives");
        assert!(s.needs_save_confirmation());
    });
    std::fs::remove_file(draft_path).unwrap();
}

#[test]
fn each_origin_has_its_title_and_only_unsaved_text_is_dirty() {
    let text_path = path("origin-notes", "txt");
    let draft_path = path("origin-draft", "writeopen");
    std::fs::write(&text_path, "Plain notes.").unwrap();
    store::save(&draft_path, &Draft::new("A saved draft.").snapshot()).unwrap();
    let mut rt =
        crate::application(State::demo).headless_runtime((1080.0, 760.0), Env::new(true, 1.0));

    rt.update(|s, tx| {
        assert_eq!((s.title().as_str(), s.dirty()), ("Sample draft", false));
        assert!(s.is_sample());

        s.open_files(std::slice::from_ref(&text_path), tx);
        assert_eq!(s.origin, Origin::Untitled);
        assert_eq!(s.title(), "Untitled");
        assert!(s.dirty(), "plain text becomes a draft when it is saved");

        s.discard_changes(tx);
        s.open_files(std::slice::from_ref(&draft_path), tx);
        assert!(s.needs_save_confirmation(), "the imported text was unsaved");
        s.discard_changes(tx);
        assert_eq!(s.path(), Some(draft_path.as_path()));
        assert_eq!(s.title(), draft_path.file_stem().unwrap().to_string_lossy());
        assert!(!s.dirty());

        s.draft.editor.insert("Now ");
        s.input_changed(tx);
        assert!(s.dirty());

        s.new_draft(tx);
        s.discard_changes(tx);
        assert_eq!((s.origin.clone(), s.dirty()), (Origin::Untitled, false));
    });
    std::fs::remove_file(text_path).unwrap();
    std::fs::remove_file(draft_path).unwrap();
}

#[test]
fn a_restored_session_keeps_its_file_and_whether_it_was_saved() {
    for dirty in [false, true] {
        let session_path = path(&format!("origin-session-{dirty}"), "json");
        let draft_path = path("origin-session-draft", "writeopen");
        let session = Session {
            document: Draft::new("Recovered.").snapshot(),
            path: Some(draft_path.clone()),
            dirty,
        };
        store::json(&session_path, &session).unwrap();
        let mut state = State::demo();
        state.restore_session(session_path.clone()).unwrap();
        assert_eq!(state.origin, Origin::File(draft_path));
        assert_eq!(state.dirty(), dirty);
        std::fs::remove_file(session_path).unwrap();
    }
}

fn edited(s: &mut State, tx: &mut Tx) {
    s.draft.editor.insert("Edited. ");
    s.input_changed(tx);
    assert!(s.dirty());
}

#[test]
fn cancelling_the_save_dialog_before_leaving_asks_again() {
    let draft_path = path("flow-save-dialog", "writeopen");
    let mut rt =
        crate::application(State::demo).headless_runtime((1080.0, 760.0), Env::new(true, 1.0));
    rt.update(|s, tx| {
        edited(s, tx);
        s.new_draft(tx);
        assert_eq!(s.flow, FileFlow::Confirming(Transition::New));
        s.save_before_leaving(tx);
        assert_eq!(s.flow, FileFlow::Saving(Transition::New));
    });
    rt.frame(0.01);
    rt.resolve_file_dialog(None).unwrap();
    rt.frame(0.02);
    assert_eq!(rt.state.flow, FileFlow::Confirming(Transition::New));
    assert!(rt.state.draft.editor.text.starts_with("Edited. "));

    rt.update(|s, tx| s.save_before_leaving(tx));
    rt.frame(0.03);
    rt.resolve_file_dialog(Some(draft_path.clone())).unwrap();
    rt.frame(0.04);
    assert_eq!(rt.state.flow, FileFlow::Idle);
    assert!(rt.state.draft.editor.text.is_empty(), "saved, then left");
    let (saved, _) = store::open(&draft_path).unwrap();
    assert!(saved.editor.text.starts_with("Edited. "));
    std::fs::remove_file(draft_path).unwrap();
}

#[test]
fn a_failed_save_before_leaving_keeps_the_draft_and_asks_again() {
    let blocker = path("flow-not-a-folder", "txt");
    std::fs::write(&blocker, "").unwrap();
    let mut rt =
        crate::application(State::demo).headless_runtime((1080.0, 760.0), Env::new(true, 1.0));
    rt.update(|s, tx| {
        s.origin = Origin::File(blocker.join("draft.writeopen"));
        edited(s, tx);
        s.new_draft(tx);
        s.save_before_leaving(tx);
        assert_eq!(s.flow, FileFlow::Confirming(Transition::New));
        assert!(
            s.error
                .as_deref()
                .unwrap()
                .starts_with("Couldn’t save the draft.")
        );
        assert!(s.draft.editor.text.starts_with("Edited. "));
        assert!(s.dirty());
    });
    std::fs::remove_file(blocker).unwrap();
}

#[test]
fn staying_while_the_save_runs_finishes_it_as_an_ordinary_save() {
    let draft_path = path("flow-stay", "writeopen");
    let app = crate::application(State::demo);
    let handle = app.handle();
    let mut rt = app.headless_runtime((1080.0, 760.0), Env::new(true, 1.0));
    rt.update(|s, tx| {
        s.start_file_worker(handle);
        s.origin = Origin::File(draft_path.clone());
        edited(s, tx);
        s.new_draft(tx);
        s.save_before_leaving(tx);
        s.cancel_transition(tx);
        assert_eq!(s.flow, FileFlow::Idle);
        s.drain_file_worker(tx);
        assert!(!s.dirty());
        assert!(
            s.draft.editor.text.starts_with("Edited. "),
            "still on this draft"
        );
    });
    std::fs::remove_file(draft_path).unwrap();
}

#[test]
fn a_newer_step_drops_an_open_that_is_still_reading() {
    let draft_path = path("flow-superseded", "writeopen");
    store::save(&draft_path, &Draft::new("Opened late.").snapshot()).unwrap();
    let app = crate::application(State::demo);
    let handle = app.handle();
    let mut rt = app.headless_runtime((1080.0, 760.0), Env::new(true, 1.0));
    rt.update(|s, tx| {
        s.start_file_worker(handle);
        s.open_files(std::slice::from_ref(&draft_path), tx);
        assert!(matches!(s.flow, FileFlow::Opening { .. }));
        s.new_draft(tx);
        assert_eq!(s.flow, FileFlow::Idle);
        s.drain_file_worker(tx);
        assert!(s.draft.editor.text.is_empty(), "the new draft stays");
        assert!(s.error.is_none());
    });
    std::fs::remove_file(draft_path).unwrap();
}

#[test]
fn saving_during_a_reload_does_not_install_the_older_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("draft.writeopen");
    let mut s = State::new(Draft::new("Original"));
    let tx = &mut Tx::default();
    s.save_to(path.clone(), tx);
    s.start_file_worker(crate::application(State::demo).handle());
    edited(&mut s, tx);
    s.open_files(std::slice::from_ref(&path), tx);
    s.discard_changes(tx);
    // The read is queued ahead of the save, but neither result has reached the UI.
    s.save_current(tx);
    s.drain_file_worker(tx);
    assert!(!s.dirty());
    let saved = store::open(&path).unwrap().0;
    assert_eq!(saved.editor.text, "Edited. Original");
    assert_eq!(s.draft.editor.text, saved.editor.text);
}

#[test]
fn a_second_reload_after_a_save_waits_for_its_own_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("draft.writeopen");
    let mut s = State::new(Draft::new("Original"));
    let tx = &mut Tx::default();
    s.save_to(path.clone(), tx);
    s.start_file_worker(crate::application(State::demo).handle());
    edited(&mut s, tx);
    s.open_files(std::slice::from_ref(&path), tx);
    s.discard_changes(tx);
    s.save_current(tx);
    s.open_files(std::slice::from_ref(&path), tx);
    s.discard_changes(tx);
    s.drain_file_worker(tx);
    assert_eq!(s.draft.editor.text, "Edited. Original");
    assert_eq!(s.revision.document, 1);
    assert!(!s.dirty());
}

#[test]
fn closing_after_save_as_needs_recovery_with_the_new_path() {
    let dir = tempfile::tempdir().unwrap();
    let session = dir.path().join("session.json");
    let mut s = State::new(Draft::new("Original"));
    let tx = &mut Tx::default();
    s.restore_session(session.clone()).unwrap();
    s.start_file_worker(crate::application(State::demo).handle());
    s.save_to(dir.path().join("first.writeopen"), tx);
    edited(&mut s, tx);
    // The edit reaches recovery before the UI learns the draft's new path.
    s.poll_recovery(1.0, tx);
    s.drain_file_worker(tx);
    let old = store::load_session(&session).unwrap().unwrap();
    assert_eq!(old.path, None);
    assert!(s.path().is_some() && s.dirty());

    // If refreshing that metadata fails, closing would reopen the draft as untitled.
    s.recovery.as_mut().unwrap().path = dir.path().to_owned();
    assert_eq!(s.request_close(tx), CloseResponse::Defer);
    assert!(s.needs_exit_confirmation());
}

#[test]
fn restart_after_a_save_before_the_ui_acknowledgement_uses_the_new_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("draft.writeopen");
    let session = dir.path().join("session.json");
    let tx = &mut Tx::default();
    let mut s = State::new(Draft::new("Original"));
    s.restore_session(session.clone()).unwrap();
    s.save_to(path, tx);
    s.finish_writes(tx);
    s.start_file_worker(crate::application(State::demo).handle());
    edited(&mut s, tx);
    s.save_current(tx);
    s.file_worker.as_ref().unwrap().drain();
    drop(s); // No UI acknowledgement and no shutdown flush.
    let mut reopened = State::demo();
    reopened.restore_session(session).unwrap();
    assert_eq!(reopened.draft.editor.text, "Edited. Original");
    assert!(!reopened.dirty());
}

#[test]
fn broken_sessions_are_preserved_while_the_writer_continues() {
    for bytes in [
        br#"{"document":{"version":1,"text":"cut"#.as_slice(),
        br#"{"document":{"version":2,"text":"future"},"dirty":true}"#,
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("session.json");
        std::fs::write(&path, bytes).unwrap();
        let mut s = State::new(Draft::new("safe"));
        assert!(s.restore_session(path.clone()).is_err());
        let tx = &mut Tx::default();
        edited(&mut s, tx);
        assert_eq!(s.request_quit(tx), QuitResponse::Defer);
        assert_eq!(std::fs::read(path).unwrap(), bytes);
        assert_eq!(s.draft.editor.text, "Edited. safe");
    }
}

#[test]
fn unsaved_session_edits_take_priority_over_an_existing_draft() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("draft.writeopen");
    let session = dir.path().join("session.json");
    store::save(&path, &Draft::new("Saved").snapshot()).unwrap();
    store::json(
        &session,
        &Session {
            document: Draft::new("Still writing").snapshot(),
            path: Some(path.clone()),
            dirty: true,
        },
    )
    .unwrap();
    let mut s = State::demo();
    s.restore_session(session).unwrap();
    assert_eq!(s.draft.editor.text, "Still writing");
    assert!(s.dirty());
    assert_eq!(store::open(&path).unwrap().0.editor.text, "Saved");
}
