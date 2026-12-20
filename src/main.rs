// Prevent console window from showing up on Windows
#![windows_subsystem = "windows"]

mod config;

mod midi;

mod jstation;

mod ui;
pub use ui::{app, APP_NAME};

fn application() -> iced::Application<
    impl iced::Program<State = app::App, Message = app::Message, Theme = iced::Theme>,
> {
    iced::application(app::App::boot, app::App::update, app::App::view)
        .title(app::App::title)
        .theme(app::App::theme)
        .subscription(app::App::subscription)
        .window_size((925, 885))
        .settings(iced::Settings {
            id: Some("org.fengalin.jstation-controller".to_string()),
            // Render with the Fira Sans embedded by iced's `fira-sans` feature
            // so text looks the same on every platform
            default_font: iced::Font::with_name("Fira Sans"),
            // iced 0.9 defaulted to 20.0, iced 0.14 defaults to 16.0
            default_text_size: 20.0.into(),
            ..Default::default()
        })
}

pub fn main() -> iced::Result {
    // FIXME use tracer instead?
    env_logger::Builder::new()
        .filter_module("jstation_controller", log::LevelFilter::Debug)
        .init();

    application().run()
}
