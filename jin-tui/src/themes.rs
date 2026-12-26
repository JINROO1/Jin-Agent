//! Hot-swappable color themes, contrast-safe search highlights, transparent
//! background mode, and 256-color / ASCII terminal capability detection.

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
    /// Tokyo Night deep indigo/blue palette.
    TokyoNight,
    /// Catppuccin Mocha pastel dark palette.
    Catppuccin,
    /// Gruvbox warm retro dark palette.
    Gruvbox,
}

impl ThemeKind {
    /// All built-in theme variants in cycle order.
    pub const ALL: &'static [ThemeKind] = &[
        Self::NeoTerminal,
        Self::Dark,
        Self::Light,
        Self::HighContrast,
        Self::Neon,
        Self::TokyoNight,
        Self::Catppuccin,
        Self::Gruvbox,
    ];

    /// Parses a theme name case-insensitively.
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "neo-terminal" | "neo" => Some(Self::NeoTerminal),
            "dark" => Some(Self::Dark),
            "light" => Some(Self::Light),
            "high-contrast" | "contrast" => Some(Self::HighContrast),
            "neon" => Some(Self::Neon),
            "tokyo-night" | "tokyo" | "tokyonight" => Some(Self::TokyoNight),
            "catppuccin" | "mocha" => Some(Self::Catppuccin),
            "gruvbox" | "gruv" => Some(Self::Gruvbox),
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
            Self::TokyoNight => "tokyo-night",
            Self::Catppuccin => "catppuccin",
            Self::Gruvbox => "gruvbox",
        }
    }

    /// Advances to the next theme (`Ctrl+T` hot-swap cycle).
    pub fn next(self) -> Self {
        let idx = Self::ALL.iter().position(|&t| t == self).unwrap_or(0);
        Self::ALL[(idx + 1) % Self::ALL.len()]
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
                user_bg: Color::Rgb(17, 26, 38),
                tool_ok: Color::Rgb(92, 214, 138),
                tool_err: Color::Rgb(240, 102, 102),
                thinking: Color::Rgb(175, 145, 235),
                highlight_bg: Color::Rgb(220, 180, 60),
                highlight_fg: Color::Rgb(12, 16, 22),
                code_keyword: Color::Rgb(198, 120, 221),
                code_string: Color::Rgb(152, 195, 121),
                code_comment: Color::Rgb(96, 114, 130),
                code_type: Color::Rgb(229, 192, 123),
                code_number: Color::Rgb(209, 154, 102),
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
                user_bg: Color::Rgb(25, 27, 36),
                tool_ok: Color::Rgb(158, 206, 106),
                tool_err: Color::Rgb(247, 118, 142),
                thinking: Color::Rgb(187, 154, 247),
                highlight_bg: Color::Rgb(224, 175, 104),
                highlight_fg: Color::Rgb(18, 18, 22),
                code_keyword: Color::Rgb(187, 154, 247),
                code_string: Color::Rgb(158, 206, 106),
                code_comment: Color::Rgb(106, 112, 128),
                code_type: Color::Rgb(125, 207, 255),
                code_number: Color::Rgb(255, 158, 100),
            },
            Self::Light => ThemePalette {
                bg: Color::Rgb(248, 249, 252),
                panel_bg: Color::Rgb(236, 241, 247),
                border: Color::Rgb(176, 188, 204),
                border_focused: Color::Rgb(14, 116, 144),
                fg: Color::Rgb(24, 32, 44),
                muted: Color::Rgb(92, 104, 122),
                accent: Color::Rgb(14, 116, 144),
                accent_alt: Color::Rgb(37, 99, 235),
                user_tag: Color::Rgb(29, 78, 216),
                assistant_tag: Color::Rgb(4, 120, 87),
                user_bg: Color::Rgb(228, 236, 248),
                tool_ok: Color::Rgb(21, 128, 61),
                tool_err: Color::Rgb(185, 28, 28),
                thinking: Color::Rgb(109, 40, 217),
                highlight_bg: Color::Rgb(250, 204, 21),
                highlight_fg: Color::Rgb(17, 24, 39),
                code_keyword: Color::Rgb(126, 34, 206),
                code_string: Color::Rgb(21, 128, 61),
                code_comment: Color::Rgb(100, 116, 139),
                code_type: Color::Rgb(180, 83, 9),
                code_number: Color::Rgb(194, 65, 12),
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
                user_bg: Color::Black,
                tool_ok: Color::Green,
                tool_err: Color::Red,
                thinking: Color::Magenta,
                highlight_bg: Color::Yellow,
                highlight_fg: Color::Black,
                code_keyword: Color::Magenta,
                code_string: Color::Green,
                code_comment: Color::Gray,
                code_type: Color::Cyan,
                code_number: Color::Yellow,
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
                user_bg: Color::Rgb(24, 14, 44),
                tool_ok: Color::Rgb(0, 245, 160),
                tool_err: Color::Rgb(255, 75, 110),
                thinking: Color::Rgb(189, 147, 249),
                highlight_bg: Color::Rgb(0, 245, 212),
                highlight_fg: Color::Rgb(10, 8, 22),
                code_keyword: Color::Rgb(255, 62, 165),
                code_string: Color::Rgb(0, 245, 212),
                code_comment: Color::Rgb(120, 102, 160),
                code_type: Color::Rgb(255, 214, 102),
                code_number: Color::Rgb(130, 170, 255),
            },
            Self::TokyoNight => ThemePalette {
                bg: Color::Rgb(26, 27, 38),
                panel_bg: Color::Rgb(22, 22, 30),
                border: Color::Rgb(59, 66, 97),
                border_focused: Color::Rgb(122, 162, 247),
                fg: Color::Rgb(192, 202, 245),
                muted: Color::Rgb(86, 95, 137),
                accent: Color::Rgb(122, 162, 247),
                accent_alt: Color::Rgb(125, 207, 255),
                user_tag: Color::Rgb(125, 207, 255),
                assistant_tag: Color::Rgb(158, 206, 106),
                user_bg: Color::Rgb(31, 35, 53),
                tool_ok: Color::Rgb(158, 206, 106),
                tool_err: Color::Rgb(247, 118, 142),
                thinking: Color::Rgb(187, 154, 247),
                highlight_bg: Color::Rgb(224, 175, 104),
                highlight_fg: Color::Rgb(22, 22, 30),
                code_keyword: Color::Rgb(187, 154, 247),
                code_string: Color::Rgb(158, 206, 106),
                code_comment: Color::Rgb(86, 95, 137),
                code_type: Color::Rgb(42, 195, 222),
                code_number: Color::Rgb(255, 158, 100),
            },
            Self::Catppuccin => ThemePalette {
                bg: Color::Rgb(30, 30, 46),
                panel_bg: Color::Rgb(24, 24, 37),
                border: Color::Rgb(69, 71, 90),
                border_focused: Color::Rgb(137, 180, 250),
                fg: Color::Rgb(205, 214, 244),
                muted: Color::Rgb(127, 132, 156),
                accent: Color::Rgb(166, 227, 161),
                accent_alt: Color::Rgb(137, 180, 250),
                user_tag: Color::Rgb(137, 220, 235),
                assistant_tag: Color::Rgb(166, 227, 161),
                user_bg: Color::Rgb(36, 39, 58),
                tool_ok: Color::Rgb(166, 227, 161),
                tool_err: Color::Rgb(243, 139, 168),
                thinking: Color::Rgb(203, 166, 247),
                highlight_bg: Color::Rgb(249, 226, 175),
                highlight_fg: Color::Rgb(24, 24, 37),
                code_keyword: Color::Rgb(203, 166, 247),
                code_string: Color::Rgb(166, 227, 161),
                code_comment: Color::Rgb(108, 112, 134),
                code_type: Color::Rgb(249, 226, 175),
                code_number: Color::Rgb(250, 179, 135),
            },
            Self::Gruvbox => ThemePalette {
                bg: Color::Rgb(40, 40, 40),
                panel_bg: Color::Rgb(29, 32, 33),
                border: Color::Rgb(80, 73, 69),
                border_focused: Color::Rgb(250, 189, 47),
                fg: Color::Rgb(235, 219, 178),
                muted: Color::Rgb(146, 131, 116),
                accent: Color::Rgb(184, 187, 38),
                accent_alt: Color::Rgb(131, 165, 152),
                user_tag: Color::Rgb(131, 165, 152),
                assistant_tag: Color::Rgb(184, 187, 38),
                user_bg: Color::Rgb(50, 48, 47),
                tool_ok: Color::Rgb(184, 187, 38),
                tool_err: Color::Rgb(251, 73, 52),
                thinking: Color::Rgb(211, 134, 155),
                highlight_bg: Color::Rgb(250, 189, 47),
                highlight_fg: Color::Rgb(29, 32, 33),
                code_keyword: Color::Rgb(251, 73, 52),
                code_string: Color::Rgb(184, 187, 38),
                code_comment: Color::Rgb(146, 131, 116),
                code_type: Color::Rgb(250, 189, 47),
                code_number: Color::Rgb(211, 134, 155),
            },
        }
    }

    /// Resolves a palette applying transparent background and 256-color fallback when requested.
    pub fn resolved_palette(self, transparent_bg: bool, truecolor: bool) -> ThemePalette {
        let mut p = self.palette();
        if !truecolor {
            p = p.downgrade_to_256();
        }
        if transparent_bg {
            p.bg = Color::Reset;
            p.panel_bg = Color::Reset;
            p.user_bg = Color::Reset;
        }
        p
    }
}

