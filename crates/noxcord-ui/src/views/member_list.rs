use crate::message::UiMessage;
use crate::theme::{panel_style, NoxPalette};
use iced::widget::{column, container, scrollable, text};
use iced::{Element, Length};
use noxcord_core::AppState;

pub fn view<'a>(palette: NoxPalette, state: &'a AppState) -> Element<'a, UiMessage> {
    let mut list = column![text("УЧАСТНИКИ").size(11).color(palette.text_muted)]
        .spacing(8)
        .padding([14, 12]);

    if let Some(gid) = state.selected_guild {
        if let Some(gs) = state.guilds.get(&gid) {
            if gs.members.is_empty() {
                list = list.push(
                    text("Список участников загружается...")
                        .size(12)
                        .color(palette.text_muted),
                );
            } else {
                for member in &gs.members {
                    let name = member.display_name().to_string();
                    list = list.push(text(name).size(14).color(palette.text_secondary));
                }
            }
        }
    } else {
        for user in state.users.values() {
            list = list.push(
                text(user.display_name().to_string())
                    .size(14)
                    .color(palette.text_secondary),
            );
        }
    }

    container(scrollable(list).height(Length::Fill))
        .width(Length::Fixed(220.0))
        .height(Length::Fill)
        .style(panel_style(palette.sidebar_bg))
        .into()
}
