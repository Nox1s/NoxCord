use noxcord_model::{SecretToken, Snowflake};
use noxcord_storage::{AppConfig, ProxyConfig};

#[derive(Debug, Clone)]
pub enum CoreCommand {
    /// Authenticate with a Discord token and optional proxy override.
    Login {
        token: SecretToken,
        proxy: ProxyConfig,
        remember: bool,
    },
    /// Enter offline demo mode with realistic mock guilds, channels, and messages.
    LoginDemo,
    /// Disconnect and remove saved token.
    Logout,
    /// Select a guild (or `None` for Direct Messages view).
    SelectGuild(Option<Snowflake>),
    /// Select a text channel to view/send messages.
    SelectChannel(Snowflake),
    /// Fetch older messages before the oldest currently loaded message in the channel.
    LoadOlderMessages(Snowflake),
    /// Send a text message to the specified channel.
    SendMessage {
        channel_id: Snowflake,
        content: String,
    },
    /// Edit an existing message.
    EditMessage {
        channel_id: Snowflake,
        message_id: Snowflake,
        content: String,
    },
    /// Delete an existing message.
    DeleteMessage {
        channel_id: Snowflake,
        message_id: Snowflake,
    },
    /// Trigger typing indicator in channel.
    TriggerTyping(Snowflake),
    /// Persist updated application configuration.
    UpdateConfig(AppConfig),
    /// Request async download of an image/avatar URL.
    RequestMedia(String),
    /// Gracefully shut down the core engine.
    Shutdown,
}
