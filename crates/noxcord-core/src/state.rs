use indexmap::IndexMap;
use noxcord_model::{
    Channel, GatewayDispatchEvent, GatewayStatus, Guild, Member, Message, Snowflake, User,
};
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

const MAX_MESSAGES_PER_CHANNEL: usize = 300;
const TYPING_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone)]
pub struct GuildState {
    pub guild: Guild,
    pub channels: Vec<Channel>,
    pub members: Vec<Member>,
}

impl GuildState {
    pub fn from_guild(guild: Guild) -> Self {
        let mut channels = guild.channels.clone();
        channels.sort_by_key(|c| (c.position, c.id));
        let members = guild.members.clone();
        Self {
            guild,
            channels,
            members,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct AppState {
    pub demo_mode: bool,
    pub connection_status: GatewayStatus,
    pub current_user: Option<User>,
    pub guilds: IndexMap<Snowflake, GuildState>,
    pub dm_channels: Vec<Channel>,
    pub messages: HashMap<Snowflake, VecDeque<Message>>,
    pub users: HashMap<Snowflake, User>,
    pub typing: HashMap<Snowflake, HashMap<Snowflake, Instant>>,
    pub selected_guild: Option<Snowflake>,
    pub selected_channel: Option<Snowflake>,
}

impl AppState {
    pub fn apply_dispatch(&mut self, event: GatewayDispatchEvent) {
        match event {
            GatewayDispatchEvent::Ready(ready) => {
                self.connection_status = GatewayStatus::Connected;
                self.users.insert(ready.user.id, ready.user.clone());
                self.current_user = Some(ready.user);

                for guild in ready.guilds {
                    self.upsert_guild(guild);
                }
                self.dm_channels = ready.private_channels;
                for dm in &self.dm_channels {
                    for u in &dm.recipients {
                        self.users.insert(u.id, u.clone());
                    }
                }
            }
            GatewayDispatchEvent::Resumed => {
                self.connection_status = GatewayStatus::Connected;
            }
            GatewayDispatchEvent::GuildCreate(guild) => {
                self.upsert_guild(*guild);
            }
            GatewayDispatchEvent::ChannelCreate(channel)
            | GatewayDispatchEvent::ChannelUpdate(channel) => {
                self.upsert_channel(*channel);
            }
            GatewayDispatchEvent::ChannelDelete(channel) => {
                self.remove_channel(channel.guild_id, channel.id);
            }
            GatewayDispatchEvent::MessageCreate(msg) => {
                self.users.insert(msg.author.id, msg.author.clone());
                self.clear_typing(msg.channel_id, msg.author.id);
                self.upsert_message(*msg);
            }
            GatewayDispatchEvent::MessageUpdate(msg) => {
                self.upsert_message(*msg);
            }
            GatewayDispatchEvent::MessageDelete(del) => {
                if let Some(list) = self.messages.get_mut(&del.channel_id) {
                    list.retain(|m| m.id != del.id);
                }
            }
            GatewayDispatchEvent::TypingStart(typing) => {
                self.typing
                    .entry(typing.channel_id)
                    .or_default()
                    .insert(typing.user_id, Instant::now());
            }
            GatewayDispatchEvent::Unknown { .. } => {}
        }
    }

    pub fn upsert_guild(&mut self, guild: Guild) {
        for member in &guild.members {
            if let Some(user) = &member.user {
                self.users.insert(user.id, user.clone());
            }
        }
        let id = guild.id;
        let mut state = GuildState::from_guild(guild);
        if let Some(existing) = self.guilds.get(&id) {
            if state.channels.is_empty() {
                state.channels = existing.channels.clone();
            }
            if state.members.is_empty() {
                state.members = existing.members.clone();
            }
        }
        self.guilds.insert(id, state);
    }

    pub fn set_guild_channels(&mut self, guild_id: Snowflake, mut channels: Vec<Channel>) {
        channels.sort_by_key(|c| (c.position, c.id));
        if let Some(gs) = self.guilds.get_mut(&guild_id) {
            gs.channels = channels;
        }
    }

    pub fn upsert_channel(&mut self, channel: Channel) {
        if let Some(guild_id) = channel.guild_id {
            if let Some(gs) = self.guilds.get_mut(&guild_id) {
                if let Some(pos) = gs.channels.iter().position(|c| c.id == channel.id) {
                    gs.channels[pos] = channel;
                } else {
                    gs.channels.push(channel);
                }
                gs.channels.sort_by_key(|c| (c.position, c.id));
            }
        } else if let Some(pos) = self.dm_channels.iter().position(|c| c.id == channel.id) {
            self.dm_channels[pos] = channel;
        } else {
            self.dm_channels.push(channel);
        }
    }

    pub fn remove_channel(&mut self, guild_id: Option<Snowflake>, channel_id: Snowflake) {
        if let Some(gid) = guild_id {
            if let Some(gs) = self.guilds.get_mut(&gid) {
                gs.channels.retain(|c| c.id != channel_id);
            }
        } else {
            self.dm_channels.retain(|c| c.id != channel_id);
        }
        if self.selected_channel == Some(channel_id) {
            self.selected_channel = None;
        }
    }

    /// Inserts or updates a message, deduplicating by message `id` or optimistic `nonce`.
    pub fn upsert_message(&mut self, msg: Message) {
        let queue = self.messages.entry(msg.channel_id).or_default();

        // Replace optimistic pending message with matching nonce
        if !msg.pending {
            if let Some(nonce) = msg.nonce_str() {
                if let Some(pos) = queue
                    .iter()
                    .position(|m| m.pending && m.nonce_str().as_deref() == Some(nonce.as_str()))
                {
                    queue[pos] = msg;
                    return;
                }
            }
        }

        // Deduplicate by message ID
        if let Some(pos) = queue.iter().position(|m| m.id == msg.id) {
            queue[pos] = msg;
            return;
        }

        queue.push_back(msg);
        while queue.len() > MAX_MESSAGES_PER_CHANNEL {
            queue.pop_front();
        }
    }

    /// Prepends historical messages (from REST API, which returns newest-first).
    pub fn prepend_history(&mut self, channel_id: Snowflake, mut history: Vec<Message>) {
        // Discord REST returns newest-first; sort oldest-first.
        history.sort_by_key(|m| m.id);
        for m in &history {
            self.users.insert(m.author.id, m.author.clone());
        }

        let queue = self.messages.entry(channel_id).or_default();
        let existing_ids: std::collections::HashSet<Snowflake> =
            queue.iter().map(|m| m.id).collect();

        let mut merged: VecDeque<Message> = history
            .into_iter()
            .filter(|m| !existing_ids.contains(&m.id))
            .collect();
        merged.extend(queue.drain(..));

        while merged.len() > MAX_MESSAGES_PER_CHANNEL {
            merged.pop_front();
        }
        *queue = merged;
    }

    pub fn remove_pending_by_nonce(&mut self, channel_id: Snowflake, nonce: &str) {
        if let Some(queue) = self.messages.get_mut(&channel_id) {
            queue.retain(|m| !(m.pending && m.nonce_str().as_deref() == Some(nonce)));
        }
    }

    pub fn active_typing_names(&self, channel_id: Snowflake) -> Vec<String> {
        let now = Instant::now();
        let Some(map) = self.typing.get(&channel_id) else {
            return Vec::new();
        };
        let self_id = self.current_user.as_ref().map(|u| u.id);

        map.iter()
            .filter(|(uid, ts)| {
                Some(**uid) != self_id && now.duration_since(**ts) < TYPING_TIMEOUT
            })
            .map(|(uid, _)| {
                self.users
                    .get(uid)
                    .map(|u| u.display_name().to_string())
                    .unwrap_or_else(|| format!("User {uid}"))
            })
            .collect()
    }

    fn clear_typing(&mut self, channel_id: Snowflake, user_id: Snowflake) {
        if let Some(map) = self.typing.get_mut(&channel_id) {
            map.remove(&user_id);
        }
    }

    pub fn selected_channel_ref(&self) -> Option<&Channel> {
        let ch_id = self.selected_channel?;
        if let Some(gid) = self.selected_guild {
            self.guilds
                .get(&gid)?
                .channels
                .iter()
                .find(|c| c.id == ch_id)
        } else {
            self.dm_channels.iter().find(|c| c.id == ch_id)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use noxcord_model::User;

    fn sample_user(id: u64, name: &str) -> User {
        User {
            id: Snowflake::new(id),
            username: name.to_string(),
            discriminator: None,
            global_name: Some(name.to_string()),
            avatar: None,
            bot: false,
        }
    }

    fn sample_msg(id: u64, ch: u64, content: &str, nonce: Option<&str>, pending: bool) -> Message {
        Message {
            id: Snowflake::new(id),
            channel_id: Snowflake::new(ch),
            guild_id: None,
            author: sample_user(1, "Nox1s"),
            content: content.to_string(),
            timestamp: "2026-12-07T12:00:00Z".to_string(),
            edited_timestamp: None,
            attachments: Vec::new(),
            embeds: Vec::new(),
            reactions: Vec::new(),
            message_reference: None,
            nonce: nonce.map(|n| serde_json::Value::String(n.to_string())),
            pending,
        }
    }

    #[test]
    fn optimistic_message_replaced_by_confirmed_nonce() {
        let mut state = AppState::default();
        let ch = Snowflake::new(10);

        state.upsert_message(sample_msg(0, 10, "hello", Some("n-1"), true));
        assert_eq!(state.messages[&ch].len(), 1);
        assert!(state.messages[&ch][0].pending);

        state.upsert_message(sample_msg(999, 10, "hello", Some("n-1"), false));
        assert_eq!(state.messages[&ch].len(), 1);
        assert!(!state.messages[&ch][0].pending);
        assert_eq!(state.messages[&ch][0].id, Snowflake::new(999));
    }

    #[test]
    fn duplicate_message_id_is_deduplicated() {
        let mut state = AppState::default();
        let ch = Snowflake::new(10);

        state.upsert_message(sample_msg(55, 10, "v1", None, false));
        state.upsert_message(sample_msg(55, 10, "v2", None, false));

        assert_eq!(state.messages[&ch].len(), 1);
        assert_eq!(state.messages[&ch][0].content, "v2");
    }
}
