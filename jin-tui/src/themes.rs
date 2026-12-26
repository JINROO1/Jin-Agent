//! Hot-swappable color themes for the Neo-Terminal Minimalista TUI.

use ratatui::style::Color;
use serde::{Deserialize, Serialize};

/// Available built-in themes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeKind {
    /// Deep charcoal with cyan & emerald Neo-Terminal accents.
    #[default]
    NeoTerminal,
    /// Muted slate dark theme.
    Dark,
    /// Crisp high-readability light theme.
    Light,
    /// Pure black/white accessibility contrast theme.
    HighContrast,
    /// Cyberpunk neon magenta/cyan theme.
    Neon,
}

impl ThemeKind {
    /// Parses a theme name case-insensitively.
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "neo-terminal" | "neo" => Some(Self::NeoTerminal),
            "dark" => Some(Self::Dark),
            "light" => Some(Self::Light),
            "high-contrast" | "contrast" => Some(Self::HighContrast),
            "neon" => Some(Self::Neon),
            _ => None,
        }
    }

    /// Returns the canonical theme name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NeoTerminal => "neo-terminal",
            Self::Dark => "dark",
            Self::Light => "light",
            Self::HighContrast => "high-contrast",
            Self::Neon => "neon",
        }
    }

    /// Advances to the next theme (`Ctrl+T` hot-swap cycle).
    pub fn next(self) -> Self {
        match self {
            Self::NeoTerminal => Self::Dark,
            Self::Dark => Self::Light,
            Self::Light => Self::HighContrast,
            Self::HighContrast => Self::Neon,
            Self::Neon => Self::NeoTerminal,
        }
    }

    /// Materializes the [`ThemePalette`] for this theme.
    pub fn palette(self) -> ThemePalette {
        match self {
            Self::NeoTerminal => ThemePalette {
                bg: Color::Rgb(11, 15, 20),
                panel_bg: Color::Rgb(16, 22, 30),
                border: Color::Rgb(42, 56, 72),
                border_focused: Color::Rgb(56, 211, 159),
                fg: Color::Rgb(220, 230, 240),
                muted: Color::Rgb(110, 128, 148),
                accent: Color::Rgb(56, 211, 159),
                accent_alt: Color::Rgb(86, 182, 245),
                user_tag: Color::Rgb(86, 182, 245),
                assistant_tag: Color::Rgb(56, 211, 159),
                tool_ok: Color::Rgb(92, 214, 138),
                tool_err: Color::Rgb(240, 102, 102),
                thinking: Color::Rgb(175, 145, 235),
                highlight_bg: Color::Rgb(60, 80, 32),
                code_keyword: Color::Rgb(198, 120, 221),
                code_string: Color::Rgb(152, 195, 121),
                code_comment: Color::Rgb(96, 114, 130),
            },
            Self::Dark => ThemePalette {
                bg: Color::Rgb(18, 18, 22),
                panel_bg: Color::Rgb(24, 24, 30),
                border: Color::Rgb(62, 62, 74),
                border_focused: Color::Rgb(122, 162, 247),
                fg: Color::Rgb(215, 220, 230),
                muted: Color::Rgb(120, 126, 140),
                accent: Color::Rgb(122, 162, 247),
                accent_alt: Color::Rgb(187, 154, 247),
                user_tag: Color::Rgb(125, 207, 255),
                assistant_tag: Color::Rgb(158, 206, 106),
                tool_ok: Color::Rgb(158, 206, 106),
                tool_err: Color::Rgb(247, 118, 142),
                thinking: Color::Rgb(187, 154, 247),
                highlight_bg: Color::Rgb(66, 62, 30),
                code_keyword: Color::Rgb(187, 154, 247),
                code_string: Color::Rgb(158, 206, 106),
                code_comment: Color::Rgb(106, 112, 128),
            },
            Self::Light => ThemePalette {
                bg: Color::Rgb(248, 249, 252),
                panel_bg: Color::Rgb(238, 242, 247),
                border: Color::Rgb(180, 190, 205),
                border_focused: Color::Rgb(14, 116, 144),
                fg: Color::Rgb(24, 32, 44),
                muted: Color::Rgb(100, 112, 128),
                accent: Color::Rgb(14, 116, 144),
                accent_alt: Color::Rgb(37, 99, 235),
                user_tag: Color::Rgb(37, 99, 235),
                assistant_tag: Color::Rgb(5, 120, 87),
                tool_ok: Color::Rgb(21, 128, 61),
                tool_err: Color::Rgb(185, 28, 28),
                thinking: Color::Rgb(109, 40, 217),
                highlight_bg: Color::Rgb(253, 224, 71),
                code_keyword: Color::Rgb(147, 51, 234),
                code_string: Color::Rgb(21, 128, 61),
                code_comment: Color::Rgb(115, 125, 140),
            },
            Self::HighContrast => ThemePalette {
                bg: Color::Black,
                panel_bg: Color::Black,
                border: Color::White,
                border_focused: Color::Yellow,
                fg: Color::White,
                muted: Color::Gray,
                accent: Color::Yellow,
                accent_alt: Color::Cyan,
                user_tag: Color::Cyan,
                assistant_tag: Color::Green,
                tool_ok: Color::Green,
                tool_err: Color::Red,
                thinking: Color::Magenta,
                highlight_bg: Color::Yellow,
                code_keyword: Color::Magenta,
                code_string: Color::Green,
                code_comment: Color::Gray,
            },
            Self::Neon => ThemePalette {
                bg: Color::Rgb(10, 8, 22),
                panel_bg: Color::Rgb(18, 12, 34),
                border: Color::Rgb(90, 46, 140),
                border_focused: Color::Rgb(0, 245, 212),
                fg: Color::Rgb(240, 236, 255),
                muted: Color::Rgb(140, 122, 180),
                accent: Color::Rgb(0, 245, 212),
                accent_alt: Color::Rgb(255, 62, 165),
                user_tag: Color::Rgb(255, 62, 165),
                assistant_tag: Color::Rgb(0, 245, 212),
                tool_ok: Color::Rgb(0, 245, 160),
                tool_err: Color::Rgb(255, 75, 110),
                thinking: Color::Rgb(189, 147, 249),
                highlight_bg: Color::Rgb(85, 30, 110),
                code_keyword: Color::Rgb(255, 62, 165),
                code_string: Color::Rgb(0, 245, 212),
                code_comment: Color::Rgb(120, 102, 160),
            },
        }
    }
}

/// Concrete RGB colors derived from a [`ThemeKind`].
#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    /// Window background.
    pub bg: Color,
    /// Secondary panel background.
    pub panel_bg: Color,
    /// Inactive border color.
    pub border: Color,
    /// Active/focused border color.
    pub border_focused: Color,
    /// Primary text color.
    pub fg: Color,
    /// Muted label color.
    pub muted: Color,
    /// Primary accent color.
    pub accent: Color,
    /// Secondary accent color.
    pub accent_alt: Color,
    /// User message label color.
    pub user_tag: Color,
    /// Assistant message label color.
    pub assistant_tag: Color,
    /// Success tool status color.
    pub tool_ok: Color,
    /// Error tool status color.
    pub tool_err: Color,
    /// Thinking/reasoning block color.
    pub thinking: Color,
    /// Search match highlight background.
    pub highlight_bg: Color,
    /// Code keyword color.
    pub code_keyword: Color,
    /// Code string literal color.
    pub code_string: Color,
    /// Code comment color.
    pub code_comment: Color,
}
