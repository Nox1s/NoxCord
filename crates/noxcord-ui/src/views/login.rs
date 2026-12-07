use crate::message::UiMessage;
use crate::theme::{accent_button_style, card_style, ghost_button_style, input_style, NoxPalette};
use iced::widget::{button, checkbox, column, container, row, text, text_input, Space};
use iced::{Alignment, Element, Length};

pub fn view<'a>(
    palette: NoxPalette,
    token_input: &'a str,
    remember_token: bool,
    proxy_enabled: bool,
    proxy_url: &'a str,
    auth_error: Option<&'a str>,
    connecting: bool,
) -> Element<'a, UiMessage> {
    let title = text("NoxCord").size(30).color(palette.text_primary);
    let subtitle = text("Нативный Discord-клиент на Rust (без Electron)")
        .size(14)
        .color(palette.text_secondary);

    let token_field = text_input("Вставьте ваш Discord токен...", token_input)
        .on_input(UiMessage::TokenInputChanged)
        .on_submit(UiMessage::SubmitLogin)
        .secure(true)
        .padding(10)
        .style(input_style(palette));

    let remember_cb = checkbox("Сохранить токен в системном Keyring", remember_token)
        .on_toggle(UiMessage::ToggleRememberToken);

    let proxy_cb = checkbox("Использовать HTTP / SOCKS5 прокси", proxy_enabled)
        .on_toggle(UiMessage::ToggleProxyEnabled);

    let mut form = column![
        title,
        subtitle,
        Space::with_height(12),
        text("Токен авторизации").size(13).color(palette.text_secondary),
        token_field,
        remember_cb,
        Space::with_height(8),
        proxy_cb,
    ]
    .spacing(8);

    if proxy_enabled {
        let proxy_input = text_input("socks5://127.0.0.1:1080 или http://host:port", proxy_url)
            .on_input(UiMessage::ProxyUrlChanged)
            .padding(10)
            .style(input_style(palette));
        form = form.push(proxy_input);
    }

    if let Some(err) = auth_error {
        form = form.push(
            container(text(err).size(13).color(palette.danger))
                .padding(8)
                .width(Length::Fill)
                .style(card_style(palette.rail_bg, palette.danger, 6.0)),
        );
    }

    let login_label = if connecting {
        "Подключение..."
    } else {
        "Войти"
    };

    let login_btn = button(
        text(login_label)
            .size(15)
            .align_x(iced::alignment::Horizontal::Center),
    )
    .width(Length::Fill)
    .padding(10)
    .style(accent_button_style(palette))
    .on_press_maybe((!connecting).then_some(UiMessage::SubmitLogin));

    let demo_btn = button(
        text("Запустить Демо-режим (без токена)")
            .size(14)
            .align_x(iced::alignment::Horizontal::Center),
    )
    .width(Length::Fill)
    .padding(10)
    .style(ghost_button_style(palette, false))
    .on_press(UiMessage::EnterDemoMode);

    let warning = text(
        "Предупреждение: сторонние клиенты с пользовательским токеном находятся в серой зоне Discord ToS.",
    )
    .size(11)
    .color(palette.text_muted);

    form = form
        .push(Space::with_height(8))
        .push(row![login_btn].width(Length::Fill))
        .push(demo_btn)
        .push(Space::with_height(4))
        .push(warning);

    let card = container(form)
        .width(Length::Fixed(440.0))
        .padding(28)
        .style(card_style(palette.sidebar_bg, palette.border, 12.0));

    container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(crate::theme::panel_style(palette.rail_bg))
        .align_y(Alignment::Center)
        .into()
}
