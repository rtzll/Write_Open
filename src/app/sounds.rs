use std::path::{Path, PathBuf};

use rune::{AppHandle, Player, Tx, prefs::Prefs};

use super::State;

const SOUND_EFFECTS: &str = "sound_effects";
const MIN_CUE_GAP: f64 = 0.11;
const TAKES: usize = 3;

pub(super) enum EditSound {
    Alternative,
    Overflow,
    RemoveAlternative,
}

pub(super) struct SoundEffects {
    prefs: Prefs,
    app: Option<AppHandle<State>>,
    clips: Option<Clips>,
    last_played: Option<f64>,
}

impl Default for SoundEffects {
    fn default() -> Self {
        Self {
            prefs: Prefs::memory(),
            app: None,
            clips: None,
            last_played: None,
        }
    }
}

struct Clips {
    alternative: Takes,
    overflow: Takes,
    removal: Takes,
}

impl Clips {
    fn load() -> Option<Self> {
        let directory = sound_directory();
        Some(Self {
            alternative: Takes::load(&directory, "alternative", 0.40)?,
            overflow: Takes::load(&directory, "overflow", 0.44)?,
            removal: Takes::load(&directory, "removal", 0.64)?,
        })
    }

    fn silence(&self) {
        for player in self
            .alternative
            .players
            .iter()
            .chain(&self.overflow.players)
            .chain(&self.removal.players)
        {
            player.set_muted(true);
            player.pause();
        }
    }
}

struct Takes {
    players: [Player; TAKES],
    next: usize,
}

impl Takes {
    fn load(directory: &Path, name: &str, volume: f32) -> Option<Self> {
        let paths: [PathBuf; TAKES] =
            std::array::from_fn(|i| directory.join(format!("{name}-{}.wav", i + 1)));
        if !paths.iter().all(|path| path.is_file()) {
            return None;
        }
        let players = paths.map(|path| {
            let player = Player::audio(path);
            player.set_volume(volume);
            player
        });
        Some(Self { players, next: 0 })
    }

    fn play(&mut self) {
        let player = &self.players[self.next];
        if !player.is_playing() {
            player.play();
        }
        self.next = (self.next + 1) % TAKES;
    }
}

fn sound_directory() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.parent()?.join("Resources/sounds")))
        .filter(|directory| directory.is_dir())
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/sounds"))
}

impl State {
    pub fn load_sound_effects(&mut self, app: AppHandle<Self>) {
        self.sounds.prefs = Prefs::open("Write_Open");
        self.sounds.app = Some(app);
        if self.sounds.prefs.get(SOUND_EFFECTS).unwrap_or(false) {
            self.sounds.clips = Clips::load();
        }
    }

    pub fn toggle_sound_effects(&mut self, tx: &mut Tx) {
        if let Some(clips) = self.sounds.clips.take() {
            clips.silence();
        } else if let Some(clips) = Clips::load() {
            self.sounds.clips = Some(clips);
        } else {
            self.error = Some("Couldn’t load the editing sounds.".into());
            return;
        }
        self.sounds.last_played = None;
        let enabled = self.sounds.clips.is_some();
        if let Err(error) = self.sounds.prefs.set(SOUND_EFFECTS, &enabled) {
            self.error = Some(format!("Couldn’t save the sound effects setting. {error}"));
        }
        self.update_sound_menu();
        if enabled {
            self.play_edit_sound(EditSound::Alternative, tx);
        }
    }

    pub(crate) fn update_sound_menu(&mut self) {
        if let Some(app) = &self.sounds.app
            && let Err(error) = app.set_menu(crate::menu_items(self.sounds.clips.is_some()))
        {
            self.error = Some(format!("Couldn’t update the Sound Effects menu. {error}"));
        }
    }

    pub(super) fn play_edit_sound(&mut self, sound: EditSound, tx: &Tx) {
        let Some(clips) = &mut self.sounds.clips else {
            return;
        };
        let now = tx.clock();
        if !matches!(sound, EditSound::RemoveAlternative)
            && self
                .sounds
                .last_played
                .is_some_and(|last| now - last < MIN_CUE_GAP)
        {
            return;
        }
        self.sounds.last_played = Some(now);
        match sound {
            EditSound::Alternative => clips.alternative.play(),
            EditSound::Overflow => clips.overflow.play(),
            EditSound::RemoveAlternative => clips.removal.play(),
        }
    }
}

#[cfg(test)]
mod tests;
