#![forbid(unsafe_code)]

mod app;
mod document;
mod lab;
mod opencode;
mod store;
mod ui;

use app::State;
use rune::{App, AppSpec, ColorScheme, MenuItem, Titlebar, tooling::Args};

fn main() {
    let args = Args::parse();
    let app = if args.headless() || args.scene.is_some() {
        application(State::demo)
    } else {
        let app = application(State::launch);
        let handle = app.handle();
        let sound_menu = handle.clone();
        app.init(move || {
            let mut state = State::launch();
            state.enable_opencode();
            state.start_file_worker(handle.clone());
            state.load_ai_preferences();
            state.load_sound_effects(handle);
            state
        })
        .on_ready(move |_| sound_menu.update(|state, _| state.update_sound_menu()))
    };
    app.run();
}

fn application(init: fn() -> State) -> App<State> {
    ui::register_fonts();
    let spec = AppSpec {
        min_size: Some((770.0, 490.0)),
        families: ("Inter", "OpenMono, ui-monospace"),
        setup: Some(State::setup),
        poll: Some(State::poll),
        scenes: app::SCENES,
        ..AppSpec::new("Write_Open", (1080.0, 760.0), init, ui::view)
    };

    let app = App::new(spec)
        .app_id("dev.write-open.desktop")
        .color_scheme(ColorScheme::Dark)
        .titlebar(Titlebar::new(ui::TITLEBAR_HEIGHT))
        .standard_menus()
        .on_key_capture(State::key)
        .on_open_files(State::open_files)
        .on_close_request(State::request_close)
        .on_quit_request(State::request_quit)
        .on_close(State::shutdown)
        .on_quit(State::shutdown);
    menu_items(false).into_iter().fold(app, App::menu_item)
}

fn menu_items(sound_effects: bool) -> [MenuItem<State>; 7] {
    [
        MenuItem::new("AI Settings…", State::open_ai_settings)
            .key_equivalent("cmd+comma".parse().expect("valid Settings shortcut")),
        MenuItem::new("Sound Effects", State::toggle_sound_effects)
            .id("sound-effects")
            .checked(sound_effects),
        MenuItem::new("New Draft", State::new_draft).menu("File"),
        MenuItem::new("Open…", State::open_draft).menu("File"),
        MenuItem::new("Save", State::save_current).menu("File"),
        MenuItem::new("Save As…", State::save_as).menu("File"),
        MenuItem::new("Export as Text or Markdown…", State::export_text).menu("File"),
    ]
}
