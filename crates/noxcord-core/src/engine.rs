use crate::command::CoreCommand;
use crate::event::CoreEvent;
use crate::media::MediaManager;
use crate::state::AppState;
use chrono::Utc;
use noxcord_gateway::{GatewayClient, GatewayConfig, GatewayNotification};
use noxcord_model::{
    Channel, ChannelType, GatewayStatus, Guild, Member, Message, SecretToken, SendMessagePayload,
    Snowflake, User,
};
use noxcord_rest::{RestClient, RestConfig};
use noxcord_storage::{AppConfig, KeyringTokenStore, MediaDiskCache, ProxyConfig, TokenStore};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio::sync::{mpsc, watch};
use tracing::{info, warn};

static NONCE_COUNTER: AtomicU64 = AtomicU64::new(1);

pub struct NoxCore {
    config: AppConfig,
    token_store: Arc<dyn TokenStore>,
    state: AppState,
    rest: Option<RestClient>,
    media: Option<MediaManager>,
    gw_shutdown: Option<watch::Sender<bool>>,
    event_tx: mpsc::UnboundedSender<CoreEvent>,
}

impl NoxCore {
    pub fn spawn(
        config: AppConfig,
        event_tx: mpsc::UnboundedSender<CoreEvent>,
    ) -> mpsc::UnboundedSender<CoreCommand> {
        let token_store: Arc<dyn TokenStore> = Arc::new(KeyringTokenStore::new());
        Self::spawn_with_store(config, token_store, event_tx)
    }

    pub fn spawn_with_store(
        config: AppConfig,
        token_store: Arc<dyn TokenStore>,
        event_tx: mpsc::UnboundedSender<CoreEvent>,
    ) -> mpsc::UnboundedSender<CoreCommand> {
        let (cmd_tx, cmd_rx) = mpsc::unbounded_channel();
        let engine = Self {
            config,
            token_store,
            state: AppState::default(),
            rest: None,
            media: None,
            gw_shutdown: None,
            event_tx,
        };
        tokio::spawn(engine.run(cmd_rx));
        cmd_tx
    }

    async fn run(mut self, mut cmd_rx: mpsc::UnboundedReceiver<CoreCommand>) {
        let (gw_tx, mut gw_rx) = mpsc::unbounded_channel::<GatewayNotification>();

        // Attempt auto-login if a token is already stored in OS keyring.
        if let Ok(Some(saved_token)) = self.token_store.load_token() {
            info!("found saved token in keyring, attempting auto-login");
            let proxy = self.config.proxy.clone();
            self.handle_login(saved_token, proxy, false, &gw_tx).await;
        }

        loop {
            tokio::select! {
                Some(cmd) = cmd_rx.recv() => {
                    match cmd {
                        CoreCommand::Login { token, proxy, remember } => {
                            self.handle_login(token, proxy, remember, &gw_tx).await;
                        }
                        CoreCommand::LoginDemo => {
                            self.handle_login_demo();
                        }
                        CoreCommand::Logout => {
                            self.handle_logout();
                        }
                        CoreCommand::SelectGuild(guild_id) => {
                            self.handle_select_guild(guild_id).await;
                        }
                        CoreCommand::SelectChannel(channel_id) => {
                            self.handle_select_channel(channel_id).await;
                        }
                        CoreCommand::LoadOlderMessages(channel_id) => {
                            self.handle_load_older(channel_id).await;
                        }
                        CoreCommand::SendMessage { channel_id, content } => {
                            self.handle_send_message(channel_id, content).await;
                        }
                        CoreCommand::EditMessage { channel_id, message_id, content } => {
                            self.handle_edit_message(channel_id, message_id, content).await;
                        }
                        CoreCommand::DeleteMessage { channel_id, message_id } => {
                            self.handle_delete_message(channel_id, message_id).await;
                        }
                        CoreCommand::TriggerTyping(channel_id) => {
                            if let Some(rest) = &self.rest {
                                let _ = rest.trigger_typing(channel_id).await;
                            }
                        }
                        CoreCommand::UpdateConfig(new_cfg) => {
                            self.config = new_cfg;
                            if let Err(err) = self.config.save_default() {
                                warn!(error = %err, "failed saving config");
                            }
                        }
                        CoreCommand::RequestMedia(url) => {
                            if let Some(media) = self.media.clone() {
                                let tx = self.event_tx.clone();
                                tokio::spawn(async move {
                                    if let Some(bytes) = media.fetch(&url).await {
                                        let _ = tx.send(CoreEvent::MediaLoaded { url, bytes });
                                    }
                                });
                            }
                        }
                        CoreCommand::Shutdown => {
                            self.stop_gateway();
                            return;
                        }
                    }
                }
                Some(gw_note) = gw_rx.recv() => {
                    match gw_note {
                        GatewayNotification::Status(status) => {
                            self.state.connection_status = status;
                            let _ = self.event_tx.send(CoreEvent::ConnectionStatusChanged(status));
                            self.emit_state();
                        }
                        GatewayNotification::Dispatch(evt) => {
                            self.state.apply_dispatch(evt);
                            self.emit_state();
                        }
                        GatewayNotification::FatalError(err) => {
                            let _ = self.event_tx.send(CoreEvent::AuthError(err));
                        }
                    }
                }
                else => break,
            }
        }
    }

