//! Configurable keyboard shortcuts loaded from `~/.jin/agent/keybindings.toml`.

use serde::{Deserialize, Serialize};
use std::path::Path;

/// Keyboard shortcut configuration for the TUI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Keybindings {
    /// Quit the application (default `ctrl+c`).
    pub quit: String,
    /// Toggle right sidebar (default `ctrl+b`).
    pub toggle_sidebar: String,
    /// Cycle theme (default `ctrl+t`).
    pub cycle_theme: String,
    /// Toggle distraction-free focus mode (default `ctrl+f`).
    pub toggle_focus: String,
    /// Expand or collapse tool output cards (default `ctrl+o`).
    pub toggle_tools: String,
    /// Copy last fenced code block via OSC 52 (default `ctrl+y`).
    pub copy_code: String,
    /// Jump to latest message (default `end`).
    pub jump_latest: String,
}

impl Default for Keybindings {
    fn default() -> Self {
        Self {
            quit: "ctrl+c".to_string(),
            toggle_sidebar: "ctrl+b".to_string(),
            cycle_theme: "ctrl+t".to_string(),
            toggle_focus: "ctrl+f".to_string(),
            toggle_tools: "ctrl+o".to_string(),
            copy_code: "ctrl+y".to_string(),
            jump_latest: "end".to_string(),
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
}
