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
