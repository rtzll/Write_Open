use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use ephyra::gens;
use rune::MarkRange;

use super::*;

struct TempDir(PathBuf);

impl TempDir {
    fn new(prefix: &str) -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "write-open-pbt-{prefix}-{}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create isolated temp dir");
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[ephyra::test(
    gen = (
        gens::pick_from(vec![
            "draft".to_owned(),
            "notes.v1".to_owned(),
            "café-draft".to_owned(),
            "outline.txt".to_owned(),
            "saved.writeopen".to_owned(),
            "UPPER.WRITEOPEN".to_owned(),
        ]),
        gens::string_len(gens::pick_from(vec!['a', 'b', ' ', '\n', 'é', '🙂', '.']), 0..=48),
        gens::string_len(gens::pick_from(vec!['x', 'y', ' ', '\n', 'ü']), 0..=24),
        gens::bool(),
    ),
    tests = 150
)]
fn save_and_open_writeopen_round_trip_and_preserve_clean_directory(
    name: String,
    text: String,
    overflow: String,
    ghost_all: bool,
) {
    let dir = TempDir::new("save");
    let target = dir.path().join(&name);

    let mut draft = Draft::new(&text);
    draft.overflow.insert(&overflow);
    if ghost_all && !text.is_empty() {
        assert!(draft.toggle_ghost(0..text.len()));
    }
    let expected_ghosts: Vec<_> = draft.ghost_marks().map(MarkRange::range).collect();
    let doc = draft.snapshot();

    let saved = save(&target, &doc).expect("initial save must succeed");
    assert!(
        saved
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("writeopen")),
        "saved path must have .writeopen extension: {saved:?}"
    );

    let had_ext = target
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("writeopen"));
    if !had_ext {
        assert!(
            save(&target, &doc).is_err(),
            "unqualified save must refuse to clobber existing .writeopen file"
        );
    }

    // Re-saving directly to the qualified path must succeed atomically.
    let resaved = save(&saved, &doc).expect("qualified overwrite must succeed");
    assert_eq!(resaved, saved);

    // No temp files may be left behind.
    for entry in fs::read_dir(dir.path()).unwrap() {
        let file_name = entry.unwrap().file_name();
        let file_name = file_name.to_string_lossy();
        assert!(
            !file_name.starts_with(".write-open-"),
            "stale temp file left behind: {file_name}"
        );
    }

    let (reopened, opened_path) = open(&saved).expect("saved .writeopen must reopen");
    assert_eq!(opened_path, Some(saved));
    assert_eq!(reopened.editor.text, text);
    assert_eq!(reopened.overflow.text, overflow);
    let actual_ghosts: Vec<_> = reopened.ghost_marks().map(MarkRange::range).collect();
    assert_eq!(actual_ghosts, expected_ghosts);
}

#[ephyra::test(
    gen = (
        gens::pick_from(vec!["import.txt", "notes.md", "plain"]),
        gens::string_len(
            gens::pick_from(vec!['a', 'b', ' ', '\n', '\r', 'é', '🙂']),
            0..=64,
        ),
    ),
    tests = 150
)]
fn open_plain_text_normalizes_line_endings_and_leaves_path_unbound(
    filename: &'static str,
    raw: String,
) {
    let dir = TempDir::new("import");
    let path = dir.path().join(filename);
    write(&path, raw.as_bytes()).expect("write fixture file");

    let (draft, opened_path) = open(&path).expect("plain text file must open");
    assert!(opened_path.is_none());
    assert!(!draft.editor.text.contains('\r'));
    assert_eq!(
        draft.editor.text,
        raw.replace("\r\n", "\n").replace('\r', "\n")
    );
}

#[ephyra::test(
    gen = (
        gens::string_len(gens::pick_from(vec!['a', ' ', '\n', 'é', '🙂']), 0..=40),
        gens::bool(),
        gens::bool(),
    ),
    tests = 150
)]
fn session_json_round_trips_and_missing_session_returns_none(
    text: String,
    has_path: bool,
    dirty: bool,
) {
    let dir = TempDir::new("session");
    let session_file = dir.path().join("Session.json");
    assert!(load_session(&session_file).unwrap().is_none());

    let draft = Draft::new(&text);
    let expected_path = has_path.then(|| dir.path().join("draft.writeopen"));
    let session = Session {
        document: draft.snapshot(),
        path: expected_path.clone(),
        dirty,
    };
    json(&session_file, &session).expect("write session json");

    let loaded = load_session(&session_file)
        .expect("load session must succeed")
        .expect("written session must exist");
    assert_eq!(loaded.path, expected_path);
    assert_eq!(loaded.dirty, dirty);
    let restored = Draft::restore(loaded.document).expect("session document must restore");
    assert_eq!(restored.editor.text, text);
}
