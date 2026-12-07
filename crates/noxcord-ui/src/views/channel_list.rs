use crate::message::UiMessage;
use crate::theme::{ghost_button_style, panel_style, NoxPalette};
use iced::widget::{
    button, column, container, horizontal_rule, horizontal_space, row, scrollable, text,
};
use iced::{Alignment, Element, Length, Padding};
use noxcord_core::AppState;
use noxcord_model::{ChannelType, GatewayStatus};

pub fn view<'a>(palette: NoxPalette, state: &'a AppState) -> Element<'a, UiMessage> {
    let header_title = match state.selected_guild {
        Some(gid) => state
            .guilds
            .get(&gid)
            .map(|g| g.guild.name.as_str())
            .unwrap_or("Сервер"),
        None => "Личные сообщения",
    };

    let header = container(text(header_title).size(16).color(palette.text_primary))
        .padding([14, 14])
        .width(Length::Fill);

    let mut list = column![].spacing(4).padding([8, 8]);

    if let Some(gid) = state.selected_guild {
        if let Some(gs) = state.guilds.get(&gid) {
            for ch in &gs.channels {
                match ch.kind {
                    ChannelType::GuildCategory => {
                        let cat_name = ch.display_name().to_uppercase();
                        list = list.push(
                            container(text(cat_name).size(11).color(palette.text_muted)).padding(
                                Padding {
                                    top: 10.0,
                                    right: 6.0,
                                    bottom: 2.0,
                                    left: 6.0,
                                },
                            ),
                        );
                    }
                    kind if kind.is_text_like() => {
                        let active = state.selected_channel == Some(ch.id);
                        let label = format!("# {}", ch.display_name());
                        let btn = button(text(label).size(14))
                            .width(Length::Fill)
                            .padding([6, 8])
                            .style(ghost_button_style(palette, active))
                            .on_press(UiMessage::SelectChannel(ch.id));
                        list = list.push(btn);
                    }
                    kind if kind.is_voice_like() => {
                        let label = format!("🔊 {}", ch.display_name());
                        list = list.push(
                            container(text(label).size(13).color(palette.text_muted))
                                .padding([6, 8]),
                        );
                    }
                    _ => {}
                }
            }
        }
    } else {
        for dm in &state.dm_channels {
            let active = state.selected_channel == Some(dm.id);
            let label = format!("@ {}", dm.display_name());
            let btn = button(text(label).size(14))
                .width(Length::Fill)
                .padding([6, 8])
                .style(ghost_button_style(palette, active))
                .on_press(UiMessage::SelectChannel(dm.id));
            list = list.push(btn);
        }
    }

    let user_name = state
        .current_user
        .as_ref()
        .map(|u| u.display_name().to_string())
        .unwrap_or_else(|| "Не в сети".to_string());

    let status_color = match state.connection_status {
        GatewayStatus::Connected => palette.success,
        GatewayStatus::Connecting
        | GatewayStatus::Handshaking
        | GatewayStatus::Resuming
        | GatewayStatus::Reconnecting => palette.warning,
        GatewayStatus::Disconnected => palette.danger,
    };

    let status_text = if state.demo_mode {
        "Демо-режим"
    } else {
        state.connection_status.label()
    };

    let user_info = column![
        text(user_name).size(14).color(palette.text_primary),
        text(status_text).size(11).color(status_color),
    ]
    .spacing(2);

    let settings_btn = button(text("Настр.").size(12))
        .padding([6, 8])
        .style(ghost_button_style(palette, false))
        .on_press(UiMessage::OpenSettings);

    let user_panel = container(
        row![user_info, horizontal_space(), settings_btn]
            .align_y(Alignment::Center)
            .spacing(8),
    )
    .padding([10, 12])
    .width(Length::Fill)
    .style(panel_style(palette.rail_bg));

    let sidebar = column![
        header,
        horizontal_rule(1),
        scrollable(list).height(Length::Fill),
        user_panel,
    ]
    .height(Length::Fill);

    container(sidebar)
        .width(Length::Fixed(240.0))
        .height(Length::Fill)
        .style(panel_style(palette.sidebar_bg))
        .into()
}
