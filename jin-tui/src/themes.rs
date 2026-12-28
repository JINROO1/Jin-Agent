//! Hot-swappable color themes (29 curated developer, AMOLED & accessibility palettes),
//! contrast-safe search highlights, transparent background mode, and 256-color /
//! ASCII terminal capability detection.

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
    /// Dracula classic purple & cyan dark palette.
    Dracula,
    /// Nord arctic slate blue palette.
    Nord,
    /// Solarized Dark calibrated precision palette.
    SolarizedDark,
    /// Solarized Light warm parchment palette.
    SolarizedLight,
    /// Monokai Pro obsidian & amber/coral palette.
    MonokaiPro,
    /// One Dark balanced Atom slate palette.
    OneDark,
    /// Rose Pine warm muted rose & iris palette.
    RosePine,
    /// Rose Pine Dawn soft editorial light palette.
    RosePineDawn,
    /// Kanagawa ink & wave blue-gold palette.
    Kanagawa,
    /// Everforest calming moss & forest green palette.
    Everforest,
    /// Ayu Dark sharp amber & midnight blue palette.
    AyuDark,
    /// Synthwave '84 retro sunset magenta & laser cyan.
    Synthwave84,
    /// Oxocarbon IBM Carbon high-clarity dark palette.
    Oxocarbon,
    /// GitHub Dark Dimmed crisp slate & electric blue.
    GitHubDark,
    /// Pure #000000 AMOLED pitch black with electric cyan accents.
    AmoledCyan,
    /// Pure #000000 AMOLED pitch black with vibrant matrix emerald accents.
    AmoledEmerald,
    /// Pure #000000 AMOLED pitch black with ruby crimson accents.
    AmoledCrimson,
    /// Pure #000000 AMOLED pitch black with neon violet & orchid accents.
    AmoledViolet,
    /// Pure #000000 AMOLED pitch black with warm amber-gold accents.
    AmoledAmber,
    /// Pure #000000 AMOLED pitch black with cool arctic frost accents.
    AmoledNord,
    /// Pure #000000 AMOLED pitch black monochrome silver & crisp white.
    AmoledMono,
}

