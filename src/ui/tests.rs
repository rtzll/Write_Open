use crate::{
    app::{
        ADD, Connection, EDITOR, Focus, Lab, LabPage, ModelTest, OVERFLOW, SAMPLE,
        sample_trim_preview,
    },
    document::{ChoiceSource, Scope},
    lab::{Review, TrimLevel},
};

use super::*;
use rune::{Env, FileDialogKind, Key, KeyEvent, Mods, Runtime};

fn runtime() -> Runtime<State> {
    let mut runtime =
        crate::application(State::demo).headless_runtime((1080.0, 760.0), Env::new(true, 1.0));
    runtime.frame(0.0);
    runtime
}

fn click(rt: &mut Runtime<State>, key: &str, time: f64) {
    rt.settle_all();
    rt.frame(0.0);
    let (x, y) = rt
        .find(key)
        .unwrap_or_else(|| panic!("Missing control {key}"));
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(time);
}

fn command(rt: &mut Runtime<State>, key: char, shift: bool, time: f64) {
    rt.key(KeyEvent {
        key: Key::Command(key),
        mods: Mods {
            cmd: true,
            shift,
            ..Mods::default()
        },
    });
    rt.frame(time);
}

mod alternatives;
mod lab;
mod marks;
mod overflow;
mod settings;
mod shifts;
mod workspace;
mod writing;
