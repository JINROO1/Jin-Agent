//! Jin Desktop (Tauri v2) backend library.
//!
//! Reuses `jin-core`, `jin-ext`, `jin-security`, and `jin-subagent` directly
//! while keeping Desktop UI extensions strictly separated from Terminal TUI extensions.

pub mod commands;
pub mod desktop_ext;
pub mod preview_server;

use std::path::PathBuf;
use std::sync::RwLock;

/// Shared desktop runtime state managed by Tauri.
pub struct DesktopState {
    pub workspace_root: RwLock<PathBuf>,
}

impl DesktopState {
    pub fn new(workspace_root: PathBuf) -> Self {
        Self {
            workspace_root: RwLock::new(workspace_root),
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let initial_root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let state = DesktopState::new(initial_root);

    tauri::Builder::default()
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            commands::get_workspace_summary,
            commands::read_workspace_file,
            commands::list_docs,
            commands::read_doc,
            commands::list_extensions_separated,
            commands::list_providers,
            commands::validate_preview_url,
            commands::set_workspace_root,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Jin Desktop");
}