impl ThemeKind {
    /// All built-in theme variants in cycle order (`Dark` follows `NeoTerminal`).
    pub const ALL: &'static [ThemeKind] = &[
        Self::NeoTerminal,
        Self::Dark,
        Self::Light,
        Self::HighContrast,
        Self::Neon,
        Self::TokyoNight,
        Self::Catppuccin,
        Self::Gruvbox,
        Self::Dracula,
        Self::Nord,
        Self::SolarizedDark,
        Self::SolarizedLight,
        Self::MonokaiPro,
        Self::OneDark,
        Self::RosePine,
        Self::RosePineDawn,
        Self::Kanagawa,
        Self::Everforest,
        Self::AyuDark,
        Self::Synthwave84,
        Self::Oxocarbon,
        Self::GitHubDark,
        Self::AmoledCyan,
        Self::AmoledEmerald,
        Self::AmoledCrimson,
        Self::AmoledViolet,
        Self::AmoledAmber,
        Self::AmoledNord,
        Self::AmoledMono,
    ];

    /// Parses a theme name case-insensitively with friendly aliases.
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "neo-terminal" | "neo" => Some(Self::NeoTerminal),
            "dark" => Some(Self::Dark),
            "light" => Some(Self::Light),
            "high-contrast" | "contrast" | "hc" => Some(Self::HighContrast),
            "neon" => Some(Self::Neon),
            "tokyo-night" | "tokyo" | "tokyonight" => Some(Self::TokyoNight),
            "catppuccin" | "mocha" => Some(Self::Catppuccin),
            "gruvbox" | "gruv" => Some(Self::Gruvbox),
            "dracula" => Some(Self::Dracula),
            "nord" => Some(Self::Nord),
            "solarized-dark" | "solarized" => Some(Self::SolarizedDark),
            "solarized-light" | "sol-light" => Some(Self::SolarizedLight),
            "monokai-pro" | "monokai" => Some(Self::MonokaiPro),
            "one-dark" | "onedark" => Some(Self::OneDark),
            "rose-pine" | "rosepine" => Some(Self::RosePine),
            "rose-pine-dawn" | "dawn" => Some(Self::RosePineDawn),
            "kanagawa" => Some(Self::Kanagawa),
            "everforest" => Some(Self::Everforest),
            "ayu-dark" | "ayu" => Some(Self::AyuDark),
            "synthwave-84" | "synthwave84" | "synthwave" => Some(Self::Synthwave84),
            "oxocarbon" => Some(Self::Oxocarbon),
            "github-dark" | "github" => Some(Self::GitHubDark),
            "amoled-cyan" | "amoled" | "oled" => Some(Self::AmoledCyan),
            "amoled-emerald" | "amoled-green" | "oled-green" => Some(Self::AmoledEmerald),
            "amoled-crimson" | "amoled-red" => Some(Self::AmoledCrimson),
            "amoled-violet" | "amoled-purple" => Some(Self::AmoledViolet),
            "amoled-amber" | "amoled-gold" => Some(Self::AmoledAmber),
            "amoled-nord" | "oled-nord" => Some(Self::AmoledNord),
            "amoled-mono" | "amoled-minimal" => Some(Self::AmoledMono),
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
            Self::Dracula => "dracula",
            Self::Nord => "nord",
            Self::SolarizedDark => "solarized-dark",
            Self::SolarizedLight => "solarized-light",
            Self::MonokaiPro => "monokai-pro",
            Self::OneDark => "one-dark",
            Self::RosePine => "rose-pine",
            Self::RosePineDawn => "rose-pine-dawn",
            Self::Kanagawa => "kanagawa",
            Self::Everforest => "everforest",
            Self::AyuDark => "ayu-dark",
            Self::Synthwave84 => "synthwave-84",
            Self::Oxocarbon => "oxocarbon",
            Self::GitHubDark => "github-dark",
            Self::AmoledCyan => "amoled-cyan",
            Self::AmoledEmerald => "amoled-emerald",
            Self::AmoledCrimson => "amoled-crimson",
            Self::AmoledViolet => "amoled-violet",
            Self::AmoledAmber => "amoled-amber",
            Self::AmoledNord => "amoled-nord",
            Self::AmoledMono => "amoled-mono",
        }
    }

    /// Returns `true` for light-background themes.
    pub fn is_light(self) -> bool {
        matches!(self, Self::Light | Self::SolarizedLight | Self::RosePineDawn)
    }

    /// Short concise description displayed inside `/theme` picker.
    pub fn description(self) -> &'static str {
        match self {
            Self::NeoTerminal => "Emerald & cyan on deep charcoal",
            Self::Dark => "Muted slate & electric blue",
            Self::Light => "Crisp daylight studio",
            Self::HighContrast => "Maximum black/white legibility",
            Self::Neon => "Electric cyan & hot magenta",
            Self::TokyoNight => "Indigo skyline & soft neon",
            Self::Catppuccin => "Pastel Mocha velvet dark",
            Self::Gruvbox => "Warm retro amber & olive",
            Self::Dracula => "Vampire violet, pink & cyan",
            Self::Nord => "Arctic frost & polar slate",
            Self::SolarizedDark => "Precision deep teal & yellow",
            Self::SolarizedLight => "Warm parchment & cobalt",
            Self::MonokaiPro => "Obsidian gold, coral & mint",
            Self::OneDark => "Balanced Atom slate & violet",
            Self::RosePine => "Muted rose, pine & iris",
            Self::RosePineDawn => "Soft editorial cream light",
            Self::Kanagawa => "Sumi ink, wave blue & gold",
            Self::Everforest => "Calming sage & moss green",
            Self::AyuDark => "Midnight navy & warm orange",
            Self::Synthwave84 => "Retro sunset laser grid",
            Self::Oxocarbon => "IBM Carbon crisp dark",
            Self::GitHubDark => "Dimmed slate & cobalt blue",
            Self::AmoledCyan => "True #000000 AMOLED & electric cyan",
            Self::AmoledEmerald => "True #000000 AMOLED & matrix emerald",
            Self::AmoledCrimson => "True #000000 AMOLED & ruby crimson",
            Self::AmoledViolet => "True #000000 AMOLED & neon violet",
            Self::AmoledAmber => "True #000000 AMOLED & warm amber gold",
            Self::AmoledNord => "True #000000 AMOLED & arctic frost",
            Self::AmoledMono => "True #000000 AMOLED monochrome silver",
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
            Self::Dracula => ThemePalette {
                bg: Color::Rgb(40, 42, 54),
                panel_bg: Color::Rgb(33, 34, 44),
                border: Color::Rgb(68, 71, 90),
                border_focused: Color::Rgb(189, 147, 249),
                fg: Color::Rgb(248, 248, 242),
                muted: Color::Rgb(98, 114, 164),
                accent: Color::Rgb(80, 250, 123),
                accent_alt: Color::Rgb(139, 233, 253),
                user_tag: Color::Rgb(255, 121, 198),
                assistant_tag: Color::Rgb(80, 250, 123),
                user_bg: Color::Rgb(49, 51, 66),
                tool_ok: Color::Rgb(80, 250, 123),
                tool_err: Color::Rgb(255, 85, 85),
                thinking: Color::Rgb(189, 147, 249),
                highlight_bg: Color::Rgb(241, 250, 140),
                highlight_fg: Color::Rgb(33, 34, 44),
                code_keyword: Color::Rgb(255, 121, 198),
                code_string: Color::Rgb(241, 250, 140),
                code_comment: Color::Rgb(98, 114, 164),
                code_type: Color::Rgb(139, 233, 253),
                code_number: Color::Rgb(189, 147, 249),
            },
            Self::Nord => ThemePalette {
                bg: Color::Rgb(46, 52, 64),
                panel_bg: Color::Rgb(36, 41, 51),
                border: Color::Rgb(76, 86, 106),
                border_focused: Color::Rgb(136, 192, 208),
                fg: Color::Rgb(236, 239, 244),
                muted: Color::Rgb(129, 144, 168),
                accent: Color::Rgb(136, 192, 208),
                accent_alt: Color::Rgb(129, 161, 193),
                user_tag: Color::Rgb(129, 161, 193),
                assistant_tag: Color::Rgb(163, 190, 140),
                user_bg: Color::Rgb(59, 66, 82),
                tool_ok: Color::Rgb(163, 190, 140),
                tool_err: Color::Rgb(191, 97, 106),
                thinking: Color::Rgb(180, 142, 173),
                highlight_bg: Color::Rgb(235, 203, 139),
                highlight_fg: Color::Rgb(36, 41, 51),
                code_keyword: Color::Rgb(129, 161, 193),
                code_string: Color::Rgb(163, 190, 140),
                code_comment: Color::Rgb(108, 122, 146),
                code_type: Color::Rgb(143, 188, 187),
                code_number: Color::Rgb(180, 142, 173),
            },
            Self::SolarizedDark => ThemePalette {
                bg: Color::Rgb(0, 43, 54),
                panel_bg: Color::Rgb(7, 54, 66),
                border: Color::Rgb(42, 92, 104),
                border_focused: Color::Rgb(42, 161, 152),
                fg: Color::Rgb(238, 232, 213),
                muted: Color::Rgb(101, 123, 131),
                accent: Color::Rgb(42, 161, 152),
                accent_alt: Color::Rgb(38, 139, 210),
                user_tag: Color::Rgb(38, 139, 210),
                assistant_tag: Color::Rgb(133, 153, 0),
                user_bg: Color::Rgb(9, 60, 74),
                tool_ok: Color::Rgb(133, 153, 0),
                tool_err: Color::Rgb(220, 50, 47),
                thinking: Color::Rgb(108, 113, 196),
                highlight_bg: Color::Rgb(181, 137, 0),
                highlight_fg: Color::Rgb(0, 43, 54),
                code_keyword: Color::Rgb(133, 153, 0),
                code_string: Color::Rgb(42, 161, 152),
                code_comment: Color::Rgb(88, 110, 117),
                code_type: Color::Rgb(181, 137, 0),
                code_number: Color::Rgb(211, 54, 130),
            },
            Self::SolarizedLight => ThemePalette {
                bg: Color::Rgb(253, 246, 227),
                panel_bg: Color::Rgb(238, 232, 213),
                border: Color::Rgb(180, 174, 156),
                border_focused: Color::Rgb(38, 139, 210),
                fg: Color::Rgb(7, 54, 66),
                muted: Color::Rgb(101, 123, 131),
                accent: Color::Rgb(42, 161, 152),
                accent_alt: Color::Rgb(38, 139, 210),
                user_tag: Color::Rgb(38, 139, 210),
                assistant_tag: Color::Rgb(133, 153, 0),
                user_bg: Color::Rgb(232, 224, 202),
                tool_ok: Color::Rgb(102, 128, 0),
                tool_err: Color::Rgb(220, 50, 47),
                thinking: Color::Rgb(108, 113, 196),
                highlight_bg: Color::Rgb(181, 137, 0),
                highlight_fg: Color::Rgb(253, 246, 227),
                code_keyword: Color::Rgb(133, 153, 0),
                code_string: Color::Rgb(42, 161, 152),
                code_comment: Color::Rgb(147, 161, 161),
                code_type: Color::Rgb(181, 137, 0),
                code_number: Color::Rgb(203, 75, 22),
            },
            Self::MonokaiPro => ThemePalette {
                bg: Color::Rgb(45, 42, 46),
                panel_bg: Color::Rgb(34, 31, 34),
                border: Color::Rgb(74, 70, 76),
                border_focused: Color::Rgb(255, 216, 102),
                fg: Color::Rgb(252, 252, 250),
                muted: Color::Rgb(114, 112, 114),
                accent: Color::Rgb(169, 220, 118),
                accent_alt: Color::Rgb(120, 220, 232),
                user_tag: Color::Rgb(255, 97, 136),
                assistant_tag: Color::Rgb(169, 220, 118),
                user_bg: Color::Rgb(56, 52, 58),
                tool_ok: Color::Rgb(169, 220, 118),
                tool_err: Color::Rgb(255, 97, 136),
                thinking: Color::Rgb(171, 157, 242),
                highlight_bg: Color::Rgb(255, 216, 102),
                highlight_fg: Color::Rgb(34, 31, 34),
                code_keyword: Color::Rgb(255, 97, 136),
                code_string: Color::Rgb(255, 216, 102),
                code_comment: Color::Rgb(114, 112, 114),
                code_type: Color::Rgb(120, 220, 232),
                code_number: Color::Rgb(171, 157, 242),
            },
            Self::OneDark => ThemePalette {
                bg: Color::Rgb(40, 44, 52),
                panel_bg: Color::Rgb(33, 37, 43),
                border: Color::Rgb(62, 68, 81),
                border_focused: Color::Rgb(97, 175, 239),
                fg: Color::Rgb(171, 178, 191),
                muted: Color::Rgb(92, 99, 112),
                accent: Color::Rgb(97, 175, 239),
                accent_alt: Color::Rgb(86, 182, 194),
                user_tag: Color::Rgb(97, 175, 239),
                assistant_tag: Color::Rgb(152, 195, 121),
                user_bg: Color::Rgb(44, 50, 60),
                tool_ok: Color::Rgb(152, 195, 121),
                tool_err: Color::Rgb(224, 108, 117),
                thinking: Color::Rgb(198, 120, 221),
                highlight_bg: Color::Rgb(229, 192, 123),
                highlight_fg: Color::Rgb(33, 37, 43),
                code_keyword: Color::Rgb(198, 120, 221),
                code_string: Color::Rgb(152, 195, 121),
                code_comment: Color::Rgb(92, 99, 112),
                code_type: Color::Rgb(229, 192, 123),
                code_number: Color::Rgb(209, 154, 102),
            },
            Self::RosePine => ThemePalette {
                bg: Color::Rgb(25, 23, 36),
                panel_bg: Color::Rgb(31, 29, 46),
                border: Color::Rgb(64, 61, 82),
                border_focused: Color::Rgb(235, 188, 186),
                fg: Color::Rgb(224, 222, 244),
                muted: Color::Rgb(144, 140, 170),
                accent: Color::Rgb(156, 207, 216),
                accent_alt: Color::Rgb(235, 188, 186),
                user_tag: Color::Rgb(235, 188, 186),
                assistant_tag: Color::Rgb(156, 207, 216),
                user_bg: Color::Rgb(38, 35, 58),
                tool_ok: Color::Rgb(156, 207, 216),
                tool_err: Color::Rgb(235, 111, 146),
                thinking: Color::Rgb(196, 167, 231),
                highlight_bg: Color::Rgb(246, 193, 119),
                highlight_fg: Color::Rgb(25, 23, 36),
                code_keyword: Color::Rgb(49, 116, 143),
                code_string: Color::Rgb(246, 193, 119),
                code_comment: Color::Rgb(110, 106, 134),
                code_type: Color::Rgb(156, 207, 216),
                code_number: Color::Rgb(196, 167, 231),
            },
            Self::RosePineDawn => ThemePalette {
                bg: Color::Rgb(250, 244, 237),
                panel_bg: Color::Rgb(242, 233, 222),
                border: Color::Rgb(206, 196, 186),
                border_focused: Color::Rgb(40, 105, 131),
                fg: Color::Rgb(87, 82, 121),
                muted: Color::Rgb(121, 117, 147),
                accent: Color::Rgb(40, 105, 131),
                accent_alt: Color::Rgb(215, 130, 126),
                user_tag: Color::Rgb(215, 130, 126),
                assistant_tag: Color::Rgb(40, 105, 131),
                user_bg: Color::Rgb(240, 228, 218),
                tool_ok: Color::Rgb(86, 148, 159),
                tool_err: Color::Rgb(180, 99, 122),
                thinking: Color::Rgb(144, 122, 169),
                highlight_bg: Color::Rgb(234, 157, 52),
                highlight_fg: Color::Rgb(250, 244, 237),
                code_keyword: Color::Rgb(40, 105, 131),
                code_string: Color::Rgb(234, 157, 52),
                code_comment: Color::Rgb(152, 147, 165),
                code_type: Color::Rgb(86, 148, 159),
                code_number: Color::Rgb(144, 122, 169),
            },
            Self::Kanagawa => ThemePalette {
                bg: Color::Rgb(31, 31, 40),
                panel_bg: Color::Rgb(22, 22, 29),
                border: Color::Rgb(54, 54, 70),
                border_focused: Color::Rgb(126, 156, 216),
                fg: Color::Rgb(220, 215, 186),
                muted: Color::Rgb(114, 113, 105),
                accent: Color::Rgb(152, 187, 108),
                accent_alt: Color::Rgb(126, 156, 216),
                user_tag: Color::Rgb(127, 180, 202),
                assistant_tag: Color::Rgb(152, 187, 108),
                user_bg: Color::Rgb(42, 42, 55),
                tool_ok: Color::Rgb(152, 187, 108),
                tool_err: Color::Rgb(228, 104, 118),
                thinking: Color::Rgb(149, 127, 184),
                highlight_bg: Color::Rgb(230, 195, 132),
                highlight_fg: Color::Rgb(22, 22, 29),
                code_keyword: Color::Rgb(149, 127, 184),
                code_string: Color::Rgb(152, 187, 108),
                code_comment: Color::Rgb(114, 113, 105),
                code_type: Color::Rgb(122, 168, 159),
                code_number: Color::Rgb(210, 126, 153),
            },
            Self::Everforest => ThemePalette {
                bg: Color::Rgb(45, 53, 59),
                panel_bg: Color::Rgb(35, 42, 46),
                border: Color::Rgb(79, 88, 88),
                border_focused: Color::Rgb(167, 192, 128),
                fg: Color::Rgb(211, 198, 170),
                muted: Color::Rgb(133, 146, 137),
                accent: Color::Rgb(167, 192, 128),
                accent_alt: Color::Rgb(127, 187, 179),
                user_tag: Color::Rgb(127, 187, 179),
                assistant_tag: Color::Rgb(167, 192, 128),
                user_bg: Color::Rgb(52, 63, 68),
                tool_ok: Color::Rgb(167, 192, 128),
                tool_err: Color::Rgb(230, 126, 128),
                thinking: Color::Rgb(214, 153, 182),
                highlight_bg: Color::Rgb(219, 188, 127),
                highlight_fg: Color::Rgb(35, 42, 46),
                code_keyword: Color::Rgb(230, 126, 128),
                code_string: Color::Rgb(167, 192, 128),
                code_comment: Color::Rgb(122, 132, 120),
                code_type: Color::Rgb(219, 188, 127),
                code_number: Color::Rgb(214, 153, 182),
            },
            Self::AyuDark => ThemePalette {
                bg: Color::Rgb(11, 14, 20),
                panel_bg: Color::Rgb(15, 19, 26),
                border: Color::Rgb(36, 44, 58),
                border_focused: Color::Rgb(255, 180, 84),
                fg: Color::Rgb(191, 189, 182),
                muted: Color::Rgb(86, 91, 102),
                accent: Color::Rgb(255, 180, 84),
                accent_alt: Color::Rgb(57, 186, 230),
                user_tag: Color::Rgb(57, 186, 230),
                assistant_tag: Color::Rgb(170, 217, 76),
                user_bg: Color::Rgb(19, 23, 33),
                tool_ok: Color::Rgb(170, 217, 76),
                tool_err: Color::Rgb(240, 113, 120),
                thinking: Color::Rgb(210, 166, 255),
                highlight_bg: Color::Rgb(255, 180, 84),
                highlight_fg: Color::Rgb(11, 14, 20),
                code_keyword: Color::Rgb(255, 143, 64),
                code_string: Color::Rgb(170, 217, 76),
                code_comment: Color::Rgb(92, 103, 115),
                code_type: Color::Rgb(89, 194, 255),
                code_number: Color::Rgb(210, 166, 255),
            },
            Self::Synthwave84 => ThemePalette {
                bg: Color::Rgb(36, 27, 47),
                panel_bg: Color::Rgb(26, 20, 35),
                border: Color::Rgb(73, 52, 99),
                border_focused: Color::Rgb(255, 126, 219),
                fg: Color::Rgb(255, 255, 255),
                muted: Color::Rgb(132, 139, 189),
                accent: Color::Rgb(54, 249, 246),
                accent_alt: Color::Rgb(255, 126, 219),
                user_tag: Color::Rgb(255, 126, 219),
                assistant_tag: Color::Rgb(54, 249, 246),
                user_bg: Color::Rgb(45, 34, 62),
                tool_ok: Color::Rgb(114, 241, 184),
                tool_err: Color::Rgb(254, 68, 80),
                thinking: Color::Rgb(249, 126, 114),
                highlight_bg: Color::Rgb(254, 222, 93),
                highlight_fg: Color::Rgb(26, 20, 35),
                code_keyword: Color::Rgb(254, 222, 93),
                code_string: Color::Rgb(255, 139, 57),
                code_comment: Color::Rgb(132, 139, 189),
                code_type: Color::Rgb(54, 249, 246),
                code_number: Color::Rgb(255, 126, 219),
            },
            Self::Oxocarbon => ThemePalette {
                bg: Color::Rgb(22, 22, 22),
                panel_bg: Color::Rgb(28, 28, 28),
                border: Color::Rgb(57, 57, 57),
                border_focused: Color::Rgb(120, 169, 255),
                fg: Color::Rgb(242, 244, 248),
                muted: Color::Rgb(141, 141, 141),
                accent: Color::Rgb(8, 189, 186),
                accent_alt: Color::Rgb(120, 169, 255),
                user_tag: Color::Rgb(120, 169, 255),
                assistant_tag: Color::Rgb(66, 190, 101),
                user_bg: Color::Rgb(34, 34, 34),
                tool_ok: Color::Rgb(66, 190, 101),
                tool_err: Color::Rgb(238, 83, 150),
                thinking: Color::Rgb(190, 149, 255),
                highlight_bg: Color::Rgb(51, 177, 255),
                highlight_fg: Color::Rgb(22, 22, 22),
                code_keyword: Color::Rgb(255, 126, 182),
                code_string: Color::Rgb(190, 149, 255),
                code_comment: Color::Rgb(111, 111, 111),
                code_type: Color::Rgb(51, 177, 255),
                code_number: Color::Rgb(130, 207, 255),
            },
            Self::GitHubDark => ThemePalette {
                bg: Color::Rgb(13, 17, 23),
                panel_bg: Color::Rgb(22, 27, 34),
                border: Color::Rgb(48, 54, 61),
                border_focused: Color::Rgb(88, 166, 255),
                fg: Color::Rgb(230, 237, 243),
                muted: Color::Rgb(139, 148, 158),
                accent: Color::Rgb(88, 166, 255),
                accent_alt: Color::Rgb(121, 192, 255),
                user_tag: Color::Rgb(121, 192, 255),
                assistant_tag: Color::Rgb(63, 185, 80),
                user_bg: Color::Rgb(25, 33, 44),
                tool_ok: Color::Rgb(63, 185, 80),
                tool_err: Color::Rgb(248, 81, 73),
                thinking: Color::Rgb(210, 168, 255),
                highlight_bg: Color::Rgb(210, 153, 34),
                highlight_fg: Color::Rgb(13, 17, 23),
                code_keyword: Color::Rgb(255, 123, 114),
                code_string: Color::Rgb(165, 214, 255),
                code_comment: Color::Rgb(139, 148, 158),
                code_type: Color::Rgb(255, 166, 87),
                code_number: Color::Rgb(121, 192, 255),
            },
            Self::AmoledCyan => ThemePalette {
                bg: Color::Rgb(0, 0, 0),
                panel_bg: Color::Rgb(0, 0, 0),
                border: Color::Rgb(34, 46, 56),
                border_focused: Color::Rgb(0, 235, 255),
                fg: Color::Rgb(236, 244, 248),
                muted: Color::Rgb(115, 134, 148),
                accent: Color::Rgb(0, 235, 255),
                accent_alt: Color::Rgb(64, 224, 176),
                user_tag: Color::Rgb(0, 235, 255),
                assistant_tag: Color::Rgb(64, 224, 176),
                user_bg: Color::Rgb(7, 14, 18),
                tool_ok: Color::Rgb(72, 232, 152),
                tool_err: Color::Rgb(255, 92, 112),
                thinking: Color::Rgb(156, 172, 255),
                highlight_bg: Color::Rgb(0, 235, 255),
                highlight_fg: Color::Rgb(0, 0, 0),
                code_keyword: Color::Rgb(108, 186, 255),
                code_string: Color::Rgb(110, 235, 175),
                code_comment: Color::Rgb(96, 116, 130),
                code_type: Color::Rgb(0, 235, 255),
                code_number: Color::Rgb(255, 198, 109),
            },
            Self::AmoledEmerald => ThemePalette {
                bg: Color::Rgb(0, 0, 0),
                panel_bg: Color::Rgb(0, 0, 0),
                border: Color::Rgb(30, 52, 40),
                border_focused: Color::Rgb(40, 240, 140),
                fg: Color::Rgb(232, 246, 238),
                muted: Color::Rgb(106, 138, 120),
                accent: Color::Rgb(40, 240, 140),
                accent_alt: Color::Rgb(128, 255, 212),
                user_tag: Color::Rgb(128, 255, 212),
                assistant_tag: Color::Rgb(40, 240, 140),
                user_bg: Color::Rgb(6, 16, 10),
                tool_ok: Color::Rgb(40, 240, 140),
                tool_err: Color::Rgb(255, 99, 99),
                thinking: Color::Rgb(140, 210, 255),
                highlight_bg: Color::Rgb(40, 240, 140),
                highlight_fg: Color::Rgb(0, 0, 0),
                code_keyword: Color::Rgb(86, 235, 165),
                code_string: Color::Rgb(178, 255, 142),
                code_comment: Color::Rgb(88, 120, 102),
                code_type: Color::Rgb(110, 224, 240),
                code_number: Color::Rgb(255, 212, 112),
            },
            Self::AmoledCrimson => ThemePalette {
                bg: Color::Rgb(0, 0, 0),
                panel_bg: Color::Rgb(0, 0, 0),
                border: Color::Rgb(58, 30, 38),
                border_focused: Color::Rgb(255, 76, 106),
                fg: Color::Rgb(246, 236, 238),
                muted: Color::Rgb(144, 116, 124),
                accent: Color::Rgb(255, 76, 106),
                accent_alt: Color::Rgb(255, 154, 118),
                user_tag: Color::Rgb(255, 154, 118),
                assistant_tag: Color::Rgb(255, 76, 106),
                user_bg: Color::Rgb(18, 7, 10),
                tool_ok: Color::Rgb(92, 226, 148),
                tool_err: Color::Rgb(255, 86, 102),
                thinking: Color::Rgb(220, 148, 255),
                highlight_bg: Color::Rgb(255, 76, 106),
                highlight_fg: Color::Rgb(0, 0, 0),
                code_keyword: Color::Rgb(255, 102, 130),
                code_string: Color::Rgb(255, 198, 132),
                code_comment: Color::Rgb(124, 96, 104),
                code_type: Color::Rgb(255, 150, 150),
                code_number: Color::Rgb(255, 218, 132),
            },
            Self::AmoledViolet => ThemePalette {
                bg: Color::Rgb(0, 0, 0),
                panel_bg: Color::Rgb(0, 0, 0),
                border: Color::Rgb(46, 34, 66),
                border_focused: Color::Rgb(192, 124, 255),
                fg: Color::Rgb(242, 238, 250),
                muted: Color::Rgb(132, 120, 156),
                accent: Color::Rgb(192, 124, 255),
                accent_alt: Color::Rgb(104, 224, 255),
                user_tag: Color::Rgb(104, 224, 255),
                assistant_tag: Color::Rgb(192, 124, 255),
                user_bg: Color::Rgb(14, 9, 22),
                tool_ok: Color::Rgb(98, 232, 168),
                tool_err: Color::Rgb(255, 96, 138),
                thinking: Color::Rgb(214, 158, 255),
                highlight_bg: Color::Rgb(192, 124, 255),
                highlight_fg: Color::Rgb(0, 0, 0),
                code_keyword: Color::Rgb(212, 146, 255),
                code_string: Color::Rgb(134, 238, 192),
                code_comment: Color::Rgb(110, 100, 136),
                code_type: Color::Rgb(116, 218, 255),
                code_number: Color::Rgb(255, 186, 122),
            },
            Self::AmoledAmber => ThemePalette {
                bg: Color::Rgb(0, 0, 0),
                panel_bg: Color::Rgb(0, 0, 0),
                border: Color::Rgb(56, 44, 24),
                border_focused: Color::Rgb(255, 190, 58),
                fg: Color::Rgb(248, 242, 230),
                muted: Color::Rgb(146, 132, 108),
                accent: Color::Rgb(255, 190, 58),
                accent_alt: Color::Rgb(255, 134, 72),
                user_tag: Color::Rgb(255, 134, 72),
                assistant_tag: Color::Rgb(255, 190, 58),
                user_bg: Color::Rgb(18, 14, 6),
                tool_ok: Color::Rgb(126, 228, 136),
                tool_err: Color::Rgb(255, 98, 92),
                thinking: Color::Rgb(216, 168, 240),
                highlight_bg: Color::Rgb(255, 190, 58),
                highlight_fg: Color::Rgb(0, 0, 0),
                code_keyword: Color::Rgb(255, 152, 92),
                code_string: Color::Rgb(182, 232, 124),
                code_comment: Color::Rgb(124, 112, 92),
                code_type: Color::Rgb(255, 212, 104),
                code_number: Color::Rgb(255, 174, 128),
            },
            Self::AmoledNord => ThemePalette {
                bg: Color::Rgb(0, 0, 0),
                panel_bg: Color::Rgb(0, 0, 0),
                border: Color::Rgb(42, 52, 66),
                border_focused: Color::Rgb(136, 192, 208),
                fg: Color::Rgb(236, 240, 246),
                muted: Color::Rgb(122, 136, 156),
                accent: Color::Rgb(136, 192, 208),
                accent_alt: Color::Rgb(129, 161, 193),
                user_tag: Color::Rgb(129, 161, 193),
                assistant_tag: Color::Rgb(136, 192, 208),
                user_bg: Color::Rgb(8, 12, 18),
                tool_ok: Color::Rgb(163, 190, 140),
                tool_err: Color::Rgb(191, 97, 106),
                thinking: Color::Rgb(180, 142, 173),
                highlight_bg: Color::Rgb(136, 192, 208),
                highlight_fg: Color::Rgb(0, 0, 0),
                code_keyword: Color::Rgb(129, 161, 193),
                code_string: Color::Rgb(163, 190, 140),
                code_comment: Color::Rgb(104, 118, 138),
                code_type: Color::Rgb(143, 188, 187),
                code_number: Color::Rgb(180, 142, 173),
            },
            Self::AmoledMono => ThemePalette {
                bg: Color::Rgb(0, 0, 0),
                panel_bg: Color::Rgb(0, 0, 0),
                border: Color::Rgb(54, 54, 58),
                border_focused: Color::Rgb(240, 240, 244),
                fg: Color::Rgb(240, 240, 244),
                muted: Color::Rgb(136, 136, 144),
                accent: Color::Rgb(240, 240, 244),
                accent_alt: Color::Rgb(184, 188, 196),
                user_tag: Color::Rgb(210, 212, 220),
                assistant_tag: Color::Rgb(255, 255, 255),
                user_bg: Color::Rgb(12, 12, 14),
                tool_ok: Color::Rgb(186, 230, 194),
                tool_err: Color::Rgb(242, 124, 124),
                thinking: Color::Rgb(176, 176, 188),
                highlight_bg: Color::Rgb(240, 240, 244),
                highlight_fg: Color::Rgb(0, 0, 0),
                code_keyword: Color::Rgb(255, 255, 255),
                code_string: Color::Rgb(198, 210, 198),
                code_comment: Color::Rgb(112, 112, 120),
                code_type: Color::Rgb(214, 218, 226),
                code_number: Color::Rgb(224, 206, 178),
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

    /// Builds a resolved palette from a trusted extension `[[themes]]` spec,
    /// falling back to `neo-terminal` defaults for any invalid hex color.
    pub fn from_hex_colors(
        bg: &str,
        panel_bg: &str,
        border: &str,
        border_focused: &str,
        accent: &str,
        accent_alt: &str,
        fg: &str,
        muted: &str,
        tool_ok: &str,
        tool_err: &str,
        thinking: &str,
        user_bg: &str,
        transparent_bg: bool,
        truecolor: bool,
    ) -> Self {
        let base = ThemeKind::NeoTerminal.palette();
        let bg_c = if transparent_bg {
            Color::Reset
        } else {
            parse_hex_rgb(bg).unwrap_or(base.bg)
        };
        let mut p = Self {
            bg: bg_c,
            panel_bg: if transparent_bg {
                Color::Reset
            } else {
                parse_hex_rgb(panel_bg).unwrap_or(base.panel_bg)
            },
            border: parse_hex_rgb(border).unwrap_or(base.border),
            border_focused: parse_hex_rgb(border_focused).unwrap_or(base.border_focused),
            fg: parse_hex_rgb(fg).unwrap_or(base.fg),
            muted: parse_hex_rgb(muted).unwrap_or(base.muted),
            accent: parse_hex_rgb(accent).unwrap_or(base.accent),
            accent_alt: parse_hex_rgb(accent_alt).unwrap_or(base.accent_alt),
            user_tag: parse_hex_rgb(accent_alt).unwrap_or(base.user_tag),
            assistant_tag: parse_hex_rgb(accent).unwrap_or(base.assistant_tag),
            user_bg: if transparent_bg {
                Color::Reset
            } else {
                parse_hex_rgb(user_bg).unwrap_or(base.user_bg)
            },
            tool_ok: parse_hex_rgb(tool_ok).unwrap_or(base.tool_ok),
            tool_err: parse_hex_rgb(tool_err).unwrap_or(base.tool_err),
            thinking: parse_hex_rgb(thinking).unwrap_or(base.thinking),
            ..base
        };
        if !truecolor {
            p = p.downgrade_to_256();
        }
        p
    }
}

/// Parses `#RRGGBB` into a `ratatui::style::Color::Rgb`.
pub fn parse_hex_rgb(raw: &str) -> Option<Color> {
    let s = raw.trim().strip_prefix('#')?;
    if s.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&s[0..2], 16).ok()?;
    let g = u8::from_str_radix(&s[2..4], 16).ok()?;
    let b = u8::from_str_radix(&s[4..6], 16).ok()?;
    Some(Color::Rgb(r, g, b))
}

/// Returns `true` when a `#RRGGBB` background color has high perceived luminance (light theme).
pub fn is_hex_light(raw: &str) -> bool {
    match parse_hex_rgb(raw) {
        Some(Color::Rgb(r, g, b)) => {
            0.2126 * (r as f32) + 0.7152 * (g as f32) + 0.0722 * (b as f32) > 140.0
        }
        _ => false,
    }
}
