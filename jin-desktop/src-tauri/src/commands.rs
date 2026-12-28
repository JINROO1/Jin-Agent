//! Typed Tauri v2 IPC commands delegating directly to `jin_desktop_host::DesktopHost`.

use crate::DesktopState;
use jin_desktop_host::{
    ApprovalDecisionDto, CheckpointSummaryDto, DesktopConfigPatch, DesktopConfigView, DocMeta,
    ExtensionTrustAction, FileContentResponse, ModelDiscoveryResult, PreviewDetectionReport,
    PreviewServerStatus, ProviderSummary, SeparatedExtensionsReport, SessionDetail,
    SessionSummary, WorkspaceSummary,
};
use tauri::State;

#[tauri::command]
pub fn get_workspace_summary(state: State<'_, DesktopState>) -> Result<WorkspaceSummary, String> {
    state.host.get_workspace_summary()
}

#[tauri::command]
pub fn read_workspace_file(
    path: String,
    state: State<'_, DesktopState>,
) -> Result<FileContentResponse, String> {
    state.host.read_workspace_file(&path)
}

#[tauri::command]
pub async fn set_workspace_root(
    path: String,
    state: State<'_, DesktopState>,
) -> Result<String, String> {
    state.host.set_workspace_root(&path).await
}

#[tauri::command]
pub fn list_docs(state: State<'_, DesktopState>) -> Vec<DocMeta> {
    state.host.list_docs()
}

#[tauri::command]
pub fn read_doc(key: String, state: State<'_, DesktopState>) -> Result<String, String> {
    state.host.read_doc(&key)
}

#[tauri::command]
pub async fn get_config(state: State<'_, DesktopState>) -> Result<DesktopConfigView, String> {
    state.host.get_config().await
}

#[tauri::command]
pub async fn update_config(
    patch: DesktopConfigPatch,
    state: State<'_, DesktopState>,
) -> Result<DesktopConfigView, String> {
    state.host.update_config(patch).await
}

#[tauri::command]
pub fn list_providers(state: State<'_, DesktopState>) -> Vec<ProviderSummary> {
    state.host.list_providers()
}

#[tauri::command]
pub async fn set_provider_api_key(
    provider_id: String,
    api_key: String,
    state: State<'_, DesktopState>,
) -> Result<ProviderSummary, String> {
    state.host.set_provider_api_key(&provider_id, &api_key).await
}

#[tauri::command]
pub async fn remove_provider_api_key(
    provider_id: String,
    state: State<'_, DesktopState>,
) -> Result<ProviderSummary, String> {
    state.host.remove_provider_api_key(&provider_id).await
}

#[tauri::command]
pub async fn discover_provider_models(
    provider_id: String,
    api_key: Option<String>,
    state: State<'_, DesktopState>,
) -> Result<ModelDiscoveryResult, String> {
    state
        .host
        .discover_provider_models(&provider_id, api_key.as_deref())
        .await
}

#[tauri::command]
pub fn list_sessions(state: State<'_, DesktopState>) -> Result<Vec<SessionSummary>, String> {
    state.host.list_sessions()
}

#[tauri::command]
pub async fn active_session(state: State<'_, DesktopState>) -> Result<SessionDetail, String> {
    Ok(state.host.active_session().await)
}

#[tauri::command]
pub async fn create_session(
    name: Option<String>,
    state: State<'_, DesktopState>,
) -> Result<SessionDetail, String> {
    state.host.create_session(name.as_deref()).await
}

#[tauri::command]
pub async fn open_session(
    id: String,
    state: State<'_, DesktopState>,
) -> Result<SessionDetail, String> {
    state.host.open_session(&id).await
}

#[tauri::command]
pub async fn rename_session(
    id: String,
    name: String,
    state: State<'_, DesktopState>,
) -> Result<SessionSummary, String> {
    state.host.rename_session(&id, &name).await
}

#[tauri::command]
pub async fn delete_session(id: String, state: State<'_, DesktopState>) -> Result<bool, String> {
    state.host.delete_session(&id).await
}

#[tauri::command]
pub async fn fork_session(
    id: String,
    name: Option<String>,
    state: State<'_, DesktopState>,
) -> Result<SessionDetail, String> {
    state.host.fork_session(&id, name.as_deref()).await
}

#[tauri::command]
pub fn export_session_markdown(
    id: String,
    state: State<'_, DesktopState>,
) -> Result<String, String> {
    state.host.export_session_markdown(&id)
}

#[tauri::command]
pub async fn list_checkpoints(
    state: State<'_, DesktopState>,
) -> Result<Vec<CheckpointSummaryDto>, String> {
    Ok(state.host.list_checkpoints().await)
}

#[tauri::command]
pub async fn rollback_last_checkpoint(
    state: State<'_, DesktopState>,
) -> Result<Option<CheckpointSummaryDto>, String> {
    state.host.rollback_last_checkpoint().await
}

#[tauri::command]
pub async fn compact_session(
    state: State<'_, DesktopState>,
) -> Result<(usize, usize), String> {
    state.host.compact_session().await
}

#[tauri::command]
pub async fn send_prompt(prompt: String, state: State<'_, DesktopState>) -> Result<(), String> {
    state.host.send_prompt(prompt).await
}

#[tauri::command]
pub fn cancel_turn(state: State<'_, DesktopState>) {
    state.host.cancel_turn();
}

#[tauri::command]
pub fn resolve_approval(
    id: String,
    decision: ApprovalDecisionDto,
    state: State<'_, DesktopState>,
) -> bool {
    state.host.resolve_approval(&id, decision)
}

#[tauri::command]
pub fn list_extensions_separated(state: State<'_, DesktopState>) -> SeparatedExtensionsReport {
    state.host.list_extensions_separated()
}

#[tauri::command]
pub fn set_extension_trust(
    name: String,
    action: ExtensionTrustAction,
    state: State<'_, DesktopState>,
) -> Result<SeparatedExtensionsReport, String> {
    state.host.set_extension_trust(&name, action)
}

#[tauri::command]
pub fn detect_preview_targets(state: State<'_, DesktopState>) -> PreviewDetectionReport {
    state.host.detect_preview_targets()
}

#[tauri::command]
pub fn preview_status(state: State<'_, DesktopState>) -> PreviewServerStatus {
    state.host.preview_status()
}

#[tauri::command]
pub fn start_preview_server(
    dir: String,
    script: String,
    state: State<'_, DesktopState>,
) -> Result<PreviewServerStatus, String> {
    state.host.start_preview_server(&dir, &script)
}

#[tauri::command]
pub fn stop_preview_server(state: State<'_, DesktopState>) -> PreviewServerStatus {
    state.host.stop_preview_server()
}

#[tauri::command]
pub fn validate_preview_url(
    url: String,
    allow_remote_https: bool,
    state: State<'_, DesktopState>,
) -> Result<String, String> {
    state.host.validate_preview_url(&url, allow_remote_https)
}