    async fn handle_login(
        &mut self,
        token: SecretToken,
        proxy: ProxyConfig,
        remember: bool,
        gw_tx: &mpsc::UnboundedSender<GatewayNotification>,
    ) {
        if token.is_empty() {
            let _ = self
                .event_tx
                .send(CoreEvent::AuthError("Токен не может быть пустым".to_string()));
            return;
        }

        self.stop_gateway();
        self.config.proxy = proxy.clone();
        let _ = self.config.save_default();

        let rest_cfg = RestConfig {
            base_url: self.config.api_base_url.clone(),
            proxy: proxy.clone(),
            ..RestConfig::default()
        };

        let rest = match RestClient::new(token.clone(), rest_cfg) {
            Ok(client) => client,
            Err(err) => {
                let _ = self.event_tx.send(CoreEvent::AuthError(err.to_string()));
                return;
            }
        };

        // Verify token via GET /users/@me
        let user = match rest.get_current_user().await {
            Ok(u) => u,
            Err(err) => {
                let _ = self.event_tx.send(CoreEvent::AuthError(err.to_string()));
                return;
            }
        };

        if remember {
            if let Err(err) = self.token_store.save_token(&token) {
                warn!(error = %err, "failed saving token to keyring");
            }
        }

        let disk_cache = AppConfig::default_cache_dir()
            .ok()
            .and_then(|dir| MediaDiskCache::new(dir.join("media"), 128 * 1024 * 1024).ok());

        self.media = Some(MediaManager::new(rest.http_client().clone(), disk_cache));
        self.state = AppState {
            demo_mode: false,
            connection_status: GatewayStatus::Connecting,
            current_user: Some(user.clone()),
            ..AppState::default()
        };
        self.state.users.insert(user.id, user);

        // Fetch initial guilds & DMs via REST so UI populates immediately even before READY
        if let Ok(guilds) = rest.get_guilds().await {
            for g in guilds {
                self.state.upsert_guild(g);
            }
        }
        if let Ok(dms) = rest.get_dm_channels().await {
            self.state.dm_channels = dms;
        }

        self.rest = Some(rest);
        self.emit_state();

        // Start WebSocket Gateway
        let (shutdown_tx, shutdown_rx) = watch::channel(false);
        self.gw_shutdown = Some(shutdown_tx);

        let gw_client = GatewayClient::new(
            token,
            GatewayConfig {
                gateway_url: self.config.gateway_url.clone(),
                proxy,
                ..GatewayConfig::default()
            },
        );
        tokio::spawn(gw_client.run(gw_tx.clone(), shutdown_rx));
    }

