//! Jin Desktop (Tauri v2) backend library.
//!
//! Thin adapter delegating every operation to `jin_desktop_host::DesktopHost`
//! and forwarding live `HostEvent` streams (`AgentEvent`, approvals, session
//! updates, and preview reload notifications) directly to the Tauri webview.

pub mod commands;

use jin_desktop_host::{DesktopHost, HostEvent};
use std::path::PathBuf;
use tauri::Emitter;

/// Shared desktop runtime state managed by Tauri.
pub struct DesktopState {
    pub host: DesktopHost,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let initial_root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let host = DesktopHost::new(initial_root).expect("failed to initialize Jin DesktopHost");
    let state = DesktopState { host: host.clone() };

    tauri::Builder::default()
        .manage(state)
        .setup(move |app| {
            let app_handle = app.handle().clone();
            let mut rx = host.subscribe();
            tauri::async_runtime::spawn(async move {
                loop {
                    match rx.recv().await {
                        Ok(event) => {
                            let _ = app_handle.emit::<HostEvent>("jin://host-event", event);
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(_) => break,
                    }
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_workspace_summary,
            commands::read_workspace_file,
            commands::set_workspace_root,
            commands::list_docs,
            commands::read_doc,
            commands::get_config,
            commands::update_config,
            commands::list_providers,
            commands::set_provider_api_key,
            commands::remove_provider_api_key,
            commands::discover_provider_models,
            commands::list_sessions,
            commands::active_session,
            commands::create_session,
            commands::open_session,
            commands::rename_session,
            commands::delete_session,
            commands::fork_session,
            commands::export_session_markdown,
            commands::list_checkpoints,
            commands::rollback_last_checkpoint,
            commands::compact_session,
            commands::send_prompt,
            commands::cancel_turn,
            commands::resolve_approval,
            commands::list_extensions_separated,
            commands::set_extension_trust,
            commands::detect_preview_targets,
            commands::preview_status,
            commands::start_preview_server,
            commands::stop_preview_server,
            commands::validate_preview_url,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Jin Desktop");
}
