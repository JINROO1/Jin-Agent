//! Shared pure-Rust backend runtime for Jin Desktop.
//!
//! Reused directly by both the Pure-Rust `jin-desktop` binary (`jin-desktop/`)
//! and the loopback bridge daemon (`jin-desktop-bridge`) so the workbench runs the
//! real `jin-core` Agent loop, tools, sessions, approvals, config vault, and
//! target-separated extensions with zero simulated logic.

pub mod approval;
pub mod extensions;
pub mod preview;
pub mod types;

pub use approval::{ApprovalBroker, AskBroker};
pub use extensions::{apply_extension_trust, discover_separated_extensions, load_trusted_desktop_ext_manager};
pub use preview::{
    detect_preview_targets, resolve_confined_attachment, resolve_confined_file,
    resolve_confined_preview_asset, validate_preview_url, PreviewProcessSupervisor,
};
pub use types::*;

use jin_core::{
    build_repo_map, fetch_models_for_provider, format_instructions_prompt, get_embedded_doc,
    git_diff_staged, git_diff_working, list_embedded_docs, load_hierarchical_instructions,
    load_rules_for_workdir, walk_workspace_files, Agent, AgentConfig, AgentEvent,
    AgentSubagentRunner, ImageAttachment, JinConfig, MemoryBank, ProviderRegistry, Role, Session,
    SessionManager, SubagentAgentTemplate, Tool, ToolRegistry,
};
use jin_subagent::SubagentManager;
use jin_ext::{
    activate_global_skills, ensure_builtin_global_skills, load_mcp_configs, register_mcp_server,
    register_trusted_extensions, CodemodeRunner, CodemodeTool, McpClient, McpExposureMode,
    McpServerConfig, SkillLoader,
};
use jin_security::CapabilityGate;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use tokio::sync::{broadcast, mpsc, watch, Mutex};

/// Sanitizes pasted API keys by trimming whitespace, quotes, and invisible zero-width characters.
pub fn sanitize_secret_input(raw: &str) -> String {
    let stripped: String = raw
        .chars()
        .filter(|c| !matches!(c, '\u{200B}' | '\u{200C}' | '\u{200D}' | '\u{FEFF}'))
        .collect();
    let trimmed = stripped.trim();
    if (trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2)
        || (trimmed.starts_with('\'') && trimmed.ends_with('\'') && trimmed.len() >= 2)
    {
        trimmed[1..trimmed.len() - 1].trim().to_string()
    } else {
        trimmed.to_string()
    }
}

fn session_to_summary(s: &Session) -> SessionSummary {
    SessionSummary {
        id: s.id.to_string(),
        name: s.name.clone(),
        workdir: s.workdir.display().to_string(),
        message_count: s.messages.len(),
        token_count: s.token_count(),
        parent_id: s.parent_id.map(|u| u.to_string()),
        created_at: s.created_at.to_rfc3339(),
        updated_at: s.updated_at.to_rfc3339(),
    }
}

fn session_to_detail(s: &Session) -> SessionDetail {
    SessionDetail {
        id: s.id.to_string(),
        name: s.name.clone(),
        workdir: s.workdir.display().to_string(),
        messages: s.messages.clone(),
        token_count: s.token_count(),
        parent_id: s.parent_id.map(|u| u.to_string()),
        created_at: s.created_at.to_rfc3339(),
        updated_at: s.updated_at.to_rfc3339(),
    }
}

fn key_source_for(jin_home: &Path, cfg: &JinConfig, provider_id: &str, api_key_env: &str) -> (bool, String) {
    if !api_key_env.is_empty() {
        if let Ok(val) = std::env::var(api_key_env) {
            if !val.trim().is_empty() {
                return (true, "env".into());
            }
        }
    }
    let vault = jin_security::KeyringStore::new("jin-agent", jin_home.join("keys.vault"));
    if vault.get(provider_id).is_some_and(|s| !s.trim().is_empty()) {
        return (true, "vault".into());
    }
    if cfg.api_keys.get(provider_id).is_some_and(|s| !s.trim().is_empty()) {
        return (true, "config".into());
    }
    (false, "none".into())
}

fn build_agent_config(cfg: &JinConfig, jin_home: &Path, workdir: &Path) -> AgentConfig {
    let model_info = cfg.resolve_model_context(&cfg.default_provider, &cfg.default_model);
    let threshold = cfg.effective_compaction_threshold(model_info.context_window);
    let compat = cfg.model_compat(&cfg.default_provider, &cfg.default_model);

    let mut system_prompt = cfg.effective_system_prompt(&cfg.system_prompt);
    system_prompt.push_str("\n\nSelf-Documentation: Use the built-in `self_docs` tool (`list` / `read` / `search`) to inspect Jin's embedded documentation (README.md, docs/EXTENSION_GUIDE.md, docs/USER_GUIDE.md, docs/TUI_DESIGN.md) before creating extensions, WASM plugins, custom themes, UI panels, skills, or MCP configs for Jin.");

    let skills_dir = jin_home.join("skills");
    let _ = ensure_builtin_global_skills(&skills_dir);

    let instr_files = load_hierarchical_instructions(Some(jin_home), workdir);
    let instr_section = format_instructions_prompt(&instr_files);
    if !instr_section.is_empty() {
        system_prompt.push_str("\n\n");
        system_prompt.push_str(&instr_section);
    }

    let mut skills = SkillLoader::new();
    let _ = skills.load_dir(&skills_dir);
    let _ = activate_global_skills(&mut skills);
    let active_skills_section = skills.active_prompt_section();
    if !active_skills_section.is_empty() {
        system_prompt.push_str("\n\n");
        system_prompt.push_str(&active_skills_section);
    }
    let skill_index_section = skills.skill_index_section();
    if !skill_index_section.is_empty() {
        system_prompt.push_str("\n\n");
        system_prompt.push_str(&skill_index_section);
    }

    AgentConfig {
        model: cfg.default_model.clone(),
        provider: cfg.default_provider.clone(),
        max_tool_iterations: cfg.max_tool_iterations,
        temperature: cfg.temperature,
        thinking_level: cfg.thinking_level,
        system_prompt,
        compaction_threshold: threshold,
        compaction_keep_recent: cfg.compaction_keep_recent,
        compat,
    }
}

fn parse_mcp_exposure(raw: Option<&str>) -> McpExposureMode {
    match raw.unwrap_or("Direct").trim().to_ascii_lowercase().as_str() {
        "modelonly" | "model-only" | "model_only" => McpExposureMode::ModelOnly,
        "codemode" => McpExposureMode::Codemode,
        "deferred" => McpExposureMode::Deferred,
        "hidden" => McpExposureMode::Hidden,
        _ => McpExposureMode::Direct,
    }
}

fn format_mcp_exposure(mode: McpExposureMode) -> String {
    match mode {
        McpExposureMode::Direct => "Direct",
        McpExposureMode::ModelOnly => "ModelOnly",
        McpExposureMode::Codemode => "Codemode",
        McpExposureMode::Deferred => "Deferred",
        McpExposureMode::Hidden => "Hidden",
    }
    .into()
}

fn mcp_config_name(cfg: &McpServerConfig) -> &str {
    match cfg {
        McpServerConfig::Stdio { name, .. } | McpServerConfig::Http { name, .. } => name.as_str(),
    }
}

fn mcp_config_to_dto(cfg: &McpServerConfig) -> McpServerDto {
    match cfg {
        McpServerConfig::Stdio {
            name,
            command,
            args,
            exposure,
        } => McpServerDto {
            id: name.clone(),
            transport: "stdio".into(),
            command: command.clone(),
            args: args.clone(),
            url: None,
            auth_token: None,
            exposure_mode: format_mcp_exposure(*exposure),
            enabled: true,
        },
        McpServerConfig::Http {
            name,
            url,
            auth_token,
            exposure,
        } => McpServerDto {
            id: name.clone(),
            transport: "http".into(),
            command: String::new(),
            args: Vec::new(),
            url: Some(url.clone()),
            auth_token: auth_token.as_ref().filter(|s| !s.trim().is_empty()).map(|_| "••••••••".into()),
            exposure_mode: format_mcp_exposure(*exposure),
            enabled: true,
        },
    }
}

fn load_mcp_configs_with_legacy(
    mcp_path: &Path,
    legacy_path: &Path,
) -> Result<Vec<McpServerConfig>, String> {
    if mcp_path.exists() {
        return load_mcp_configs(mcp_path).map_err(|e| format!("Failed to load mcp.json: {e}"));
    }
    if legacy_path.exists() {
        let raw = std::fs::read_to_string(legacy_path)
            .map_err(|e| format!("Failed to read legacy MCP config: {e}"))?;
        let legacy: Vec<McpServerDto> =
            serde_json::from_str(&raw).map_err(|e| format!("Invalid legacy MCP JSON: {e}"))?;
        return Ok(legacy
            .into_iter()
            .map(|item| {
                let exposure = parse_mcp_exposure(Some(&item.exposure_mode));
                if item.transport.eq_ignore_ascii_case("http") {
                    McpServerConfig::Http {
                        name: item.id,
                        url: item.url.unwrap_or_default(),
                        auth_token: item.auth_token,
                        exposure,
                    }
                } else {
                    McpServerConfig::Stdio {
                        name: item.id,
                        command: item.command,
                        args: item.args,
                        exposure,
                    }
                }
            })
            .collect());
    }
    Ok(Vec::new())
}

/// Parses optional leading `[agent:<id>]` and `[mode:<mode>]` directives emitted by Jin Desktop.
pub fn parse_prompt_prefixes(raw: &str) -> (Option<String>, Option<String>, String) {
    let mut rest = raw.trim_start();
    let mut agent_id: Option<String> = None;
    let mut mode_id: Option<String> = None;

    for _ in 0..2 {
        if let Some(after) = rest.strip_prefix("[agent:") {
            if let Some(end) = after.find(']') {
                let id = after[..end].trim();
                if !id.is_empty() {
                    agent_id = Some(id.to_string());
                }
                rest = after[end + 1..].trim_start();
                continue;
            }
        }
        if let Some(after) = rest.strip_prefix("[mode:") {
            if let Some(end) = after.find(']') {
                let m = after[..end].trim().to_ascii_lowercase();
                if !m.is_empty() {
                    mode_id = Some(m);
                }
                rest = after[end + 1..].trim_start();
                continue;
            }
        }
        break;
    }

    (agent_id, mode_id, rest.to_string())
}

fn mode_directive(mode: &str) -> Option<&'static str> {
    match mode {
        "chat" => Some("[MODE: CHAT] Answer concisely and conversationally without editing files unless explicitly requested."),
        "code" => Some("[MODE: CODE] Implement changes directly using minimal, clean, well-tested patches."),
        "plan" => Some("[MODE: PLAN] Analyze the codebase thoroughly first and propose a clear step-by-step plan before modifying files."),
        "review" => Some("[MODE: REVIEW] Audit code carefully for bugs, edge cases, security risks, and regressions. Prefer findings over edits."),
        _ => None,
    }
}

/// Temporarily applies a custom agent profile (`provider`, `model`, `system_prompt`, `allowed_tools`, linked `subagents`)
/// and/or prompt mode directive to the running `Agent`. Returns `true` if `AgentConfig` was mutated and must be restored.
fn apply_agent_and_mode_overrides(
    agent: &mut Agent,
    cfg: &JinConfig,
    agent_id: Option<&str>,
    mode_id: Option<&str>,
) -> bool {
    let profile = agent_id.and_then(|id| cfg.custom_agents.iter().find(|a| a.id == id));
    let mode_text = mode_id.and_then(mode_directive);
    if profile.is_none() && mode_text.is_none() {
        return false;
    }

    let mut extra_sections: Vec<String> = Vec::new();
    let mut next_provider: Option<String> = None;
    let mut next_model: Option<String> = None;

    if let Some(p) = profile {
        if let Some(ref prov) = p.provider {
            if !prov.trim().is_empty() {
                next_provider = Some(prov.trim().to_string());
            }
        }
        if let Some(ref m) = p.model {
            if !m.trim().is_empty() {
                next_model = Some(m.trim().to_string());
            }
        }
        if !p.system_prompt.trim().is_empty() {
            extra_sections.push(p.system_prompt.trim().to_string());
        }
        if !p.allowed_tools.is_empty() {
            extra_sections.push(format!(
                "[ALLOWED TOOLS] Restrict your tool usage to: {}.",
                p.allowed_tools.join(", ")
            ));
        }
        let roster = JinConfig::format_subagent_roster(p);
        if !roster.trim().is_empty() {
            extra_sections.push(roster.trim().to_string());
        }
    }

    if let Some(mt) = mode_text {
        extra_sections.push(mt.to_string());
    }

    agent.update_config(|c| {
        if let Some(prov) = next_provider {
            c.provider = prov;
        }
        if let Some(m) = next_model {
            c.model = m;
        }
        if !extra_sections.is_empty() {
            let base = c.system_prompt.trim();
            if base.is_empty() {
                c.system_prompt = extra_sections.join("\n\n");
            } else {
                c.system_prompt = format!("{base}\n\n{}", extra_sections.join("\n\n"));
            }
        }
    });
    if let Some(p) = profile {
        let allow = if p.allowed_tools.is_empty() {
            None
        } else {
            Some(p.allowed_tools.clone())
        };
        agent.tools().set_active_tools(allow, true);
        agent.tools().set_subagent_profiles(p.subagents.clone());
    }
    true
}

/// Complete stateful backend powering Jin Desktop.
#[derive(Clone)]
pub struct DesktopHost {
    jin_home: PathBuf,
    workspace_root: Arc<RwLock<PathBuf>>,
    config: Arc<RwLock<JinConfig>>,
    session_manager: SessionManager,
    agent: Arc<Mutex<Agent>>,
    tools: Arc<ToolRegistry>,
    codemode_pool: Arc<ToolRegistry>,
    subagent_manager: Arc<SubagentManager>,
    approval_broker: ApprovalBroker,
    ask_broker: AskBroker,
    cancel_tx: Arc<RwLock<Option<watch::Sender<bool>>>>,
    turn_running: Arc<RwLock<bool>>,
    events: broadcast::Sender<HostEvent>,
    preview: Arc<PreviewProcessSupervisor>,
}

