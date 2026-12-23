use iced::widget::{button, container, pick_list, slider, text_input, toggler};
use iced::{Border, Color, Shadow, Theme, Vector};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppTheme {
    Dark,
    Light,
}

impl AppTheme {
    pub fn toggle(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Dark => "Light",
            Self::Light => "Dark",
        }
    }

    pub fn iced_theme(self) -> Theme {
        match self {
            Self::Dark => Theme::Dark,
            Self::Light => Theme::Light,
        }
    }

    pub fn palette(self) -> Palette {
        match self {
            Self::Dark => Palette {
                bg: Color::from_rgb8(13, 15, 20),
                card: Color::from_rgb8(22, 26, 34),
                card_border: Color::from_rgba(1.0, 1.0, 1.0, 0.07),
                surface_alt: Color::from_rgb8(31, 36, 48),
                surface_hover: Color::from_rgb8(42, 49, 64),
                text: Color::from_rgb8(239, 243, 248),
                text_muted: Color::from_rgb8(148, 160, 178),
                accent: Color::from_rgb8(56, 189, 248),
                accent_soft: Color::from_rgba(0.22, 0.74, 0.97, 0.16),
                accent_text: Color::from_rgb8(11, 18, 28),
                success: Color::from_rgb8(52, 211, 153),
                warning: Color::from_rgb8(251, 191, 36),
                danger: Color::from_rgb8(248, 113, 113),
                shadow: Color::from_rgba(0.0, 0.0, 0.0, 0.35),
            },
            Self::Light => Palette {
                bg: Color::from_rgb8(244, 246, 250),
                card: Color::from_rgb8(255, 255, 255),
                card_border: Color::from_rgba(0.06, 0.09, 0.16, 0.08),
                surface_alt: Color::from_rgb8(235, 239, 246),
                surface_hover: Color::from_rgb8(224, 230, 240),
                text: Color::from_rgb8(17, 24, 39),
                text_muted: Color::from_rgb8(99, 111, 130),
                accent: Color::from_rgb8(2, 132, 199),
                accent_soft: Color::from_rgba(0.01, 0.52, 0.78, 0.12),
                accent_text: Color::WHITE,
                success: Color::from_rgb8(16, 163, 115),
                warning: Color::from_rgb8(217, 119, 6),
                danger: Color::from_rgb8(220, 38, 38),
                shadow: Color::from_rgba(0.06, 0.09, 0.16, 0.06),
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg: Color,
    pub card: Color,
    pub card_border: Color,
    pub surface_alt: Color,
    pub surface_hover: Color,
    pub text: Color,
    pub text_muted: Color,
    pub accent: Color,
    pub accent_soft: Color,
    pub accent_text: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
    pub shadow: Color,
}

pub fn page_bg(p: Palette) -> container::Style {
    container::Style {
        background: Some(p.bg.into()),
        text_color: Some(p.text),
        ..Default::default()
    }
}

pub fn card_style(p: Palette) -> container::Style {
    container::Style {
        background: Some(p.card.into()),
        text_color: Some(p.text),
        border: Border {
            color: p.card_border,
            width: 1.0,
            radius: 16.0.into(),
        },
        shadow: Shadow {
            color: p.shadow,
            offset: Vector::new(0.0, 4.0),
            blur_radius: 16.0,
        },
        ..Default::default()
    }
}

pub fn subcard_style(p: Palette) -> container::Style {
    container::Style {
        background: Some(p.surface_alt.into()),
        text_color: Some(p.text),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: 12.0.into(),
        },
        ..Default::default()
    }
}

pub fn status_pill_style(color: Color) -> container::Style {
    container::Style {
        background: Some(Color { a: 0.14, ..color }.into()),
        text_color: Some(color),
        border: Border {
            color: Color { a: 0.35, ..color },
            width: 1.0,
            radius: 999.0.into(),
        },
        ..Default::default()
    }
}

pub fn primary_button(p: Palette, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered => Color {
            a: 0.9,
            ..p.accent
        },
        button::Status::Pressed => Color {
            a: 0.78,
            ..p.accent
        },
        button::Status::Disabled => p.surface_alt,
        button::Status::Active => p.accent,
    };
    let text_color = if matches!(status, button::Status::Disabled) {
        p.text_muted
    } else {
        p.accent_text
    };
    button::Style {
        background: Some(bg.into()),
        text_color,
        border: Border {
            radius: 10.0.into(),
            ..Default::default()
        },
        ..Default::default()
    }
}

pub fn chip_button(p: Palette, active: bool, status: button::Status) -> button::Style {
    let bg = if active {
        match status {
            button::Status::Hovered => Color {
                a: 0.24,
                ..p.accent
            },
            _ => p.accent_soft,
        }
    } else {
        match status {
            button::Status::Hovered => p.surface_hover,
            button::Status::Pressed => p.surface_hover,
            _ => p.surface_alt,
        }
    };
    let border_color = if active {
        p.accent
    } else {
        p.card_border
    };
    let text_color = if active { p.accent } else { p.text };
    button::Style {
        background: Some(bg.into()),
        text_color,
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 10.0.into(),
        },
        ..Default::default()
    }
}