/// Detected terminal rendering capabilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalCaps {
    /// True when terminal supports 24-bit RGB (`COLORTERM=truecolor|24bit`).
    pub truecolor: bool,
    /// True when `NO_COLOR` is set.
    pub no_color: bool,
    /// True when plain ASCII borders/icons should be preferred.
    pub ascii_fallback: bool,
}

impl TerminalCaps {
    /// Inspects environment variables to detect color & Unicode capability.
    pub fn detect() -> Self {
        let colorterm = std::env::var("COLORTERM").unwrap_or_default().to_ascii_lowercase();
        let term = std::env::var("TERM").unwrap_or_default().to_ascii_lowercase();
        let lang = std::env::var("LANG")
            .or_else(|_| std::env::var("LC_ALL"))
            .unwrap_or_default()
            .to_ascii_lowercase();
        let no_color = std::env::var_os("NO_COLOR").is_some();
        let is_termux = std::env::var_os("TERMUX_VERSION").is_some();
        let truecolor = !no_color
            && (colorterm.contains("truecolor")
                || colorterm.contains("24bit")
                || term.contains("direct")
                || term.contains("kitty")
                || term.contains("wezterm")
                || is_termux);
        let ascii_fallback = term == "dumb"
            || term == "linux"
            || (!lang.is_empty() && !lang.contains("utf"));
        Self {
            truecolor,
            no_color,
            ascii_fallback,
        }
    }
}

