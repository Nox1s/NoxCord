use iced::widget::{button, container, text_input};
use iced::{Background, Border, Color, Shadow, Theme};
use noxcord_storage::ThemeName;

#[derive(Debug, Clone, Copy)]
pub struct NoxPalette {
    pub rail_bg: Color,
    pub sidebar_bg: Color,
    pub chat_bg: Color,
    pub input_bg: Color,
    pub surface_hover: Color,
    pub surface_active: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub border: Color,
    pub danger: Color,
    pub success: Color,
    pub warning: Color,
}

impl NoxPalette {
    pub fn for_theme(theme: ThemeName) -> Self {
        match theme {
            ThemeName::NoxDark => Self {
                rail_bg: Color::from_rgb8(0x1E, 0x1F, 0x22),
                sidebar_bg: Color::from_rgb8(0x2B, 0x2D, 0x31),
                chat_bg: Color::from_rgb8(0x31, 0x33, 0x38),
                input_bg: Color::from_rgb8(0x38, 0x3A, 0x40),
                surface_hover: Color::from_rgb8(0x35, 0x37, 0x3C),
                surface_active: Color::from_rgb8(0x40, 0x42, 0x49),
                accent: Color::from_rgb8(0x58, 0x65, 0xF2),
                accent_hover: Color::from_rgb8(0x47, 0x52, 0xC4),
                text_primary: Color::from_rgb8(0xF2, 0xF3, 0xF5),
                text_secondary: Color::from_rgb8(0xB5, 0xBA, 0xC1),
                text_muted: Color::from_rgb8(0x80, 0x84, 0x8E),
                border: Color::from_rgb8(0x23, 0x24, 0x28),
                danger: Color::from_rgb8(0xDA, 0x37, 0x3C),
                success: Color::from_rgb8(0x23, 0xA5, 0x5A),
                warning: Color::from_rgb8(0xF0, 0xB2, 0x32),
            },
            ThemeName::Midnight => Self {
                rail_bg: Color::from_rgb8(0x0B, 0x0C, 0x10),
                sidebar_bg: Color::from_rgb8(0x12, 0x14, 0x1A),
                chat_bg: Color::from_rgb8(0x16, 0x19, 0x21),
                input_bg: Color::from_rgb8(0x1E, 0x22, 0x2D),
                surface_hover: Color::from_rgb8(0x22, 0x27, 0x34),
                surface_active: Color::from_rgb8(0x2A, 0x30, 0x40),
                accent: Color::from_rgb8(0x72, 0x89, 0xDA),
                accent_hover: Color::from_rgb8(0x5B, 0x6E, 0xAE),
                text_primary: Color::from_rgb8(0xED, 0xF0, 0xF5),
                text_secondary: Color::from_rgb8(0xA6, 0xAE, 0xBD),
                text_muted: Color::from_rgb8(0x6D, 0x74, 0x85),
                border: Color::from_rgb8(0x1F, 0x23, 0x2E),
                danger: Color::from_rgb8(0xE0, 0x43, 0x48),
                success: Color::from_rgb8(0x2D, 0xB8, 0x6A),
                warning: Color::from_rgb8(0xF0, 0xB2, 0x32),
            },
            ThemeName::Light => Self {
                rail_bg: Color::from_rgb8(0xE3, 0xE5, 0xE8),
                sidebar_bg: Color::from_rgb8(0xF2, 0xF3, 0xF5),
                chat_bg: Color::from_rgb8(0xFF, 0xFF, 0xFF),
                input_bg: Color::from_rgb8(0xEB, 0xED, 0xEF),
                surface_hover: Color::from_rgb8(0xE0, 0xE2, 0xE6),
                surface_active: Color::from_rgb8(0xD4, 0xD7, 0xDC),
                accent: Color::from_rgb8(0x58, 0x65, 0xF2),
                accent_hover: Color::from_rgb8(0x47, 0x52, 0xC4),
                text_primary: Color::from_rgb8(0x06, 0x06, 0x07),
                text_secondary: Color::from_rgb8(0x4E, 0x50, 0x58),
                text_muted: Color::from_rgb8(0x6D, 0x6F, 0x78),
                border: Color::from_rgb8(0xCC, 0xD0, 0xD6),
                danger: Color::from_rgb8(0xDA, 0x37, 0x3C),
                success: Color::from_rgb8(0x1A, 0x8C, 0x4A),
                warning: Color::from_rgb8(0xC8, 0x8A, 0x10),
            },
        }
    }

    pub fn iced_theme(theme: ThemeName) -> Theme {
        let p = Self::for_theme(theme);
        Theme::custom(
            theme.label().to_string(),
            iced::theme::Palette {
                background: p.chat_bg,
                text: p.text_primary,
                primary: p.accent,
                success: p.success,
                danger: p.danger,
            },
        )
    }
}

pub fn panel_style(bg: Color) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(bg)),
        ..Default::default()
    }
}

pub fn card_style(bg: Color, border_color: Color, radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(Background::Color(bg)),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: radius.into(),
        },
        ..Default::default()
    }
}

pub fn accent_button_style(p: NoxPalette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered | button::Status::Pressed => p.accent_hover,
            _ => p.accent,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: Color::WHITE,
            border: Border {
                radius: 6.0.into(),
                ..Default::default()
            },
            shadow: Shadow::default(),
        }
    }
}

pub fn danger_button_style(p: NoxPalette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered | button::Status::Pressed => Color::from_rgb8(0xB8, 0x2B, 0x30),
            _ => p.danger,
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: Color::WHITE,
            border: Border {
                radius: 6.0.into(),
                ..Default::default()
            },
            shadow: Shadow::default(),
        }
    }
}

pub fn ghost_button_style(
    p: NoxPalette,
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = if active {
            Some(Background::Color(p.surface_active))
        } else {
            match status {
                button::Status::Hovered | button::Status::Pressed => {
                    Some(Background::Color(p.surface_hover))
                }
                _ => None,
            }
        };
        button::Style {
            background: bg,
            text_color: if active {
                p.text_primary
            } else {
                p.text_secondary
            },
            border: Border {
                radius: 6.0.into(),
                ..Default::default()
            },
            shadow: Shadow::default(),
        }
    }
}

pub fn guild_icon_button_style(
    p: NoxPalette,
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let (bg, radius) = if active {
            (p.accent, 14.0)
        } else {
            match status {
                button::Status::Hovered | button::Status::Pressed => (p.accent, 16.0),
                _ => (p.chat_bg, 24.0),
            }
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: if active { Color::WHITE } else { p.text_primary },
            border: Border {
                radius: radius.into(),
                ..Default::default()
            },
            shadow: Shadow::default(),
        }
    }
}

pub fn input_style(p: NoxPalette) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let border_color = match status {
            text_input::Status::Focused => p.accent,
            _ => p.border,
        };
        text_input::Style {
            background: Background::Color(p.input_bg),
            border: Border {
                color: border_color,
                width: 1.0,
                radius: 6.0.into(),
            },
            icon: p.text_muted,
            placeholder: p.text_muted,
            value: p.text_primary,
            selection: p.accent,
        }
    }
}
