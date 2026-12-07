pub mod app;
pub mod message;
pub mod theme;
pub mod views;

pub use iced::Result as UiResult;
use noxcord_storage::AppConfig;

pub fn run(config: AppConfig) -> UiResult {
    iced::application(
        app::NoxCordApp::title,
        app::NoxCordApp::update,
        app::NoxCordApp::view,
    )
    .subscription(app::NoxCordApp::subscription)
    .theme(app::NoxCordApp::theme)
    .window_size(iced::Size::new(1280.0, 800.0))
    .run_with(move || app::NoxCordApp::new(config))
}
