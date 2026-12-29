//! Serializable DTOs shared by `jin-desktop-host`, the Pure-Rust `jin-desktop` binary, and the loopback bridge.

use jin_core::{AgentEvent, Message, ThinkingLevel};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceFileEntry {
    pub path: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrateSummary {
    pub name: String,
    pub files: usize,
    pub rs_files: usize,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceSummary {
    pub name: String,
    pub version: String,
    pub root: String,
    pub crates: Vec<CrateSummary>,
    pub total_files: usize,
    pub rust_files: usize,
    pub files: Vec<WorkspaceFileEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileContentResponse {
    pub path: String,
    pub bytes: u64,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocMeta {
    pub path: String,
    pub alias: String,
    pub title: String,
    pub bytes: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionSummary {
    pub id: String,
    pub name: String,
    pub workdir: String,
    pub message_count: usize,
    pub token_count: usize,
    pub parent_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionDetail {
    pub id: String,
    pub name: String,
    pub workdir: String,
    pub messages: Vec<Message>,
    pub token_count: usize,
    pub parent_id: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderSummary {
    pub id: String,
    pub display_name: String,
    pub protocol: String,
    pub default_model: String,
    pub base_url: String,
    pub api_key_env: String,
    pub has_key: bool,
    pub key_source: String,
    pub cached_models: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopConfigView {
    pub default_provider: String,
    pub default_model: String,
    pub max_tool_iterations: usize,
    pub temperature: f32,
    pub thinking_level: ThinkingLevel,
    pub system_prompt: String,
    pub auto_verify: bool,
    pub workdir: String,
    pub active_session_id: String,
    pub active_session_name: String,
    pub checkpoint_count: usize,
    pub context_tokens: usize,
    pub compaction_threshold: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DesktopConfigPatch {
    pub default_provider: Option<String>,
    pub default_model: Option<String>,
    pub max_tool_iterations: Option<usize>,
    pub temperature: Option<f32>,
    pub thinking_level: Option<ThinkingLevel>,
    pub system_prompt: Option<String>,
    pub auto_verify: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelDiscoveryResult {
    pub provider_id: String,
    pub models: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtensionSummary {
    pub name: String,
    pub version: String,
    pub description: String,
    pub target: String,
    pub trust_state: String,
    pub capabilities: Vec<String>,
    pub tools_count: usize,
    pub providers_count: usize,
    pub has_desktop_ui: bool,
    pub has_tui_ui: bool,
    pub source_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopPanelRuntime {
    pub extension_name: String,
    pub id: String,
    pub title: String,
    pub zone: String,
    pub description: String,
    pub entry_path: Option<String>,
    pub html_content: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopToolbarActionRuntime {
    pub extension_name: String,
    pub label: String,
    pub action: String,
    pub tooltip: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DesktopUiRuntimeConfig {
    pub accent_color: Option<String>,
    pub preview_layout: Option<String>,
    pub css_vars: HashMap<String, String>,
    pub dock_panels: Vec<DesktopPanelRuntime>,
    pub toolbar_actions: Vec<DesktopToolbarActionRuntime>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeparatedExtensionsReport {
    pub desktop_dir: String,
    pub terminal_dir: String,
    pub desktop_extensions: Vec<ExtensionSummary>,
    pub terminal_extensions: Vec<ExtensionSummary>,
    pub shared_functional: Vec<ExtensionSummary>,
    pub desktop_ui: DesktopUiRuntimeConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtensionTrustAction {
    Acknowledge,
    Trust,
    Kill,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalDecisionDto {
    AllowOnce,
    AllowSession,
    AlwaysAllowRule,
    Deny,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreviewServerStatus {
    pub running: bool,
    pub url: Option<String>,
    pub script: Option<String>,
    pub project_dir: String,
    pub pid: Option<u32>,
    pub last_output: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreviewProjectCandidate {
    pub label: String,
    pub kind: String,
    pub path: String,
    pub url: Option<String>,
    pub script: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreviewDetectionReport {
    pub workdir: String,
    pub static_files: Vec<String>,
    pub dev_scripts: Vec<PreviewProjectCandidate>,
    pub active_local_urls: Vec<String>,
    pub server_status: PreviewServerStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckpointSummaryDto {
    pub label: String,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event", content = "payload", rename_all = "snake_case")]
pub enum HostEvent {
    Agent(AgentEvent),
    ApprovalRequested {
        id: String,
        tool: String,
        summary: String,
        detail: String,
    },
    ApprovalResolved {
        id: String,
        decision: ApprovalDecisionDto,
    },
    SessionUpdated {
        session: SessionSummary,
    },
    PreviewReload {
        reason: String,
        path: Option<String>,
    },
    TurnState {
        running: bool,
    },
}