/// Converts an RGB color to the closest xterm 256-color palette index.
pub fn rgb_to_ansi256(r: u8, g: u8, b: u8) -> u8 {
    if r == g && g == b {
        if r < 8 {
            return 16;
        }
        if r > 248 {
            return 231;
        }
        return (((r as f32 - 8.0) / 247.0) * 24.0).round() as u8 + 232;
    }
    let ri = ((r as f32 / 255.0) * 5.0).round() as u8;
    let gi = ((g as f32 / 255.0) * 5.0).round() as u8;
    let bi = ((b as f32 / 255.0) * 5.0).round() as u8;
    16 + 36 * ri + 6 * gi + bi
}

fn downgrade_color(c: Color) -> Color {
    match c {
        Color::Rgb(r, g, b) => Color::Indexed(rgb_to_ansi256(r, g, b)),
        other => other,
    }
}

/// Concrete colors derived from a [`ThemeKind`].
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
    /// Subtle user message bubble background.
    pub user_bg: Color,
    /// Success tool status color.
    pub tool_ok: Color,
    /// Error tool status color.
    pub tool_err: Color,
    /// Thinking/reasoning block color.
    pub thinking: Color,
    /// Search match highlight background.
    pub highlight_bg: Color,
    /// Search match highlight foreground (contrast-safe).
    pub highlight_fg: Color,
    /// Code keyword color.
    pub code_keyword: Color,
    /// Code string literal color.
    pub code_string: Color,
    /// Code comment color.
    pub code_comment: Color,
    /// Code type/module identifier color.
    pub code_type: Color,
    /// Code numeric literal color.
    pub code_number: Color,
}

impl ThemePalette {
    /// Downgrades all RGB colors to 256-color indexed values for legacy terminals.
    pub fn downgrade_to_256(self) -> Self {
        Self {
            bg: downgrade_color(self.bg),
            panel_bg: downgrade_color(self.panel_bg),
            border: downgrade_color(self.border),
            border_focused: downgrade_color(self.border_focused),
            fg: downgrade_color(self.fg),
            muted: downgrade_color(self.muted),
            accent: downgrade_color(self.accent),
            accent_alt: downgrade_color(self.accent_alt),
            user_tag: downgrade_color(self.user_tag),
            assistant_tag: downgrade_color(self.assistant_tag),
            user_bg: downgrade_color(self.user_bg),
            tool_ok: downgrade_color(self.tool_ok),
            tool_err: downgrade_color(self.tool_err),
            thinking: downgrade_color(self.thinking),
            highlight_bg: downgrade_color(self.highlight_bg),
            highlight_fg: downgrade_color(self.highlight_fg),
            code_keyword: downgrade_color(self.code_keyword),
            code_string: downgrade_color(self.code_string),
            code_comment: downgrade_color(self.code_comment),
            code_type: downgrade_color(self.code_type),
            code_number: downgrade_color(self.code_number),
        }
    }
}
