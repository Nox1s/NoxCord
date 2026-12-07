use noxcord_core::{CoreCommand, CoreEvent};
use noxcord_model::Snowflake;
use noxcord_storage::ThemeName;
use tokio::sync::mpsc;

#[derive(Debug, Clone)]
pub enum UiMessage {
    CoreReady(mpsc::UnboundedSender<CoreCommand>),
    CoreEvent(CoreEvent),

    // Login screen
    TokenInputChanged(String),
    ToggleRememberToken(bool),
    ToggleProxyEnabled(bool),
    ProxyUrlChanged(String),
    SubmitLogin,
    EnterDemoMode,

    // Navigation & Chat
    SelectGuild(Option<Snowflake>),
    SelectChannel(Snowflake),
    LoadOlderMessages,
    DraftChanged(String),
    SendMessage,
    DeleteMessage(Snowflake),
    ToggleMemberList,

    // Settings modal
    OpenSettings,
    CloseSettings,
    SelectTheme(ThemeName),
    SaveSettings,
    Logout,
    DismissBanner,
}
