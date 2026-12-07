use crate::message::UiMessage;
use crate::theme::{
    accent_button_style, card_style, danger_button_style, ghost_button_style, input_style,
    panel_style, NoxPalette,
};
use iced::widget::{
    button, checkbox, column, container, horizontal_rule, horizontal_space, row, text, text_input,
    Space,
};
use iced::{Alignment, Element, Length};
use noxcord_storage::ThemeName;

pub fn view<'a>(
    palette: NoxPalette,
    current_theme: ThemeName,
    proxy_enabled: bool,
    proxy_url: &'a str,
) -> Element<'a, UiMessage> {
    let header = row![
        text("Настройки NoxCord").size(20).color(palette.text_primary),
        horizontal_space(),
        button(text("Закрыть").size(13))
            .padding([6, 12])
            .style(ghost_button_style(palette, false))
            .on_press(UiMessage::CloseSettings),
    ]
    .align_y(Alignment::Center);

    let mut theme_row = row![].spacing(8);
    for t in ThemeName::ALL {
        let active = t == current_theme;
        let btn = if active {
            button(text(t.label()).size(13))
                .padding([8, 14])
                .style(accent_button_style(palette))
                .on_press(UiMessage::SelectTheme(t))
        } else {
            button(text(t.label()).size(13))
                .padding([8, 14])
                .style(ghost_button_style(palette, false))
                .on_press(UiMessage::SelectTheme(t))
        };
        theme_row = theme_row.push(btn);
    }

    let proxy_cb = checkbox("Включить прокси (HTTP / SOCKS5)", proxy_enabled)
        .on_toggle(UiMessage::ToggleProxyEnabled);

    let proxy_input = text_input("socks5://127.0.0.1:1080", proxy_url)
        .on_input(UiMessage::ProxyUrlChanged)
        .padding(8)
        .style(input_style(palette));

    let actions = row![
        button(text("Выйти из аккаунта").size(14))
            .padding([8, 14])
            .style(danger_button_style(palette))
            .on_press(UiMessage::Logout),
        horizontal_space(),
        button(text("Сохранить").size(14))
            .padding([8, 18])
            .style(accent_button_style(palette))
            .on_press(UiMessage::SaveSettings),
    ]
    .align_y(Alignment::Center);

    let modal_content = column![
        header,
        horizontal_rule(1),
        text("Тема оформления").size(14).color(palette.text_secondary),
        theme_row,
        Space::with_height(10),
        text("Сеть и прокси").size(14).color(palette.text_secondary),
        proxy_cb,
        proxy_input,
        Space::with_height(16),
        horizontal_rule(1),
        actions,
    ]
    .spacing(10);

    let card = container(modal_content)
        .width(Length::Fixed(520.0))
        .padding(24)
        .style(card_style(palette.sidebar_bg, palette.border, 12.0));

    container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(panel_style(palette.rail_bg))
        .into()
}
