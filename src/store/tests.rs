use super::*;

#[test]
fn first_launch_can_only_be_claimed_once() {
    let directory =
        std::env::temp_dir().join(format!("write-open-first-launch-{}", std::process::id()));
    assert!(claim_first_launch(&directory));
    assert!(!claim_first_launch(&directory));
    fs::remove_file(directory.join("launched")).unwrap();
    fs::remove_dir(directory).unwrap();
}

mod pbt;

// Exit the child without unwinding or running application shutdown hooks.
#[test]
fn interrupted_session_write() {
    const PHASE: &str = "WRITE_OPEN_TEST_INTERRUPTION";
    const STOPPED: i32 = 73;
    const SESSION: &str = "restart-test.json";
    let document = |text| Session {
        document: Draft::new(text).snapshot(),
        path: None,
        dirty: true,
    };
    if let Ok(phase) = std::env::var(PHASE) {
        let path = Path::new(SESSION);
        assert!(path.exists());
        let next = serde_json::to_vec(&document("after")).unwrap();
        match phase.as_str() {
            "partial" | "synced" => {
                write_atomic(path, |file| {
                    if phase == "partial" {
                        file.write_all(&next[..next.len() / 2])?;
                    } else {
                        file.write_all(&next)?;
                        file.sync_all()?;
                    }
                    std::process::exit(STOPPED);
                })
                .unwrap();
            }
            "renamed" => write(path, &next).unwrap(),
            "collision" => {
                let stale = format!(".write-open-{}-0.tmp", std::process::id());
                fs::write(&stale, b"interrupted").unwrap();
                write(path, &next).unwrap();
                assert_eq!(fs::read(&stale).unwrap(), b"interrupted");
            }
            _ => panic!("unexpected write phase"),
        }
        std::process::exit(STOPPED);
    }
    for (phase, expected) in [
        ("partial", "before"),
        ("synced", "before"),
        ("renamed", "after"),
        ("collision", "after"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(SESSION);
        json(&path, &document("before")).unwrap();
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .current_dir(dir.path())
            .args(["--exact", "store::tests::interrupted_session_write"])
            .env(PHASE, phase)
            .output()
            .unwrap();
        assert_eq!(
            child.status.code(),
            Some(STOPPED),
            "{phase}: {}",
            String::from_utf8_lossy(&child.stdout)
        );
        let session = load_session(&path).unwrap().unwrap();
        assert_eq!(
            Draft::restore(session.document).unwrap().editor.text,
            expected,
            "{phase}"
        );
        json(&path, &document("next save")).unwrap();
        assert_eq!(
            Draft::restore(load_session(&path).unwrap().unwrap().document)
                .unwrap()
                .editor
                .text,
            "next save"
        );
    }
}
