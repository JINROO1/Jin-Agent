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
pub struct WorkspaceAttachmentResponse {
    pub path: String,
    pub kind: String,
    pub mime: String,
    pub bytes: u64,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub base64: Option<String>,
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
    pub theme: String,
    pub language: String,
    pub bell_enabled: bool,
    pub compact_mode: bool,
    pub active_agent: Option<String>,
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
    pub theme: Option<String>,
    pub language: Option<String>,
    pub bell_enabled: Option<bool>,
    pub compact_mode: Option<bool>,
    pub active_agent: Option<String>,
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
    AskRequested {
        id: String,
        question: String,
        choices: Vec<String>,
    },
    AskResolved {
        id: String,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitFileDiffDto {
    pub path: String,
    pub additions: usize,
    pub deletions: usize,
    pub status: String,
    pub diff: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitStatusResponse {
    pub available: bool,
    pub branch: String,
    pub dirty_count: usize,
    pub staged_count: usize,
    pub untracked_count: usize,
    pub files: Vec<String>,
}

fn default_stdio_transport() -> String {
    "stdio".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitDiffResponse {
    pub available: bool,
    pub branch: String,
    pub files: Vec<GitFileDiffDto>,
    #[serde(default)]
    pub conflicts: Vec<String>,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitRevertRequest {
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerDto {
    pub id: String,
    #[serde(default = "default_stdio_transport")]
    pub transport: String,
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub auth_token: Option<String>,
    pub exposure_mode: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpAddRequest {
    pub id: String,
    #[serde(default)]
    pub transport: Option<String>,
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub args: Option<Vec<String>>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub auth_token: Option<String>,
    pub exposure_mode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpTestResultDto {
    pub id: String,
    pub transport: String,
    pub ok: bool,
    pub tools_count: usize,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolSummaryDto {
    pub name: String,
    pub description: String,
    pub active: bool,
    pub essential: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolToggleRequest {
    pub name: String,
    #[serde(default)]
    pub active: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentSummaryDto {
    pub id: String,
    pub role: String,
    pub task: String,
    pub status: String,
    pub created_at: String,
    pub output_preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentProfileDto {
    pub id: String,
    pub label: String,
    pub description: String,
    pub model_hint: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentSpawnRequest {
    pub role: String,
    pub task: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentSteerRequest {
    pub id: String,
    pub instruction: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoctorCheckDto {
    pub id: String,
    pub label: String,
    pub status: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoctorReportDto {
    pub ok: bool,
    pub checked_at: String,
    pub checks: Vec<DoctorCheckDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtensionCreateRequest {
    pub name: String,
    pub description: String,
    pub target: String,
    pub accent_color: Option<String>,
    pub panel_title: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtensionCreateResponse {
    pub name: String,
    pub target: String,
    pub manifest_path: String,
    pub report: SeparatedExtensionsReport,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShellRunRequest {
    pub command: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShellRunResponse {
    pub command: String,
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryEntryDto {
    pub id: String,
    pub kind: String,
    pub content: String,
    pub tags: Vec<String>,
    pub importance: u8,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryCreateRequest {
    pub kind: Option<String>,
    pub content: String,
    pub tags: Option<Vec<String>>,
    pub importance: Option<u8>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitReviewFindingDto {
    pub severity: String,
    pub file: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitReviewResponse {
    pub available: bool,
    pub branch: String,
    pub files_reviewed: usize,
    pub findings: Vec<GitReviewFindingDto>,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitCommitRequest {
    pub message: Option<String>,
    pub stage_all: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GitCommitResponse {
    pub committed: bool,
    pub suggested_message: String,
    pub output: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatsResponseDto {
    pub session_count: usize,
    pub total_messages: usize,
    pub total_tokens: usize,
    pub active_messages: usize,
    pub active_tokens: usize,
    pub estimated_cost_usd: f64,
    pub compaction_threshold: usize,
    pub provider: String,
    pub model: String,
    pub thinking_level: String,
    pub max_tool_iterations: usize,
    pub custom_agents_count: usize,
    pub memories_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogLineDto {
    pub timestamp: String,
    pub level: String,
    pub source: String,
    pub message: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LinkedSubagentDto {
    pub id: String,
    pub name: String,
    pub description: String,
    pub system_prompt: String,
    pub allowed_tools: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentProfileDto {
    pub id: String,
    pub name: String,
    pub description: String,
    pub system_prompt: String,
    pub provider: Option<String>,
    pub model: Option<String>,
    pub allowed_tools: Vec<String>,
    #[serde(default)]
    pub subagents: Vec<LinkedSubagentDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomProviderRequest {
    pub id: String,
    pub display_name: String,
    pub protocol: String,
    pub base_url: String,
    pub default_model: String,
    pub api_key_env: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentUndoResponse {
    pub removed_prompt: Option<String>,
    pub restored_files: usize,
    pub session: SessionDetail,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateExtensionPromptRequest {
    pub prompt: String,
    #[serde(default)]
    pub run: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateExtensionPromptResponse {
    pub full_prompt: String,
    pub extensions_dir: String,
    pub started: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BansosRelayItemDto {
    pub url: String,
    pub label: String,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BansosWarpStatusDto {
    pub installed: bool,
    pub running: bool,
    pub enabled: bool,
    pub proactive: bool,
    pub proxy_url: String,
    pub last_ip: Option<String>,
    pub hops: usize,
    pub burnt_blocks_today: usize,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BansosStatusDto {
    pub installed: bool,
    pub relay_enabled: bool,
    pub active_relay_url: String,
    pub status_bar_shown: bool,
    pub relays: Vec<BansosRelayItemDto>,
    pub warp: BansosWarpStatusDto,
    pub models: Vec<String>,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BansosActionRequest {
    pub action: String,
    #[serde(default)]
    pub arg: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub target: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BansosActionResponse {
    pub ok: bool,
    pub message: String,
    pub status: BansosStatusDto,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageAttachmentDto {
    pub name: String,
    pub mime: String,
    pub base64: String,
    #[serde(default)]
    pub bytes: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SendPromptRequest {
    #[serde(default)]
    pub prompt: String,
    #[serde(default)]
    pub attachments: Vec<ImageAttachmentDto>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SessionPinRequest {
    #[serde(default)]
    pub message_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionPinResponse {
    pub message_id: String,
    pub pinned: bool,
    pub pinned_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptTemplateDto {
    pub id: String,
    pub title: String,
    pub description: String,
    pub prompt: String,
    pub category: String,
    #[serde(default)]
    pub custom: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppendHistoryRequest {
    #[serde(default)]
    pub entry: String,
    #[serde(default)]
    pub clear: bool,
}

