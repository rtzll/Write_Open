use rune::Env;

use super::*;
use crate::{app::SAMPLE, application, document::Scope};

#[test]
fn editing_cues_follow_successful_actions_and_respect_the_preference() {
    let mut runtime =
        application(State::demo).headless_runtime((770.0, 490.0), Env::new(true, 1.0));
    let prefs_path = std::env::temp_dir().join(format!(
        "write-open-sound-effects-{}.json",
        std::process::id()
    ));
    runtime.state.sounds.prefs = Prefs::at(&prefs_path);
    let word = SAMPLE.find("different").unwrap();
    let group = runtime.state.draft.at(word, Some(Scope::Word)).unwrap();
    assert!(runtime.state.sounds.clips.is_none());

    runtime.update(|state, tx| {
        state.toggle_sound_effects(tx);
        assert_eq!(state.sounds.prefs.get(SOUND_EFFECTS), Some(true));
        let takes = &state.sounds.clips.as_ref().unwrap().alternative;
        assert!(
            takes.players[0].is_playing(),
            "enabling sounds plays a preview"
        );
        assert_eq!(takes.next, 1);
    });
    runtime.frame(0.2);
    runtime.update(|state, tx| {
        state.choose(group, 0, tx);
        assert_eq!(state.sounds.clips.as_ref().unwrap().alternative.next, 1);

        state.cycle(group, 1, tx);
        state.cycle(group, 1, tx);
        assert_eq!(state.draft.find(group).unwrap().selected, 2);
        let takes = &state.sounds.clips.as_ref().unwrap().alternative;
        assert!(takes.players[1].is_playing());
        assert_eq!(takes.next, 2, "rapid steps share one cue");
        assert!(!state.remove_alternative(group, 4, 0, tx));
        assert_eq!(state.sounds.clips.as_ref().unwrap().removal.next, 0);
        assert!(state.remove_alternative(group, 0, 1, tx));
        let removal = &state.sounds.clips.as_ref().unwrap().removal;
        assert!(removal.players[0].is_playing());
        assert_eq!(removal.next, 1, "a deletion plays even just after a click");
    });
    assert_eq!(Prefs::at(&prefs_path).get(SOUND_EFFECTS), Some(true));

    runtime.frame(0.2);
    runtime.update(|state, tx| {
        state.stash(word..word + "new".len(), tx);
        assert_eq!(state.sounds.clips.as_ref().unwrap().overflow.next, 1);
    });
    runtime.frame(0.2);
    runtime.update(|state, tx| {
        state.insert_overflow_at(word..word, "new".into(), tx);
        assert_eq!(state.sounds.clips.as_ref().unwrap().overflow.next, 2);

        state.toggle_sound_effects(tx);
        assert_eq!(state.sounds.prefs.get(SOUND_EFFECTS), Some(false));
        assert!(state.sounds.clips.is_none());
        state.insert_overflow_at(0..0, "One more line.\n".into(), tx);
        assert!(state.sounds.last_played.is_none());
    });
    assert_eq!(Prefs::at(&prefs_path).get(SOUND_EFFECTS), Some(false));
    std::fs::remove_file(prefs_path).unwrap();
}