impl DesktopHost {
    /// Creates a new `DesktopHost` using the standard `~/.jin/agent` home directory.
    pub fn new(workspace_root: PathBuf) -> Result<Self, String> {
        Self::with_home(workspace_root, JinConfig::default_home_dir())
    }

    /// Creates a `DesktopHost` with an explicit `jin_home` directory (useful for tests & isolation).
    pub fn with_home(workspace_root: PathBuf, jin_home: PathBuf) -> Result<Self, String> {
        let canonical_root =
            std::fs::canonicalize(&workspace_root).unwrap_or(workspace_root.clone());
        let cfg_path = jin_home.join("config.toml");
        let cfg = JinConfig::load_for_workdir(&cfg_path, &canonical_root)
            .map_err(|e| format!("Failed to load Jin config: {e}"))?;

        let sessions_dir = jin_home.join("sessions");
        let session_manager = SessionManager::new(&sessions_dir);
        let session = session_manager
            .load_latest_for_workdir(&canonical_root)
            .unwrap_or_else(|_| Session::new("new", &canonical_root));

        let memory = Arc::new(MemoryBank::new(
            jin_home.join("memory"),
            cfg.cass_endpoint.clone(),
        ));
        let skills_dir = jin_home.join("skills");
        let tools = Arc::new(ToolRegistry::with_builtins(
            Arc::clone(&memory),
            skills_dir.clone(),
            None,
        ));
        let codemode_pool = Arc::new(ToolRegistry::with_builtins(
            Arc::clone(&memory),
            skills_dir.clone(),
            None,
        ));
        let ext_mgr = Arc::new(RwLock::new(load_trusted_desktop_ext_manager(&jin_home)));
        let _ = register_trusted_extensions(Arc::clone(&ext_mgr), &tools);
        let _ = register_trusted_extensions(ext_mgr, &codemode_pool);

        let providers = Arc::new(ProviderRegistry::from_config(&cfg));
        let gate = Arc::new(CapabilityGate::new().map_err(|e| format!("Security gate error: {e}"))?);
        let rules = Arc::new(RwLock::new(load_rules_for_workdir(&cfg, &canonical_root)));

        if let Ok(cm_runner) = CodemodeRunner::new(Arc::clone(&codemode_pool)) {
            let cm_runner = cm_runner.with_gate(Arc::clone(&gate));
            tools.register(Arc::new(CodemodeTool::new(Arc::new(cm_runner))));
        }

        let agent_cfg = build_agent_config(&cfg, &jin_home, &canonical_root);
        let subagent_runner = Arc::new(AgentSubagentRunner::new(
            SubagentAgentTemplate {
                provider: agent_cfg.provider.clone(),
                model: agent_cfg.model.clone(),
                max_tool_iterations: agent_cfg.max_tool_iterations,
                temperature: agent_cfg.temperature,
                thinking_level: agent_cfg.thinking_level,
                system_prompt: agent_cfg.system_prompt.clone(),
                compaction_threshold: agent_cfg.compaction_threshold,
                compaction_keep_recent: agent_cfg.compaction_keep_recent,
                compat: agent_cfg.compat.clone(),
                workdir: canonical_root.clone(),
                skills_dir: skills_dir.clone(),
            },
            Arc::clone(&providers),
            Arc::clone(&gate),
            Arc::clone(&memory),
            Arc::clone(&tools),
            None,
        ));
        let subagent_manager = Arc::new(SubagentManager::new(subagent_runner, None));
        tools.attach_subagent_manager(Arc::clone(&subagent_manager));
        if let Some(active) = cfg.active_agent_profile() {
            tools.set_subagent_profiles(active.subagents.clone());
            if !active.allowed_tools.is_empty() {
                tools.set_active_tools(Some(active.allowed_tools.clone()), true);
                codemode_pool.set_active_tools(Some(active.allowed_tools.clone()), true);
            }
        }

        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            let mcp_path = jin_home.join("mcp.json");
            let legacy_mcp_path = jin_home.join("mcp_servers.json");
            let tools_bg = Arc::clone(&tools);
            let pool_bg = Arc::clone(&codemode_pool);
            handle.spawn(async move {
                if let Ok(servers) = load_mcp_configs_with_legacy(&mcp_path, &legacy_mcp_path) {
                    for srv in servers {
                        let _ = register_mcp_server(srv, &tools_bg, &pool_bg).await;
                    }
                }
            });

            let need_bansos = cfg.default_provider == "bansos"
                || jin_home.join("extensions").join("jin-bansos").exists();
            if need_bansos {
                handle.spawn(async move {
                    jin_core::bansos::refresh_opencode_ua().await;
                    let _ = jin_core::bansos::ensure_alive_catalog().await;
                });
            }
        }

        let (events, _) = broadcast::channel(256);
        let approval_broker = ApprovalBroker::new(events.clone());
        let ask_broker = AskBroker::new(events.clone());

        let agent = Agent::new(agent_cfg, session, Arc::clone(&tools), providers, gate)
            .with_session_manager(session_manager.clone())
            .with_approval_handler(Arc::new(approval_broker.clone()))
            .with_ask_handler(Arc::new(ask_broker.clone()))
            .with_permission_rules(rules)
            .with_hooks(cfg.hooks.clone())
            .with_auto_verify(cfg.auto_verify)
            .with_memory_bank(memory);

        let preview = Arc::new(PreviewProcessSupervisor::new(
            canonical_root.display().to_string(),
        ));