    fn handle_login_demo(&mut self) {
        self.stop_gateway();
        self.rest = None;
        self.state = build_demo_state();
        self.emit_state();
    }

    fn handle_logout(&mut self) {
        self.stop_gateway();
        self.rest = None;
        self.media = None;
        self.state = AppState::default();
        if let Err(err) = self.token_store.delete_token() {
            warn!(error = %err, "failed deleting token from keyring");
        }
        let _ = self.event_tx.send(CoreEvent::LoggedOut);
    }

    async fn handle_select_guild(&mut self, guild_id: Option<Snowflake>) {
        self.state.selected_guild = guild_id;

        if let Some(gid) = guild_id {
            let needs_channels = self
                .state
                .guilds
                .get(&gid)
                .map(|g| g.channels.is_empty())
                .unwrap_or(false);

            if needs_channels {
                if let Some(rest) = &self.rest {
                    match rest.get_guild_channels(gid).await {
                        Ok(channels) => self.state.set_guild_channels(gid, channels),
                        Err(err) => {
                            let _ = self.event_tx.send(CoreEvent::Error(err.to_string()));
                        }
                    }
                }
            }

            // Auto-select first text channel in guild
            let first_text = self.state.guilds.get(&gid).and_then(|g| {
                g.channels
                    .iter()
                    .find(|c| c.kind.is_text_like())
                    .map(|c| c.id)
            });

            if let Some(ch_id) = first_text {
                self.handle_select_channel(ch_id).await;
                return;
            } else {
                self.state.selected_channel = None;
            }
        } else {
            let first_dm = self.state.dm_channels.first().map(|c| c.id);
            if let Some(ch_id) = first_dm {
                self.handle_select_channel(ch_id).await;
                return;
            } else {
                self.state.selected_channel = None;
            }
        }

        self.emit_state();
    }

    async fn handle_select_channel(&mut self, channel_id: Snowflake) {
        self.state.selected_channel = Some(channel_id);
        let has_messages = self
            .state
            .messages
            .get(&channel_id)
            .map(|q| !q.is_empty())
            .unwrap_or(false);

        if !has_messages {
            if let Some(rest) = &self.rest {
                match rest.get_messages(channel_id, None, 50).await {
                    Ok(msgs) => self.state.prepend_history(channel_id, msgs),
                    Err(err) => {
                        let _ = self.event_tx.send(CoreEvent::Error(err.to_string()));
                    }
                }
            }
        }
        self.emit_state();
    }

    async fn handle_load_older(&mut self, channel_id: Snowflake) {
        let oldest = self
            .state
            .messages
            .get(&channel_id)
            .and_then(|q| q.front())
            .map(|m| m.id);

        if let (Some(rest), Some(before_id)) = (&self.rest, oldest) {
            match rest.get_messages(channel_id, Some(before_id), 50).await {
                Ok(msgs) => {
                    self.state.prepend_history(channel_id, msgs);
                    self.emit_state();
                }
                Err(err) => {
                    let _ = self.event_tx.send(CoreEvent::Error(err.to_string()));
                }
            }
        }
    }

