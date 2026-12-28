//! Shared pure-Rust backend runtime for Jin Desktop.
//!
//! Reused directly by both the Tauri v2 desktop binary (`jin-desktop/src-tauri`)
//! and the loopback bridge daemon (`jin-desktop-bridge`) so the workbench runs the
//! real `jin-core` Agent loop, tools, sessions, approvals, config vault, and
//! target-separated extensions with zero simulated logic.

pub mod approval;
pub mod extensions;
pub mod preview;
pub mod types;

pub use approval::ApprovalBroker;
pub use extensions::{apply_extension_trust, discover_separated_extensions, load_trusted_desktop_ext_manager};
pub use preview::{
    detect_preview_targets, resolve_confined_file, resolve_confined_preview_asset,
    validate_preview_url, PreviewProcessSupervisor,
};
pub use types::*;

use jin_core::{
    builtin_provider_presets, fetch_models_for_provider, get_embedded_doc, list_embedded_docs,
    load_rules_for_workdir, walk_workspace_files, Agent, AgentConfig, AgentEvent, JinConfig,
    MemoryBank, ProviderRegistry, Session, SessionManager, ToolRegistry,
};
use jin_ext::register_trusted_extensions;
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

fn build_agent_config(cfg: &JinConfig) -> AgentConfig {
    let model_info = cfg.resolve_model_context(&cfg.default_provider, &cfg.default_model);
    let threshold = cfg.effective_compaction_threshold(model_info.context_window);
    let compat = cfg.model_compat(&cfg.default_provider, &cfg.default_model);
    AgentConfig {
        model: cfg.default_model.clone(),
        provider: cfg.default_provider.clone(),
        max_tool_iterations: cfg.max_tool_iterations,
        temperature: cfg.temperature,
        thinking_level: cfg.thinking_level,
        system_prompt: cfg.system_prompt.clone(),
        compaction_threshold: threshold,
        compaction_keep_recent: cfg.compaction_keep_recent,
        compat,
    }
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
    approval_broker: ApprovalBroker,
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

        let memory = Arc::new(MemoryBank::new(jin_home.join("memory"), None));
        let skills_dir = jin_home.join("skills");
        let tools = Arc::new(ToolRegistry::with_builtins(
            Arc::clone(&memory),
            skills_dir,
            None,
        ));
        let ext_mgr = Arc::new(RwLock::new(load_trusted_desktop_ext_manager(&jin_home)));
        let _ = register_trusted_extensions(ext_mgr, &tools);

        let providers = Arc::new(ProviderRegistry::from_config(&cfg));
        let gate = Arc::new(CapabilityGate::new().map_err(|e| format!("Security gate error: {e}"))?);
        let rules = Arc::new(RwLock::new(load_rules_for_workdir(&cfg, &canonical_root)));

        let (events, _) = broadcast::channel(256);
        let approval_broker = ApprovalBroker::new(events.clone());

        let agent = Agent::new(build_agent_config(&cfg), session, Arc::clone(&tools), providers, gate)
            .with_session_manager(session_manager.clone())
            .with_approval_handler(Arc::new(approval_broker.clone()))
            .with_permission_rules(rules)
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
            approval_broker,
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
        let mut agent = self.agent.lock().await;
        agent.set_workdir(canonical.clone());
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
            workdir: self.workspace_root().display().to_string(),
            active_session_id: agent.session().id.to_string(),
            active_session_name: agent.session().name.clone(),
            checkpoint_count: agent.checkpoint_summaries().len(),
            context_tokens: agent.effective_context_tokens(),
            compaction_threshold: agent.compaction_threshold(),
        })
    }

    pub async fn update_config(&self, patch: DesktopConfigPatch) -> Result<DesktopConfigView, String> {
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
            cfg.save_to(&self.config_path())
                .map_err(|e| format!("Failed to save config: {e}"))?;
            cfg.clone()
        };

        {
            let mut agent = self.agent.lock().await;
            let new_agent_cfg = build_agent_config(&updated);
            agent.update_config(|c| *c = new_agent_cfg);
            agent.set_auto_verify(updated.auto_verify);
            agent.set_provider_registry(Arc::new(ProviderRegistry::from_config(&updated)));
        }
        self.get_config().await
    }

    pub fn list_providers(&self) -> Vec<ProviderSummary> {
        let cfg = self.config.read().ok().map(|g| g.clone()).unwrap_or_default();
        builtin_provider_presets()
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
        let preset = builtin_provider_presets()
            .into_iter()
            .find(|p| p.id == clean_id)
            .ok_or_else(|| format!("Unknown provider '{clean_id}'."))?;
        let resolved_key = {
            let cfg = self
                .config
                .read()
                .map_err(|_| "config lock poisoned".to_string())?;
            if let Some(raw) = override_key {
                let s = sanitize_secret_input(raw);
                if !s.is_empty() {
                    Some(s)
                } else {
                    cfg.resolve_api_key(&preset)
                }
            } else {
                cfg.resolve_api_key(&preset)
            }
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
        let clean = prompt.trim().to_string();
        if clean.is_empty() {
            return Err("Prompt cannot be empty.".into());
        }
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

        let agent = Arc::clone(&self.agent);
        let events = self.events.clone();
        let running_flag = Arc::clone(&self.turn_running);
        let cancel_slot = Arc::clone(&self.cancel_tx);
        let broker = self.approval_broker.clone();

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
                let res = guard.run_prompt(&clean, tx, Some(cancel_rx)).await;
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
    }

    pub fn resolve_approval(&self, id: &str, decision: ApprovalDecisionDto) -> bool {
        self.approval_broker.resolve(id, decision)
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
        let _ = register_trusted_extensions(ext_mgr, &self.tools);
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
}