pub fn ghost_button(p: Palette, status: button::Status) -> button::Style {
    let bg = match status {
        button::Status::Hovered | button::Status::Pressed => p.surface_hover,
        _ => p.surface_alt,
    };
    button::Style {
        background: Some(bg.into()),
        text_color: p.text,
        border: Border {
            color: p.card_border,
            width: 1.0,
            radius: 10.0.into(),
        },
        ..Default::default()
    }
}

pub fn hero_card_style(p: Palette) -> container::Style {
    container::Style {
        background: Some(p.card.into()),
        text_color: Some(p.text),
        border: Border {
            color: p.card_border,
            width: 1.0,
            radius: 22.0.into(),
        },
        shadow: Shadow {
            color: p.shadow,
            offset: Vector::new(0.0, 8.0),
            blur_radius: 26.0,
        },
        ..Default::default()
    }
}

pub fn segmented_bar_style(p: Palette) -> container::Style {
    container::Style {
        background: Some(p.surface_alt.into()),
        border: Border {
            color: p.card_border,
            width: 1.0,
            radius: 12.0.into(),
        },
        ..Default::default()
    }
}

pub fn segment_button(p: Palette, active: bool, status: button::Status) -> button::Style {
    let bg = if active {
        p.card
    } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
        Color {
            a: 0.45,
            ..p.card
        }
    } else {
        Color::TRANSPARENT
    };
    let text_color = if active { p.accent } else { p.text_muted };
    button::Style {
        background: Some(bg.into()),
        text_color,
        border: Border {
            color: if active {
                p.card_border
            } else {
                Color::TRANSPARENT
            },
            width: if active { 1.0 } else { 0.0 },
            radius: 9.0.into(),
        },
        shadow: if active {
            Shadow {
                color: p.shadow,
                offset: Vector::new(0.0, 2.0),
                blur_radius: 6.0,
            }
        } else {
            Shadow::default()
        },
        ..Default::default()
    }
}

pub fn meta_chip_style(p: Palette) -> container::Style {
    container::Style {
        background: Some(p.surface_alt.into()),
        text_color: Some(p.text_muted),
        border: Border {
            color: p.card_border,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..Default::default()
    }
}

pub fn toggler_style(p: Palette, status: toggler::Status) -> toggler::Style {
    let (bg, fg) = match status {
        toggler::Status::Active { is_toggled: true }
        | toggler::Status::Hovered { is_toggled: true } => (p.accent, Color::WHITE),
        toggler::Status::Active { is_toggled: false } => (p.surface_hover, p.text_muted),
        toggler::Status::Hovered { is_toggled: false } => (p.surface_hover, p.text),
        toggler::Status::Disabled { is_toggled: true } => (p.accent_soft, p.text_muted),
        toggler::Status::Disabled { is_toggled: false } => (p.surface_alt, p.text_muted),
    };
    toggler::Style {
        background: bg.into(),
        background_border_width: 1.0,
        background_border_color: p.card_border,
        foreground: fg.into(),
        foreground_border_width: 0.0,
        foreground_border_color: Color::TRANSPARENT,
        border_radius: Some(999.0.into()),
        padding_ratio: 0.14,
        text_color: None,
    }
}

pub fn slider_style(p: Palette, status: slider::Status) -> slider::Style {
    let handle_bg = match status {
        slider::Status::Hovered | slider::Status::Dragged => Color::WHITE,
        slider::Status::Active => p.accent,
    };
    slider::Style {
        rail: slider::Rail {
            backgrounds: (p.accent.into(), p.surface_hover.into()),
            width: 4.5,
            border: Border {
                radius: 999.0.into(),
                ..Default::default()
            },
        },
        handle: slider::Handle {
            shape: slider::HandleShape::Circle { radius: 7.5 },
            background: handle_bg.into(),
            border_width: 2.0,
            border_color: p.accent,
        },
    }
}

pub fn input_style(p: Palette, status: text_input::Status) -> text_input::Style {
    let border_color = match status {
        text_input::Status::Focused { .. } => p.accent,
        text_input::Status::Hovered => Color {
            a: 0.35,
            ..p.accent
        },
        _ => p.card_border,
    };
    text_input::Style {
        background: p.surface_alt.into(),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 10.0.into(),
        },
        icon: p.text_muted,
        placeholder: p.text_muted,
        value: p.text,
        selection: p.accent_soft,
    }
}

pub fn pick_list_style(p: Palette, status: pick_list::Status) -> pick_list::Style {
    let border_color = match status {
        pick_list::Status::Hovered | pick_list::Status::Opened { .. } => p.accent,
        pick_list::Status::Active => p.card_border,
    };
    pick_list::Style {
        text_color: p.text,
        placeholder_color: p.text_muted,
        handle_color: p.text_muted,
        background: p.surface_alt.into(),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 10.0.into(),
        },
    }
}
