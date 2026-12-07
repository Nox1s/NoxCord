use crate::{Channel, Guild, Message, Snowflake, User};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GatewayOpcode {
    Dispatch = 0,
    Heartbeat = 1,
    Identify = 2,
    PresenceUpdate = 3,
    VoiceStateUpdate = 4,
    Resume = 6,
    Reconnect = 7,
    RequestGuildMembers = 8,
    InvalidSession = 9,
    Hello = 10,
    HeartbeatAck = 11,
}

impl GatewayOpcode {
    pub const fn from_u8(v: u8) -> Option<Self> {
        match v {
            0 => Some(Self::Dispatch),
            1 => Some(Self::Heartbeat),
            2 => Some(Self::Identify),
            3 => Some(Self::PresenceUpdate),
            4 => Some(Self::VoiceStateUpdate),
            6 => Some(Self::Resume),
            7 => Some(Self::Reconnect),
            8 => Some(Self::RequestGuildMembers),
            9 => Some(Self::InvalidSession),
            10 => Some(Self::Hello),
            11 => Some(Self::HeartbeatAck),
            _ => None,
        }
    }
}

impl Serialize for GatewayOpcode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_u8(*self as u8)
    }
}

impl<'de> Deserialize<'de> for GatewayOpcode {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = u8::deserialize(deserializer)?;
        Self::from_u8(value)
            .ok_or_else(|| serde::de::Error::custom(format!("unknown gateway opcode: {value}")))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GatewayPayload {
    pub op: GatewayOpcode,
    #[serde(default)]
    pub d: Option<serde_json::Value>,
    #[serde(default)]
    pub s: Option<u64>,
    #[serde(default)]
    pub t: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HelloData {
    pub heartbeat_interval: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IdentifyData {
    pub token: String,
    pub properties: IdentifyProperties,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub intents: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compress: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IdentifyProperties {
    pub os: String,
    pub browser: String,
    pub device: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResumeData {
    pub token: String,
    pub session_id: String,
    pub seq: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReadyData {
    pub v: u8,
    pub user: User,
    pub session_id: String,
    #[serde(default)]
    pub resume_gateway_url: Option<String>,
    #[serde(default)]
    pub guilds: Vec<Guild>,
    #[serde(default)]
    pub private_channels: Vec<Channel>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MessageDeleteData {
    pub id: Snowflake,
    pub channel_id: Snowflake,
    #[serde(default)]
    pub guild_id: Option<Snowflake>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypingStartData {
    pub channel_id: Snowflake,
    #[serde(default)]
    pub guild_id: Option<Snowflake>,
    pub user_id: Snowflake,
    pub timestamp: u64,
}

#[derive(Debug, Clone)]
pub enum GatewayDispatchEvent {
    Ready(Box<ReadyData>),
    Resumed,
    MessageCreate(Box<Message>),
    MessageUpdate(Box<Message>),
    MessageDelete(MessageDeleteData),
    GuildCreate(Box<Guild>),
    ChannelCreate(Box<Channel>),
    ChannelUpdate(Box<Channel>),
    ChannelDelete(Box<Channel>),
    TypingStart(TypingStartData),
    Unknown {
        event_name: String,
        data: serde_json::Value,
    },
}

impl GatewayDispatchEvent {
    pub fn parse(event_name: &str, data: serde_json::Value) -> Result<Self, serde_json::Error> {
        match event_name {
            "READY" => Ok(Self::Ready(Box::new(serde_json::from_value(data)?))),
            "RESUMED" => Ok(Self::Resumed),
            "MESSAGE_CREATE" => Ok(Self::MessageCreate(Box::new(serde_json::from_value(data)?))),
            "MESSAGE_UPDATE" => {
                // Partial MESSAGE_UPDATE events (e.g. embed unfurls) may omit author/timestamp.
                match serde_json::from_value::<Message>(data.clone()) {
                    Ok(msg) => Ok(Self::MessageUpdate(Box::new(msg))),
                    Err(_) => Ok(Self::Unknown {
                        event_name: event_name.to_string(),
                        data,
                    }),
                }
            }
            "MESSAGE_DELETE" => Ok(Self::MessageDelete(serde_json::from_value(data)?)),
            "GUILD_CREATE" => Ok(Self::GuildCreate(Box::new(serde_json::from_value(data)?))),
            "CHANNEL_CREATE" => Ok(Self::ChannelCreate(Box::new(serde_json::from_value(data)?))),
            "CHANNEL_UPDATE" => Ok(Self::ChannelUpdate(Box::new(serde_json::from_value(data)?))),
            "CHANNEL_DELETE" => Ok(Self::ChannelDelete(Box::new(serde_json::from_value(data)?))),
            "TYPING_START" => Ok(Self::TypingStart(serde_json::from_value(data)?)),
            _ => Ok(Self::Unknown {
                event_name: event_name.to_string(),
                data,
            }),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GatewayStatus {
    #[default]
    Disconnected,
    Connecting,
    Handshaking,
    Connected,
    Resuming,
    Reconnecting,
}

impl GatewayStatus {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Disconnected => "Отключено",
            Self::Connecting => "Подключение...",
            Self::Handshaking => "Авторизация...",
            Self::Connected => "В сети",
            Self::Resuming => "Восстановление...",
            Self::Reconnecting => "Переподключение...",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_ready_dispatch() {
        let payload = serde_json::json!({
            "v": 10,
            "user": {
                "id": "100",
                "username": "tester"
            },
            "session_id": "sess_abc",
            "resume_gateway_url": "wss://gateway-us-east1.discord.gg",
            "guilds": [],
            "private_channels": []
        });

        let evt = GatewayDispatchEvent::parse("READY", payload).expect("parse READY");
        match evt {
            GatewayDispatchEvent::Ready(ready) => {
                assert_eq!(ready.session_id, "sess_abc");
                assert_eq!(ready.user.username, "tester");
            }
            other => panic!("expected Ready, got {other:?}"),
        }
    }
}
