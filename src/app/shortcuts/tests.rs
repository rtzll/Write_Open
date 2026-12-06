use super::*;

#[test]
fn a_backspace_that_removed_an_alternative_is_spent_until_let_go() {
    let mut held = Backspace::HeldAfterRemoval;
    assert!(held.swallows(true, true), "its repeats are dropped");
    assert!(held.swallows(true, true));
    assert!(
        !held.swallows(false, true),
        "another key's repeat isn't Backspace"
    );
    assert_eq!(held, Backspace::HeldAfterRemoval);

    assert!(!held.swallows(true, false), "a fresh press deletes again");
    assert_eq!(held, Backspace::Free);
    assert!(!held.swallows(true, true), "and so do its repeats");

    let mut held = Backspace::HeldAfterRemoval;
    assert!(!held.swallows(false, false), "any other press frees it too");
    assert!(!held.swallows(true, true));
}