    async fn handle_send_message(&mut self, channel_id: Snowflake, content: String) {
        let trimmed = content.trim().to_string();
        if trimmed.is_empty() {
            return;
        }

        let Some(author) = self.state.current_user.clone() else {
            return;
        };

        let seq = NONCE_COUNTER.fetch_add(1, Ordering::Relaxed);
        let nonce = format!("noxcord-{seq}");

        if self.state.demo_mode {
            let demo_msg = Message {
                id: Snowflake::new(900_000_000 + seq),
                channel_id,
                guild_id: self.state.selected_guild,
                author,
                content: trimmed,
                timestamp: Utc::now().to_rfc3339(),
                edited_timestamp: None,
                attachments: Vec::new(),
                embeds: Vec::new(),
                reactions: Vec::new(),
                message_reference: None,
                nonce: Some(serde_json::Value::String(nonce)),
                pending: false,
            };
            self.state.upsert_message(demo_msg);
            self.emit_state();
            return;
        }

        // Optimistic UI insert
        let optimistic = Message {
            id: Snowflake::new(u64::MAX - seq),
            channel_id,
            guild_id: self.state.selected_guild,
            author,
            content: trimmed.clone(),
            timestamp: Utc::now().to_rfc3339(),
            edited_timestamp: None,
            attachments: Vec::new(),
            embeds: Vec::new(),
            reactions: Vec::new(),
            message_reference: None,
            nonce: Some(serde_json::Value::String(nonce.clone())),
            pending: true,
        };
        self.state.upsert_message(optimistic);
        self.emit_state();

        if let Some(rest) = &self.rest {
            let payload = SendMessagePayload {
                content: trimmed,
                nonce: Some(nonce.clone()),
                message_reference: None,
            };
            match rest.send_message(channel_id, &payload).await {
                Ok(confirmed) => {
                    self.state.upsert_message(confirmed);
                    self.emit_state();
                }
                Err(err) => {
                    self.state.remove_pending_by_nonce(channel_id, &nonce);
                    self.emit_state();
                    let _ = self.event_tx.send(CoreEvent::Error(err.to_string()));
                }
            }
        }
    }

    async fn handle_edit_message(
        &mut self,
        channel_id: Snowflake,
        message_id: Snowflake,
        content: String,
    ) {
        if let Some(rest) = &self.rest {
            match rest.edit_message(channel_id, message_id, &content).await {
                Ok(updated) => {
                    self.state.upsert_message(updated);
                    self.emit_state();
                }
                Err(err) => {
                    let _ = self.event_tx.send(CoreEvent::Error(err.to_string()));
                }
            }
        }
    }

    async fn handle_delete_message(&mut self, channel_id: Snowflake, message_id: Snowflake) {
        if self.state.demo_mode {
            if let Some(q) = self.state.messages.get_mut(&channel_id) {
                q.retain(|m| m.id != message_id);
            }
            self.emit_state();
            return;
        }

        if let Some(rest) = &self.rest {
            match rest.delete_message(channel_id, message_id).await {
                Ok(()) => {
                    if let Some(q) = self.state.messages.get_mut(&channel_id) {
                        q.retain(|m| m.id != message_id);
                    }
                    self.emit_state();
                }
                Err(err) => {
                    let _ = self.event_tx.send(CoreEvent::Error(err.to_string()));
                }
            }
        }
    }

    fn stop_gateway(&mut self) {
        if let Some(tx) = self.gw_shutdown.take() {
            let _ = tx.send(true);
        }
    }

    fn emit_state(&self) {
        let _ = self
            .event_tx
            .send(CoreEvent::StateUpdated(Box::new(self.state.clone())));
    }
}

