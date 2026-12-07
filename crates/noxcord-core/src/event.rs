use crate::state::AppState;
use noxcord_model::GatewayStatus;

#[derive(Debug, Clone)]
pub enum CoreEvent {
    StateUpdated(Box<AppState>),
    ConnectionStatusChanged(GatewayStatus),
    AuthError(String),
    Error(String),
    MediaLoaded { url: String, bytes: Vec<u8> },
    LoggedOut,
}