        Ok(Self {
            jin_home,
            workspace_root: Arc::new(RwLock::new(canonical_root)),
            config: Arc::new(RwLock::new(cfg)),
            session_manager,
            agent: Arc::new(Mutex::new(agent)),
            tools,
            codemode_pool,
            subagent_manager,
            approval_broker,
            ask_broker,
            cancel_tx: Arc::new(RwLock::new(None)),
            turn_running: Arc::new(RwLock::new(false)),
            events,
            preview,
        })
    }

    pub fn subscribe(&self) -> broadcast::Receiver<HostEvent> {
        self.events.subscribe()
    }

    pub fn jin_home(&self) -> &Path {
        &self.jin_home
    }

    pub fn workspace_root(&self) -> PathBuf {
        self.workspace_root
            .read()
            .map(|g| g.clone())
            .unwrap_or_else(|_| PathBuf::from("."))
    }

    fn config_path(&self) -> PathBuf {
        self.jin_home.join("config.toml")
    }

    pub fn is_turn_running(&self) -> bool {
        self.turn_running.read().map(|g| *g).unwrap_or(false)
    }

    pub fn get_workspace_summary(&self) -> Result<WorkspaceSummary, String> {
        let root = self.workspace_root();
        let rel_files = walk_workspace_files(&root, 400);
        let mut files = Vec::new();
        let mut rust_files = 0usize;
        for rel in rel_files {
            let full = root.join(&rel);
            let bytes = std::fs::metadata(&full).map(|m| m.len()).unwrap_or(0);
            if rel.ends_with(".rs") {
                rust_files += 1;
            }
            files.push(WorkspaceFileEntry { path: rel, bytes });
        }
        let known_crates = [
            "jin-security",
            "jin-subagent",
            "jin-core",
            "jin-ext",
            "jin-rpc",
            "jin-sdk",
            "jin-tui",
            "jin-cli",
            "jin-desktop-host",
            "jin-desktop",
        ];
        let mut crates = Vec::new();
        for name in known_crates {
            let matched: Vec<_> = files
                .iter()
                .filter(|f| f.path.starts_with(&format!("{name}/")))
                .collect();
            if !matched.is_empty() {
                crates.push(CrateSummary {
                    name: name.to_string(),
                    files: matched.len(),
                    rs_files: matched.iter().filter(|f| f.path.ends_with(".rs")).count(),
                    bytes: matched.iter().map(|f| f.bytes).sum(),
                });
            }
        }
        Ok(WorkspaceSummary {
            name: root
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "Jin Workspace".into()),
            version: env!("CARGO_PKG_VERSION").into(),
            root: root.display().to_string(),
            crates,
            total_files: files.len(),
            rust_files,
            files,
        })
    }

    pub async fn set_workspace_root(&self, path: &str) -> Result<String, String> {
        let canonical = std::fs::canonicalize(PathBuf::from(path.trim()))
            .map_err(|_| "Selected folder does not exist.".to_string())?;
        if !canonical.is_dir() {
            return Err("Selected path must be a directory.".into());
        }
        self.preview.stop();
        if let Ok(mut guard) = self.workspace_root.write() {
            *guard = canonical.clone();
        }
        let reloaded_cfg = JinConfig::load_for_workdir(&self.config_path(), &canonical)
            .ok()
            .or_else(|| self.config.read().ok().map(|g| g.clone()));
        if let Some(ref cfg) = reloaded_cfg {
            if let Ok(mut guard) = self.config.write() {
                *guard = cfg.clone();
            }
        }
        let mut agent = self.agent.lock().await;
        agent.set_workdir(canonical.clone());
        if let Some(cfg) = reloaded_cfg {
            let next_agent_cfg = build_agent_config(&cfg, &self.jin_home, &canonical);
            agent.update_config(|c| *c = next_agent_cfg);
        }
        Ok(canonical.display().to_string())
    }

    pub fn read_workspace_file(&self, rel_path: &str) -> Result<FileContentResponse, String> {
        let root = self.workspace_root();
        let (resolved, bytes) = resolve_confined_file(&root, rel_path)?;
        let content = std::fs::read_to_string(&resolved)
            .map_err(|_| "File is not valid UTF-8 text.".to_string())?;
        Ok(FileContentResponse {
            path: rel_path.to_string(),
            bytes,
            content,
        })
    }

    pub fn read_workspace_attachment(
        &self,
        rel_path: &str,
    ) -> Result<WorkspaceAttachmentResponse, String> {
        let root = self.workspace_root();
        let (resolved, bytes) = resolve_confined_attachment(&root, rel_path)?;
        let ext = resolved
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_ascii_lowercase());
        if matches!(
            ext.as_deref(),
            Some("png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp")
        ) {
            let img = ImageAttachment::from_path(&resolved).map_err(|e| e.to_string())?;
            return Ok(WorkspaceAttachmentResponse {
                path: rel_path.to_string(),
                kind: "image".into(),
                mime: img.mime,
                bytes: img.bytes as u64,
                content: None,
                base64: Some(img.base64),
            });
        }
        if bytes > 512 * 1024 {
            return Err("Text attachment exceeds 512 KiB limit.".into());
        }
        let content = std::fs::read_to_string(&resolved)
            .map_err(|_| "File is not valid UTF-8 text or supported image format.".to_string())?;
        Ok(WorkspaceAttachmentResponse {
            path: rel_path.to_string(),
            kind: "text".into(),
            mime: "text/plain".into(),
            bytes,
            content: Some(content),
            base64: None,
        })
    }

    pub fn list_docs(&self) -> Vec<DocMeta> {
        list_embedded_docs()
            .iter()
            .map(|d| DocMeta {
                path: d.path.into(),
                alias: d.alias.into(),
                title: d.title.into(),
                bytes: d.content.len(),
            })
            .collect()
    }

    pub fn read_doc(&self, key: &str) -> Result<String, String> {
        get_embedded_doc(key)
            .map(|d| d.content.to_string())
            .ok_or_else(|| format!("Unknown embedded doc '{key}'."))
    }

    pub async fn get_config(&self) -> Result<DesktopConfigView, String> {
        let cfg = self
            .config
            .read()
            .map_err(|_| "config lock poisoned".to_string())?
            .clone();
        let agent = self.agent.lock().await;
        Ok(DesktopConfigView {
            default_provider: cfg.default_provider,
            default_model: cfg.default_model,
            max_tool_iterations: cfg.max_tool_iterations,
            temperature: cfg.temperature,
            thinking_level: cfg.thinking_level,
            system_prompt: cfg.system_prompt,
            auto_verify: cfg.auto_verify,
            theme: cfg.theme,
            language: cfg.language,
            bell_enabled: cfg.bell_enabled,
            compact_mode: cfg.compact_mode,
            active_agent: cfg.active_agent,
            workdir: self.workspace_root().display().to_string(),
            active_session_id: agent.session().id.to_string(),
            active_session_name: agent.session().name.clone(),
            checkpoint_count: agent.checkpoint_summaries().len(),
            context_tokens: agent.effective_context_tokens(),
            compaction_threshold: agent.compaction_threshold(),
        })
    }

    pub async fn update_config(&self, patch: DesktopConfigPatch) -> Result<DesktopConfigView, String> {
        let active_agent_changed = patch.active_agent.is_some();
        let updated = {
            let mut cfg = self
                .config
                .write()
                .map_err(|_| "config lock poisoned".to_string())?;
            if let Some(p) = patch.default_provider {
                let clean = p.trim();
                if !clean.is_empty() {
                    cfg.default_provider = clean.to_string();
                }
            }
            if let Some(m) = patch.default_model {
                let clean = m.trim();
                if !clean.is_empty() {
                    cfg.default_model = clean.to_string();
                }
            }
            if let Some(max_it) = patch.max_tool_iterations {
                cfg.max_tool_iterations = max_it.min(500);
            }
            if let Some(temp) = patch.temperature {
                cfg.temperature = temp.clamp(0.0, 2.0);
            }
            if let Some(tl) = patch.thinking_level {
                cfg.thinking_level = tl;
            }
            if let Some(sp) = patch.system_prompt {
                if !sp.trim().is_empty() {
                    cfg.system_prompt = sp;
                }
            }
            if let Some(av) = patch.auto_verify {
                cfg.auto_verify = av;
            }
            if let Some(th) = patch.theme {
                let clean = th.trim().to_ascii_lowercase();
                if !clean.is_empty() {
                    cfg.theme = clean;
                }
            }
            if let Some(lang) = patch.language {
                let clean = lang.trim().to_ascii_lowercase();
                if clean == "en" || clean == "es" {
                    cfg.language = clean;
                }
            }
            if let Some(bell) = patch.bell_enabled {
                cfg.bell_enabled = bell;
            }
            if let Some(compact) = patch.compact_mode {
                cfg.compact_mode = compact;
            }
            if let Some(agent_id) = patch.active_agent {
                let clean = agent_id.trim();
                if clean.is_empty() || clean.eq_ignore_ascii_case("default") {
                    cfg.active_agent = None;
                } else if let Some(found) = cfg
                    .custom_agents
                    .iter()
                    .find(|a| a.id.eq_ignore_ascii_case(clean))
                    .map(|a| a.id.clone())
                {
                    cfg.active_agent = Some(found);
                } else {
                    return Err(format!("Agent profile '{clean}' not found."));
                }
            }
            cfg.save_to(&self.config_path())
                .map_err(|e| format!("Failed to save config: {e}"))?;
            cfg.clone()
        };

        if active_agent_changed {
            if let Some(active) = updated.active_agent_profile() {
                self.tools.set_subagent_profiles(active.subagents.clone());
                let allow = if active.allowed_tools.is_empty() {
                    None
                } else {
                    Some(active.allowed_tools.clone())
                };
                self.tools.set_active_tools(allow.clone(), true);
                self.codemode_pool.set_active_tools(allow, true);
            } else {
                self.tools.set_subagent_profiles(Vec::new());
                self.tools.set_active_tools(None, true);
                self.codemode_pool.set_active_tools(None, true);
            }
        }

        {
            let mut agent = self.agent.lock().await;
            let new_agent_cfg = build_agent_config(&updated, &self.jin_home, &self.workspace_root());
            agent.update_config(|c| *c = new_agent_cfg);
            agent.set_auto_verify(updated.auto_verify);
            agent.set_provider_registry(Arc::new(ProviderRegistry::from_config(&updated)));
        }
        self.get_config().await
    }

    pub fn list_providers(&self) -> Vec<ProviderSummary> {
        let cfg = self.config.read().ok().map(|g| g.clone()).unwrap_or_default();
        cfg.all_providers()
            .into_iter()
            .map(|p| {
                let (has_key, key_source) = key_source_for(&self.jin_home, &cfg, &p.id, &p.api_key_env);
                let cached_models = cfg
                    .discovered_models_cache
                    .get(&p.id)
                    .cloned()
                    .unwrap_or_default();
                ProviderSummary {
                    id: p.id,
                    display_name: p.display_name,
                    protocol: format!("{:?}", p.protocol),
                    default_model: p.default_model,
                    base_url: p.base_url,
                    api_key_env: p.api_key_env,
                    has_key,
                    key_source,
                    cached_models,
                }
            })
            .collect()
    }

    pub async fn set_provider_api_key(
        &self,
        provider_id: &str,
        raw_key: &str,
    ) -> Result<ProviderSummary, String> {
        let clean_id = provider_id.trim();
        let clean_key = sanitize_secret_input(raw_key);
        if clean_id.is_empty() || clean_key.is_empty() {
            return Err("Provider ID and API key are required.".into());
        }
        let updated = {
            let mut cfg = self
                .config
                .write()
                .map_err(|_| "config lock poisoned".to_string())?;
            let _backend = cfg.store_api_key(clean_id, &clean_key);
            cfg.save_to(&self.config_path())
                .map_err(|e| format!("Failed to save config: {e}"))?;
            cfg.clone()
        };
        {
            let mut agent = self.agent.lock().await;
            agent.set_provider_registry(Arc::new(ProviderRegistry::from_config(&updated)));
        }
        self.list_providers()
            .into_iter()
            .find(|p| p.id == clean_id)
            .ok_or_else(|| format!("Unknown provider '{clean_id}'."))
    }

    pub async fn remove_provider_api_key(&self, provider_id: &str) -> Result<ProviderSummary, String> {
        let clean_id = provider_id.trim();
        let updated = {
            let mut cfg = self
                .config
                .write()
                .map_err(|_| "config lock poisoned".to_string())?;
            cfg.purge_api_key(clean_id);
            cfg.save_to(&self.config_path())
                .map_err(|e| format!("Failed to save config: {e}"))?;
            cfg.clone()
        };
        {
            let mut agent = self.agent.lock().await;
            agent.set_provider_registry(Arc::new(ProviderRegistry::from_config(&updated)));
        }
        self.list_providers()
            .into_iter()
            .find(|p| p.id == clean_id)
            .ok_or_else(|| format!("Unknown provider '{clean_id}'."))
    }

    pub async fn discover_provider_models(
        &self,
        provider_id: &str,
        override_key: Option<&str>,
    ) -> Result<ModelDiscoveryResult, String> {
        let clean_id = provider_id.trim();
        let (preset, resolved_key) = {
            let cfg = self
                .config
                .read()
                .map_err(|_| "config lock poisoned".to_string())?;
            let preset = cfg
                .all_providers()
                .into_iter()
                .find(|p| p.id == clean_id)
                .ok_or_else(|| format!("Unknown provider '{clean_id}'."))?;
            let key = if let Some(raw) = override_key {
                let s = sanitize_secret_input(raw);
                if !s.is_empty() {
                    Some(s)
                } else {
                    cfg.resolve_api_key(&preset)
                }
            } else {
                cfg.resolve_api_key(&preset)
            };
            (preset, key)
        };
        let discovered = fetch_models_for_provider(&preset, resolved_key.as_deref(), None).await?;
        let mut ids = Vec::with_capacity(discovered.len());
        {
            let mut cfg = self
                .config
                .write()
                .map_err(|_| "config lock poisoned".to_string())?;
            for (model_id, ctx) in &discovered {
                ids.push(model_id.clone());
                if let Some(window) = ctx {
                    cfg.cache_model_context(clean_id, model_id, *window);
                }
            }
            cfg.cache_discovered_models(clean_id, ids.clone());
            let _ = cfg.save_to(&self.config_path());
        }
        Ok(ModelDiscoveryResult {
            provider_id: clean_id.to_string(),
            models: ids,
        })
    }

    pub fn list_sessions(&self) -> Result<Vec<SessionSummary>, String> {
        let root = self.workspace_root();
        let sessions = self
            .session_manager
            .list_for_workdir(&root)
            .map_err(|e| e.to_string())?;
        Ok(sessions.iter().map(session_to_summary).collect())
    }

    pub async fn active_session(&self) -> SessionDetail {
        let agent = self.agent.lock().await;
        session_to_detail(agent.session())
    }

    pub async fn create_session(&self, name: Option<&str>) -> Result<SessionDetail, String> {
        let root = self.workspace_root();
        let label = name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("new");
        let session = Session::new(label, &root);
        self.session_manager
            .save(&session)
            .map_err(|e| e.to_string())?;
        let mut agent = self.agent.lock().await;
        agent.set_session(session.clone());
        let _ = self.events.send(HostEvent::SessionUpdated {
            session: session_to_summary(&session),
        });
        Ok(session_to_detail(&session))
    }

    pub async fn open_session(&self, id: &str) -> Result<SessionDetail, String> {
        let session = self
            .session_manager
            .load_by_id_or_path(id.trim())
            .map_err(|e| e.to_string())?;
        let mut agent = self.agent.lock().await;
        agent.set_session(session.clone());
        let _ = self.events.send(HostEvent::SessionUpdated {
            session: session_to_summary(&session),
        });
        Ok(session_to_detail(&session))
    }

    pub async fn rename_session(&self, id: &str, new_name: &str) -> Result<SessionSummary, String> {
        let clean = new_name.trim();
        if clean.is_empty() {
            return Err("Session name cannot be empty.".into());
        }
        let updated = self
            .session_manager
            .rename_by_id(id.trim(), clean)
            .map_err(|e| e.to_string())?;
        let mut agent = self.agent.lock().await;
        if agent.session().id == updated.id {
            agent.session_mut().name = updated.name.clone();
        }
        let summary = session_to_summary(&updated);
        let _ = self.events.send(HostEvent::SessionUpdated {
            session: summary.clone(),
        });
        Ok(summary)
    }

    pub async fn delete_session(&self, id: &str) -> Result<bool, String> {
        let deleted = self
            .session_manager
            .delete_by_id(id.trim())
            .map_err(|e| e.to_string())?;
        if deleted {
            let mut agent = self.agent.lock().await;
            if agent.session().id.to_string() == id.trim() {
                let fresh = Session::new("new", self.workspace_root());
                let _ = self.session_manager.save(&fresh);
                agent.set_session(fresh.clone());
                let _ = self.events.send(HostEvent::SessionUpdated {
                    session: session_to_summary(&fresh),
                });
            }
        }
        Ok(deleted)
    }

    pub async fn fork_session(&self, id: &str, new_name: Option<&str>) -> Result<SessionDetail, String> {
        let root = self.workspace_root();
        let label = new_name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("fork");
        let forked = self
            .session_manager
            .fork_to_workdir(id.trim(), label, &root)
            .map_err(|e| e.to_string())?;
        let mut agent = self.agent.lock().await;
        agent.set_session(forked.clone());
        let _ = self.events.send(HostEvent::SessionUpdated {
            session: session_to_summary(&forked),
        });
        Ok(session_to_detail(&forked))
    }

    pub fn export_session_markdown(&self, id: &str) -> Result<String, String> {
        let session = self
            .session_manager
            .load_by_id_or_path(id.trim())
            .map_err(|e| e.to_string())?;
        Ok(session.export_markdown())
    }

    pub async fn toggle_session_pin(&self, message_id: Option<&str>) -> Result<SessionPinResponse, String> {
        let mut agent = self.agent.lock().await;
        let target_idx = match message_id.map(str::trim).filter(|s| !s.is_empty()) {
            Some(id) => agent
                .session()
                .messages
                .iter()
                .position(|m| m.id == id)
                .ok_or_else(|| format!("Message '{id}' not found in active session."))?,
            None => agent
                .session()
                .messages
                .iter()
                .rposition(|m| m.role == Role::Assistant)
                .ok_or_else(|| "No assistant reply in active session to pin.".to_string())?,
        };
        let pinned = agent
            .session_mut()
            .toggle_pin(target_idx)
            .ok_or_else(|| "Failed to toggle pin.".to_string())?;
        let toggled_id = agent.session().messages[target_idx].id.clone();
        agent.save_now();
        let pinned_ids = agent
            .session()
            .messages
            .iter()
            .filter(|m| m.pinned)
            .map(|m| m.id.clone())
            .collect();
        let _ = self.events.send(HostEvent::SessionUpdated {
            session: session_to_summary(agent.session()),
        });
        Ok(SessionPinResponse {
            message_id: toggled_id,
            pinned,
            pinned_ids,
        })
    }

    pub fn list_custom_templates(&self) -> Vec<PromptTemplateDto> {
        #[derive(serde::Deserialize, Default)]
        struct TemplatesFile {
            #[serde(default)]
            templates: Vec<RawTemplate>,
        }
        #[derive(serde::Deserialize)]
        struct RawTemplate {
            name: String,
            #[serde(default)]
            description: String,
            body: String,
            #[serde(default)]
            category: Option<String>,
        }

        let path = self.jin_home.join("templates.toml");
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return Vec::new();
        };
        let Ok(parsed) = toml::from_str::<TemplatesFile>(&raw) else {
            return Vec::new();
        };
        parsed
            .templates
            .into_iter()
            .filter(|t| !t.name.trim().is_empty() && !t.body.trim().is_empty())
            .map(|t| {
                let id = t
                    .name
                    .trim()
                    .to_ascii_lowercase()
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                    .collect::<String>();
                PromptTemplateDto {
                    id: format!("custom-{id}"),
                    title: t.name.trim().to_string(),
                    description: if t.description.trim().is_empty() {
                        "Custom template from templates.toml".into()
                    } else {
                        t.description.trim().to_string()
                    },
                    prompt: t.body,
                    category: t
                        .category
                        .as_deref()
                        .map(str::trim)
                        .filter(|c| matches!(*c, "workflow" | "extension" | "testing" | "design"))
                        .unwrap_or("workflow")
                        .to_string(),
                    custom: true,
                }
            })
            .collect()
    }

    pub fn get_prompt_history(&self) -> Vec<String> {
        let path = self.jin_home.join("history");
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return Vec::new();
        };
        raw.lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| l.replace("\\n", "\n"))
            .rev()
            .take(500)
            .collect()
    }

    pub fn append_prompt_history(&self, req: AppendHistoryRequest) -> Vec<String> {
        let path = self.jin_home.join("history");
        if req.clear {
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&path, "");
            return Vec::new();
        }
        let clean = req.entry.trim();
        if clean.is_empty() || clean.starts_with("/bansos deploy") {
            return self.get_prompt_history();
        }
        let mut oldest_first: Vec<String> = std::fs::read_to_string(&path)
            .ok()
            .map(|raw| {
                raw.lines()
                    .filter(|l| !l.trim().is_empty())
                    .map(|l| l.replace("\\n", "\n"))
                    .collect()
            })
            .unwrap_or_default();
        oldest_first.retain(|item| item != clean);
        oldest_first.push(clean.to_string());
        if oldest_first.len() > 500 {
            let drop_n = oldest_first.len() - 500;
            oldest_first.drain(0..drop_n);
        }
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let body = oldest_first
            .iter()
            .map(|h| h.replace('\n', "\\n"))
            .collect::<Vec<_>>()
            .join("\n");
        let _ = std::fs::write(&path, body);
        oldest_first.into_iter().rev().collect()
    }

    pub async fn list_checkpoints(&self) -> Vec<CheckpointSummaryDto> {
        let agent = self.agent.lock().await;
        agent
            .checkpoint_summaries()
            .into_iter()
            .map(|(label, paths)| CheckpointSummaryDto {
                label,
                files: paths.into_iter().map(|p| p.display().to_string()).collect(),
            })
            .collect()
    }

    pub async fn rollback_last_checkpoint(&self) -> Result<Option<CheckpointSummaryDto>, String> {
        let mut agent = self.agent.lock().await;
        let rolled = agent.rollback_last_checkpoint().map_err(|e| e.to_string())?;
        if let Some((label, paths)) = rolled {
            let _ = self.events.send(HostEvent::PreviewReload {
                reason: "checkpoint_rollback".into(),
                path: paths.first().map(|p| p.display().to_string()),
            });
            Ok(Some(CheckpointSummaryDto {
                label,
                files: paths.into_iter().map(|p| p.display().to_string()).collect(),
            }))
        } else {
            Ok(None)
        }
    }

    pub async fn compact_session(&self) -> Result<(usize, usize), String> {
        let mut agent = self.agent.lock().await;
        let report = agent.compact_smart().await;
        let _ = self.events.send(HostEvent::SessionUpdated {
            session: session_to_summary(agent.session()),
        });
        Ok((report.original_tokens, report.compacted_tokens))
    }

    /// Runs a real `jin-core` agent turn asynchronously, streaming every event onto `self.events`.
    pub async fn send_prompt(&self, prompt: String) -> Result<(), String> {
        self.send_prompt_with_attachments(prompt, Vec::new()).await
    }

    /// Runs a real `jin-core` agent turn with multimodal image attachments and `@mention` expansion.
    pub async fn send_prompt_with_attachments(
        &self,
        prompt: String,
        attachments: Vec<ImageAttachmentDto>,
    ) -> Result<(), String> {
        let clean = prompt.trim().to_string();
        let valid_attachments: Vec<ImageAttachment> = attachments
            .into_iter()
            .take(6)
            .filter_map(|att| {
                let b64 = att.base64.trim().to_string();
                if b64.is_empty() {
                    return None;
                }
                let byte_len = if att.bytes > 0 {
                    att.bytes
                } else {
                    (b64.len() * 3) / 4
                };
                if byte_len > ImageAttachment::MAX_BYTES {
                    return None;
                }
                let mime = if att.mime.trim().starts_with("image/") {
                    att.mime.trim().to_string()
                } else {
                    "image/png".to_string()
                };
                let label = if att.name.trim().is_empty() {
                    "image.png".to_string()
                } else {
                    att.name.trim().to_string()
                };
                Some(ImageAttachment {
                    path: label,
                    mime,
                    base64: b64,
                    bytes: byte_len,
                })
            })
            .collect();

        if clean.is_empty() && valid_attachments.is_empty() {
            return Err("Prompt cannot be empty.".into());
        }
        let prompt_body = if clean.is_empty() {
            "Describe the attached image(s).".to_string()
        } else {
            clean
        };
        {
            let mut running = self
                .turn_running
                .write()
                .map_err(|_| "turn state lock poisoned".to_string())?;
            if *running {
                return Err("An agent turn is already running. Cancel it first.".into());
            }
            *running = true;
        }
        let (cancel_tx, cancel_rx) = watch::channel(false);
        if let Ok(mut slot) = self.cancel_tx.write() {
            *slot = Some(cancel_tx);
        }

        let (agent_id, mode_id, stripped_prompt) = parse_prompt_prefixes(&prompt_body);
        let effective_prompt = if stripped_prompt.trim().is_empty() {
            prompt_body.clone()
        } else {
            stripped_prompt
        };
        let cfg_snapshot = self.config.read().map(|g| g.clone()).ok();
        let workdir = self.workspace_root();

        let agent = Arc::clone(&self.agent);
        let events = self.events.clone();
        let running_flag = Arc::clone(&self.turn_running);
        let cancel_slot = Arc::clone(&self.cancel_tx);
        let broker = self.approval_broker.clone();
        let ask_broker = self.ask_broker.clone();

        tokio::spawn(async move {
            let _ = events.send(HostEvent::TurnState { running: true });
            let (tx, mut rx) = mpsc::channel::<AgentEvent>(128);
            let fwd_events = events.clone();
            let forwarder = tokio::spawn(async move {
                while let Some(evt) = rx.recv().await {
                    if let AgentEvent::FileChanged { ref path, .. } = evt {
                        let _ = fwd_events.send(HostEvent::PreviewReload {
                            reason: "file_changed".into(),
                            path: Some(path.clone()),
                        });
                    }
                    let _ = fwd_events.send(HostEvent::Agent(evt));
                }
            });

            let result = {
                let mut guard = agent.lock().await;
                let prev_cfg = guard.config().clone();
                let applied_override = if let Some(ref cfg) = cfg_snapshot {
                    apply_agent_and_mode_overrides(&mut guard, cfg, agent_id.as_deref(), mode_id.as_deref())
                } else {
                    false
                };
                let recent_errors: Vec<String> = guard
                    .session()
                    .messages
                    .iter()
                    .rev()
                    .filter(|m| {
                        m.tool_success == Some(false)
                            || (m.role == Role::System && m.content.to_ascii_lowercase().contains("error"))
                    })
                    .take(5)
                    .map(|m| {
                        let label = m.tool_name.as_deref().unwrap_or("system");
                        format!("{label}: {}", m.content.lines().next().unwrap_or("").trim())
                    })
                    .collect();
                let expanded_prompt = expand_desktop_at_mentions(&effective_prompt, &workdir, &recent_errors);
                let res = guard
                    .run_prompt_with_attachments(&expanded_prompt, valid_attachments, tx, Some(cancel_rx))
                    .await;
                if applied_override {
                    guard.update_config(|c| {
                        c.provider = prev_cfg.provider;
                        c.model = prev_cfg.model;
                        c.system_prompt = prev_cfg.system_prompt;
                    });
                    let orig_prof = cfg_snapshot.as_ref().and_then(|c| c.active_agent_profile());
                    let orig_tools = orig_prof.and_then(|a| {
                        if a.allowed_tools.is_empty() {
                            None
                        } else {
                            Some(a.allowed_tools.clone())
                        }
                    });
                    guard.tools().set_active_tools(orig_tools, true);
                    guard
                        .tools()
                        .set_subagent_profiles(orig_prof.map(|a| a.subagents.clone()).unwrap_or_default());
                }
                guard.save_now();
                let _ = events.send(HostEvent::SessionUpdated {
                    session: session_to_summary(guard.session()),
                });
                res
            };

            let _ = forwarder.await;
            if let Err(err) = result {
                let _ = events.send(HostEvent::Agent(AgentEvent::Error {
                    message: err.to_string(),
                }));
            }
            broker.cancel_all();
            ask_broker.cancel_all();
            if let Ok(mut slot) = cancel_slot.write() {
                *slot = None;
            }
            if let Ok(mut running) = running_flag.write() {
                *running = false;
            }
            let _ = events.send(HostEvent::TurnState { running: false });
        });

        Ok(())
    }

    pub fn cancel_turn(&self) {
        if let Ok(slot) = self.cancel_tx.read() {
            if let Some(ref tx) = *slot {
                let _ = tx.send(true);
            }
        }
        self.approval_broker.cancel_all();
        self.ask_broker.cancel_all();
    }

    pub fn resolve_approval(&self, id: &str, decision: ApprovalDecisionDto) -> bool {
        self.approval_broker.resolve(id, decision)
    }

    pub fn resolve_ask(&self, id: &str, answer: String) -> bool {
        self.ask_broker.resolve(id, answer)
    }

    pub fn list_extensions_separated(&self) -> SeparatedExtensionsReport {
        discover_separated_extensions(&self.jin_home)
    }

    pub fn set_extension_trust(
        &self,
        name: &str,
        action: ExtensionTrustAction,
    ) -> Result<SeparatedExtensionsReport, String> {
        let report = apply_extension_trust(&self.jin_home, name, action)?;
        let ext_mgr = Arc::new(RwLock::new(load_trusted_desktop_ext_manager(&self.jin_home)));
        let _ = register_trusted_extensions(Arc::clone(&ext_mgr), &self.tools);
        let _ = register_trusted_extensions(ext_mgr, &self.codemode_pool);
        Ok(report)
    }

    pub fn detect_preview_targets(&self) -> PreviewDetectionReport {
        detect_preview_targets(&self.workspace_root(), self.preview.status())
    }

    pub fn preview_status(&self) -> PreviewServerStatus {
        self.preview.status()
    }

    pub fn start_preview_server(&self, rel_dir: &str, script: &str) -> Result<PreviewServerStatus, String> {
        self.preview.start(&self.workspace_root(), rel_dir, script)
    }

    pub fn stop_preview_server(&self) -> PreviewServerStatus {
        self.preview.stop()
    }

    pub fn validate_preview_url(&self, raw: &str, allow_remote_https: bool) -> Result<String, String> {
        validate_preview_url(raw, allow_remote_https)
    }

    pub fn read_preview_asset(&self, rel_path: &str) -> Result<(Vec<u8>, &'static str), String> {
        let (path, mime) = resolve_confined_preview_asset(&self.workspace_root(), rel_path)?;
        let bytes = std::fs::read(&path).map_err(|_| "Failed to read preview asset.".to_string())?;
        Ok((bytes, mime))
    }

    pub fn git_status(&self) -> GitStatusResponse {
        let root = self.workspace_root();
        let output = std::process::Command::new("git")
            .args(["status", "--porcelain=v1", "-b"])
            .current_dir(&root)
            .output();
        let Ok(out) = output else {
            return GitStatusResponse {
                available: false,
                branch: "unknown".into(),
                dirty_count: 0,
                staged_count: 0,
                untracked_count: 0,
                files: Vec::new(),
            };
        };
        if !out.status.success() {
            return GitStatusResponse {
                available: false,
                branch: "none".into(),
                dirty_count: 0,
                staged_count: 0,
                untracked_count: 0,
                files: Vec::new(),
            };
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let mut branch = "detached".to_string();
        let mut staged = 0usize;
        let mut untracked = 0usize;
        let mut files = Vec::new();
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("## ") {
                branch = rest.split("...").next().unwrap_or(rest).trim().to_string();
                continue;
            }
            if line.len() < 4 {
                continue;
            }
            let bytes = line.as_bytes();
            let x = bytes[0] as char;
            let y = bytes[1] as char;
            if x == '?' && y == '?' {
                untracked += 1;
            } else if x != ' ' {
                staged += 1;
            }
            files.push(line[3..].trim().to_string());
        }
        GitStatusResponse {
            available: true,
            branch,
            dirty_count: files.len(),
            staged_count: staged,
            untracked_count: untracked,
            files,
        }
    }

    pub fn git_diff(&self) -> GitDiffResponse {
        let status = self.git_status();
        if !status.available {
            return GitDiffResponse {
                available: false,
                branch: status.branch,
                files: Vec::new(),
                conflicts: Vec::new(),
                message: Some("Git repository not detected in current workspace root.".into()),
            };
        }
        let root = self.workspace_root();
        let conflicts = std::process::Command::new("git")
            .args(["diff", "--name-only", "--diff-filter=U"])
            .current_dir(&root)
            .output()
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let out = std::process::Command::new("git")
            .args(["diff", "--no-color", "--unified=3", "HEAD"])
            .current_dir(&root)
            .output()
            .or_else(|_| {
                std::process::Command::new("git")
                    .args(["diff", "--no-color", "--unified=3"])
                    .current_dir(&root)
                    .output()
            });
        let Ok(out) = out else {
            return GitDiffResponse {
                available: false,
                branch: status.branch,
                files: Vec::new(),
                conflicts,
                message: Some("Failed to invoke git diff.".into()),
            };
        };
        let raw = String::from_utf8_lossy(&out.stdout).to_string();
        let mut files: Vec<GitFileDiffDto> = Vec::new();
        let mut current_path: Option<String> = None;
        let mut current_lines: Vec<String> = Vec::new();
        let mut adds = 0usize;
        let mut dels = 0usize;

        let flush = |files: &mut Vec<GitFileDiffDto>,
                     path: &mut Option<String>,
                     lines: &mut Vec<String>,
                     adds: &mut usize,
                     dels: &mut usize| {
            if let Some(p) = path.take() {
                files.push(GitFileDiffDto {
                    path: p,
                    additions: *adds,
                    deletions: *dels,
                    status: "modified".into(),
                    diff: lines.join("\n"),
                });
                lines.clear();
                *adds = 0;
                *dels = 0;
            }
        };

        for line in raw.lines() {
            if let Some(rest) = line.strip_prefix("diff --git ") {
                flush(&mut files, &mut current_path, &mut current_lines, &mut adds, &mut dels);
                let parsed_path = rest
                    .split_whitespace()
                    .nth(1)
                    .map(|b| b.strip_prefix("b/").unwrap_or(b).to_string())
                    .unwrap_or_else(|| rest.to_string());
                current_path = Some(parsed_path);
                continue;
            }
            if current_path.is_some() {
                if line.starts_with('+') && !line.starts_with("+++ ") {
                    adds += 1;
                } else if line.starts_with('-') && !line.starts_with("--- ") {
                    dels += 1;
                }
                current_lines.push(line.to_string());
            }
        }
        flush(&mut files, &mut current_path, &mut current_lines, &mut adds, &mut dels);

        GitDiffResponse {
            available: true,
            branch: status.branch,
            files,
            conflicts,
            message: None,
        }
    }

    pub fn git_revert_file(&self, rel_path: &str) -> Result<GitDiffResponse, String> {
        let normalized = rel_path.trim().replace('\\', "/");
        if normalized.is_empty()
            || normalized.contains('\0')
            || normalized.starts_with('/')
            || normalized.split('/').any(|seg| seg == "..")
        {
            return Err("Invalid relative file path for revert.".into());
        }
        let root = self.workspace_root();
        let canon_root = std::fs::canonicalize(&root).unwrap_or_else(|_| root.clone());
        let candidate = root.join(&normalized);
        if candidate.exists() {
            if let Ok(canon) = std::fs::canonicalize(&candidate) {
                if !canon.starts_with(&canon_root) {
                    return Err("Revert path escapes workspace root.".into());
                }
            }
        }
        let out = std::process::Command::new("git")
            .args(["checkout", "--", &normalized])
            .current_dir(&root)
            .output()
            .map_err(|e| format!("Failed to invoke git checkout: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            return Err(if err.is_empty() {
                format!("Failed to revert {normalized}")
            } else {
                err
            });
        }
        Ok(self.git_diff())
    }

    fn mcp_registry_path(&self) -> PathBuf {
        self.jin_home.join("mcp.json")
    }

    fn legacy_mcp_registry_path(&self) -> PathBuf {
        self.jin_home.join("mcp_servers.json")
    }

    fn load_mcp_server_configs(&self) -> Result<Vec<McpServerConfig>, String> {
        load_mcp_configs_with_legacy(&self.mcp_registry_path(), &self.legacy_mcp_registry_path())
    }

    fn save_mcp_server_configs(&self, configs: &[McpServerConfig]) -> Result<(), String> {
        std::fs::create_dir_all(&self.jin_home)
            .map_err(|e| format!("Failed to create Jin home directory: {e}"))?;
        let payload = serde_json::json!({ "servers": configs });
        let data = serde_json::to_string_pretty(&payload)
            .map_err(|e| format!("Failed to serialize MCP config: {e}"))?;
        std::fs::write(self.mcp_registry_path(), data)
            .map_err(|e| format!("Failed to write mcp.json: {e}"))
    }

    pub fn list_mcp_servers(&self) -> Result<Vec<McpServerDto>, String> {
        let configs = self.load_mcp_server_configs()?;
        Ok(configs.iter().map(mcp_config_to_dto).collect())
    }

    pub async fn add_mcp_server(&self, req: McpAddRequest) -> Result<Vec<McpServerDto>, String> {
        let id = req.id.trim().to_string();
        if id.is_empty()
            || id.len() > 64
            || !id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err("Invalid MCP server identifier (use letters, numbers, '-' or '_').".into());
        }
        let transport = req
            .transport
            .as_deref()
            .unwrap_or("stdio")
            .trim()
            .to_ascii_lowercase();
        let exposure = parse_mcp_exposure(req.exposure_mode.as_deref());

        let entry = if transport == "http" {
            let url = req.url.as_deref().unwrap_or("").trim().to_string();
            if !(url.starts_with("http://") || url.starts_with("https://")) {
                return Err("HTTP MCP server URL must start with http:// or https://.".into());
            }
            let auth_token = req
                .auth_token
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            McpServerConfig::Http {
                name: id.clone(),
                url,
                auth_token,
                exposure,
            }
        } else {
            let command = req.command.trim().to_string();
            if command.is_empty() {
                return Err("MCP command cannot be empty for stdio transport.".into());
            }
            McpServerConfig::Stdio {
                name: id.clone(),
                command,
                args: req.args.unwrap_or_default(),
                exposure,
            }
        };

        let mut configs = self.load_mcp_server_configs().unwrap_or_default();
        configs.retain(|c| mcp_config_name(c) != id);
        configs.push(entry.clone());
        self.save_mcp_server_configs(&configs)?;

        let tools_bg = Arc::clone(&self.tools);
        let pool_bg = Arc::clone(&self.codemode_pool);
        tokio::spawn(async move {
            let _ = register_mcp_server(entry, &tools_bg, &pool_bg).await;
        });

        Ok(configs.iter().map(mcp_config_to_dto).collect())
    }

    pub fn remove_mcp_server(&self, id: &str) -> Result<Vec<McpServerDto>, String> {
        let mut configs = self.load_mcp_server_configs().unwrap_or_default();
        configs.retain(|c| mcp_config_name(c) != id.trim());
        self.save_mcp_server_configs(&configs)?;
        Ok(configs.iter().map(mcp_config_to_dto).collect())
    }

    pub async fn test_mcp_servers(&self) -> Result<Vec<McpTestResultDto>, String> {
        let configs = self.load_mcp_server_configs()?;
        let mut results = Vec::with_capacity(configs.len());
        for srv in configs {
            let id = mcp_config_name(&srv).to_string();
            let transport = match &srv {
                McpServerConfig::Stdio { .. } => "stdio".to_string(),
                McpServerConfig::Http { .. } => "http".to_string(),
            };
            match McpClient::connect(srv).await {
                Ok(client) => match client.initialize().await {
                    Ok(_) => match client.list_tools().await {
                        Ok(tools) => results.push(McpTestResultDto {
                            id,
                            transport,
                            ok: true,
                            tools_count: tools.len(),
                            error: None,
                        }),
                        Err(e) => results.push(McpTestResultDto {
                            id,
                            transport,
                            ok: false,
                            tools_count: 0,
                            error: Some(e.to_string()),
                        }),
                    },
                    Err(e) => results.push(McpTestResultDto {
                        id,
                        transport,
                        ok: false,
                        tools_count: 0,
                        error: Some(e.to_string()),
                    }),
                },
                Err(e) => results.push(McpTestResultDto {
                    id,
                    transport,
                    ok: false,
                    tools_count: 0,
                    error: Some(e.to_string()),
                }),
            }
        }
        Ok(results)
    }

    pub fn list_tools_status(&self) -> Vec<ToolSummaryDto> {
        let active: std::collections::HashSet<String> =
            self.tools.active_tool_names().into_iter().collect();
        self.tools
            .list_tools()
            .into_iter()
            .map(|(name, description)| {
                let essential = self
                    .tools
                    .get_tool(&name)
                    .is_some_and(|t| t.is_essential());
                ToolSummaryDto {
                    active: active.contains(&name),
                    name,
                    description,
                    essential,
                }
            })
            .collect()
    }

    pub fn toggle_tool(&self, name: &str, active: Option<bool>) -> Result<Vec<ToolSummaryDto>, String> {
        let clean = name.trim();
        if self.tools.get_tool(clean).is_none() {
            return Err(format!("Unknown tool '{clean}'."));
        }
        let all_names: Vec<String> = self.tools.list_tools().into_iter().map(|(n, _)| n).collect();
        let mut current: std::collections::HashSet<String> =
            self.tools.active_tool_names().into_iter().collect();
        let next_state = active.unwrap_or_else(|| !current.contains(clean));
        if next_state {
            current.insert(clean.to_string());
        } else {
            current.remove(clean);
        }
        if current.len() >= all_names.len() {
            self.tools.set_active_tools(None, false);
            self.codemode_pool.set_active_tools(None, false);
        } else {
            let allow: Vec<String> = current.into_iter().collect();
            self.tools.set_active_tools(Some(allow.clone()), false);
            self.codemode_pool.set_active_tools(Some(allow), false);
        }
        Ok(self.list_tools_status())
    }

    fn subagent_state_path(&self) -> PathBuf {
        self.jin_home.join("desktop_subagents.json")
    }

    pub fn list_subagent_profiles(&self) -> Vec<SubagentProfileDto> {
        vec![
            SubagentProfileDto {
                id: "reviewer".into(),
                label: "Reviewer".into(),
                description: "Code review, structural checks, and regression detection".into(),
                model_hint: None,
            },
            SubagentProfileDto {
                id: "tester".into(),
                label: "Tester".into(),
                description: "Unit tests, edge cases, and build verification".into(),
                model_hint: None,
            },
            SubagentProfileDto {
                id: "security".into(),
                label: "Security".into(),
                description: "Capability gates, traversal guards, and secret audits".into(),
                model_hint: None,
            },
            SubagentProfileDto {
                id: "coder".into(),
                label: "Coder".into(),
                description: "Multi-file implementation and clean refactoring".into(),
                model_hint: None,
            },
        ]
    }

    pub async fn list_subagents(&self) -> Result<Vec<SubagentSummaryDto>, String> {
        let mut out: Vec<SubagentSummaryDto> = self
            .subagent_manager
            .list_all()
            .await
            .into_iter()
            .rev()
            .map(|r| SubagentSummaryDto {
                id: r.id.to_string(),
                role: r.name,
                task: r.prompt,
                status: r.state.to_string(),
                created_at: r.created_at.to_rfc3339(),
                output_preview: r
                    .result
                    .or(r.error)
                    .or_else(|| r.inbox.last().map(|m| format!("Steered: {}", m.content)))
                    .unwrap_or_default(),
            })
            .collect();
        let path = self.subagent_state_path();
        if path.exists() {
            if let Ok(raw) = std::fs::read_to_string(&path) {
                if let Ok(legacy) = serde_json::from_str::<Vec<SubagentSummaryDto>>(&raw) {
                    for item in legacy {
                        if !out.iter().any(|x| x.id == item.id) {
                            out.push(item);
                        }
                    }
                }
            }
        }
        Ok(out)
    }

    fn save_subagents(&self, list: &[SubagentSummaryDto]) -> Result<(), String> {
        std::fs::create_dir_all(&self.jin_home)
            .map_err(|e| format!("Failed to create Jin home directory: {e}"))?;
        let data = serde_json::to_string_pretty(list)
            .map_err(|e| format!("Failed to serialize subagents: {e}"))?;
        std::fs::write(self.subagent_state_path(), data)
            .map_err(|e| format!("Failed to write subagents: {e}"))
    }

    pub async fn spawn_subagent(&self, req: SubagentSpawnRequest) -> Result<Vec<SubagentSummaryDto>, String> {
        let task = req.task.trim().to_string();
        if task.is_empty() {
            return Err("Subagent task instruction cannot be empty.".into());
        }
        let allowed = ["reviewer", "tester", "security", "coder"];
        let role = req.role.trim().to_lowercase();
        let valid_role = if allowed.contains(&role.as_str()) { role } else { "coder".into() };
        let parent_sid = {
            let guard = self.agent.lock().await;
            Some(guard.session().id)
        };
        let role_prompt = format!("[Role: {valid_role}] {task}");
        let _id = self
            .subagent_manager
            .spawn(valid_role, role_prompt, Vec::new(), parent_sid, None)
            .await;
        self.list_subagents().await
    }

    pub async fn stop_subagent(&self, id: &str) -> Result<Vec<SubagentSummaryDto>, String> {
        if let Ok(uuid) = uuid::Uuid::parse_str(id.trim()) {
            let _ = self.subagent_manager.stop(&uuid).await;
            return self.list_subagents().await;
        }
        let mut list = self.list_subagents().await.unwrap_or_default();
        if let Some(item) = list.iter_mut().find(|s| s.id == id) {
            item.status = "stopped".into();
        }
        self.save_subagents(&list)?;
        Ok(list)
    }

    pub async fn steer_subagent(&self, req: SubagentSteerRequest) -> Result<Vec<SubagentSummaryDto>, String> {
        let instruction = req.instruction.trim();
        if instruction.is_empty() {
            return Err("Steering instruction cannot be empty.".into());
        }
        if let Ok(uuid) = uuid::Uuid::parse_str(req.id.trim()) {
            self.subagent_manager
                .steer(&uuid, instruction.to_string())
                .await
                .map_err(|e| e.to_string())?;
            return self.list_subagents().await;
        }
        let mut list = self.list_subagents().await.unwrap_or_default();
        if let Some(item) = list.iter_mut().find(|s| s.id == req.id) {
            item.output_preview = format!("Steered: {instruction}");
            item.status = "steered".into();
        }
        self.save_subagents(&list)?;
        Ok(list)
    }

    pub fn run_doctor(&self) -> DoctorReportDto {
        let mut checks = Vec::new();
        let root = self.workspace_root();
        checks.push(DoctorCheckDto {
            id: "workspace".into(),
            label: "Workspace Root".into(),
            status: if root.exists() { "ok".into() } else { "error".into() },
            detail: root.display().to_string(),
        });

        let cfg_path = self.config_path();
        checks.push(DoctorCheckDto {
            id: "config".into(),
            label: "Configuration File".into(),
            status: if cfg_path.exists() { "ok".into() } else { "warn".into() },
            detail: cfg_path.display().to_string(),
        });

        let providers = self.list_providers();
        let configured_keys = providers.iter().filter(|p| p.has_key).count();
        checks.push(DoctorCheckDto {
            id: "providers".into(),
            label: "Provider Credentials".into(),
            status: if configured_keys > 0 { "ok".into() } else { "warn".into() },
            detail: format!("{configured_keys} provider(s) have API keys configured"),
        });

        let git = self.git_status();
        checks.push(DoctorCheckDto {
            id: "git".into(),
            label: "Git Repository".into(),
            status: if git.available { "ok".into() } else { "warn".into() },
            detail: if git.available {
                format!("branch {} ({} changed)", git.branch, git.dirty_count)
            } else {
                "Not a Git working tree or git not installed".into()
            },
        });

        let node_ok = std::process::Command::new("node")
            .arg("--version")
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);
        checks.push(DoctorCheckDto {
            id: "node".into(),
            label: "Node.js Runtime".into(),
            status: if node_ok { "ok".into() } else { "warn".into() },
            detail: if node_ok {
                "node available on PATH".into()
            } else {
                "node not found (optional for preview dev servers)".into()
            },
        });

        let ext_report = self.list_extensions_separated();
        checks.push(DoctorCheckDto {
            id: "extensions".into(),
            label: "Extensions Directories".into(),
            status: "ok".into(),
            detail: format!(
                "{} desktop · {} terminal · {} shared",
                ext_report.desktop_extensions.len(),
                ext_report.terminal_extensions.len(),
                ext_report.shared_functional.len()
            ),
        });

        let ok = !checks.iter().any(|c| c.status == "error");
        DoctorReportDto {
            ok,
            checked_at: chrono::Utc::now().to_rfc3339(),
            checks,
        }
    }

    pub fn create_extension_scaffold(
        &self,
        req: ExtensionCreateRequest,
    ) -> Result<ExtensionCreateResponse, String> {
        let slug = req.name.trim().to_lowercase();
        if slug.is_empty()
            || slug.len() > 48
            || !slug
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        {
            return Err("Extension name must use lowercase letters, digits, '-' or '_'.".into());
        }
        let target = match req.target.trim().to_lowercase().as_str() {
            "desktop" => "desktop",
            "tui" => "tui",
            "both" => "both",
            _ => return Err("Target must be 'desktop', 'tui', or 'both'.".into()),
        };
        let desc = req.description.trim().replace('"', "'");
        let base_dir = if target == "desktop" {
            self.jin_home.join("desktop-extensions")
        } else {
            self.jin_home.join("extensions")
        };
        let ext_dir = base_dir.join(&slug);
        std::fs::create_dir_all(&ext_dir)
            .map_err(|e| format!("Failed to create extension directory: {e}"))?;

        let manifest = if target == "desktop" {
            let accent = req
                .accent_color
                .as_deref()
                .filter(|c| c.starts_with('#') && (c.len() == 4 || c.len() == 7))
                .unwrap_or("#2dd4bf");
            let panel_title = req
                .panel_title
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&slug)
                .replace('"', "'");
            let panel_html = format!(
                "<!doctype html><html><body style=\"font-family:system-ui;padding:16px;background:#0b0f14;color:#e7edf4\"><h3>{panel_title}</h3><p>{desc}</p></body></html>"
            );
            std::fs::write(ext_dir.join("panel.html"), panel_html)
                .map_err(|e| format!("Failed to write panel.html: {e}"))?;
            format!(
                "name = \"{slug}\"\nversion = \"0.1.0\"\ntarget = \"desktop\"\ndescription = \"{desc}\"\n\n[desktop]\naccent_color = \"{accent}\"\npreview_layout = \"split\"\n\n[[desktop.dock_panels]]\nid = \"{slug}-panel\"\ntitle = \"{panel_title}\"\nzone = \"inspector\"\nentry = \"panel.html\"\n"
            )
        } else if target == "tui" {
            format!(
                "name = \"{slug}\"\nversion = \"0.1.0\"\ntarget = \"tui\"\ndescription = \"{desc}\"\n\n[[widgets]]\nid = \"{slug}-status\"\nslot = \"status_bar\"\ntext = \"{slug}\"\n"
            )
        } else {
            format!(
                "name = \"{slug}\"\nversion = \"0.1.0\"\ntarget = \"both\"\ndescription = \"{desc}\"\n"
            )
        };

        let manifest_path = ext_dir.join("extension.toml");
        std::fs::write(&manifest_path, manifest)
            .map_err(|e| format!("Failed to write extension.toml: {e}"))?;

        let report = self.list_extensions_separated();
        Ok(ExtensionCreateResponse {
            name: slug,
            target: target.to_string(),
            manifest_path: manifest_path.display().to_string(),
            report,
        })
    }

    pub async fn rollback_checkpoints(&self, steps: usize) -> Result<Vec<CheckpointSummaryDto>, String> {
        let count = steps.max(1).min(20);
        let mut rolled = Vec::new();
        for _ in 0..count {
            match self.rollback_last_checkpoint().await? {
                Some(cp) => rolled.push(cp),
                None => break,
            }
        }
        Ok(rolled)
    }

    pub fn export_session_json(&self, id: &str) -> Result<String, String> {
        let session = self
            .session_manager
            .load_by_id_or_path(id.trim())
            .map_err(|e| e.to_string())?;
        serde_json::to_string_pretty(&session).map_err(|e| e.to_string())
    }

    pub fn run_shell_command(&self, raw_cmd: &str) -> Result<ShellRunResponse, String> {
        let cmd = raw_cmd.trim();
        if cmd.is_empty() {
            return Err("Command cannot be empty.".into());
        }
        let workdir = self.workspace_root();
        let started = std::time::Instant::now();
        let output = if cfg!(target_os = "windows") {
            std::process::Command::new("cmd")
                .args(["/C", cmd])
                .current_dir(&workdir)
                .output()
        } else {
            std::process::Command::new("sh")
                .args(["-c", cmd])
                .current_dir(&workdir)
                .output()
        }
        .map_err(|e| format!("Failed to execute command: {e}"))?;

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        Ok(ShellRunResponse {
            command: cmd.to_string(),
            exit_code: output.status.code().unwrap_or(-1),
            stdout: stdout.chars().take(32_000).collect(),
            stderr: stderr.chars().take(16_000).collect(),
            duration_ms: started.elapsed().as_millis() as u64,
        })
    }

    fn cass_endpoint(&self) -> Option<String> {
        self.config
            .read()
            .ok()
            .and_then(|c| c.cass_endpoint.clone())
    }

    pub fn list_memories(&self, query: Option<&str>) -> Result<Vec<MemoryEntryDto>, String> {
        let bank = MemoryBank::new(self.jin_home.join("memory"), self.cass_endpoint());
        let entries = match query.map(str::trim).filter(|q| !q.is_empty()) {
            Some(q) => bank.recall(q, 100),
            None => bank.load_all(),
        }
        .map_err(|e| e.to_string())?;
        Ok(entries
            .into_iter()
            .map(|e| MemoryEntryDto {
                id: e.id.to_string(),
                kind: format!("{:?}", e.kind).to_lowercase(),
                content: e.content,
                tags: e.tags,
                importance: e.importance,
                created_at: e.created_at.to_rfc3339(),
                updated_at: e.updated_at.to_rfc3339(),
            })
            .collect())
    }

    pub fn add_memory(&self, req: MemoryCreateRequest) -> Result<MemoryEntryDto, String> {
        let content = req.content.trim();
        if content.is_empty() {
            return Err("Memory content cannot be empty.".into());
        }
        let bank = MemoryBank::new(self.jin_home.join("memory"), self.cass_endpoint());
        let tags = req.tags.unwrap_or_default();
        let importance = req.importance.unwrap_or(5).clamp(1, 10);
        let entry = match req.kind.as_deref().unwrap_or("fact") {
            "lesson" => bank.learn(content, tags, importance),
            _ => bank.retain(content, tags, importance),
        }
        .map_err(|e| e.to_string())?;
        Ok(MemoryEntryDto {
            id: entry.id.to_string(),
            kind: format!("{:?}", entry.kind).to_lowercase(),
            content: entry.content,
            tags: entry.tags,
            importance: entry.importance,
            created_at: entry.created_at.to_rfc3339(),
            updated_at: entry.updated_at.to_rfc3339(),
        })
    }

    pub fn delete_memory(&self, id: &str) -> Result<bool, String> {
        let uuid = uuid::Uuid::parse_str(id.trim()).map_err(|_| "Invalid memory ID.".to_string())?;
        let bank = MemoryBank::new(self.jin_home.join("memory"), self.cass_endpoint());
        bank.edit(uuid, None, None, true).map_err(|e| e.to_string())?;
        Ok(true)
    }

    pub fn git_review(&self) -> GitReviewResponse {
        let diff = self.git_diff();
        if !diff.available {
            return GitReviewResponse {
                available: false,
                branch: diff.branch,
                files_reviewed: 0,
                findings: Vec::new(),
                summary: diff.message.unwrap_or_else(|| "Git repository unavailable.".into()),
            };
        }
        let mut findings = Vec::new();
        for f in &diff.files {
            for line in f.diff.lines() {
                if !line.starts_with('+') || line.starts_with("+++") {
                    continue;
                }
                let body = &line[1..];
                let lower = body.to_ascii_lowercase();
                if lower.contains("todo!") || lower.contains("unimplemented!") || lower.contains("dbg!(") {
                    findings.push(GitReviewFindingDto {
                        severity: "warn".into(),
                        file: f.path.clone(),
                        message: format!("Temporary macro or stub found: {}", body.trim()),
                    });
                } else if lower.contains("unwrap()") && f.path.ends_with(".rs") {
                    findings.push(GitReviewFindingDto {
                        severity: "info".into(),
                        file: f.path.clone(),
                        message: "Consider handling Result/Option instead of unwrap().".into(),
                    });
                } else if lower.contains("console.log(") && (f.path.ends_with(".ts") || f.path.ends_with(".tsx") || f.path.ends_with(".js")) {
                    findings.push(GitReviewFindingDto {
                        severity: "info".into(),
                        file: f.path.clone(),
                        message: "Debug console.log added.".into(),
                    });
                } else if lower.contains("api_key=") || lower.contains("sk-") || lower.contains("password=") {
                    findings.push(GitReviewFindingDto {
                        severity: "error".into(),
                        file: f.path.clone(),
                        message: "Potential hardcoded secret detected.".into(),
                    });
                }
            }
        }
        let summary = if diff.files.is_empty() {
            "Working tree is clean — nothing to review.".into()
        } else if findings.is_empty() {
            format!("Reviewed {} file(s); no heuristic issues found.", diff.files.len())
        } else {
            format!(
                "Reviewed {} file(s); found {} heuristic finding(s).",
                diff.files.len(),
                findings.len()
            )
        };
        GitReviewResponse {
            available: true,
            branch: diff.branch,
            files_reviewed: diff.files.len(),
            findings,
            summary,
        }
    }

    pub fn git_commit(&self, req: GitCommitRequest) -> Result<GitCommitResponse, String> {
        let workdir = self.workspace_root();
        let diff = self.git_diff();
        let suggested = if diff.files.is_empty() {
            "chore: update workspace".into()
        } else if diff.files.len() == 1 {
            format!("feat: update {}", diff.files[0].path)
        } else {
            format!("feat: update {} files", diff.files.len())
        };
        let msg = req
            .message
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .unwrap_or(&suggested)
            .to_string();
        if req.stage_all.unwrap_or(false) {
            let add_out = std::process::Command::new("git")
                .args(["add", "-A"])
                .current_dir(&workdir)
                .output()
                .map_err(|e| format!("Failed to stage changes: {e}"))?;
            if !add_out.status.success() {
                return Err(String::from_utf8_lossy(&add_out.stderr).to_string());
            }
        }
        if req.message.is_none() {
            return Ok(GitCommitResponse {
                committed: false,
                suggested_message: suggested,
                output: "Suggested Conventional Commit message generated (nothing committed yet).".into(),
            });
        }
        let out = std::process::Command::new("git")
            .args(["commit", "-m", &msg])
            .current_dir(&workdir)
            .output()
            .map_err(|e| format!("Failed to run git commit: {e}"))?;
        let combined = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        if !out.status.success() {
            return Err(combined);
        }
        Ok(GitCommitResponse {
            committed: true,
            suggested_message: msg,
            output: combined.trim().to_string(),
        })
    }

    pub async fn get_stats(&self) -> StatsResponseDto {
        let sessions = self.list_sessions().unwrap_or_default();
        let total_messages: usize = sessions.iter().map(|s| s.message_count).sum();
        let total_tokens: usize = sessions.iter().map(|s| s.token_count).sum();
        let active = self.active_session().await;
        let cfg = self.config.read().unwrap().clone();
        let memories_count = self.list_memories(None).map(|v| v.len()).unwrap_or(0);
        let model_info = cfg.resolve_model_context(&cfg.default_provider, &cfg.default_model);
        let compaction_threshold = cfg.effective_compaction_threshold(model_info.context_window);
        let estimated_cost_usd = (total_tokens as f64 / 1_000_000.0) * 3.0;
        StatsResponseDto {
            session_count: sessions.len(),
            total_messages,
            total_tokens,
            active_messages: active.messages.len(),
            active_tokens: active.token_count,
            estimated_cost_usd,
            compaction_threshold,
            provider: cfg.default_provider,
            model: cfg.default_model,
            thinking_level: format!("{:?}", cfg.thinking_level).to_lowercase(),
            max_tool_iterations: cfg.max_tool_iterations,
            custom_agents_count: cfg.custom_agents.len(),
            memories_count,
        }
    }

    pub fn list_logs(&self, limit: usize) -> Vec<LogLineDto> {
        let log_dir = self.jin_home.join("logs");
        let mut lines = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&log_dir) {
            let mut files: Vec<_> = entries.filter_map(Result::ok).map(|e| e.path()).collect();
            files.sort();
            if let Some(latest) = files.last() {
                if let Ok(raw) = std::fs::read_to_string(latest) {
                    for line in raw.lines().rev().take(limit.clamp(10, 500)) {
                        lines.push(LogLineDto {
                            timestamp: chrono::Utc::now().to_rfc3339(),
                            level: if line.contains("ERROR") {
                                "error".into()
                            } else if line.contains("WARN") {
                                "warn".into()
                            } else {
                                "info".into()
                            },
                            source: latest
                                .file_name()
                                .map(|n| n.to_string_lossy().to_string())
                                .unwrap_or_else(|| "jin.log".into()),
                            message: line.to_string(),
                        });
                    }
                }
            }
        }
        lines.reverse();
        lines
    }

    fn agent_profile_to_dto(a: &jin_core::AgentProfileConfig) -> AgentProfileDto {
        AgentProfileDto {
            id: a.id.clone(),
            name: a.name.clone(),
            description: a.description.clone(),
            system_prompt: a.system_prompt.clone(),
            provider: a.provider.clone(),
            model: a.model.clone(),
            allowed_tools: a.allowed_tools.clone(),
            subagents: a
                .subagents
                .iter()
                .map(|s| LinkedSubagentDto {
                    id: s.id.clone(),
                    name: s.name.clone(),
                    description: s.description.clone(),
                    system_prompt: s.system_prompt.clone(),
                    allowed_tools: s.allowed_tools.clone(),
                })
                .collect(),
        }
    }

    pub fn list_agent_profiles(&self) -> Vec<AgentProfileDto> {
        let cfg = self.config.read().unwrap();
        cfg.custom_agents
            .iter()
            .map(Self::agent_profile_to_dto)
            .collect()
    }

    pub fn upsert_agent_profile(&self, dto: AgentProfileDto) -> Result<Vec<AgentProfileDto>, String> {
        let id = dto.id.trim().to_lowercase();
        if id.is_empty()
            || !id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
        {
            return Err("Agent ID must use lowercase letters, digits, '-' or '_'.".into());
        }
        let linked_subagents = dto
            .subagents
            .into_iter()
            .filter_map(|s| {
                let sid = s.id.trim().to_lowercase();
                if sid.is_empty() {
                    return None;
                }
                Some(jin_core::SubagentProfileConfig {
                    id: sid.clone(),
                    name: if s.name.trim().is_empty() { sid } else { s.name.trim().to_string() },
                    description: s.description.trim().to_string(),
                    system_prompt: s.system_prompt,
                    allowed_tools: s
                        .allowed_tools
                        .into_iter()
                        .map(|t| t.trim().to_string())
                        .filter(|t| !t.is_empty())
                        .collect(),
                })
            })
            .collect();
        let mut cfg = self.config.write().unwrap();
        let entry = jin_core::AgentProfileConfig {
            id: id.clone(),
            name: if dto.name.trim().is_empty() { id.clone() } else { dto.name.trim().to_string() },
            description: dto.description.trim().to_string(),
            system_prompt: dto.system_prompt,
            provider: dto.provider.filter(|s| !s.trim().is_empty()),
            model: dto.model.filter(|s| !s.trim().is_empty()),
            allowed_tools: dto
                .allowed_tools
                .into_iter()
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty())
                .collect(),
            subagents: linked_subagents,
        };
        if let Some(pos) = cfg.custom_agents.iter().position(|a| a.id == id) {
            cfg.custom_agents[pos] = entry;
        } else {
            cfg.custom_agents.push(entry);
        }
        let _ = cfg.save_to(&self.jin_home.join("config.toml"));
        Ok(cfg
            .custom_agents
            .iter()
            .map(Self::agent_profile_to_dto)
            .collect())
    }

    pub fn delete_agent_profile(&self, id: &str) -> Result<Vec<AgentProfileDto>, String> {
        let mut cfg = self.config.write().unwrap();
        cfg.custom_agents.retain(|a| a.id != id.trim());
        let _ = cfg.save_to(&self.jin_home.join("config.toml"));
        Ok(cfg
            .custom_agents
            .iter()
            .map(Self::agent_profile_to_dto)
            .collect())
    }

    pub async fn undo_last_turn(&self) -> Result<AgentUndoResponse, String> {
        if self.is_turn_running() {
            return Err("Cannot undo while an agent turn is running. Cancel it first.".into());
        }
        let (removed_prompt, restored_files, detail) = {
            let mut guard = self.agent.lock().await;
            let removed = guard.session_mut().pop_last_turn();
            let restored = guard
                .rollback_last_checkpoint()
                .ok()
                .flatten()
                .map(|(_, paths)| paths.len())
                .unwrap_or(0);
            guard.save_now();
            let summary = session_to_summary(guard.session());
            let detail = session_to_detail(guard.session());
            let _ = self.events.send(HostEvent::SessionUpdated { session: summary });
            if restored > 0 {
                let _ = self.events.send(HostEvent::PreviewReload {
                    reason: "undo_rollback".into(),
                    path: None,
                });
            }
            (removed, restored, detail)
        };
        Ok(AgentUndoResponse {
            removed_prompt,
            restored_files,
            session: detail,
        })
    }

    pub async fn create_extension_prompt(
        &self,
        req: CreateExtensionPromptRequest,
    ) -> Result<CreateExtensionPromptResponse, String> {
        let clean = req.prompt.trim();
        if clean.is_empty() {
            return Err("Extension description prompt cannot be empty.".into());
        }
        let ext_dir = self.jin_home.join("extensions");
        let full_prompt = jin_core::build_create_extension_prompt(clean, &ext_dir);
        let mut started = false;
        if req.run {
            self.send_prompt(full_prompt.clone()).await?;
            started = true;
        }
        Ok(CreateExtensionPromptResponse {
            full_prompt,
            extensions_dir: ext_dir.display().to_string(),
            started,
        })
    }

    pub async fn get_bansos_status(&self) -> BansosStatusDto {
        use jin_core::bansos::{
            full_status_summary, get_alive_catalog, resolve_relay_state, warp_engine, StatusBar,
        };
        let state = resolve_relay_state();
        let ws = warp_engine().lock().await.status();
        let summary = full_status_summary().await;
        let models = get_alive_catalog()
            .into_iter()
            .map(|m| m.def.id)
            .collect::<Vec<_>>();
        let installed = self.jin_home.join("extensions").join("jin-bansos").exists();
        let relays = state
            .relays
            .iter()
            .map(|r| BansosRelayItemDto {
                url: r.url.clone(),
                label: r.label.clone().unwrap_or_else(|| "manual".into()),
                active: r.url == state.url,
            })
            .collect();
        let warp_cfg = state.warp.unwrap_or_default();
        BansosStatusDto {
            installed,
            relay_enabled: state.enabled,
            active_relay_url: state.url,
            status_bar_shown: matches!(state.status_bar, StatusBar::Shown),
            relays,
            warp: BansosWarpStatusDto {
                installed: ws.installed,
                running: ws.running,
                enabled: warp_cfg.enabled,
                proactive: warp_cfg.proactive.unwrap_or(false),
                proxy_url: ws.proxy_url,
                last_ip: ws.last_ip,
                hops: ws.hops,
                burnt_blocks_today: ws.burnt_blocks_today,
                last_error: ws.last_error,
            },
            models,
            summary,
        }
    }

    pub async fn run_bansos_action(
        &self,
        req: BansosActionRequest,
    ) -> Result<BansosActionResponse, String> {
        use jin_core::bansos::{
            commit_relay_state, deploy_cloudflare_relay, deploy_vercel_relay, get_alive_catalog,
            hop_and_track, install_embedded_extension_at, install_warp_binaries,
            models_from_cache, proactive_policy, refresh_catalog_cache, refresh_opencode_ua,
            remove_relay, set_alive_catalog, set_relay, set_warp_auto_activated,
            uninstall_embedded_extension_at, warp_engine, StatusBar,
        };
        let action = req.action.trim().to_ascii_lowercase();
        let arg = req.arg.as_deref().map(str::trim).unwrap_or("");
        let cfg_path = self.config_path();

        let message = match action.as_str() {
            "install" => {
                let report = install_embedded_extension_at(&self.jin_home, Some(&cfg_path), true)?;
                if let Ok(reloaded) = JinConfig::load_from(&cfg_path) {
                    if let Ok(mut cfg) = self.config.write() {
                        *cfg = reloaded.clone();
                    }
                    let mut agent = self.agent.lock().await;
                    agent.set_provider_registry(Arc::new(ProviderRegistry::from_config(&reloaded)));
                }
                format!("Installed jin-bansos to {}", report.dest_dir.display())
            }
            "uninstall" => {
                let removed = uninstall_embedded_extension_at(&self.jin_home, Some(&cfg_path))?;
                if let Ok(reloaded) = JinConfig::load_from(&cfg_path) {
                    if let Ok(mut cfg) = self.config.write() {
                        *cfg = reloaded.clone();
                    }
                    let mut agent = self.agent.lock().await;
                    agent.set_provider_registry(Arc::new(ProviderRegistry::from_config(&reloaded)));
                }
                if removed {
                    "Uninstalled jin-bansos".into()
                } else {
                    "jin-bansos was not installed".into()
                }
            }
            "on" => {
                let next = commit_relay_state(|s| {
                    if s.url.is_empty() {
                        if let Some(first) = s.relays.first().cloned() {
                            s.url = first.url;
                        }
                    }
                    s.enabled = !s.url.is_empty();
                })?;
                if next.enabled {
                    format!("Relay ON -> {}", next.url)
                } else {
                    return Err("No relay URL saved. Add or deploy a relay first.".into());
                }
            }
            "off" => {
                commit_relay_state(|s| s.enabled = false)?;
                "Relay OFF (direct/WARP)".into()
            }
            "show" => {
                commit_relay_state(|s| s.status_bar = StatusBar::Shown)?;
                "Bansos status indicator shown".into()
            }
            "hide" => {
                commit_relay_state(|s| s.status_bar = StatusBar::Hidden)?;
                "Bansos status indicator hidden".into()
            }
            "url" | "use" => {
                if arg.is_empty() {
                    return Err("Relay URL is required.".into());
                }
                let label = req.label.as_deref().filter(|s| !s.trim().is_empty()).unwrap_or("manual");
                let next = commit_relay_state(|s| set_relay(s, true, arg, Some(label), None))?;
                format!("Relay ON -> {}", next.url)
            }
            "remove" => {
                if arg.is_empty() {
                    return Err("Relay URL is required.".into());
                }
                let next = commit_relay_state(|s| {
                    remove_relay(s, arg);
                    if s.url == arg {
                        if let Some(first) = s.relays.first() {
                            s.url = first.url.clone();
                        } else {
                            s.url.clear();
                            s.enabled = false;
                        }
                    }
                })?;
                format!("Removed relay ({} remaining)", next.relays.len())
            }
            "refresh-models" | "models" => {
                refresh_opencode_ua().await;
                let live = refresh_catalog_cache().await;
                set_alive_catalog(models_from_cache(&live));
                let count = get_alive_catalog().len();
                format!("Refreshed {count} active free model(s)")
            }
            "deploy" => {
                let target = req
                    .target
                    .as_deref()
                    .map(|t| t.trim().to_ascii_lowercase())
                    .unwrap_or_else(|| "cloudflare".into());
                let env_tok = std::env::var(if target == "vercel" {
                    "VERCEL_TOKEN"
                } else {
                    "CLOUDFLARE_API_TOKEN"
                })
                .ok();
                let tok = if !arg.is_empty() {
                    arg.to_string()
                } else {
                    env_tok.unwrap_or_default()
                };
                if tok.trim().is_empty() {
                    return Err(format!("API token required for {target} relay deployment."));
                }
                let name = req
                    .label
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .map(str::to_string)
                    .unwrap_or_else(|| format!("bansos-relay-{}", chrono::Utc::now().timestamp()));
                let (url, auth) = if target == "vercel" {
                    deploy_vercel_relay(tok.trim(), &name, |_| {})
                        .await
                        .map(|u| (u, None))?
                } else {
                    deploy_cloudflare_relay(tok.trim(), &name, |_| {})
                        .await
                        .map(|(u, a)| (u, Some(a)))?
                };
                commit_relay_state(|s| {
                    set_relay(s, true, &url, Some(&format!("deployed {name}")), auth.as_deref())
                })?;
                format!("Deployed {target} relay -> {url}")
            }
            "warp_setup" => {
                let bin_dir = warp_engine().lock().await.bin_dir.clone();
                let (wgcf, wireproxy) = install_warp_binaries(&bin_dir, |_| {}).await?;
                format!("WARP ready: {}, {}", wgcf.display(), wireproxy.display())
            }
            "warp_on" => {
                let (ok, proxy_url, err_opt) = {
                    let mut eng = warp_engine().lock().await;
                    let ok = eng.ensure_started().await;
                    let st = eng.status();
                    (ok, st.proxy_url, st.last_error)
                };
                if !ok {
                    return Err(format!(
                        "WARP start failed: {}",
                        err_opt.unwrap_or_else(|| "unknown error".into())
                    ));
                }
                commit_relay_state(|s| {
                    let mut w = s.warp.take().unwrap_or_default();
                    w.enabled = true;
                    s.warp = Some(w);
                })?;
                format!("WARP ON ({proxy_url})")
            }
            "warp_off" => {
                warp_engine().lock().await.stop().await;
                set_warp_auto_activated(false);
                commit_relay_state(|s| {
                    let mut w = s.warp.take().unwrap_or_default();
                    w.enabled = false;
                    s.warp = Some(w);
                })?;
                "WARP OFF".into()
            }
            "warp_hop" => {
                let prev_ip = warp_engine().lock().await.last_ip().map(str::to_string);
                let res = hop_and_track(true).await;
                if !res.ok {
                    return Err(format!("WARP hop failed: {}", res.error.unwrap_or_default()));
                }
                format!(
                    "WARP hopped {} -> {}",
                    prev_ip.as_deref().unwrap_or("?"),
                    res.ip.as_deref().unwrap_or("?")
                )
            }
            "warp_proactive_on" => {
                commit_relay_state(|s| {
                    let mut w = s.warp.take().unwrap_or_default();
                    w.proactive = Some(true);
                    s.warp = Some(w);
                })?;
                if let Ok(mut p) = proactive_policy().lock() {
                    p.set_enabled(true);
                }
                "WARP proactive rotation ON".into()
            }
            "warp_proactive_off" => {
                commit_relay_state(|s| {
                    let mut w = s.warp.take().unwrap_or_default();
                    w.proactive = Some(false);
                    s.warp = Some(w);
                })?;
                if let Ok(mut p) = proactive_policy().lock() {
                    p.set_enabled(false);
                }
                "WARP proactive rotation OFF".into()
            }
            "status" => "Status refreshed".into(),
            other => return Err(format!("Unknown bansos action: {other}")),
        };

        let status = self.get_bansos_status().await;
        Ok(BansosActionResponse {
            ok: true,
            message,
            status,
        })
    }

    pub async fn add_custom_provider(&self, req: CustomProviderRequest) -> Result<Vec<ProviderSummary>, String> {
        let id = req.id.trim().to_lowercase();
        if id.is_empty() || req.base_url.trim().is_empty() || req.default_model.trim().is_empty() {
            return Err("Provider ID, Base URL, and default model are required.".into());
        }
        let protocol = match req.protocol.trim().to_ascii_lowercase().as_str() {
            "anthropic" => jin_core::ProviderProtocol::Anthropic,
            "gemini" | "google" => jin_core::ProviderProtocol::Gemini,
            _ => jin_core::ProviderProtocol::OpenAiCompat,
        };
        let preset = jin_core::ProviderPreset {
            id: id.clone(),
            display_name: if req.display_name.trim().is_empty() {
                id.clone()
            } else {
                req.display_name.trim().to_string()
            },
            protocol,
            base_url: req.base_url.trim().trim_end_matches('/').to_string(),
            default_model: req.default_model.trim().to_string(),
            api_key_env: req.api_key_env.unwrap_or_default().trim().to_string(),
            compat: Default::default(),
        };
        let updated = {
            let mut cfg = self.config.write().unwrap();
            if let Some(pos) = cfg.custom_providers.iter().position(|p| p.id == id) {
                cfg.custom_providers[pos] = preset;
            } else {
                cfg.custom_providers.push(preset);
            }
            cfg.save_to(&self.jin_home.join("config.toml"))
                .map_err(|e| e.to_string())?;
            cfg.clone()
        };
        {
            let mut agent = self.agent.lock().await;
            agent.set_provider_registry(Arc::new(ProviderRegistry::from_config(&updated)));
        }
        Ok(self.list_providers())
    }
}

