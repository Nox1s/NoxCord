use crate::message::UiMessage;
use crate::theme::NoxPalette;
use crate::views;
use iced::futures::SinkExt;
use iced::widget::row;
use iced::{Element, Length, Subscription, Task, Theme};
use noxcord_core::{AppState, CoreCommand, CoreEvent, NoxCore};
use noxcord_model::SecretToken;
use noxcord_storage::{AppConfig, ProxyConfig};
use tokio::sync::mpsc;

pub struct NoxCordApp {
    config: AppConfig,
    core_tx: Option<mpsc::UnboundedSender<CoreCommand>>,
    state: AppState,
    logged_in: bool,
    connecting: bool,

    // Form & UI state
    token_input: String,
    remember_token: bool,
    proxy_enabled: bool,
    proxy_url: String,
    draft: String,
    auth_error: Option<String>,
    banner_error: Option<String>,
    show_settings: bool,
}

impl NoxCordApp {
    pub fn new(config: AppConfig) -> (Self, Task<UiMessage>) {
        let proxy_enabled = config.proxy.enabled;
        let proxy_url = config.proxy.url.clone();
        (
            Self {
                config,
                core_tx: None,
                state: AppState::default(),
                logged_in: false,
                connecting: false,
                token_input: String::new(),
                remember_token: true,
                proxy_enabled,
                proxy_url,
                draft: String::new(),
                auth_error: None,
                banner_error: None,
                show_settings: false,
            },
            Task::none(),
        )
    }

    pub fn title(&self) -> String {
        if let Some(ch) = self.state.selected_channel_ref() {
            format!("NoxCord — #{}", ch.display_name())
        } else {
            "NoxCord".to_string()
        }
    }

    pub fn theme(&self) -> Theme {
        NoxPalette::iced_theme(self.config.theme)
    }

    pub fn subscription(&self) -> Subscription<UiMessage> {
        Subscription::run(core_event_stream)
    }

    pub fn update(&mut self, message: UiMessage) -> Task<UiMessage> {
        match message {
            UiMessage::CoreReady(tx) => {
                self.core_tx = Some(tx);
            }
            UiMessage::CoreEvent(event) => match event {
                CoreEvent::StateUpdated(new_state) => {
                    self.state = *new_state;
                    self.logged_in = self.state.current_user.is_some();
                    self.connecting = false;
                    self.auth_error = None;
                }
                CoreEvent::ConnectionStatusChanged(status) => {
                    self.state.connection_status = status;
                }
                CoreEvent::AuthError(err) => {
                    self.connecting = false;
                    self.auth_error = Some(err);
                }
                CoreEvent::Error(err) => {
                    self.banner_error = Some(err);
                }
                CoreEvent::MediaLoaded { .. } => {}
                CoreEvent::LoggedOut => {
                    self.logged_in = false;
                    self.connecting = false;
                    self.show_settings = false;
                    self.state = AppState::default();
                    self.token_input.clear();
                    self.draft.clear();
                }
            },
            UiMessage::TokenInputChanged(val) => {
                self.token_input = val;
            }
            UiMessage::ToggleRememberToken(val) => {
                self.remember_token = val;
            }
            UiMessage::ToggleProxyEnabled(val) => {
                self.proxy_enabled = val;
            }
            UiMessage::ProxyUrlChanged(val) => {
                self.proxy_url = val;
            }
            UiMessage::SubmitLogin => {
                self.auth_error = None;
                self.connecting = true;
                let proxy = ProxyConfig {
                    enabled: self.proxy_enabled,
                    url: self.proxy_url.clone(),
                };
                self.send_core(CoreCommand::Login {
                    token: SecretToken::new(self.token_input.clone()),
                    proxy,
                    remember: self.remember_token,
                });
            }
            UiMessage::EnterDemoMode => {
                self.auth_error = None;
                self.send_core(CoreCommand::LoginDemo);
            }
            UiMessage::SelectGuild(gid) => {
                self.send_core(CoreCommand::SelectGuild(gid));
            }
            UiMessage::SelectChannel(cid) => {
                self.send_core(CoreCommand::SelectChannel(cid));
            }
            UiMessage::LoadOlderMessages => {
                if let Some(cid) = self.state.selected_channel {
                    self.send_core(CoreCommand::LoadOlderMessages(cid));
                }
            }
            UiMessage::DraftChanged(val) => {
                self.draft = val;
            }
            UiMessage::SendMessage => {
                if let Some(cid) = self.state.selected_channel {
                    let content = std::mem::take(&mut self.draft);
                    if !content.trim().is_empty() {
                        self.send_core(CoreCommand::SendMessage {
                            channel_id: cid,
                            content,
                        });
                    }
                }
            }
            UiMessage::DeleteMessage(mid) => {
                if let Some(cid) = self.state.selected_channel {
                    self.send_core(CoreCommand::DeleteMessage {
                        channel_id: cid,
                        message_id: mid,
                    });
                }
            }
            UiMessage::ToggleMemberList => {
                self.config.show_member_list = !self.config.show_member_list;
                self.send_core(CoreCommand::UpdateConfig(self.config.clone()));
            }
            UiMessage::OpenSettings => {
                self.show_settings = true;
            }
            UiMessage::CloseSettings => {
                self.show_settings = false;
            }
            UiMessage::SelectTheme(theme) => {
                self.config.theme = theme;
                self.send_core(CoreCommand::UpdateConfig(self.config.clone()));
            }
            UiMessage::SaveSettings => {
                self.config.proxy = ProxyConfig {
                    enabled: self.proxy_enabled,
                    url: self.proxy_url.clone(),
                };
                self.send_core(CoreCommand::UpdateConfig(self.config.clone()));
                self.show_settings = false;
            }
            UiMessage::Logout => {
                self.send_core(CoreCommand::Logout);
            }
            UiMessage::DismissBanner => {
                self.banner_error = None;
            }
        }
        Task::none()
    }

    pub fn view(&self) -> Element<'_, UiMessage> {
        let palette = NoxPalette::for_theme(self.config.theme);

        if !self.logged_in {
            return views::login::view(
                palette,
                &self.token_input,
                self.remember_token,
                self.proxy_enabled,
                &self.proxy_url,
                self.auth_error.as_deref(),
                self.connecting,
            );
        }

        if self.show_settings {
            return views::settings::view(
                palette,
                self.config.theme,
                self.proxy_enabled,
                &self.proxy_url,
            );
        }

        let mut layout = row![
            views::guild_rail::view(palette, &self.state),
            views::channel_list::view(palette, &self.state),
            views::chat::view(
                palette,
                &self.state,
                &self.draft,
                self.config.show_member_list,
                self.banner_error.as_deref(),
            ),
        ]
        .width(Length::Fill)
        .height(Length::Fill);

        if self.config.show_member_list {
            layout = layout.push(views::member_list::view(palette, &self.state));
        }

        layout.into()
    }

    fn send_core(&self, cmd: CoreCommand) {
        if let Some(tx) = &self.core_tx {
            let _ = tx.send(cmd);
        }
    }
}

fn core_event_stream() -> impl iced::futures::Stream<Item = UiMessage> {
    iced::stream::channel(64, |mut output| async move {
        let config = AppConfig::load_default().unwrap_or_default();
        let (event_tx, mut event_rx) = mpsc::unbounded_channel();
        let cmd_tx = NoxCore::spawn(config, event_tx);

        let _ = output.send(UiMessage::CoreReady(cmd_tx)).await;

        while let Some(event) = event_rx.recv().await {
            if output.send(UiMessage::CoreEvent(event)).await.is_err() {
                break;
            }
        }
    })
}