fn build_demo_state() -> AppState {
    let me = User {
        id: Snowflake::new(1001),
        username: "nox1s".to_string(),
        discriminator: None,
        global_name: Some("Nox1s".to_string()),
        avatar: None,
        bot: false,
    };
    let ferris = User {
        id: Snowflake::new(1002),
        username: "ferris".to_string(),
        discriminator: None,
        global_name: Some("Ferris the Crab".to_string()),
        avatar: None,
        bot: false,
    };
    let bot = User {
        id: Snowflake::new(1003),
        username: "noxcord_bot".to_string(),
        discriminator: None,
        global_name: Some("NoxCord System".to_string()),
        avatar: None,
        bot: true,
    };

    let guild_id = Snowflake::new(2001);
    let general_id = Snowflake::new(3001);
    let dev_id = Snowflake::new(3002);
    let voice_id = Snowflake::new(3003);
    let dm_id = Snowflake::new(4001);

    let guild = Guild {
        id: guild_id,
        name: "NoxCord HQ".to_string(),
        icon: None,
        owner_id: Some(me.id),
        channels: vec![
            Channel {
                id: Snowflake::new(3000),
                kind: ChannelType::GuildCategory,
                guild_id: Some(guild_id),
                name: Some("ТЕКСТОВЫЕ КАНАЛЫ".to_string()),
                topic: None,
                position: 0,
                parent_id: None,
                last_message_id: None,
                recipients: Vec::new(),
            },
            Channel {
                id: general_id,
                kind: ChannelType::GuildText,
                guild_id: Some(guild_id),
                name: Some("general".to_string()),
                topic: Some("Нативный Discord клиент на Rust без Electron".to_string()),
                position: 1,
                parent_id: Some(Snowflake::new(3000)),
                last_message_id: None,
                recipients: Vec::new(),
            },
            Channel {
                id: dev_id,
                kind: ChannelType::GuildText,
                guild_id: Some(guild_id),
                name: Some("rust-dev".to_string()),
                topic: Some("Обсуждение iced, tokio и Discord Gateway v10".to_string()),
                position: 2,
                parent_id: Some(Snowflake::new(3000)),
                last_message_id: None,
                recipients: Vec::new(),
            },
            Channel {
                id: voice_id,
                kind: ChannelType::GuildVoice,
                guild_id: Some(guild_id),
                name: Some("Голосовой (v0.3)".to_string()),
                topic: None,
                position: 3,
                parent_id: None,
                last_message_id: None,
                recipients: Vec::new(),
            },
        ],
        roles: Vec::new(),
        members: vec![
            Member {
                user: Some(me.clone()),
                nick: None,
                roles: Vec::new(),
            },
            Member {
                user: Some(ferris.clone()),
                nick: None,
                roles: Vec::new(),
            },
            Member {
                user: Some(bot.clone()),
                nick: None,
                roles: Vec::new(),
            },
        ],
    };

    let dm = Channel {
        id: dm_id,
        kind: ChannelType::Dm,
        guild_id: None,
        name: None,
        topic: None,
        position: 0,
        parent_id: None,
        last_message_id: None,
        recipients: vec![ferris.clone()],
    };

    let mut state = AppState {
        demo_mode: true,
        connection_status: GatewayStatus::Connected,
        current_user: Some(me.clone()),
        selected_guild: Some(guild_id),
        selected_channel: Some(general_id),
        dm_channels: vec![dm],
        ..AppState::default()
    };

    state.upsert_guild(guild);
    state.users.insert(me.id, me);
    state.users.insert(ferris.id, ferris.clone());
    state.users.insert(bot.id, bot.clone());

    state.upsert_message(Message {
        id: Snowflake::new(5001),
        channel_id: general_id,
        guild_id: Some(guild_id),
        author: bot,
        content: "Добро пожаловать в NoxCord (Демо-режим)! Никакого Electron — чистый Rust + iced."
            .to_string(),
        timestamp: "2026-12-07T16:00:00Z".to_string(),
        edited_timestamp: None,
        attachments: Vec::new(),
        embeds: Vec::new(),
        reactions: Vec::new(),
        message_reference: None,
        nonce: None,
        pending: false,
    });
    state.upsert_message(Message {
        id: Snowflake::new(5002),
        channel_id: general_id,
        guild_id: Some(guild_id),
        author: ferris,
        content: "Попробуй отправить сообщение ниже, переключить тему в настройках или выбрать другой канал!"
            .to_string(),
        timestamp: "2026-12-07T16:01:00Z".to_string(),
        edited_timestamp: None,
        attachments: Vec::new(),
        embeds: Vec::new(),
        reactions: Vec::new(),
        message_reference: None,
        nonce: None,
        pending: false,
    });

    state
}