fn cap_utf8(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n... (truncated)", &s[..end])
}

fn parse_file_range(spec: &str) -> (&str, Option<(usize, usize)>) {
    if let Some((path, rest)) = spec.rsplit_once(':') {
        if path.is_empty() {
            return (spec, None);
        }
        if let Some((a, b)) = rest.split_once('-') {
            if let (Ok(start), Ok(end)) = (a.parse::<usize>(), b.parse::<usize>()) {
                if start >= 1 && end >= start {
                    return (path, Some((start, end)));
                }
            }
        } else if let Ok(line) = rest.parse::<usize>() {
            if line >= 1 {
                let start = line.saturating_sub(5).max(1);
                let end = line.saturating_add(15);
                return (path, Some((start, end)));
            }
        }
    }
    (spec, None)
}

/// Expands inline `@diff`, `@staged`, `@errors`, `@repo`, `@file`, and `@file:start-end`
/// context mentions inside `prompt` before handing the turn to `jin-core`.
pub fn expand_desktop_at_mentions(
    prompt: &str,
    workdir: &Path,
    recent_errors: &[String],
) -> String {
    let mut blocks = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let canon_root = std::fs::canonicalize(workdir).unwrap_or_else(|_| workdir.to_path_buf());

    for raw_tok in prompt.split_whitespace() {
        let trimmed = raw_tok.trim_end_matches(|c: char| matches!(c, ',' | '.' | ';' | ')' | ']' | '?'));
        let Some(spec) = trimmed.strip_prefix('@') else {
            continue;
        };
        if spec.is_empty() || !seen.insert(spec.to_string()) {
            continue;
        }
        match spec.to_ascii_lowercase().as_str() {
            "diff" => {
                let diff = git_diff_working(workdir).unwrap_or_default();
                let body = if diff.trim().is_empty() {
                    "(working tree diff is empty)".to_string()
                } else {
                    cap_utf8(&diff, 16_000)
                };
                blocks.push(format!("--- @diff ---\n{body}"));
            }
            "staged" => {
                let diff = git_diff_staged(workdir).unwrap_or_default();
                let body = if diff.trim().is_empty() {
                    "(staged diff is empty)".to_string()
                } else {
                    cap_utf8(&diff, 16_000)
                };
                blocks.push(format!("--- @staged ---\n{body}"));
            }
            "errors" => {
                let body = if recent_errors.is_empty() {
                    "(no recent errors in active session)".to_string()
                } else {
                    recent_errors
                        .iter()
                        .map(|e| format!("- {e}"))
                        .collect::<Vec<_>>()
                        .join("\n")
                };
                blocks.push(format!("--- @errors ---\n{}", cap_utf8(&body, 8_000)));
            }
            "repo" => {
                let map = build_repo_map(workdir, 80);
                blocks.push(format!("--- @repo ---\n{}", cap_utf8(&map, 8_000)));
            }
            _ => {
                let (rel_path, range) = parse_file_range(spec);
                let candidate = workdir.join(rel_path);
                if !candidate.is_file() {
                    continue;
                }
                let Ok(canon) = std::fs::canonicalize(&candidate) else {
                    continue;
                };
                if !canon.starts_with(&canon_root) {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(&canon) else {
                    continue;
                };
                let body = if let Some((start, end)) = range {
                    text.lines()
                        .enumerate()
                        .skip(start.saturating_sub(1))
                        .take(end.saturating_sub(start) + 1)
                        .map(|(i, l)| format!("{:>4}| {l}", i + 1))
                        .collect::<Vec<_>>()
                        .join("\n")
                } else {
                    text
                };
                blocks.push(format!("--- @{spec} ---\n{}", cap_utf8(&body, 16_000)));
            }
        }
    }

    if blocks.is_empty() {
        prompt.to_string()
    } else {
        format!("{prompt}\n\n{}", blocks.join("\n\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn real_agent_turn_streams_tools_sessions_and_checkpoints() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let work = tmp.path().join("project");
        let home = tmp.path().join("jin-home");
        std::fs::create_dir_all(&work).expect("work");
        std::fs::create_dir_all(&home).expect("home");
        std::fs::write(work.join("index.html"), "<h1>Hello Jin</h1>").expect("html");
        let cfg = JinConfig {
            default_provider: "local-echo".into(),
            default_model: "jin-echo-v1".into(),
            ..Default::default()
        };
        cfg.save_to(&home.join("config.toml")).expect("save cfg");

        let host = DesktopHost::with_home(work.clone(), home.clone()).expect("host");
        let mut rx = host.subscribe();

        // Trigger a real tool-demo turn through jin-core::Agent (local-echo runs `ls`).
        host.send_prompt("/tool-demo list".into()).await.expect("send_prompt");

        let mut saw_tool_finish = false;
        let mut saw_finished = false;
        let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
        while tokio::time::Instant::now() < deadline {
            match tokio::time::timeout(std::time::Duration::from_millis(500), rx.recv()).await {
                Ok(Ok(HostEvent::Agent(AgentEvent::ToolExecutionFinished { tool, success: true, .. }))) => {
                    if tool == "ls" {
                        saw_tool_finish = true;
                    }
                }
                Ok(Ok(HostEvent::Agent(AgentEvent::Finished { response, .. }))) => {
                    assert!(response.contains("Tool execution completed"));
                    saw_finished = true;
                    break;
                }
                Ok(Ok(_)) => {}
                _ => break,
            }
        }
        assert!(saw_tool_finish, "expected real ls tool execution");
        assert!(saw_finished, "expected Finished event");

        // Session persisted to disk and can be listed, renamed, forked, exported, deleted.
        let sessions = host.list_sessions().expect("list sessions");
        assert_eq!(sessions.len(), 1);
        let sid = sessions[0].id.clone();
        let renamed = host.rename_session(&sid, "Desktop Real Test").await.expect("rename");
        assert_eq!(renamed.name, "Desktop Real Test");
        let md = host.export_session_markdown(&sid).expect("export md");
        assert!(md.contains("Desktop Real Test"));
        let forked = host.fork_session(&sid, Some("Forked Run")).await.expect("fork");
        assert_eq!(forked.name, "Forked Run");
        assert!(host.delete_session(&forked.id).await.expect("delete"));

        // Preview detection discovers real index.html.
        let report = host.detect_preview_targets();
        assert!(report.static_files.iter().any(|p| p == "index.html"));
        let (bytes, mime) = host.read_preview_asset("index.html").expect("asset");
        assert!(mime.starts_with("text/html"));
        assert!(String::from_utf8_lossy(&bytes).contains("Hello Jin"));
        assert!(host.read_preview_asset("../secret.txt").is_err());
    }

    #[tokio::test]
    async fn approval_broker_resolves_and_cancels_cleanly() {
        use jin_core::{ApprovalDecision, ApprovalHandler, ApprovalRequest};
        let (tx, mut rx) = broadcast::channel(16);
        let broker = ApprovalBroker::new(tx);
        let broker_clone = broker.clone();
        let task = tokio::spawn(async move {
            broker_clone
                .request_approval(ApprovalRequest {
                    tool: "delete_file".into(),
                    summary: "Delete demo.txt".into(),
                    detail: r#"{"path":"demo.txt"}"#.into(),
                })
                .await
        });

        let req_id = loop {
            match rx.recv().await.expect("event") {
                HostEvent::ApprovalRequested { id, tool, .. } => {
                    assert_eq!(tool, "delete_file");
                    break id;
                }
                _ => continue,
            }
        };
        assert!(broker.resolve(&req_id, ApprovalDecisionDto::AllowOnce));
        assert_eq!(task.await.expect("join"), ApprovalDecision::AllowOnce);
    }

    #[test]
    fn extensions_trust_persists_and_sanitizes_desktop_css_and_panels() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let home = tmp.path();
        let desk_ext = home.join("desktop-extensions/palette-mod");
        let tui_ext = home.join("extensions/tui-mod");
        std::fs::create_dir_all(&desk_ext).expect("desk dir");
        std::fs::create_dir_all(&tui_ext).expect("tui dir");
        std::fs::write(desk_ext.join("panel.html"), "<div>Live Inspector</div>").expect("panel html");
        std::fs::write(
            desk_ext.join("extension.toml"),
            r##"
name = "palette-mod"
version = "0.2.0"
target = "desktop"
description = "Desktop panel mod"

[desktop]
accent_color = "#2dd4bf"
preview_layout = "split"

[desktop.css_vars]
"--jin-accent" = "#2dd4bf"
"--bad-var" = "red"
"--jin-evil" = "url(https://evil.example/x)"

[[desktop.dock_panels]]
id = "inspector"
title = "Live Inspector"
zone = "inspector"
entry = "panel.html"

[[desktop.toolbar_actions]]
label = "Tokens"
action = "panel:inspector"
tooltip = "Open token inspector"
"##,
        )
        .expect("desk toml");
        std::fs::write(
            tui_ext.join("extension.toml"),
            r#"
name = "tui-mod"
version = "0.1.0"
target = "tui"
description = "Terminal widget"
[[widgets]]
id = "w1"
slot = "status_bar"
text = "ok"
"#,
        )
        .expect("tui toml");

        // Initially pending -> desktop_ui must NOT apply untrusted extensions.
        let initial = discover_separated_extensions(home);
        assert_eq!(initial.desktop_extensions.len(), 1);
        assert_eq!(initial.terminal_extensions.len(), 1);
        assert!(initial.desktop_ui.dock_panels.is_empty());

        // Trust desktop extension -> persists and activates sanitized CSS + confined panel HTML.
        let trusted = apply_extension_trust(home, "palette-mod", ExtensionTrustAction::Trust)
            .expect("trust ok");
        assert_eq!(trusted.desktop_ui.accent_color.as_deref(), Some("#2dd4bf"));
        assert_eq!(trusted.desktop_ui.css_vars.len(), 1);
        assert!(trusted.desktop_ui.css_vars.contains_key("--jin-accent"));
        assert_eq!(trusted.desktop_ui.dock_panels.len(), 1);
        assert!(trusted.desktop_ui.dock_panels[0]
            .html_content
            .as_deref()
            .unwrap_or("")
            .contains("Live Inspector"));
        assert_eq!(trusted.desktop_ui.toolbar_actions.len(), 1);
    }

    #[test]
    fn preview_validation_and_secret_sanitization_work() {
        assert!(validate_preview_url("http://localhost:5173", false).is_ok());
        assert!(validate_preview_url("http://127.0.0.1:3000", false).is_ok());
        assert!(validate_preview_url("javascript:alert(1)", true).is_err());
        assert!(validate_preview_url("http://169.254.169.254/latest", true).is_err());
        assert!(validate_preview_url("https://example.com", false).is_err());
        assert!(validate_preview_url("https://example.com", true).is_ok());
        assert_eq!(sanitize_secret_input("  \"\u{200B}sk-abc123\u{FEFF}\"  "), "sk-abc123");
    }

    #[test]
    fn expand_desktop_at_mentions_injects_confined_files_and_errors() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let work = tmp.path();
        std::fs::create_dir_all(work.join("src")).unwrap();
        std::fs::write(work.join("src/main.rs"), "line1\nline2\nline3\n").unwrap();
        let expanded = expand_desktop_at_mentions(
            "Inspect @src/main.rs:2-3 and @errors",
            work,
            &["bash: exit 1".to_string()],
        );
        assert!(expanded.contains("--- @src/main.rs:2-3 ---"));
        assert!(expanded.contains("2| line2"));
        assert!(expanded.contains("bash: exit 1"));
    }

    #[tokio::test]
    async fn desktop_host_parity_endpoints_persist_pins_templates_history_and_images() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let work = tmp.path().join("project");
        let home = tmp.path().join("jin-home");
        std::fs::create_dir_all(&work).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        // Minimal valid 1x1 PNG header bytes + text file
        std::fs::write(work.join("shot.png"), b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR").unwrap();
        std::fs::write(work.join("notes.txt"), "hello world").unwrap();
        std::fs::write(
            home.join("templates.toml"),
            "[[templates]]\nname = \"Audit\"\ndescription = \"Check bugs\"\nbody = \"Audit this repo.\"\n",
        )
        .unwrap();

        let cfg = JinConfig {
            default_provider: "local-echo".into(),
            default_model: "jin-echo-v1".into(),
            ..Default::default()
        };
        cfg.save_to(&home.join("config.toml")).unwrap();

        let host = DesktopHost::with_home(work.clone(), home.clone()).expect("host");

        let img_att = host.read_workspace_attachment("shot.png").expect("img att");
        assert_eq!(img_att.kind, "image");
        assert_eq!(img_att.mime, "image/png");
        assert!(img_att.base64.is_some());

        let txt_att = host.read_workspace_attachment("notes.txt").expect("txt att");
        assert_eq!(txt_att.kind, "text");
        assert_eq!(txt_att.content.as_deref(), Some("hello world"));
        assert!(host.read_workspace_attachment("../escape.png").is_err());

        let tpls = host.list_custom_templates();
        assert_eq!(tpls.len(), 1);
        assert_eq!(tpls[0].title, "Audit");

        host.append_prompt_history(AppendHistoryRequest {
            entry: "/bansos deploy secret-token".into(),
            clear: false,
        });
        assert!(host.get_prompt_history().is_empty());
        let hist = host.append_prompt_history(AppendHistoryRequest {
            entry: "explain architecture".into(),
            clear: false,
        });
        assert_eq!(hist, vec!["explain architecture".to_string()]);
    }
}

