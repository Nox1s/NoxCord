use async_trait::async_trait;
use noxcord_model::Snowflake;
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VoiceConnectionState {
    #[default]
    Disconnected,
    Connecting,
    Connected,
}

#[derive(Debug, Error)]
pub enum VoiceError {
    #[error("voice engine is not yet implemented in MVP (planned for v0.3)")]
    NotImplemented,
}

#[async_trait]
pub trait VoiceEngine: Send + Sync {
    async fn connect(
        &mut self,
        guild_id: Snowflake,
        channel_id: Snowflake,
    ) -> Result<(), VoiceError>;
    async fn disconnect(&mut self) -> Result<(), VoiceError>;
    fn set_mute(&mut self, muted: bool);
    fn set_deaf(&mut self, deafened: bool);
    fn state(&self) -> VoiceConnectionState;
}

/// No-op voice backend used in MVP to keep clean extension points for v0.3.
#[derive(Debug, Default)]
pub struct NoopVoiceEngine {
    muted: bool,
    deafened: bool,
}

impl NoopVoiceEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_muted(&self) -> bool {
        self.muted
    }

    pub fn is_deafened(&self) -> bool {
        self.deafened
    }
}

#[async_trait]
impl VoiceEngine for NoopVoiceEngine {
    async fn connect(
        &mut self,
        _guild_id: Snowflake,
        _channel_id: Snowflake,
    ) -> Result<(), VoiceError> {
        Err(VoiceError::NotImplemented)
    }

    async fn disconnect(&mut self) -> Result<(), VoiceError> {
        Ok(())
    }

    fn set_mute(&mut self, muted: bool) {
        self.muted = muted;
    }

    fn set_deaf(&mut self, deafened: bool) {
        self.deafened = deafened;
    }

    fn state(&self) -> VoiceConnectionState {
        VoiceConnectionState::Disconnected
    }
}
