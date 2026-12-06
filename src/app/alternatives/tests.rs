use rune::{Env, Runtime};

use super::*;

fn bursting(origin: BurstOrigin) -> Runtime<State> {
    let mut rt =
        crate::application(State::demo).headless_runtime((1080.0, 760.0), Env::new(true, 1.0));
    rt.state.ui.choice_burst = Some(ChoiceBurst {
        serial: 0,
        rect: [0.0; 4],
        origin,
        start: Start::Pending,
    });
    rt
}

fn poll(rt: &mut Runtime<State>, clock: f64) -> bool {
    let mut changed = false;
    rt.update(|s, tx| changed = s.poll_choice_burst(clock, tx));
    changed
}

#[test]
fn an_inline_burst_reveals_the_replacement_once_then_ends() {
    let mut rt = bursting(BurstOrigin::Draft {
        group: 7,
        outgoing: "old".into(),
        revealed: false,
    });
    // The first poll starts the burst, however long ago the frame before it drew.
    assert!(!poll(&mut rt, 30.0));
    let end = 30.0 + ChoiceBurst::DURATION;
    let reveal = ChoiceBurst::reveal_at(end);
    let hidden = |rt: &Runtime<State>| rt.state.ui.choice_burst.as_ref().unwrap().hidden_choice();

    assert!(!poll(&mut rt, reveal - 0.01));
    assert_eq!(hidden(&rt), Some(7));
    assert!(poll(&mut rt, reveal), "the replacement shows");
    assert_eq!(hidden(&rt), None);
    assert!(
        !poll(&mut rt, reveal + 0.01),
        "nothing changes until the burst ends"
    );
    assert!(poll(&mut rt, end));
    assert!(rt.state.ui.choice_burst.is_none());
    assert!(!poll(&mut rt, end + 0.1));
}

#[test]
fn a_rail_burst_hides_nothing_and_only_ends() {
    let mut rt = bursting(BurstOrigin::Rail);
    assert!(!poll(&mut rt, 1.0));
    assert_eq!(
        rt.state.ui.choice_burst.as_ref().unwrap().hidden_choice(),
        None
    );
    assert!(!poll(
        &mut rt,
        ChoiceBurst::reveal_at(1.0 + ChoiceBurst::DURATION)
    ));
    assert!(poll(&mut rt, 1.0 + ChoiceBurst::DURATION));
    assert!(rt.state.ui.choice_burst.is_none());
}
