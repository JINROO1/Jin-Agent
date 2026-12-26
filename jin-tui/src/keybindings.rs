//! Configurable keyboard shortcuts loaded from `~/.jin/agent/keybindings.toml`
//! with a real binding parser and `KeyEvent` matcher.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Keyboard shortcut configuration for the TUI.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Keybindings {
    /// Quit the application (default `ctrl+c`).
    pub quit: String,
    /// Cancel active streaming turn (default `esc`).
    pub cancel: String,
    /// Toggle right sidebar (default `ctrl+b`).
    pub toggle_sidebar: String,
    /// Cycle theme (default `ctrl+t`).
    pub cycle_theme: String,
    /// Toggle distraction-free focus mode (default `ctrl+f`).
    pub toggle_focus: String,
    /// Expand or collapse tool output cards (default `ctrl+o`).
    pub toggle_tools: String,
    /// Copy last fenced code block / open copy picker (default `ctrl+y`).
    pub copy_code: String,
    /// Jump to latest message (default `end`).
    pub jump_latest: String,
    /// Open fuzzy command palette (default `ctrl+k`).
    pub palette: String,
    /// Open reverse prompt history search (default `ctrl+r`).
    pub reverse_search: String,
    /// Open git diff viewer (default `ctrl+d`).
    pub diff: String,
    /// Open help overlay (default `f1`).
    pub help: String,
    /// Open session tree picker (default `ctrl+s`).
    pub tree: String,
    /// Toggle compact/comfortable reading density (default `ctrl+g`).
    pub density: String,
}

impl Default for Keybindings {
    fn default() -> Self {
        Self {
            quit: "ctrl+c".to_string(),
            cancel: "esc".to_string(),
            toggle_sidebar: "ctrl+b".to_string(),
            cycle_theme: "ctrl+t".to_string(),
            toggle_focus: "ctrl+f".to_string(),
            toggle_tools: "ctrl+o".to_string(),
            copy_code: "ctrl+y".to_string(),
            jump_latest: "end".to_string(),
            palette: "ctrl+k".to_string(),
            reverse_search: "ctrl+r".to_string(),
            diff: "ctrl+d".to_string(),
            help: "f1".to_string(),
            tree: "ctrl+s".to_string(),
            density: "ctrl+g".to_string(),
        }
    }
}

impl Keybindings {
    /// Loads keybindings from `path`, falling back to defaults when absent or invalid.
    pub fn load_from(path: &Path) -> Self {
        let Ok(raw) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        toml::from_str::<Self>(&raw).unwrap_or_default()
    }

    /// Returns `true` when `key` matches the configured binding specification `spec`
    /// (e.g. `"ctrl+b"`, `"alt+enter"`, `"f1"`, `"end"`).
    pub fn matches(spec: &str, key: KeyEvent) -> bool {
        let Some((want_mods, want_code)) = parse_binding(spec) else {
            return false;
        };
        let key_code = match key.code {
            KeyCode::Char(c) => KeyCode::Char(c.to_ascii_lowercase()),
            other => other,
        };
        if key_code != want_code {
            return false;
        }
        let norm_mods = key.modifiers & (KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SHIFT);
        // For uppercase char bindings or shifted symbols, ignore SHIFT when not requested unless alpha
        if matches!(want_code, KeyCode::Char(c) if c.is_ascii_alphabetic()) {
            norm_mods == want_mods
        } else {
            (norm_mods & (KeyModifiers::CONTROL | KeyModifiers::ALT))
                == (want_mods & (KeyModifiers::CONTROL | KeyModifiers::ALT))
                && (!want_mods.contains(KeyModifiers::SHIFT) || norm_mods.contains(KeyModifiers::SHIFT))
        }
    }
}

/// Parses a human-readable binding like `"ctrl+shift+k"` into `(KeyModifiers, KeyCode)`.
pub fn parse_binding(spec: &str) -> Option<(KeyModifiers, KeyCode)> {
    let trimmed = spec.trim().to_ascii_lowercase();
    if trimmed.is_empty() {
        return None;
    }
    let mut mods = KeyModifiers::NONE;
    let parts: Vec<&str> = trimmed.split('+').map(str::trim).collect();
    let (key_part, mod_parts) = parts.split_last()?;
    for m in mod_parts {
        match *m {
            "ctrl" | "control" | "c" => mods |= KeyModifiers::CONTROL,
            "alt" | "meta" | "m" => mods |= KeyModifiers::ALT,
            "shift" | "s" => mods |= KeyModifiers::SHIFT,
            _ => return None,
        }
    }
    let code = match *key_part {
        "esc" | "escape" => KeyCode::Esc,
        "enter" | "return" => KeyCode::Enter,
        "tab" => KeyCode::Tab,
        "backtab" => KeyCode::BackTab,
        "backspace" | "bs" => KeyCode::Backspace,
        "delete" | "del" => KeyCode::Delete,
        "home" => KeyCode::Home,
        "end" => KeyCode::End,
        "pgup" | "pageup" => KeyCode::PageUp,
        "pgdn" | "pagedown" => KeyCode::PageDown,
        "up" => KeyCode::Up,
        "down" => KeyCode::Down,
        "left" => KeyCode::Left,
        "right" => KeyCode::Right,
        "space" => KeyCode::Char(' '),
        s if s.starts_with('f') && s.len() >= 2 => {
            let n = s[1..].parse::<u8>().ok()?;
            KeyCode::F(n)
        }
        s if s.chars().count() == 1 => {
            let ch = s.chars().next()?;
            KeyCode::Char(ch.to_ascii_lowercase())
        }
        _ => return None,
    };
    Some((mods, code))
}
