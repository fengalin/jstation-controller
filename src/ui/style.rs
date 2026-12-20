//! Custom styles for iced 0.13+ closure-based widget styling.
//!
//! Since iced 0.13, widgets are styled with `.style(impl Fn(&Theme, Status) -> Style)`
//! and the built-in appearances are plain functions (e.g. `button::primary`).

use iced::{
    widget::{button, checkbox, container, progress_bar, radio, toggler},
    Background, Border, Color, Theme,
};

pub fn background_style(theme: &Theme) -> container::Style {
    let mut style = container::transparent(theme);
    if matches!(theme, Theme::Light) {
        style.background = Some(Background::Color(Color::from_rgb(0.98, 0.99, 0.99)));
    }
    style
}

#[derive(Clone, Copy)]
pub enum Button {
    Default,
    Active,
    ModalClose,
    ListItem,
    ListItemSelected,
}

impl Button {
    /// Returns a styling closure usable with the widget `.style()` method.
    pub fn style_fn(self) -> impl Fn(&Theme, button::Status) -> button::Style {
        move |theme, status| self.style(theme, status)
    }

    fn style(self, theme: &Theme, status: button::Status) -> button::Style {
        use button::Status;

        if matches!(status, Status::Disabled) {
            // Dim the active appearance, like iced's own button styles do
            let style = self.style(theme, Status::Active);

            return button::Style {
                background: style
                    .background
                    .map(|background| background.scale_alpha(0.5)),
                text_color: style.text_color.scale_alpha(0.5),
                ..style
            };
        }

        let base = button::primary(theme, status);
        let hovered = matches!(status, Status::Hovered);

        match self {
            Button::Default => button::Style {
                background: Some(Background::Color(match theme {
                    Theme::Dark if hovered => Color::from_rgb(0.3, 0.3, 0.3),
                    Theme::Dark => Color::from_rgb(0.2, 0.2, 0.2),
                    Theme::Light if hovered => Color::from_rgb(0.5, 0.5, 0.5),
                    Theme::Light => Color::from_rgb(0.7, 0.7, 0.7),
                    _ => return base,
                })),
                text_color: Color::WHITE,
                ..base
            },
            Button::ListItem => button::Style {
                background: Some(Background::Color(match theme {
                    Theme::Dark if hovered => Color::from_rgb(0.2, 0.2, 0.2),
                    Theme::Dark => Color::from_rgb(0.1, 0.1, 0.1),
                    Theme::Light if hovered => Color::from_rgb(0.7, 0.7, 0.7),
                    Theme::Light => Color::from_rgb(0.97, 0.98, 0.98),
                    _ => return base,
                })),
                text_color: match theme {
                    Theme::Dark if hovered => Color::from_rgb(0.6, 0.6, 0.65),
                    Theme::Dark => Color::from_rgb(0.7, 0.7, 0.75),
                    Theme::Light if hovered => Color::from_rgb(0.35, 0.3, 0.3),
                    Theme::Light => Color::from_rgb(0.45, 0.4, 0.4),
                    _ => return base,
                },
                ..base
            },
            Button::ListItemSelected | Button::Active => button::Style {
                background: Some(Background::Color(if hovered {
                    Color::from_rgb(0.75, 0.0, 0.0)
                } else {
                    Color::from_rgb(0.55, 0.0, 0.0)
                })),
                text_color: if hovered {
                    Color::WHITE
                } else {
                    Color::from_rgb(0.9, 0.9, 0.95)
                },
                ..base
            },
            Button::ModalClose => button::Style {
                background: if hovered {
                    Some(Background::Color(match theme {
                        Theme::Dark => Color::from_rgb(0.2, 0.2, 0.2),
                        Theme::Light => Color::from_rgb(0.8, 0.8, 0.8),
                        _ => return base,
                    }))
                } else {
                    None
                },
                text_color: match theme {
                    Theme::Dark => Color::from_rgb(0.7, 0.7, 0.75),
                    Theme::Light => Color::from_rgb(0.25, 0.2, 0.2),
                    _ => return base,
                },
                border: if hovered {
                    base.border.rounded(20.0)
                } else {
                    base.border
                },
                ..base
            },
        }
    }
}

pub fn checkbox_style(theme: &Theme, status: checkbox::Status) -> checkbox::Style {
    use checkbox::Status;

    const BORDER_COLOR: Color = Color::from_rgb(0.5, 0.5, 0.55);

    let base = checkbox::primary(theme, status);

    let mut style = checkbox::Style {
        background: Background::Color(Color::TRANSPARENT),
        border: Border {
            color: BORDER_COLOR,
            ..base.border
        },
        icon_color: match theme {
            Theme::Light => Color::from_rgb(0.5, 0.5, 0.55),
            _ => base.icon_color,
        },
        ..base
    };

    if let Status::Hovered { .. } = status {
        style.background = Background::Color(match theme {
            Theme::Dark => Color::from_rgb8(101, 101, 102),
            Theme::Light => Color::from_rgb8(202, 201, 201),
            _ => return base,
        });
    }

    style
}

pub fn dsp_container_style(theme: &Theme) -> container::Style {
    let base = container::transparent(theme);

    let color = match theme {
        Theme::Dark => Color::from_rgb(0.28, 0.28, 0.3),
        Theme::Light => Color::from_rgb(0.925, 0.92, 0.92),
        _ => return base,
    };

    container::Style {
        background: Some(Background::Color(color)),
        border: Border {
            color,
            ..base.border
        }
        .rounded(4.0),
        ..base
    }
}

pub fn radio_style(theme: &Theme, status: radio::Status) -> radio::Style {
    use radio::Status;

    const BORDER_COLOR: Color = Color::from_rgb(0.5, 0.5, 0.55);

    let base = radio::default(theme, status);

    let mut style = radio::Style {
        background: Background::Color(Color::TRANSPARENT),
        dot_color: BORDER_COLOR,
        border_color: BORDER_COLOR,
        ..base
    };

    if let Status::Hovered { .. } = status {
        style.background = Background::Color(match theme {
            Theme::Dark => Color::from_rgb8(101, 101, 102),
            Theme::Light => Color::from_rgb8(202, 201, 201),
            _ => return base,
        });
    }

    style
}

pub fn toggler_style(theme: &Theme, status: toggler::Status) -> toggler::Style {
    use toggler::Status;

    const ACTIVE_BACKGROUND: Color = Color::from_rgb(0.55, 0.0, 0.0);

    let mut style = toggler::default(theme, status);

    let is_toggled = match status {
        Status::Active { is_toggled }
        | Status::Hovered { is_toggled }
        | Status::Disabled { is_toggled } => is_toggled,
    };

    if is_toggled {
        style.background = Background::Color(ACTIVE_BACKGROUND);
    }

    style
}

pub fn progress_bar_style(theme: &Theme) -> progress_bar::Style {
    let base = progress_bar::primary(theme);

    progress_bar::Style {
        // Same red as the on/off togglers
        bar: Background::Color(Color::from_rgb(0.55, 0.0, 0.0)),
        ..base
    }
}
