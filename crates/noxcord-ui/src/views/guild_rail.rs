use crate::message::UiMessage;
use crate::theme::{guild_icon_button_style, panel_style, NoxPalette};
use iced::widget::{button, column, container, horizontal_rule, scrollable, text};
use iced::{Alignment, Element, Length};
use noxcord_core::AppState;

pub fn view<'a>(palette: NoxPalette, state: &'a AppState) -> Element<'a, UiMessage> {
    let dm_active = state.selected_guild.is_none();
    let dm_button = button(
        text("DM")
            .size(15)
            .align_x(iced::alignment::Horizontal::Center),
    )
    .width(Length::Fixed(48.0))
    .height(Length::Fixed(48.0))
    .style(guild_icon_button_style(palette, dm_active))
    .on_press(UiMessage::SelectGuild(None));

    let mut guild_col = column![dm_button, horizontal_rule(1)]
        .spacing(10)
        .align_x(Alignment::Center)
        .padding([12, 8]);

    for (guild_id, gs) in &state.guilds {
        let active = state.selected_guild == Some(*guild_id);
        let label = gs.guild.initials();
        let btn = button(
            text(label)
                .size(15)
                .align_x(iced::alignment::Horizontal::Center),
        )
        .width(Length::Fixed(48.0))
        .height(Length::Fixed(48.0))
        .style(guild_icon_button_style(palette, active))
        .on_press(UiMessage::SelectGuild(Some(*guild_id)));
        guild_col = guild_col.push(btn);
    }

    container(scrollable(guild_col).height(Length::Fill))
        .width(Length::Fixed(72.0))
        .height(Length::Fill)
        .style(panel_style(palette.rail_bg))
        .into()
}
