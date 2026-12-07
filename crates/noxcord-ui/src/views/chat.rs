use crate::message::UiMessage;
use crate::theme::{accent_button_style, card_style, ghost_button_style, input_style, panel_style, NoxPalette};
use iced::widget::{
    button, column, container, horizontal_rule, horizontal_space, row, scrollable, text,
    text_input, Space,
};
use iced::{Alignment, Element, Length};
use noxcord_core::AppState;

pub fn view<'a>(
    palette: NoxPalette,
    state: &'a AppState,
    draft: &'a str,
    show_member_list: bool,
    banner_error: Option<&'a str>,
) -> Element<'a, UiMessage> {
    let channel = state.selected_channel_ref();
    let header_name = channel
        .map(|c| format!("# {}", c.display_name()))
        .unwrap_or_else(|| "Выберите канал".to_string());
    let topic = channel
        .and_then(|c| c.topic.as_deref())
        .filter(|t| !t.is_empty());

    let mut header_row = row![text(header_name).size(16).color(palette.text_primary)]
        .spacing(12)
        .align_y(Alignment::Center);

    if let Some(t) = topic {
        header_row = header_row.push(text(t).size(12).color(palette.text_muted));
    }

    let members_toggle = button(text(if show_member_list {
        "Скрыть участников"
    } else {
        "Участники"
    })
    .size(12))
    .padding([6, 10])
    .style(ghost_button_style(palette, show_member_list))
    .on_press(UiMessage::ToggleMemberList);

    header_row = header_row.push(horizontal_space()).push(members_toggle);

    let header = container(header_row)
        .padding([12, 16])
        .width(Length::Fill);

    let mut feed = column![].spacing(10).padding([12, 16]);

    if let Some(err) = banner_error {
        let banner = container(
            row![
                text(err).size(13).color(palette.danger),
                horizontal_space(),
                button(text("Закрыть").size(12))
                    .style(ghost_button_style(palette, false))
                    .on_press(UiMessage::DismissBanner)
            ]
            .align_y(Alignment::Center),
        )
        .padding([8, 12])
        .width(Length::Fill)
        .style(card_style(palette.rail_bg, palette.danger, 6.0));
        feed = feed.push(banner);
    }

    if let Some(channel_id) = state.selected_channel {
        let load_more = button(text("Загрузить ранние сообщения").size(12))
            .padding([4, 10])
            .style(ghost_button_style(palette, false))
            .on_press(UiMessage::LoadOlderMessages);
        feed = feed.push(load_more);

        let my_id = state.current_user.as_ref().map(|u| u.id);
        if let Some(msgs) = state.messages.get(&channel_id) {
            for msg in msgs {
                let author_label = msg.author.display_name().to_string();
                let time_short = format_short_time(&msg.timestamp);
                let mut meta = row![
                    text(author_label).size(14).color(palette.text_primary),
                    text(time_short).size(11).color(palette.text_muted),
                ]
                .spacing(8)
                .align_y(Alignment::Center);

                if msg.pending {
                    meta = meta.push(text("отправка...").size(11).color(palette.warning));
                } else if msg.edited_timestamp.is_some() {
                    meta = meta.push(text("(ред.)").size(11).color(palette.text_muted));
                }

                if Some(msg.author.id) == my_id && !msg.pending {
                    let del_btn = button(text("×").size(12))
                        .padding([0, 6])
                        .style(ghost_button_style(palette, false))
                        .on_press(UiMessage::DeleteMessage(msg.id));
                    meta = meta.push(horizontal_space()).push(del_btn);
                }

                let body_color = if msg.pending {
                    palette.text_muted
                } else {
                    palette.text_secondary
                };

                let mut msg_col = column![meta, text(&msg.content).size(14).color(body_color)]
                    .spacing(3);

                for att in &msg.attachments {
                    msg_col = msg_col.push(
                        text(format!("[Вложение: {} ({} Б)]", att.filename, att.size))
                            .size(12)
                            .color(palette.accent),
                    );
                }

                for embed in &msg.embeds {
                    let embed_title = embed.title.as_deref().unwrap_or("Embed");
                    let embed_desc = embed.description.as_deref().unwrap_or("");
                    msg_col = msg_col.push(
                        container(
                            column![
                                text(embed_title).size(13).color(palette.text_primary),
                                text(embed_desc).size(12).color(palette.text_secondary),
                            ]
                            .spacing(4),
                        )
                        .padding(8)
                        .style(card_style(palette.sidebar_bg, palette.accent, 6.0)),
                    );
                }

                feed = feed.push(msg_col);
            }
        } else {
            feed = feed.push(
                text("В этом канале пока нет сообщений.")
                    .size(14)
                    .color(palette.text_muted),
            );
        }
    } else {
        feed = feed.push(
            text("Выберите сервер и канал слева, чтобы начать общение.")
                .size(14)
                .color(palette.text_muted),
        );
    }

    let typing_line = state
        .selected_channel
        .map(|cid| state.active_typing_names(cid))
        .unwrap_or_default();

    let typing_widget: Element<'a, UiMessage> = if typing_line.is_empty() {
        Space::with_height(4).into()
    } else {
        container(
            text(format!("{} печатает...", typing_line.join(", ")))
                .size(12)
                .color(palette.text_muted),
        )
        .padding([2, 16])
        .into()
    };

    let placeholder = channel
        .map(|c| format!("Написать в #{}", c.display_name()))
        .unwrap_or_else(|| "Выберите канал...".to_string());

    let input = text_input(&placeholder, draft)
        .on_input(UiMessage::DraftChanged)
        .on_submit(UiMessage::SendMessage)
        .padding(10)
        .style(input_style(palette));

    let send_btn = button(text("Отправить").size(14))
        .padding([10, 16])
        .style(accent_button_style(palette))
        .on_press_maybe(
            (state.selected_channel.is_some() && !draft.trim().is_empty())
                .then_some(UiMessage::SendMessage),
        );

    let composer = container(
        row![input, send_btn]
            .spacing(8)
            .align_y(Alignment::Center),
    )
    .padding([10, 16]);

    let chat_col = column![
        header,
        horizontal_rule(1),
        scrollable(feed).height(Length::Fill),
        typing_widget,
        composer,
    ]
    .height(Length::Fill);

    container(chat_col)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(panel_style(palette.chat_bg))
        .into()
}

fn format_short_time(iso: &str) -> String {
    if iso.len() >= 16 {
        iso[11..16].to_string()
    } else {
        iso.to_string()
    }
}
