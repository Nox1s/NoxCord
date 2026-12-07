use noxcord_storage::AppConfig;
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;

fn main() -> noxcord_ui::UiResult {
    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info,wgpu=warn,naga=warn,iced=warn"));

    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .init();

    let config = match AppConfig::load_default() {
        Ok(cfg) => cfg,
        Err(err) => {
            warn!(error = %err, "failed loading config.toml, using defaults");
            AppConfig::default()
        }
    };

    info!("starting NoxCord native Rust client");
    noxcord_ui::run(config)
}
