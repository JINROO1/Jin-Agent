//! Async TUI runner with dedicated `crossterm` event thread, RAII terminal guard
//! (mouse capture + bracketed paste), dirty-flag rendering, real keybindings,
//! turn cancellation, prompt queueing, interactive `ask`, config persistence,
//! and all slash commands.

use crate::helpers::{
    collect_doctor_lines, collect_git_snapshot, expand_at_mentions, find_workspace_conflicts,
    format_tokens_compact, is_risky_command, load_extension_rows, load_history, load_mcp_summaries,
    load_templates, parse_create_command_arg, parse_diff_files, provider_has_api_key, save_history,
    set_extension_trust_state, suggest_files, Attachment, CreateCommandAction,
};
use crate::i18n::{tr, Lang};
use crate::keybindings::Keybindings;
use crate::state::{
    update, ActiveModal, AgentEditorState, AgentProfileRowKind, AppEvent, AppState,
    ApprovalModalState, AskPromptState, ConfirmState, InputQuickAction, SessionTreeEntry,
    TouchAction, TranscriptPos, TranscriptSelection,
};
use crate::themes::ThemeKind;
use crate::ui::{compute_touch_regions, compute_transcript_max_scroll, compute_ui_cache, draw};
use anyhow::Result;
use async_trait::async_trait;
use base64::Engine;
use crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseEvent, MouseEventKind,
};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use jin_core::{
    fetch_models_for_provider, git_diff_staged, git_diff_working, is_free_provider_or_model,
    load_hierarchical_instructions, review_diff_findings, suggest_conventional_commit,
    termux_clipboard_get, termux_clipboard_set, Agent, AgentEvent, AgentProfileConfig,
    ApprovalDecision, ApprovalHandler, ApprovalRequest, AskHandler, CoreError, JinConfig,
    MemoryBank, ModelCompatFlags, ProviderPreset, ProviderProtocol, ProviderRegistry, Role,
    Session, SessionManager, SubagentProfileConfig, ThinkingLevel, ToolContext, UsageStats,
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, oneshot, watch, Mutex};

struct TerminalGuard;

impl TerminalGuard {
    fn enter() -> Result<Self> {
        enable_raw_mode()?;
        let mut stdout = io::stdout();
        execute!(
            stdout,
            EnterAlternateScreen,
            EnableMouseCapture,
            EnableBracketedPaste
        )?;
        Ok(Self)
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        let _ = execute!(
            io::stdout(),
            DisableBracketedPaste,
            DisableMouseCapture,
            LeaveAlternateScreen
        );
        let _ = disable_raw_mode();
    }
}

/// Incoming terminal event sent by the dedicated `crossterm` reader thread.
enum TermEvent {
    Key(KeyEvent),
    Mouse(MouseEvent),
    Paste(String),
    Resize,
}

/// Incoming interactive `ask` tool request routed to the TUI modal.
struct AskRequest {
    question: String,
    choices: Vec<String>,
    reply: oneshot::Sender<Result<String, CoreError>>,
}

struct TuiAskHandler {
    tx: mpsc::Sender<AskRequest>,
}

#[async_trait]
impl AskHandler for TuiAskHandler {
    async fn ask(&self, question: &str, choices: &[String]) -> Result<String, CoreError> {
        let (reply_tx, reply_rx) = oneshot::channel();
        self.tx
            .send(AskRequest {
                question: question.to_string(),
                choices: choices.to_vec(),
                reply: reply_tx,
            })
            .await
            .map_err(|_| CoreError::Cancelled)?;
        reply_rx.await.map_err(|_| CoreError::Cancelled)?
    }
}

/// Incoming interactive sensitive-action approval request routed to the TUI modal.
struct ApprovalIpcRequest {
    req: ApprovalRequest,
    reply: oneshot::Sender<ApprovalDecision>,
}

struct TuiApprovalHandler {
    tx: mpsc::Sender<ApprovalIpcRequest>,
}

#[async_trait]
impl ApprovalHandler for TuiApprovalHandler {
    async fn request_approval(&self, req: ApprovalRequest) -> ApprovalDecision {
        let (reply_tx, reply_rx) = oneshot::channel();
        if self
            .tx
            .send(ApprovalIpcRequest {
                req,
                reply: reply_tx,
            })
            .await
            .is_err()
        {
            return ApprovalDecision::Deny;
        }
        reply_rx.await.unwrap_or(ApprovalDecision::Deny)
    }
}

/// Background `/models` discovery result sent back to the TUI event loop.
struct ProviderModelsResult {
    provider_id: String,
    result: Result<Vec<(String, Option<usize>)>, String>,
}

/// Extra launch options passed from `jin-cli` into the TUI runner.
#[derive(Default)]
pub struct TuiLaunchOptions {
    /// Loaded `JinConfig` used for API key checks & preference persistence.
    pub config: Option<JinConfig>,
    /// Path where preference updates (`theme`, `thinking`, `lang`, etc.) are saved.
    pub config_path: Option<PathBuf>,
    /// Optional background subagent wakeup receiver.
    pub subagent_rx: Option<mpsc::Receiver<jin_subagent::SubagentEvent>>,
    /// Global skills + hierarchical instruction suffix preserved across `/mode` switches.
    pub system_prompt_suffix: Option<String>,
}

struct RuntimeCtx {
    agent: Arc<Mutex<Agent>>,
    session_manager: Option<SessionManager>,
    agent_tx: mpsc::Sender<AgentEvent>,
    models_tx: mpsc::Sender<ProviderModelsResult>,
    cfg: JinConfig,
    cfg_path: PathBuf,
    history_path: PathBuf,
    cancel_tx: Option<watch::Sender<bool>>,
    pending_ask_reply: Option<oneshot::Sender<Result<String, CoreError>>>,
    pending_approval_reply: Option<oneshot::Sender<ApprovalDecision>>,
    system_prompt_suffix: String,
}

impl RuntimeCtx {
    fn save_config(&self) {
        let _ = self.cfg.save_to(&self.cfg_path);
    }

    fn persist_ui_prefs(&mut self, state: &AppState) {
        self.cfg.theme = state
            .custom_theme_name
            .as_deref()
            .unwrap_or(state.theme.as_str())
            .to_string();
        self.cfg.thinking_level = state.thinking_level;
        self.cfg.language = state.language.as_str().to_string();
        self.cfg.bell_enabled = state.bell_enabled;
        self.cfg.compact_mode = state.compact_density;
        self.cfg.show_touch_bar = state.show_touch_bar;
        self.cfg.sidebar_width = state.sidebar_width;
        self.cfg.transparent_bg = state.transparent_bg;
        self.cfg.ascii_mode = state.ascii_mode;
        self.save_config();
    }

    fn start_prompt(&mut self, state: &mut AppState, prompt: String) {
        let recent_errors = state.recent_session_errors();
        let (mut full_prompt, injected) =
            expand_at_mentions(&prompt, state.session.workdir(), &recent_errors);
        if !injected.is_empty() {
            state.push_toast(format!("Context: {}", injected.join(", ")), false);
        }
        let mut img_atts: Vec<jin_core::ImageAttachment> = Vec::new();
        if !state.attachments.is_empty() {
            let mut ctx_block = String::new();
            for a in state.attachments.drain(..) {
                if let Some(body) = a.content {
                    ctx_block.push_str(&format!("\n\n--- Attached file: {} ---\n{body}\n", a.path.display()));
                } else if let Some(img) = a.image {
                    ctx_block.push_str(&format!("\n\n[Attached image: {} ({})]\n", a.path.display(), img.mime));
                    img_atts.push(img);
                } else {
                    ctx_block.push_str(&format!("\n\n[Attached image: {}]\n", a.path.display()));
                }
            }
            full_prompt.push_str(&ctx_block);
        }
        if !img_atts.is_empty()
            && !self
                .cfg
                .resolve_model_context(&state.provider, &state.model)
                .supports_vision
        {
            state.push_toast(
                format!("{} lacks vision — sending image metadata note only", state.model),
                true,
            );
        }

        state
            .session
            .add_user_message_with_attachments(&full_prompt, img_atts.clone());
        state.is_busy = true;
        state.live_phase = "Thinking".into();
        state.active_iteration = 1;
        state.turn_edited_files = 0;
        state.pending_verify_cmd = None;
        state.streaming_text.clear();
        state.streaming_thinking.clear();
        state.turn_started_at = Some(Instant::now());
        if state.scroll_from_bottom == 0 {
            state.unseen_while_scrolled = 0;
        }
        state.dirty = true;

        let (cancel_tx, cancel_rx) = watch::channel(false);
        self.cancel_tx = Some(cancel_tx);

        let ag = Arc::clone(&self.agent);
        let tx = self.agent_tx.clone();
        tokio::spawn(async move {
            let mut guard = ag.lock().await;
            let res = guard
                .run_prompt_with_attachments(&full_prompt, img_atts, tx.clone(), Some(cancel_rx))
                .await;
            if matches!(res, Err(CoreError::Cancelled)) {
                return;
            }
        });
    }

    async fn sync_session_from_agent(&self, state: &mut AppState) {
        let guard = self.agent.lock().await;
        state.session = guard.session().clone();
        state.refresh_metrics_with_config(&self.cfg);
        state.recompute_search_matches();
        state.dirty = true;
    }

    fn refresh_git(&self, state: &mut AppState, include_diff: bool) {
        let snap = collect_git_snapshot(state.session.workdir(), include_diff);
        state.git_branch = snap.branch;
        state.git_dirty_count = snap.dirty_count;
        if include_diff {
            state.git_diff_text = snap.diff_text;
        }
        state.dirty = true;
    }

    fn refresh_catalogs(&mut self, state: &mut AppState) {
        let all_presets = self.cfg.all_providers();
        let mut providers: Vec<(String, String, String)> = all_presets
            .iter()
            .map(|p| (p.id.clone(), p.display_name.clone(), p.default_model.clone()))
            .collect();
        if !providers.iter().any(|(id, _, _)| id == "bansos")
            && jin_core::bansos::is_extension_installed()
        {
            let p = jin_core::bansos::default_bansos_provider_preset();
            providers.push((p.id, p.display_name, p.default_model));
        }

        state.configured_providers.clear();
        for (id, _, _) in &providers {
            if provider_has_api_key(id, &self.cfg) {
                state.configured_providers.insert(id.clone());
            }
        }
        state.custom_provider_ids = self
            .cfg
            .custom_providers
            .iter()
            .map(|p| p.id.clone())
            .collect();

        // Preload cached/custom model IDs so unlocked catalogs stay visible across restarts.
        for (pid, models) in &self.cfg.discovered_models_cache {
            if providers.iter().any(|(id, _, _)| id == pid) {
                let entry = state.discovered_models.entry(pid.clone()).or_default();
                for m in models {
                    if !m.trim().is_empty() && !entry.contains(m) {
                        entry.push(m.clone());
                    }
                }
            }
        }
        for cm in &self.cfg.custom_models {
            let entry = state
                .discovered_models
                .entry(cm.provider.clone())
                .or_default();
            if !entry.contains(&cm.id) {
                entry.push(cm.id.clone());
            }
        }
        for key in self.cfg.model_context_cache.keys() {
            if let Some((pid, model_id)) = key.split_once('/') {
                if !model_id.is_empty() && providers.iter().any(|(id, _, _)| id == pid) {
                    let entry = state
                        .discovered_models
                        .entry(pid.to_string())
                        .or_default();
                    if !entry.iter().any(|m| m == model_id) {
                        entry.push(model_id.to_string());
                    }
                }
            }
        }
        for list in state.discovered_models.values_mut() {
            list.sort();
            list.dedup();
        }

        state.available_providers = providers;
        state.active_agent_id = self.cfg.active_agent.clone();
        state.agent_profiles = self.cfg.custom_agents.clone();
        state.extension_rows = load_extension_rows();
        state.mcp_rows = load_mcp_summaries();
        state.templates = load_templates(&JinConfig::default_home_dir().join("templates.toml"));
        state.has_api_key = provider_has_api_key(&state.provider, &self.cfg);
        state.refresh_bansos_indicator();
    }

    fn spawn_fetch_provider_models(&self, state: &mut AppState, provider_id: &str) {
        self.spawn_fetch_provider_models_with_key(state, provider_id, None);
    }

    fn spawn_fetch_provider_models_with_key(
        &self,
        state: &mut AppState,
        provider_id: &str,
        override_key: Option<String>,
    ) {
        let pid = provider_id.to_string();
        let tx = self.models_tx.clone();
        if pid == "bansos" {
            state.fetching_models_for = Some(pid.clone());
            state.dirty = true;
            tokio::spawn(async move {
                let _ = jin_core::bansos::ensure_alive_catalog().await;
                let entries: Vec<(String, Option<usize>)> = jin_core::bansos::get_alive_catalog()
                    .into_iter()
                    .map(|m| (m.def.id, Some(m.def.context_window)))
                    .collect();
                let _ = tx
                    .send(ProviderModelsResult {
                        provider_id: pid,
                        result: Ok(entries),
                    })
                    .await;
            });
            return;
        }
        let Some(preset) = self
            .cfg
            .all_providers()
            .into_iter()
            .find(|p| p.id.eq_ignore_ascii_case(&pid))
        else {
            return;
        };
        let canonical_id = preset.id.clone();
        let api_key = override_key
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty())
            .or_else(|| self.cfg.resolve_api_key(&preset));
        let proxy_url = self
            .cfg
            .proxy_url
            .clone()
            .filter(|p| !p.trim().is_empty());
        state.fetching_models_for = Some(canonical_id.clone());
        state.dirty = true;
        tokio::spawn(async move {
            let result =
                fetch_models_for_provider(&preset, api_key.as_deref(), proxy_url.as_deref()).await;
            let _ = tx
                .send(ProviderModelsResult {
                    provider_id: canonical_id,
                    result,
                })
                .await;
        });
    }

    async fn refresh_tool_rows(&self, state: &mut AppState) {
        let guard = self.agent.lock().await;
        let active = guard.tools().active_tool_names();
        let all = guard.tools().list_tools();
        state.active_tool_count = active.len();
        state.tool_rows = all
            .into_iter()
            .map(|(n, d)| {
                let on = active.contains(&n);
                (n, d, on)
            })
            .collect();
    }
}

/// Runs the interactive Neo-Terminal TUI until the user exits (`Ctrl+C` or `/quit`).
pub async fn run_tui(
    agent: Arc<Mutex<Agent>>,
    session_manager: Option<SessionManager>,
    theme: ThemeKind,
    keybindings: Keybindings,
) -> Result<()> {
    run_tui_with_wakeups(agent, session_manager, theme, keybindings, None).await
}

/// Runs the interactive TUI with an optional background subagent wakeup receiver.
pub async fn run_tui_with_wakeups(
    agent: Arc<Mutex<Agent>>,
    session_manager: Option<SessionManager>,
    theme: ThemeKind,
    keybindings: Keybindings,
    subagent_rx: Option<mpsc::Receiver<jin_subagent::SubagentEvent>>,
) -> Result<()> {
    run_tui_with_options(
        agent,
        session_manager,
        theme,
        keybindings,
        TuiLaunchOptions {
            config: None,
            config_path: None,
            subagent_rx,
            system_prompt_suffix: None,
        },
    )
    .await
}

/// Runs the interactive TUI with full configuration persistence & live diagnostics.
pub async fn run_tui_with_options(
    agent: Arc<Mutex<Agent>>,
    session_manager: Option<SessionManager>,
    theme: ThemeKind,
    keybindings: Keybindings,
    options: TuiLaunchOptions,
) -> Result<()> {
    let _guard = TerminalGuard::enter()?;
    let backend = CrosstermBackend::new(io::stdout());
    let mut terminal = Terminal::new(backend)?;

    let (ask_tx, mut ask_rx) = mpsc::channel::<AskRequest>(8);
    let (approval_tx, mut approval_rx) = mpsc::channel::<ApprovalIpcRequest>(8);
    let (session, provider, model, thinking_level, tool_count) = {
        let mut guard = agent.lock().await;
        guard.set_ask_handler(Some(Arc::new(TuiAskHandler { tx: ask_tx })));
        guard.set_approval_handler(Some(Arc::new(TuiApprovalHandler { tx: approval_tx })));
        (
            guard.session().clone(),
            guard.config().provider.clone(),
            guard.config().model.clone(),
            guard.config().thinking_level,
            guard.tools().active_tool_names().len(),
        )
    };

    let cfg_path = options
        .config_path
        .unwrap_or_else(JinConfig::default_config_path);
    let cfg = options
        .config
        .unwrap_or_else(|| JinConfig::load_for_workdir(&cfg_path, session.workdir()).unwrap_or_default());
    let history_path = JinConfig::default_home_dir().join("history");

    let mut state = AppState::new(
        session,
        provider,
        model,
        thinking_level,
        theme,
        keybindings,
        tool_count,
    );
    state.language = Lang::from_code(&cfg.language).unwrap_or(Lang::En);
    state.bell_enabled = cfg.bell_enabled;
    state.compact_density = cfg.compact_mode;
    state.show_touch_bar = cfg.show_touch_bar;
    state.transparent_bg = cfg.transparent_bg;
    if cfg.ascii_mode {
        state.ascii_mode = true;
    }
    if cfg.sidebar_width >= 22 {
        state.sidebar_width = cfg.sidebar_width;
    }
    state.refresh_metrics_with_config(&cfg);
    // Sync agent's initial compaction threshold to real resolved model context window.
    {
        let mut guard = agent.lock().await;
        guard.set_compaction_threshold(state.compaction_threshold);
    }
    state.history = load_history(&history_path);

    let (term_tx, mut term_rx) = mpsc::channel::<TermEvent>(128);
    let (agent_tx, mut agent_rx) = mpsc::channel::<AgentEvent>(256);
    let (models_tx, mut models_rx) = mpsc::channel::<ProviderModelsResult>(16);

    let system_prompt_suffix = options.system_prompt_suffix.unwrap_or_default();
    let mut ctx = RuntimeCtx {
        agent,
        session_manager,
        agent_tx,
        models_tx,
        cfg,
        cfg_path,
        history_path,
        cancel_tx: None,
        pending_ask_reply: None,
        pending_approval_reply: None,
        system_prompt_suffix,
    };
    ctx.refresh_catalogs(&mut state);
    reload_extension_ui_state(&mut state).await;
    if ThemeKind::from_name(&ctx.cfg.theme).is_none() {
        let saved_name = ctx.cfg.theme.trim().to_ascii_lowercase();
        if let Some(ext) = state
            .ext_themes
            .iter()
            .find(|t| t.name.to_ascii_lowercase() == saved_name)
            .cloned()
        {
            state.custom_theme_name = Some(ext.name);
            state.custom_theme_palette = Some(ext.palette);
        }
    }
    ctx.refresh_tool_rows(&mut state).await;
    ctx.refresh_git(&mut state, false);
    refresh_session_tree_cache(&mut state, &ctx);
    if state.provider == "bansos" || jin_core::bansos::is_extension_installed() {
        let is_active_bansos = state.provider == "bansos";
        tokio::spawn(async move {
            jin_core::bansos::refresh_opencode_ua().await;
            let _ = jin_core::bansos::ensure_alive_catalog().await;
            if is_active_bansos {
                let _ = jin_core::bansos::shared_proxy().await;
            }
        });
    }
    let mut subagent_rx = options.subagent_rx;

    let term_paused = Arc::new(AtomicBool::new(false));
    let term_paused_reader = Arc::clone(&term_paused);
    std::thread::spawn(move || loop {
        if term_paused_reader.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }
        if let Ok(true) = event::poll(Duration::from_millis(80)) {
            if let Ok(ev) = event::read() {
                let msg = match ev {
                    Event::Key(k) if k.kind == KeyEventKind::Press => Some(TermEvent::Key(k)),
                    Event::Mouse(m) => Some(TermEvent::Mouse(m)),
                    Event::Paste(s) => Some(TermEvent::Paste(s)),
                    Event::Resize(_, _) => Some(TermEvent::Resize),
                    _ => None,
                };
                if let Some(m) = msg {
                    if term_tx.blocking_send(m).is_err() {
                        break;
                    }
                }
            }
        }
    });

    let mut ticker = tokio::time::interval(Duration::from_millis(30));
    let stream_draw_interval = Duration::from_millis(33);
    let mut last_stream_draw = Instant::now() - stream_draw_interval;
    let mut pending_stream_draw = false;

    while !state.should_quit {
        if state.pending_external_editor {
            state.pending_external_editor = false;
            run_external_editor_for_prompt(&mut state, &mut terminal, &term_paused);
        }
        // Dirty-flag rendering: skip redundant redraws while idle (saves battery/CPU on Termux!).
        if state.dirty {
            if let Ok(size) = terminal.size() {
                let area = ratatui::layout::Rect::new(0, 0, size.width, size.height);
                state.touch_regions = compute_touch_regions(area, &state);
                state.last_max_scroll = compute_transcript_max_scroll(area, &state);
            }
            terminal.draw(|f| draw(f, &state))?;
            state.dirty = false;
            pending_stream_draw = false;
            last_stream_draw = Instant::now();
        }
        if state.pending_bell {
            state.pending_bell = false;
            let _ = io::stdout().write_all(b"\x07");
            let _ = io::stdout().flush();
        }

        let mut immediate_draw = false;

        tokio::select! {
            _ = ticker.tick() => {
                update(&mut state, AppEvent::Tick);
                if pending_stream_draw && last_stream_draw.elapsed() >= stream_draw_interval {
                    immediate_draw = true;
                }
            }
            Some(first_ae) = agent_rx.recv() => {
                let mut events = vec![first_ae];
                while let Ok(next_ae) = agent_rx.try_recv() {
                    events.push(next_ae);
                    if events.len() >= 256 {
                        break;
                    }
                }
                let mut finished = false;
                let mut last_error: Option<String> = None;
                let mut only_stream_chunks = true;
                for ae in events {
                    match &ae {
                        AgentEvent::TokenChunk { .. } | AgentEvent::ThinkingChunk { .. } => {}
                        AgentEvent::Finished { .. } => {
                            only_stream_chunks = false;
                            finished = true;
                        }
                        AgentEvent::Error { message } => {
                            only_stream_chunks = false;
                            finished = true;
                            last_error = Some(message.clone());
                        }
                        _ => {
                            only_stream_chunks = false;
                        }
                    }
                    update(&mut state, AppEvent::Agent(ae));
                }
                if finished {
                    ctx.cancel_tx = None;
                    ctx.sync_session_from_agent(&mut state).await;
                    if let Some(err_msg) = last_error {
                        let formatted = format!("Error: {err_msg}");
                        let already_present = state
                            .session
                            .messages()
                            .last()
                            .is_some_and(|m| m.content == formatted);
                        if !already_present {
                            state.session.add_system_message(&formatted);
                        }
                    }
                    ctx.refresh_git(&mut state, false);
                    state.refresh_bansos_indicator();
                    if !state.is_busy {
                        if let Some(next_prompt) = state.prompt_queue.pop_front() {
                            ctx.start_prompt(&mut state, next_prompt);
                        }
                    }
                    immediate_draw = true;
                } else if only_stream_chunks {
                    if last_stream_draw.elapsed() >= stream_draw_interval {
                        immediate_draw = true;
                    } else {
                        pending_stream_draw = true;
                        state.dirty = false;
                    }
                } else {
                    immediate_draw = true;
                }
            }
            Some(ask_req) = ask_rx.recv() => {
                ctx.pending_ask_reply = Some(ask_req.reply);
                state.ask_state = Some(AskPromptState {
                    question: ask_req.question,
                    choices: ask_req.choices,
                    selected: 0,
                    input: String::new(),
                });
                state.modal = ActiveModal::Ask;
                state.dirty = true;
                immediate_draw = true;
            }
            Some(ap_req) = approval_rx.recv() => {
                if state.session_allowed_tools.contains(&ap_req.req.tool) {
                    let _ = ap_req.reply.send(ApprovalDecision::AllowOnce);
                } else {
                    ctx.pending_approval_reply = Some(ap_req.reply);
                    state.approval_state = Some(ApprovalModalState {
                        tool: ap_req.req.tool,
                        summary: ap_req.req.summary,
                        detail: ap_req.req.detail,
                        selected: 0,
                        show_detail: false,
                    });
                    state.modal = ActiveModal::Approval;
                    state.dirty = true;
                    immediate_draw = true;
                }
            }
            Some(sub_evt) = async {
                match subagent_rx.as_mut() {
                    Some(rx) => rx.recv().await,
                    None => std::future::pending().await,
                }
            } => {
                update(&mut state, AppEvent::Agent(AgentEvent::SubagentWakeup { event: sub_evt }));
                immediate_draw = true;
            }
            Some(mr) = models_rx.recv() => {
                if state.fetching_models_for.as_deref() == Some(mr.provider_id.as_str()) {
                    state.fetching_models_for = None;
                }
                match mr.result {
                    Ok(entries) => {
                        let mut should_save = false;
                        let mut ids = Vec::with_capacity(entries.len());
                        for (model_id, ctx_win) in entries {
                            if let Some(w) = ctx_win {
                                if w > 0 {
                                    ctx.cfg.cache_model_context(&mr.provider_id, &model_id, w);
                                    should_save = true;
                                }
                            }
                            if !ids.contains(&model_id) {
                                ids.push(model_id);
                            }
                        }
                        ids.sort();
                        ids.dedup();
                        let count = ids.len();
                        if !ids.is_empty() {
                            if ctx.cfg.cache_discovered_models(&mr.provider_id, ids.clone()) {
                                should_save = true;
                            }
                            state.discovered_models.insert(mr.provider_id.clone(), ids.clone());
                            // Auto-select the first discovered model when a custom provider left default blank.
                            if state.provider == mr.provider_id && state.model == "default" {
                                if let Some(first_model) = ids.first().cloned() {
                                    apply_provider_model(&mut state, &mut ctx, mr.provider_id.clone(), first_model).await;
                                    should_save = false;
                                }
                            }
                        }
                        if should_save {
                            ctx.save_config();
                        }
                        if state.modal == ActiveModal::ModelPicker {
                            let len = state.filtered_models().len();
                            if len == 0 {
                                state.modal_selected = 0;
                            } else {
                                state.modal_selected = state.modal_selected.min(len - 1);
                            }
                        }
                        state.refresh_metrics_with_config(&ctx.cfg);
                        if count == 0 {
                            state.push_toast(
                                format!("Endpoint returned 0 models for '{}'", mr.provider_id),
                                true,
                            );
                        } else {
                            state.push_toast(
                                format!("Loaded {count} models for '{}'", mr.provider_id),
                                false,
                            );
                        }
                    }
                    Err(err) => {
                        state.push_toast(
                            format!("Model list unavailable for '{}': {err}", mr.provider_id),
                            true,
                        );
                    }
                }
                state.dirty = true;
                immediate_draw = true;
            }
            Some(tev) = term_rx.recv() => {
                match tev {
                    TermEvent::Resize => state.dirty = true,
                    TermEvent::Paste(s) => {
                        if state.modal == ActiveModal::Login {
                            state.login_buffer.push_str(s.trim());
                        } else if state.modal == ActiveModal::AddProvider {
                            let clean = s.replace(['\r', '\n'], "");
                            let f = &mut state.add_provider_form;
                            f.error = None;
                            match f.active_field {
                                0 => {
                                    for ch in clean.trim().chars() {
                                        let lc = ch.to_ascii_lowercase();
                                        if lc.is_ascii_alphanumeric() || lc == '-' || lc == '_' {
                                            f.id.push(lc);
                                        }
                                    }
                                }
                                1 => f.display_name.push_str(clean.trim()),
                                3 => f.base_url.push_str(clean.trim()),
                                4 => f.default_model.push_str(clean.trim()),
                                5 => f.api_key.push_str(clean.trim()),
                                _ => {}
                            }
                        } else if state.modal == ActiveModal::AgentEditor {
                            if let Some(ref mut ed) = state.agent_editor {
                                paste_into_agent_editor(ed, &s);
                            }
                        } else if state.modal == ActiveModal::Ask {
                            if let Some(ref mut a) = state.ask_state {
                                a.input.push_str(&s.replace('\n', " "));
                            }
                        } else {
                            state.input.insert_str(&s);
                        }
                        state.dirty = true;
                    }
                    TermEvent::Mouse(m) => {
                        handle_mouse(&mut state, m, &mut ctx).await;
                    }
                    TermEvent::Key(k) => {
                        handle_key(&mut state, k, &mut ctx).await;
                    }
                }
                immediate_draw = true;
            }
        }

        if immediate_draw && (state.dirty || pending_stream_draw) {
            if let Ok(size) = terminal.size() {
                let area = ratatui::layout::Rect::new(0, 0, size.width, size.height);
                state.touch_regions = compute_touch_regions(area, &state);
                state.last_max_scroll = compute_transcript_max_scroll(area, &state);
                state.ui_cache = compute_ui_cache(area, &state);
                state.ensure_input_cursor_visible(state.ui_cache.input_inner.height as usize);
            }
            terminal.draw(|f| draw(f, &state))?;
            state.dirty = false;
            pending_stream_draw = false;
            last_stream_draw = Instant::now();
        }
    }

    Ok(())
}

async fn handle_mouse(state: &mut AppState, m: MouseEvent, ctx: &mut RuntimeCtx) {
    match m.kind {
        MouseEventKind::ScrollUp => match state.modal {
            ActiveModal::Diff => {
                state.diff_scroll = state.diff_scroll.saturating_sub(3);
                state.dirty = true;
            }
            ActiveModal::Tree => {
                state.tree_selected = state.tree_selected.saturating_sub(1);
                state.dirty = true;
            }
            ActiveModal::Ask => {
                if let Some(ref mut a) = state.ask_state {
                    a.selected = a.selected.saturating_sub(1);
                    state.dirty = true;
                }
            }
            ActiveModal::CommandPalette
            | ActiveModal::ReverseSearch
            | ActiveModal::ProviderPicker
            | ActiveModal::ModelPicker
            | ActiveModal::ThemePicker
            | ActiveModal::ToolsExt
            | ActiveModal::Templates
            | ActiveModal::CopyPicker
            | ActiveModal::Agents
            | ActiveModal::AgentProfiles
            | ActiveModal::Pins => {
                state.modal_selected = state.modal_selected.saturating_sub(1);
                if state.modal == ActiveModal::ThemePicker {
                    if let Some(entry) = state.filtered_theme_entries().get(state.modal_selected).cloned() {
                        state.preview_theme_entry(&entry);
                    }
                }
                state.dirty = true;
            }
            _ => update(state, AppEvent::Scroll(4)),
        },
        MouseEventKind::ScrollDown => match state.modal {
            ActiveModal::Diff => {
                state.diff_scroll = state.diff_scroll.saturating_add(3);
                state.dirty = true;
            }
            ActiveModal::ExtensionPanel => {
                state.ext_panel_scroll = state.ext_panel_scroll.saturating_add(3);
                state.dirty = true;
            }
            ActiveModal::Tree => {
                if state.tree_selected + 1 < state.session_tree.len() {
                    state.tree_selected += 1;
                }
                state.dirty = true;
            }
            ActiveModal::Ask => {
                if let Some(ref mut a) = state.ask_state {
                    if a.selected + 1 < a.choices.len() {
                        a.selected += 1;
                    }
                    state.dirty = true;
                }
            }
            ActiveModal::CommandPalette => {
                let len = state.filtered_palette().len();
                if state.modal_selected + 1 < len {
                    state.modal_selected += 1;
                }
                state.dirty = true;
            }
            ActiveModal::ReverseSearch => {
                let len = state.filtered_reverse_history().len();
                if state.modal_selected + 1 < len {
                    state.modal_selected += 1;
                }
                state.dirty = true;
            }
            ActiveModal::ProviderPicker => {
                let len = state.filtered_providers().len();
                if state.modal_selected + 1 < len {
                    state.modal_selected += 1;
                }
                state.dirty = true;
            }
            ActiveModal::ModelPicker => {
                let len = state.filtered_models().len();
                if state.modal_selected + 1 < len {
                    state.modal_selected += 1;
                }
                state.dirty = true;
            }
            ActiveModal::ThemePicker => {
                let list = state.filtered_theme_entries();
                if state.modal_selected + 1 < list.len() {
                    state.modal_selected += 1;
                }
                if let Some(entry) = list.get(state.modal_selected) {
                    state.preview_theme_entry(entry);
                }
                state.dirty = true;
            }
            ActiveModal::ToolsExt => {
                let len = match state.tools_ext_tab {
                    0 => state.tool_rows.len(),
                    1 => state.extension_rows.len(),
                    _ => state.mcp_rows.len(),
                };
                if state.modal_selected + 1 < len {
                    state.modal_selected += 1;
                }
                state.dirty = true;
            }
            ActiveModal::Templates => {
                if state.modal_selected + 1 < state.templates.len() {
                    state.modal_selected += 1;
                }
                state.dirty = true;
            }
            ActiveModal::CopyPicker => {
                if state.modal_selected + 1 < state.copy_entries.len() {
                    state.modal_selected += 1;
                }
                state.dirty = true;
            }
            ActiveModal::Agents => {
                if state.modal_selected + 1 < state.subagent_records.len() {
                    state.modal_selected += 1;
                }
                state.dirty = true;
            }
            ActiveModal::AgentProfiles => {
                let len = state.agent_profile_rows().len();
                if state.modal_selected + 1 < len {
                    state.modal_selected += 1;
                }
                state.dirty = true;
            }
            ActiveModal::Pins => {
                let len = state.pinned_entries().len();
                if state.modal_selected + 1 < len {
                    state.modal_selected += 1;
                }
                state.dirty = true;
            }
            _ => update(state, AppEvent::Scroll(-4)),
        },
        MouseEventKind::Down(_) => {
            // 1. Modal list item click
            if state.modal != ActiveModal::None {
                if let Some(rect) = state.ui_cache.modal_list_rect {
                    if m.column >= rect.x
                        && m.column < rect.x + rect.width
                        && m.row >= rect.y
                        && m.row < rect.y + rect.height
                    {
                        let r = (m.row - rect.y) as usize;
                        let idx = state.ui_cache.modal_list_start + r;
                        if idx < state.ui_cache.modal_list_len {
                            state.modal_selected = idx;
                            if state.modal == ActiveModal::ThemePicker {
                                if let Some(entry) = state.filtered_theme_entries().get(idx).cloned() {
                                    state.preview_theme_entry(&entry);
                                }
                            }
                            state.dirty = true;
                            return;
                        }
                    }
                }
            }

            // 2. Touch bar regions
            let hit = state
                .touch_regions
                .iter()
                .find(|r| m.row == r.y && m.column >= r.x0 && m.column < r.x1)
                .map(|r| r.action);
            if let Some(action) = hit {
                match action {
                    TouchAction::StopOrPalette => {
                        if state.is_busy {
                            cancel_active_turn(state, ctx);
                        } else {
                            state.modal_query.clear();
                            state.modal_selected = 0;
                            state.modal = ActiveModal::CommandPalette;
                            state.dirty = true;
                        }
                    }
                    TouchAction::Tools => update(state, AppEvent::ToggleTools),
                    TouchAction::Copy => open_copy_picker(state),
                    TouchAction::Select => {
                        state.selection_mode = !state.selection_mode;
                        if state.selection_mode {
                            state.push_toast(tr(state.language, "selection_start"), false);
                        } else {
                            state.clear_transcript_selection();
                        }
                        state.dirty = true;
                    }
                    TouchAction::Theme => {
                        state.custom_theme_palette = None;
                        state.custom_theme_name = None;
                        update(state, AppEvent::CycleTheme);
                        ctx.persist_ui_prefs(state);
                    }
                    TouchAction::Latest => update(state, AppEvent::JumpLatest),
                    TouchAction::Custom(idx) => {
                        if let Some(cmd) = state.ext_touch_buttons.get(idx).map(|b| b.command.clone()) {
                            if cmd.starts_with('/') {
                                handle_slash_command(state, &cmd, ctx).await;
                            } else {
                                run_direct_shell_command(state, &cmd).await;
                            }
                        }
                    }
                }
                return;
            }

            // 3. Prompt input quick buttons: [↵], [📋], [➤]
            for (rect, action) in &state.ui_cache.input_quick_buttons {
                if m.column >= rect.x
                    && m.column < rect.x + rect.width
                    && m.row >= rect.y
                    && m.row < rect.y + rect.height
                {
                    match action {
                        InputQuickAction::Newline => {
                            state.input.insert_newline();
                            state.ensure_input_cursor_visible(state.ui_cache.input_inner.height as usize);
                            state.dirty = true;
                            return;
                        }
                        InputQuickAction::Paste => {
                            if let Ok(clip) = jin_core::termux_clipboard_get() {
                                if !clip.is_empty() {
                                    state.input.insert_str(&clip);
                                    state.ensure_input_cursor_visible(state.ui_cache.input_inner.height as usize);
                                    state.dirty = true;
                                }
                            }
                            return;
                        }
                        InputQuickAction::Send => {
                            let text = state.input.as_str().trim().to_string();
                            if !text.is_empty() {
                                state.input.clear();
                                state.history_idx = None;
                                state.input_scroll_y = 0;
                                ctx.start_prompt(state, text);
                                state.dirty = true;
                            }
                            return;
                        }
                    }
                }
            }

            // 4. Transcript scrollbar jump
            if let Some(rect) = state.ui_cache.scrollbar_rect {
                if m.column == rect.x && m.row >= rect.y && m.row < rect.y + rect.height {
                    let rel_y = (m.row - rect.y) as f64;
                    let total_h = rect.height.max(1) as f64;
                    let ratio = (rel_y / total_h).clamp(0.0, 1.0);
                    let target_scroll_y = (ratio * state.ui_cache.transcript_max_scroll as f64).round() as u16;
                    state.scroll_from_bottom = state.ui_cache.transcript_max_scroll.saturating_sub(target_scroll_y);
                    state.dirty = true;
                    return;
                }
            }

            // 5. Sidebar Changed files click -> open /diff
            for (rect, path) in &state.ui_cache.sidebar_file_rects {
                if m.column >= rect.x
                    && m.column < rect.x + rect.width
                    && m.row >= rect.y
                    && m.row < rect.y + rect.height
                {
                    if let Some(pos) = state.diff_files.iter().position(|(p, _)| p == path) {
                        state.diff_selected_file = pos;
                    }
                    state.modal = ActiveModal::Diff;
                    state.diff_scroll = 0;
                    state.dirty = true;
                    return;
                }
            }

            // 6. Prompt input visual cursor placement
            let inp = state.ui_cache.input_inner;
            if inp.width > 0
                && inp.height > 0
                && m.column >= inp.x
                && m.column < inp.x + inp.width
                && m.row >= inp.y
                && m.row < inp.y + inp.height
            {
                let prefix = if state.ascii_mode { "> " } else { "› " };
                let visual_row = (m.row - inp.y) as usize + state.input_scroll_y as usize;
                let visual_col = m.column.saturating_sub(inp.x);
                state.input.set_cursor_visual(prefix, inp.width, visual_row, visual_col);
                state.dirty = true;
                return;
            }

            // 7. Transcript text click / selection / tool toggle
            let tr_inner = state.ui_cache.transcript_inner;
            if tr_inner.width > 0
                && tr_inner.height > 0
                && m.column >= tr_inner.x
                && m.column < tr_inner.x + tr_inner.width
                && m.row >= tr_inner.y
                && m.row < tr_inner.y + tr_inner.height
            {
                let rel_row = (m.row - tr_inner.y) as usize;
                let abs_row = state.ui_cache.transcript_scroll_y as usize + rel_row;
                let rel_col = m.column - tr_inner.x;
                let pos = TranscriptPos { row: abs_row, col: rel_col };

                if state.selection_mode {
                    if let Some(mut sel) = state.transcript_selection.take() {
                        sel.head = pos;
                        sel.dragging = false;
                        state.transcript_selection = Some(sel);
                        if let Some(text) = state.extract_selected_transcript_text() {
                            let _ = copy_osc52(&text);
                            let _ = jin_core::termux_clipboard_set(&text);
                            let count = text.chars().count();
                            state.push_toast(
                                tr(state.language, "selection_end").replace("{n}", &count.to_string()),
                                false,
                            );
                        }
                        state.selection_mode = false;
                    } else {
                        state.transcript_selection = Some(TranscriptSelection {
                            anchor: pos,
                            head: pos,
                            dragging: false,
                        });
                        state.push_toast(tr(state.language, "selection_start"), false);
                    }
                    state.dirty = true;
                    return;
                }

                if state.ui_cache.tool_toggle_rows.contains(&abs_row) {
                    update(state, AppEvent::ToggleTools);
                    return;
                }

                state.transcript_selection = Some(TranscriptSelection {
                    anchor: pos,
                    head: pos,
                    dragging: true,
                });
                state.dirty = true;
            }
        }
        MouseEventKind::Drag(_) => {
            if let Some(ref mut sel) = state.transcript_selection {
                if sel.dragging {
                    let tr_inner = state.ui_cache.transcript_inner;
                    if tr_inner.width > 0 && tr_inner.height > 0 {
                        let clamped_row = m.row.clamp(tr_inner.y, tr_inner.y + tr_inner.height.saturating_sub(1));
                        let clamped_col = m.column.clamp(tr_inner.x, tr_inner.x + tr_inner.width.saturating_sub(1));
                        let abs_row = state.ui_cache.transcript_scroll_y as usize + (clamped_row - tr_inner.y) as usize;
                        let rel_col = clamped_col - tr_inner.x;
                        sel.head = TranscriptPos { row: abs_row, col: rel_col };
                        state.dirty = true;
                    }
                }
            }
        }
        MouseEventKind::Up(_) => {
            if let Some(ref mut sel) = state.transcript_selection {
                if sel.dragging {
                    sel.dragging = false;
                    if sel.is_empty() {
                        state.transcript_selection = None;
                    } else if let Some(text) = state.extract_selected_transcript_text() {
                        let _ = copy_osc52(&text);
                        let _ = jin_core::termux_clipboard_set(&text);
                        let count = text.chars().count();
                        state.push_toast(
                            tr(state.language, "selection_end").replace("{n}", &count.to_string()),
                            false,
                        );
                    }
                    state.dirty = true;
                }
            }
        }
        _ => {}
    }
}

fn cancel_active_turn(state: &mut AppState, ctx: &mut RuntimeCtx) {
    if let Some(tx) = ctx.cancel_tx.take() {
        let _ = tx.send(true);
    }
    update(state, AppEvent::TurnCancelled);
}

fn open_copy_picker(state: &mut AppState) {
    state.rebuild_copy_entries();
    if state.copy_entries.len() == 1 {
        let code = state.copy_entries[0].content.clone();
        if copy_osc52(&code).is_ok() {
            state.push_toast(format!("Copied {} bytes via OSC 52", code.len()), false);
        } else {
            state.push_toast("Failed to emit OSC 52 sequence", true);
        }
    } else if state.copy_entries.is_empty() {
        state.push_toast(tr(state.language, "no_code_blocks"), true);
    } else {
        state.modal_selected = 0;
        state.modal = ActiveModal::CopyPicker;
        state.dirty = true;
    }
}

async fn handle_key(state: &mut AppState, key: KeyEvent, ctx: &mut RuntimeCtx) {
    let kb = state.keybindings.clone();

    // Quit shortcut (double Ctrl+C required when busy so a single tap cancels instead).
    if Keybindings::matches(&kb.quit, key) {
        if state.is_busy {
            let confirmed = state
                .last_ctrl_c
                .is_some_and(|t| t.elapsed() < Duration::from_secs(2));
            if confirmed {
                update(state, AppEvent::Quit);
            } else {
                state.last_ctrl_c = Some(Instant::now());
                cancel_active_turn(state, ctx);
                state.push_toast(tr(state.language, "quit_confirm"), false);
            }
        } else {
            update(state, AppEvent::Quit);
        }
        return;
    }

    // Active modal takes precedence for regular keys.
    if state.modal != ActiveModal::None {
        handle_modal_key(state, key, ctx).await;
        return;
    }

    // Two-tap selection mode toggle (`Alt+S`).
    if key.modifiers.contains(KeyModifiers::ALT)
        && (key.code == KeyCode::Char('s') || key.code == KeyCode::Char('S'))
    {
        state.selection_mode = !state.selection_mode;
        if state.selection_mode {
            state.push_toast(tr(state.language, "selection_start"), false);
        } else {
            state.clear_transcript_selection();
        }
        state.dirty = true;
        return;
    }

    // Dismiss active transcript selection with Esc.
    if key.code == KeyCode::Esc && (state.transcript_selection.is_some() || state.selection_mode) {
        state.clear_transcript_selection();
        return;
    }

    // Copy selected transcript text via Ctrl+C or 'c' (when input is empty).
    if state.transcript_selection.is_some()
        && ((key.modifiers.contains(KeyModifiers::CONTROL)
            && (key.code == KeyCode::Char('c') || key.code == KeyCode::Char('C')))
            || (state.input.is_empty() && key.code == KeyCode::Char('c')))
    {
        if let Some(text) = state.extract_selected_transcript_text() {
            let _ = copy_osc52(&text);
            let _ = jin_core::termux_clipboard_set(&text);
            let count = text.chars().count();
            state.push_toast(
                tr(state.language, "selection_end").replace("{n}", &count.to_string()),
                false,
            );
            state.clear_transcript_selection();
        }
        return;
    }

    // Global configurable keybindings.
    if Keybindings::matches(&kb.cancel, key) && state.is_busy {
        cancel_active_turn(state, ctx);
        return;
    }
    if Keybindings::matches(&kb.toggle_sidebar, key) {
        update(state, AppEvent::ToggleSidebar);
        return;
    }
    if Keybindings::matches(&kb.cycle_theme, key) {
        update(state, AppEvent::CycleTheme);
        ctx.persist_ui_prefs(state);
        return;
    }
    if Keybindings::matches(&kb.toggle_focus, key) {
        update(state, AppEvent::ToggleFocus);
        return;
    }
    if Keybindings::matches(&kb.toggle_tools, key) {
        update(state, AppEvent::ToggleTools);
        return;
    }
    if Keybindings::matches(&kb.copy_code, key) {
        open_copy_picker(state);
        return;
    }
    if Keybindings::matches(&kb.palette, key)
        || (key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('p'))
    {
        state.modal_query.clear();
        state.modal_selected = 0;
        state.modal = ActiveModal::CommandPalette;
        state.dirty = true;
        return;
    }
    if Keybindings::matches(&kb.reverse_search, key) {
        state.modal_query.clear();
        state.modal_selected = 0;
        state.modal = ActiveModal::ReverseSearch;
        state.dirty = true;
        return;
    }
    if Keybindings::matches(&kb.diff, key) {
        open_diff_modal(state, ctx);
        return;
    }
    if Keybindings::matches(&kb.help, key) {
        state.modal = ActiveModal::Help;
        state.dirty = true;
        return;
    }
    if Keybindings::matches(&kb.tree, key) {
        open_tree_modal(state, ctx);
        return;
    }
    if Keybindings::matches(&kb.density, key) {
        update(state, AppEvent::ToggleDensity);
        ctx.persist_ui_prefs(state);
        return;
    }

    let custom_ext_cmd = state
        .ext_keybindings
        .iter()
        .find(|ek| Keybindings::matches(&ek.key, key))
        .map(|ek| ek.command.clone());
    if let Some(cmd) = custom_ext_cmd {
        if cmd.starts_with('/') {
            handle_slash_command(state, &cmd, ctx).await;
        } else {
            run_direct_shell_command(state, &cmd).await;
        }
        return;
    }

    // Search navigation when input is empty and a search filter is active.
    if state.input.is_empty() && state.search_query.is_some() {
        if key.code == KeyCode::Char('n') {
            update(state, AppEvent::SearchNext);
            return;
        }
        if key.code == KeyCode::Char('N') {
            update(state, AppEvent::SearchPrev);
            return;
        }
    }

    // Turn-to-turn navigation (`Alt+Up`/`Alt+Down` anywhere, or `[`/`]` with empty input).
    if key.modifiers.contains(KeyModifiers::ALT) {
        if key.code == KeyCode::Up {
            if let Some((n, tot)) = state.jump_turn(true) {
                state.push_toast(format!("Turn {n}/{tot}"), false);
            }
            return;
        }
        if key.code == KeyCode::Down {
            if let Some((n, tot)) = state.jump_turn(false) {
                state.push_toast(format!("Turn {n}/{tot}"), false);
            }
            return;
        }
    }
    if state.input.is_empty() && !state.is_busy {
        match key.code {
            KeyCode::Char('[') => {
                if let Some((n, tot)) = state.jump_turn(true) {
                    state.push_toast(format!("Turn {n}/{tot}"), false);
                }
                return;
            }
            KeyCode::Char(']') => {
                if let Some((n, tot)) = state.jump_turn(false) {
                    state.push_toast(format!("Turn {n}/{tot}"), false);
                }
                return;
            }
            KeyCode::Char('v') if state.pending_verify_cmd.is_some() => {
                if let Some(cmd) = state.pending_verify_cmd.take() {
                    run_direct_shell_command(state, &cmd).await;
                }
                return;
            }
            KeyCode::Char(d @ '1'..='4') if state.session.messages().is_empty() => {
                let idx = (d as u8 - b'1') as usize;
                let wd = state.session.workdir().display().to_string();
                let active_id = state.session.id.to_string();
                let target_id = state
                    .session_tree
                    .iter()
                    .filter(|s| s.workdir == wd && s.id != active_id)
                    .nth(idx)
                    .map(|s| s.id.clone());
                if let Some(tid) = target_id {
                    handle_slash_command(state, &format!("/resume {tid}"), ctx).await;
                    return;
                }
            }
            _ => {}
        }
    }

    // readline-style input editing shortcuts.
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        match key.code {
            KeyCode::Char('a') => {
                state.input.move_home();
                state.ensure_input_cursor_visible(state.ui_cache.input_inner.height as usize);
                state.dirty = true;
                return;
            }
            KeyCode::Char('e') => {
                state.input.move_end();
                state.ensure_input_cursor_visible(state.ui_cache.input_inner.height as usize);
                state.dirty = true;
                return;
            }
            KeyCode::Char('w') => {
                state.input.delete_word_back();
                state.ensure_input_cursor_visible(state.ui_cache.input_inner.height as usize);
                state.dirty = true;
                return;
            }
            KeyCode::Char('u') => {
                state.input.kill_to_line_start();
                state.ensure_input_cursor_visible(state.ui_cache.input_inner.height as usize);
                state.dirty = true;
                return;
            }
            KeyCode::Char('z') => {
                state.input.undo();
                state.ensure_input_cursor_visible(state.ui_cache.input_inner.height as usize);
                state.dirty = true;
                return;
            }
            KeyCode::Char('y') => {
                state.input.redo();
                state.ensure_input_cursor_visible(state.ui_cache.input_inner.height as usize);
                state.dirty = true;
                return;
            }
            KeyCode::Left => {
                state.input.move_word_left();
                state.ensure_input_cursor_visible(state.ui_cache.input_inner.height as usize);
                state.dirty = true;
                return;
            }
            KeyCode::Right => {
                state.input.move_word_right();
                state.ensure_input_cursor_visible(state.ui_cache.input_inner.height as usize);
                state.dirty = true;
                return;
            }
            KeyCode::Char('l') => {
                state.search_query = None;
                state.search_matches.clear();
                state.dirty = true;
                return;
            }
            KeyCode::Char('g') => {
                state.pending_external_editor = true;
                state.dirty = true;
                return;
            }
            _ => {}
        }
    }

    // Alt+Enter or Shift+Enter inserts a newline inside the multiline input buffer.
    if key.code == KeyCode::Enter
        && (key.modifiers.contains(KeyModifiers::ALT)
            || key.modifiers.contains(KeyModifiers::SHIFT))
    {
        state.input.insert_newline();
        state.ensure_input_cursor_visible(state.ui_cache.input_inner.height as usize);
        state.dirty = true;
        return;
    }

    let suggestions = state.slash_suggestions();
    match key.code {
        KeyCode::End => {
            if state.input.is_empty() {
                update(state, AppEvent::JumpLatest);
            } else {
                state.input.move_end();
                state.ensure_input_cursor_visible(state.ui_cache.input_inner.height as usize);
                state.dirty = true;
            }
        }
        KeyCode::Home => {
            state.input.move_home();
            state.ensure_input_cursor_visible(state.ui_cache.input_inner.height as usize);
            state.dirty = true;
        }
        KeyCode::Left => {
            state.input.move_left();
            state.ensure_input_cursor_visible(state.ui_cache.input_inner.height as usize);
            state.dirty = true;
        }
        KeyCode::Right => {
            state.input.move_right();
            state.ensure_input_cursor_visible(state.ui_cache.input_inner.height as usize);
            state.dirty = true;
        }
        KeyCode::Delete => {
            state.input.delete_forward();
            state.ensure_input_cursor_visible(state.ui_cache.input_inner.height as usize);
            state.dirty = true;
        }
        KeyCode::PageUp => update(state, AppEvent::Scroll(10)),
        KeyCode::PageDown => update(state, AppEvent::Scroll(-10)),
        KeyCode::Up => {
            let prefix = if state.ascii_mode { "> " } else { "› " };
            let inner_w = state.ui_cache.input_inner.width.max(10);
            if state.input.move_visual_up(prefix, inner_w) {
                state.ensure_input_cursor_visible(state.ui_cache.input_inner.height as usize);
                state.dirty = true;
            } else if !suggestions.is_empty() {
                state.suggestion_idx = state.suggestion_idx.saturating_sub(1);
                state.dirty = true;
            } else if !state.history.is_empty() {
                let next_idx = match state.history_idx {
                    None => state.history.len() - 1,
                    Some(i) => i.saturating_sub(1),
                };
                state.history_idx = Some(next_idx);
                state.input.set(state.history[next_idx].clone());
                state.ensure_input_cursor_visible(state.ui_cache.input_inner.height as usize);
                state.dirty = true;
            }
        }
        KeyCode::Down => {
            let prefix = if state.ascii_mode { "> " } else { "› " };
            let inner_w = state.ui_cache.input_inner.width.max(10);
            if state.input.move_visual_down(prefix, inner_w) {
                state.ensure_input_cursor_visible(state.ui_cache.input_inner.height as usize);
                state.dirty = true;
            } else if !suggestions.is_empty() {
                let max = suggestions.len().saturating_sub(1);
                if state.suggestion_idx < max {
                    state.suggestion_idx += 1;
                }
                state.dirty = true;
            } else if let Some(i) = state.history_idx {
                if i + 1 < state.history.len() {
                    state.history_idx = Some(i + 1);
                    state.input.set(state.history[i + 1].clone());
                } else {
                    state.history_idx = None;
                    state.input.clear();
                }
                state.ensure_input_cursor_visible(state.ui_cache.input_inner.height as usize);
                state.dirty = true;
            }
        }
        KeyCode::Tab => {
            if let Some((start, token)) = state.input.active_at_token() {
                if !suggestions.is_empty() {
                    let idx = state.suggestion_idx.min(suggestions.len().saturating_sub(1));
                    let repl = suggestions[idx].0.clone();
                    state.input.replace_before_cursor(start, &repl);
                    state.suggestion_idx = 0;
                    state.dirty = true;
                } else {
                    let token_owned = token.to_string();
                    let matches = suggest_files(state.session.workdir(), &token_owned);
                    if let Some(first) = matches.first() {
                        let repl = format!("@{first}");
                        state.input.replace_before_cursor(start, &repl);
                        state.dirty = true;
                    }
                }
            } else if !suggestions.is_empty() {
                let idx = state.suggestion_idx.min(suggestions.len().saturating_sub(1));
                state.input.set(suggestions[idx].0.clone());
                state.suggestion_idx = 0;
                state.dirty = true;
            }
        }
        KeyCode::Backspace => {
            state.input.backspace();
            state.suggestion_idx = 0;
            state.dirty = true;
        }
        KeyCode::Enter => {
            let text = state.input.take();
            state.history_idx = None;
            state.suggestion_idx = 0;
            let trimmed = text.trim();
            if trimmed.is_empty() {
                state.dirty = true;
                return;
            }
            let skip_history = trimmed.starts_with("/bansos deploy");
            if !skip_history && state.history.last().map(String::as_str) != Some(trimmed) {
                state.history.push(trimmed.to_string());
                save_history(&ctx.history_path, &state.history);
            }
            if trimmed.starts_with('/') {
                handle_slash_command(state, trimmed, ctx).await;
            } else if let Some(shell_cmd) = trimmed.strip_prefix('!').map(str::trim).filter(|s| !s.is_empty()) {
                run_direct_shell_command(state, shell_cmd).await;
            } else if is_risky_command(trimmed) {
                state.confirm_state = Some(ConfirmState {
                    message: "This prompt mentions a potentially destructive command.".into(),
                    detail: trimmed.chars().take(120).collect(),
                    pending_prompt: Some(trimmed.to_string()),
                });
                state.modal = ActiveModal::Confirm;
                state.dirty = true;
            } else if state.is_busy {
                state.prompt_queue.push_back(trimmed.to_string());
                state.push_toast(
                    format!("Queued ({} waiting)", state.prompt_queue.len()),
                    false,
                );
            } else {
                ctx.start_prompt(state, trimmed.to_string());
            }
        }
        KeyCode::Char(c) => {
            state.input.insert_char(c);
            state.suggestion_idx = 0;
            state.dirty = true;
        }
        _ => {}
    }
}

async fn handle_modal_key(state: &mut AppState, key: KeyEvent, ctx: &mut RuntimeCtx) {
    match state.modal {
        ActiveModal::Help | ActiveModal::Doctor => {
            if matches!(key.code, KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q')) {
                state.modal = ActiveModal::None;
                state.dirty = true;
            }
        }
        ActiveModal::Diff => match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {
                state.modal = ActiveModal::None;
                state.dirty = true;
            }
            KeyCode::Up => {
                if state.diff_files.len() > 1 {
                    state.diff_selected_file = state.diff_selected_file.saturating_sub(1);
                    state.diff_scroll = 0;
                } else {
                    state.diff_scroll = state.diff_scroll.saturating_sub(1);
                }
                state.dirty = true;
            }
            KeyCode::Down => {
                if state.diff_files.len() > 1 {
                    if state.diff_selected_file + 1 < state.diff_files.len() {
                        state.diff_selected_file += 1;
                        state.diff_scroll = 0;
                    }
                } else {
                    state.diff_scroll = state.diff_scroll.saturating_add(1);
                }
                state.dirty = true;
            }
            KeyCode::Char('k') => {
                state.diff_scroll = state.diff_scroll.saturating_sub(2);
                state.dirty = true;
            }
            KeyCode::Char('j') => {
                state.diff_scroll = state.diff_scroll.saturating_add(2);
                state.dirty = true;
            }
            KeyCode::PageUp => {
                state.diff_scroll = state.diff_scroll.saturating_sub(10);
                state.dirty = true;
            }
            KeyCode::PageDown => {
                state.diff_scroll = state.diff_scroll.saturating_add(10);
                state.dirty = true;
            }
            KeyCode::Char('r') => {
                if let Some((rel, _)) = state.diff_files.get(state.diff_selected_file).cloned() {
                    let wd = state.session.workdir().to_path_buf();
                    let out = std::process::Command::new("git")
                        .args(["checkout", "--", &rel])
                        .current_dir(&wd)
                        .output();
                    match out {
                        Ok(o) if o.status.success() => {
                            open_diff_modal(state, ctx);
                            state.push_toast(format!("Reverted {rel}"), false);
                        }
                        Ok(o) => {
                            let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
                            state.push_toast(format!("Revert failed: {err}"), true);
                        }
                        Err(e) => state.push_toast(format!("Revert failed: {e}"), true),
                    }
                }
            }
            KeyCode::Char('m') => {
                if state.diff_conflicts.is_empty() {
                    state.push_toast("No merge conflicts detected", false);
                } else {
                    let list = state.diff_conflicts.join(", ");
                    state.modal = ActiveModal::None;
                    let prompt = format!(
                        "Resolve the Git merge conflicts in: {list}. Preserve both sides' intent cleanly."
                    );
                    if state.is_busy {
                        state.prompt_queue.push_back(prompt);
                        state.push_toast("Queued merge-conflict resolution prompt", false);
                    } else {
                        ctx.start_prompt(state, prompt);
                    }
                }
            }
            _ => {}
        },
        ActiveModal::Tree => {
            if let Some(mut buf) = state.tree_renaming.take() {
                match key.code {
                    KeyCode::Esc => state.dirty = true,
                    KeyCode::Enter => {
                        let target_id = state
                            .filtered_session_tree()
                            .get(state.tree_selected)
                            .map(|e| e.id.clone());
                        if let Some(id) = target_id {
                            let new_name = buf.trim().to_string();
                            if !new_name.is_empty() {
                                if let Some(ref mgr) = ctx.session_manager {
                                    if let Ok(updated) = mgr.rename_by_id(&id, &new_name) {
                                        if updated.id == state.session.id {
                                            state.session.name = new_name.clone();
                                        }
                                        state.push_toast(format!("Renamed to '{new_name}'"), false);
                                    }
                                }
                            }
                        }
                        open_tree_modal(state, ctx);
                    }
                    KeyCode::Backspace => {
                        buf.pop();
                        state.tree_renaming = Some(buf);
                        state.dirty = true;
                    }
                    KeyCode::Char(c) => {
                        buf.push(c);
                        state.tree_renaming = Some(buf);
                        state.dirty = true;
                    }
                    _ => state.tree_renaming = Some(buf),
                }
                return;
            }
            if state.tree_filtering {
                match key.code {
                    KeyCode::Esc => {
                        state.tree_filter.clear();
                        state.tree_filtering = false;
                        state.tree_selected = 0;
                        state.dirty = true;
                    }
                    KeyCode::Enter => {
                        state.tree_filtering = false;
                        let max_idx = state.filtered_session_tree().len().saturating_sub(1);
                        state.tree_selected = state.tree_selected.min(max_idx);
                        state.dirty = true;
                    }
                    KeyCode::Backspace => {
                        state.tree_filter.pop();
                        state.tree_selected = 0;
                        state.dirty = true;
                    }
                    KeyCode::Char(c) => {
                        state.tree_filter.push(c);
                        state.tree_selected = 0;
                        state.dirty = true;
                    }
                    _ => {}
                }
                return;
            }
            if state.tree_confirm_delete {
                if key.code == KeyCode::Char('d') {
                    state.tree_confirm_delete = false;
                    let selected_entry = state
                        .filtered_session_tree()
                        .get(state.tree_selected)
                        .cloned()
                        .cloned();
                    if let (Some(entry), Some(mgr)) = (selected_entry, &ctx.session_manager) {
                        match mgr.delete_by_id(&entry.id) {
                            Ok(_) => {
                                if entry.id == state.session.id.to_string() {
                                    create_new_session(state, ctx, "").await;
                                    state.modal = ActiveModal::Tree;
                                }
                                state.push_toast(format!("Deleted '{}'", entry.name), false);
                                open_tree_modal(state, ctx);
                            }
                            Err(e) => state.push_toast(e.to_string(), true),
                        }
                    }
                } else {
                    state.tree_confirm_delete = false;
                    state.dirty = true;
                }
                return;
            }
            let filtered_len = state.filtered_session_tree().len();
            match key.code {
                KeyCode::Esc | KeyCode::Char('q') => {
                    state.modal = ActiveModal::None;
                    state.tree_confirm_delete = false;
                    state.dirty = true;
                }
                KeyCode::Char('/') => {
                    state.tree_filtering = true;
                    state.dirty = true;
                }
                KeyCode::Up => {
                    state.tree_selected = state.tree_selected.saturating_sub(1);
                    state.dirty = true;
                }
                KeyCode::Down => {
                    if state.tree_selected + 1 < filtered_len {
                        state.tree_selected += 1;
                    }
                    state.dirty = true;
                }
                KeyCode::PageUp => {
                    state.tree_selected = state.tree_selected.saturating_sub(8);
                    state.dirty = true;
                }
                KeyCode::PageDown => {
                    if filtered_len > 0 {
                        state.tree_selected = (state.tree_selected + 8).min(filtered_len - 1);
                    }
                    state.dirty = true;
                }
                KeyCode::Home => {
                    state.tree_selected = 0;
                    state.dirty = true;
                }
                KeyCode::End => {
                    if filtered_len > 0 {
                        state.tree_selected = filtered_len - 1;
                    }
                    state.dirty = true;
                }
                KeyCode::Char('n') => {
                    create_new_session(state, ctx, "").await;
                    state.modal = ActiveModal::None;
                    state.dirty = true;
                }
                KeyCode::Enter => {
                    let selected_entry = state
                        .filtered_session_tree()
                        .get(state.tree_selected)
                        .cloned()
                        .cloned();
                    if let (Some(entry), Some(mgr)) = (selected_entry, &ctx.session_manager) {
                        match mgr.load_by_id_or_path(&entry.id) {
                            Ok(loaded) => {
                                state.save_current_draft();
                                let name = loaded.name.clone();
                                {
                                    let mut guard = ctx.agent.lock().await;
                                    guard.save_now();
                                    guard.set_session(loaded.clone());
                                }
                                state.session = loaded;
                                state.restore_draft_for(&state.session.id.to_string());
                                state.streaming_text.clear();
                                state.streaming_thinking.clear();
                                state.scroll_from_bottom = 0;
                                state.unseen_while_scrolled = 0;
                                state.recompute_search_matches();
                                state.refresh_metrics();
                                state.modal = ActiveModal::None;
                                state.push_toast(format!("Loaded session '{name}'"), false);
                            }
                            Err(e) => state.push_toast(e.to_string(), true),
                        }
                    }
                }
                KeyCode::Char('f') => {
                    let selected_entry = state
                        .filtered_session_tree()
                        .get(state.tree_selected)
                        .cloned()
                        .cloned();
                    if let (Some(entry), Some(mgr)) = (selected_entry, &ctx.session_manager) {
                        let workdir = state.session.workdir().to_path_buf();
                        let fork_name = format!("{}-fork", entry.name);
                        match mgr.fork_to_workdir(&entry.id, &fork_name, &workdir) {
                            Ok(forked) => {
                                state.save_current_draft();
                                let mut guard = ctx.agent.lock().await;
                                guard.save_now();
                                guard.set_session(forked.clone());
                                state.session = forked;
                                state.restore_draft_for(&state.session.id.to_string());
                                state.scroll_from_bottom = 0;
                                state.recompute_search_matches();
                                state.refresh_metrics();
                                state.modal = ActiveModal::None;
                                state.push_toast(format!("Forked '{fork_name}'"), false);
                            }
                            Err(e) => state.push_toast(e.to_string(), true),
                        }
                    }
                }
                KeyCode::Char('r') => {
                    if let Some(entry) = state.filtered_session_tree().get(state.tree_selected) {
                        state.tree_renaming = Some(entry.name.clone());
                        state.dirty = true;
                    }
                }
                KeyCode::Char('d') => {
                    if state.filtered_session_tree().get(state.tree_selected).is_some() {
                        state.tree_confirm_delete = true;
                        state.dirty = true;
                    }
                }
                _ => {}
            }
        }
        ActiveModal::CommandPalette => match key.code {
            KeyCode::Esc => {
                state.modal = ActiveModal::None;
                state.dirty = true;
            }
            KeyCode::Up => {
                state.modal_selected = state.modal_selected.saturating_sub(1);
                state.dirty = true;
            }
            KeyCode::Down => {
                let len = state.filtered_palette().len();
                if state.modal_selected + 1 < len {
                    state.modal_selected += 1;
                }
                state.dirty = true;
            }
            KeyCode::PageUp => {
                state.modal_selected = state.modal_selected.saturating_sub(8);
                state.dirty = true;
            }
            KeyCode::PageDown => {
                let len = state.filtered_palette().len();
                if len > 0 {
                    state.modal_selected = (state.modal_selected + 8).min(len - 1);
                }
                state.dirty = true;
            }
            KeyCode::Home => {
                state.modal_selected = 0;
                state.dirty = true;
            }
            KeyCode::End => {
                let len = state.filtered_palette().len();
                if len > 0 {
                    state.modal_selected = len - 1;
                }
                state.dirty = true;
            }
            KeyCode::Backspace => {
                state.modal_query.pop();
                state.modal_selected = 0;
                state.dirty = true;
            }
            KeyCode::Enter => {
                let filtered = state.filtered_palette();
                if let Some((cmd, _)) = filtered.get(state.modal_selected).cloned() {
                    state.modal = ActiveModal::None;
                    handle_slash_command(state, &cmd, ctx).await;
                }
            }
            KeyCode::Char(c) => {
                state.modal_query.push(c);
                state.modal_selected = 0;
                state.dirty = true;
            }
            _ => {}
        },
        ActiveModal::ReverseSearch => match key.code {
            KeyCode::Esc => {
                state.modal = ActiveModal::None;
                state.dirty = true;
            }
            KeyCode::Up => {
                state.modal_selected = state.modal_selected.saturating_sub(1);
                state.dirty = true;
            }
            KeyCode::Down => {
                let len = state.filtered_reverse_history().len();
                if state.modal_selected + 1 < len {
                    state.modal_selected += 1;
                }
                state.dirty = true;
            }
            KeyCode::PageUp => {
                state.modal_selected = state.modal_selected.saturating_sub(8);
                state.dirty = true;
            }
            KeyCode::PageDown => {
                let len = state.filtered_reverse_history().len();
                if len > 0 {
                    state.modal_selected = (state.modal_selected + 8).min(len - 1);
                }
                state.dirty = true;
            }
            KeyCode::Home => {
                state.modal_selected = 0;
                state.dirty = true;
            }
            KeyCode::End => {
                let len = state.filtered_reverse_history().len();
                if len > 0 {
                    state.modal_selected = len - 1;
                }
                state.dirty = true;
            }
            KeyCode::Backspace => {
                state.modal_query.pop();
                state.modal_selected = 0;
                state.dirty = true;
            }
            KeyCode::Enter => {
                let hits = state.filtered_reverse_history();
                if let Some(chosen) = hits.get(state.modal_selected) {
                    state.input.set(chosen.clone());
                }
                state.modal = ActiveModal::None;
                state.dirty = true;
            }
            KeyCode::Char(c) => {
                state.modal_query.push(c);
                state.modal_selected = 0;
                state.dirty = true;
            }
            _ => {}
        },
        ActiveModal::ProviderPicker => {
            let list = state.filtered_providers();
            let has_ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
            match key.code {
                KeyCode::Esc => {
                    state.modal = ActiveModal::None;
                    state.dirty = true;
                }
                KeyCode::Up => {
                    state.modal_selected = state.modal_selected.saturating_sub(1);
                    state.dirty = true;
                }
                KeyCode::Down => {
                    if state.modal_selected + 1 < list.len() {
                        state.modal_selected += 1;
                    }
                    state.dirty = true;
                }
                KeyCode::PageUp => {
                    state.modal_selected = state.modal_selected.saturating_sub(8);
                    state.dirty = true;
                }
                KeyCode::PageDown => {
                    if !list.is_empty() {
                        state.modal_selected = (state.modal_selected + 8).min(list.len() - 1);
                    }
                    state.dirty = true;
                }
                KeyCode::Home => {
                    state.modal_selected = 0;
                    state.dirty = true;
                }
                KeyCode::End => {
                    if !list.is_empty() {
                        state.modal_selected = list.len() - 1;
                    }
                    state.dirty = true;
                }
                KeyCode::Char('n') if has_ctrl => {
                    state.add_provider_form.clear();
                    state.modal = ActiveModal::AddProvider;
                    state.dirty = true;
                }
                KeyCode::Char('e') | KeyCode::Char('k') if has_ctrl => {
                    if let Some((pid, _, _)) = list.get(state.modal_selected) {
                        state.login_provider = pid.clone();
                        state.login_buffer.clear();
                        state.login_from_provider_picker = true;
                        state.provider_key_env_hint = ctx
                            .cfg
                            .all_providers()
                            .into_iter()
                            .find(|p| p.id == *pid)
                            .map(|p| p.api_key_env)
                            .unwrap_or_default();
                        state.modal = ActiveModal::Login;
                        state.dirty = true;
                    }
                }
                KeyCode::Char('d') if has_ctrl => {
                    if let Some((pid, _, _)) = list.get(state.modal_selected) {
                        if let Some(pos) = ctx.cfg.custom_providers.iter().position(|p| p.id == *pid)
                        {
                            let removed_id = ctx.cfg.custom_providers.remove(pos).id;
                            ctx.cfg.purge_api_key(&removed_id);
                            ctx.cfg.remove_discovered_models(&removed_id);
                            state.discovered_models.remove(&removed_id);
                            ctx.save_config();
                            let reg = Arc::new(ProviderRegistry::from_config(&ctx.cfg));
                            ctx.agent.lock().await.set_provider_registry(reg);
                            ctx.refresh_catalogs(state);
                            let max_idx = state.filtered_providers().len().saturating_sub(1);
                            state.modal_selected = state.modal_selected.min(max_idx);
                            state.push_toast(
                                format!("Removed custom provider '{removed_id}'"),
                                false,
                            );
                        } else {
                            state.push_toast("Only custom providers can be deleted", true);
                        }
                        state.dirty = true;
                    }
                }
                KeyCode::Backspace => {
                    state.modal_query.pop();
                    state.modal_selected = 0;
                    state.dirty = true;
                }
                KeyCode::Enter => {
                    if let Some((pid, _, default_model)) = list.get(state.modal_selected) {
                        if !provider_has_api_key(pid, &ctx.cfg) {
                            state.login_provider = pid.clone();
                            state.login_buffer.clear();
                            state.login_from_provider_picker = true;
                            state.provider_key_env_hint = ctx
                                .cfg
                                .all_providers()
                                .into_iter()
                                .find(|p| p.id == *pid)
                                .map(|p| p.api_key_env)
                                .unwrap_or_default();
                            state.modal = ActiveModal::Login;
                            state.push_toast(
                                format!("Enter API key for '{pid}' to unlock its models"),
                                false,
                            );
                            state.dirty = true;
                        } else {
                            apply_provider_model(state, ctx, pid.clone(), default_model.clone())
                                .await;
                            state.model_picker_provider = Some(pid.clone());
                            state.modal_query.clear();
                            state.modal_selected = 0;
                            state.modal = ActiveModal::ModelPicker;
                            ctx.spawn_fetch_provider_models(state, pid);
                            state.dirty = true;
                        }
                    } else {
                        state.modal = ActiveModal::None;
                    }
                }
                KeyCode::Char(c)
                    if !key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                {
                    state.modal_query.push(c);
                    state.modal_selected = 0;
                    state.dirty = true;
                }
                _ => {}
            }
        }
        ActiveModal::ModelPicker => {
            let list = state.filtered_models();
            let has_ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
            match key.code {
                KeyCode::Esc => {
                    state.model_picker_provider = None;
                    state.modal = ActiveModal::None;
                    state.dirty = true;
                }
                KeyCode::Tab => {
                    if state.model_picker_provider.is_some() {
                        state.model_picker_provider = None;
                    } else {
                        state.model_picker_provider = Some(state.provider.clone());
                    }
                    state.modal_selected = 0;
                    state.dirty = true;
                }
                KeyCode::Char('r') if has_ctrl => {
                    let target = state
                        .model_picker_provider
                        .clone()
                        .unwrap_or_else(|| state.provider.clone());
                    ctx.spawn_fetch_provider_models(state, &target);
                    state.push_toast(format!("Refreshing models for '{target}'…"), false);
                }
                KeyCode::Up => {
                    state.modal_selected = state.modal_selected.saturating_sub(1);
                    state.dirty = true;
                }
                KeyCode::Down => {
                    if state.modal_selected + 1 < list.len() {
                        state.modal_selected += 1;
                    }
                    state.dirty = true;
                }
                KeyCode::PageUp => {
                    state.modal_selected = state.modal_selected.saturating_sub(8);
                    state.dirty = true;
                }
                KeyCode::PageDown => {
                    if !list.is_empty() {
                        state.modal_selected = (state.modal_selected + 8).min(list.len() - 1);
                    }
                    state.dirty = true;
                }
                KeyCode::Home => {
                    state.modal_selected = 0;
                    state.dirty = true;
                }
                KeyCode::End => {
                    if !list.is_empty() {
                        state.modal_selected = list.len() - 1;
                    }
                    state.dirty = true;
                }
                KeyCode::Backspace => {
                    state.modal_query.pop();
                    state.modal_selected = 0;
                    state.dirty = true;
                }
                KeyCode::Enter => {
                    if let Some((pid, _, m)) = list.get(state.modal_selected) {
                        apply_provider_model(state, ctx, pid.clone(), m.clone()).await;
                    } else if !state.modal_query.trim().is_empty() {
                        let target_pid = state
                            .model_picker_provider
                            .clone()
                            .unwrap_or_else(|| state.provider.clone());
                        apply_provider_model(
                            state,
                            ctx,
                            target_pid,
                            state.modal_query.trim().to_string(),
                        )
                        .await;
                    }
                    state.model_picker_provider = None;
                    state.modal = ActiveModal::None;
                }
                KeyCode::Char(c)
                    if !key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                {
                    state.modal_query.push(c);
                    state.modal_selected = 0;
                    state.dirty = true;
                }
                _ => {}
            }
        }
        ActiveModal::ThemePicker => {
            let preview_selected = |s: &mut AppState| {
                let list = s.filtered_theme_entries();
                if !list.is_empty() {
                    let idx = s.modal_selected.min(list.len() - 1);
                    s.modal_selected = idx;
                    let entry = list[idx].clone();
                    s.preview_theme_entry(&entry);
                } else {
                    s.dirty = true;
                }
            };
            match key.code {
                KeyCode::Esc => {
                    state.restore_theme_before_preview();
                    state.modal = ActiveModal::None;
                }
                KeyCode::Up => {
                    state.modal_selected = state.modal_selected.saturating_sub(1);
                    preview_selected(state);
                }
                KeyCode::Down => {
                    let len = state.filtered_theme_entries().len();
                    if state.modal_selected + 1 < len {
                        state.modal_selected += 1;
                    }
                    preview_selected(state);
                }
                KeyCode::PageUp => {
                    state.modal_selected = state.modal_selected.saturating_sub(8);
                    preview_selected(state);
                }
                KeyCode::PageDown => {
                    let len = state.filtered_theme_entries().len();
                    if len > 0 {
                        state.modal_selected = (state.modal_selected + 8).min(len - 1);
                    }
                    preview_selected(state);
                }
                KeyCode::Home => {
                    state.modal_selected = 0;
                    preview_selected(state);
                }
                KeyCode::End => {
                    let len = state.filtered_theme_entries().len();
                    if len > 0 {
                        state.modal_selected = len - 1;
                    }
                    preview_selected(state);
                }
                KeyCode::Backspace => {
                    state.modal_query.pop();
                    state.modal_selected = 0;
                    preview_selected(state);
                }
                KeyCode::Enter => {
                    let list = state.filtered_theme_entries();
                    let label = if let Some(entry) = list.get(state.modal_selected).cloned() {
                        state.preview_theme_entry(&entry);
                        entry.name().to_string()
                    } else {
                        state
                            .custom_theme_name
                            .clone()
                            .unwrap_or_else(|| state.theme.as_str().to_string())
                    };
                    state.theme_before_preview = None;
                    state.custom_theme_before_preview = None;
                    state.modal = ActiveModal::None;
                    ctx.persist_ui_prefs(state);
                    state.push_toast(format!("Theme: {label}"), false);
                }
                KeyCode::Char(c) => {
                    state.modal_query.push(c);
                    state.modal_selected = 0;
                    preview_selected(state);
                }
                _ => {}
            }
        }
        ActiveModal::Login => match key.code {
            KeyCode::Esc => {
                state.login_buffer.clear();
                state.modal = if state.login_from_provider_picker {
                    ActiveModal::ProviderPicker
                } else {
                    ActiveModal::None
                };
                state.login_from_provider_picker = false;
                state.dirty = true;
            }
            KeyCode::Backspace => {
                state.login_buffer.pop();
                state.dirty = true;
            }
            KeyCode::Enter => {
                let key_val = state
                    .login_buffer
                    .trim()
                    .trim_matches(|c: char| matches!(c, '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{feff}'))
                    .trim_matches('"')
                    .trim_matches('\'')
                    .trim()
                    .to_string();
                let pid = state.login_provider.clone();
                let from_picker = state.login_from_provider_picker;
                state.login_buffer.clear();
                state.login_from_provider_picker = false;
                if !key_val.is_empty() {
                    let matched_preset = ctx
                        .cfg
                        .all_providers()
                        .into_iter()
                        .find(|p| p.id.eq_ignore_ascii_case(&pid));
                    let canonical_pid = matched_preset
                        .as_ref()
                        .map(|p| p.id.clone())
                        .unwrap_or_else(|| pid.clone());
                    let env_shadows = matched_preset
                        .as_ref()
                        .filter(|p| !p.api_key_env.is_empty())
                        .is_some_and(|p| {
                            std::env::var(&p.api_key_env).is_ok_and(|v| !v.trim().is_empty())
                        });
                    let backend = ctx.cfg.store_api_key(&canonical_pid, &key_val);
                    ctx.save_config();
                    ctx.refresh_catalogs(state);
                    let default_model = matched_preset
                        .map(|p| p.default_model)
                        .unwrap_or_else(|| {
                            if state.provider == canonical_pid {
                                state.model.clone()
                            } else {
                                "default".to_string()
                            }
                        });
                    apply_provider_model(state, ctx, canonical_pid.clone(), default_model).await;
                    state.model_picker_provider = Some(canonical_pid.clone());
                    state.modal_query.clear();
                    state.modal_selected = 0;
                    state.modal = ActiveModal::ModelPicker;
                    ctx.spawn_fetch_provider_models_with_key(
                        state,
                        &canonical_pid,
                        Some(key_val),
                    );
                    let note = if env_shadows {
                        format!("Saved key for '{canonical_pid}' ({backend}; env var overrides later) · loading models…")
                    } else {
                        format!("Saved API key for '{canonical_pid}' ({backend}) · loading models…")
                    };
                    state.push_toast(note, false);
                } else {
                    state.modal = if from_picker {
                        ActiveModal::ProviderPicker
                    } else {
                        ActiveModal::None
                    };
                }
                state.dirty = true;
            }
            KeyCode::Char(c)
                if !key
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
            {
                state.login_buffer.push(c);
                state.dirty = true;
            }
            _ => {}
        },
        ActiveModal::AddProvider => {
            let field_count = crate::state::AddProviderFormState::FIELD_COUNT;
            match key.code {
                KeyCode::Esc => {
                    state.add_provider_form.error = None;
                    state.modal = ActiveModal::ProviderPicker;
                    state.dirty = true;
                }
                KeyCode::Tab | KeyCode::Down => {
                    state.add_provider_form.active_field =
                        (state.add_provider_form.active_field + 1) % field_count;
                    state.dirty = true;
                }
                KeyCode::BackTab | KeyCode::Up => {
                    state.add_provider_form.active_field =
                        (state.add_provider_form.active_field + field_count - 1) % field_count;
                    state.dirty = true;
                }
                KeyCode::Left if state.add_provider_form.active_field == 2 => {
                    state.add_provider_form.protocol_idx =
                        (state.add_provider_form.protocol_idx + 3) % 4;
                    state.dirty = true;
                }
                KeyCode::Right | KeyCode::Char(' ')
                    if state.add_provider_form.active_field == 2 =>
                {
                    state.add_provider_form.protocol_idx =
                        (state.add_provider_form.protocol_idx + 1) % 4;
                    state.dirty = true;
                }
                KeyCode::Backspace => {
                    let f = &mut state.add_provider_form;
                    f.error = None;
                    match f.active_field {
                        0 => {
                            f.id.pop();
                        }
                        1 => {
                            f.display_name.pop();
                        }
                        3 => {
                            f.base_url.pop();
                        }
                        4 => {
                            f.default_model.pop();
                        }
                        5 => {
                            f.api_key.pop();
                        }
                        _ => {}
                    }
                    state.dirty = true;
                }
                KeyCode::Enter => {
                    let id = state.add_provider_form.id.trim().to_ascii_lowercase();
                    let protocol = state.add_provider_form.protocol();
                    let raw_url = state
                        .add_provider_form
                        .base_url
                        .trim()
                        .trim_end_matches('/')
                        .to_string();
                    let default_model = state.add_provider_form.default_model.trim().to_string();
                    let display_name = if state.add_provider_form.display_name.trim().is_empty() {
                        id.clone()
                    } else {
                        state.add_provider_form.display_name.trim().to_string()
                    };
                    let api_key = state
                        .add_provider_form
                        .api_key
                        .trim()
                        .trim_matches(|c: char| matches!(c, '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{feff}'))
                        .trim_matches('"')
                        .trim_matches('\'')
                        .trim()
                        .to_string();

                    let base_url = if protocol == ProviderProtocol::LocalEcho && raw_url.is_empty() {
                        "local://echo".to_string()
                    } else {
                        raw_url
                    };

                    if id.is_empty() || id.contains(' ') {
                        state.add_provider_form.error =
                            Some("ID is required (use lowercase letters, numbers, - or _)".into());
                        state.dirty = true;
                    } else if protocol != ProviderProtocol::LocalEcho
                        && !(base_url.starts_with("http://") || base_url.starts_with("https://"))
                    {
                        state.add_provider_form.error =
                            Some("Base URL must start with http:// or https://".into());
                        state.dirty = true;
                    } else {
                        let effective_model = if default_model.is_empty() {
                            "default".to_string()
                        } else {
                            default_model
                        };
                        let new_preset = ProviderPreset {
                            id: id.clone(),
                            display_name,
                            protocol,
                            base_url,
                            default_model: effective_model.clone(),
                            api_key_env: String::new(),
                            compat: ModelCompatFlags::default(),
                        };
                        if let Some(pos) = ctx.cfg.custom_providers.iter().position(|p| p.id == id)
                        {
                            ctx.cfg.custom_providers[pos] = new_preset;
                        } else {
                            ctx.cfg.custom_providers.push(new_preset);
                        }
                        if !api_key.is_empty() {
                            ctx.cfg.store_api_key(&id, &api_key);
                        }
                        ctx.save_config();
                        ctx.refresh_catalogs(state);
                        state.add_provider_form.clear();
                        apply_provider_model(state, ctx, id.clone(), effective_model).await;
                        state.model_picker_provider = Some(id.clone());
                        state.modal_query.clear();
                        state.modal_selected = 0;
                        state.modal = ActiveModal::ModelPicker;
                        ctx.spawn_fetch_provider_models_with_key(
                            state,
                            &id,
                            if api_key.is_empty() {
                                None
                            } else {
                                Some(api_key)
                            },
                        );
                        state.push_toast(
                            format!("Added custom provider '{id}' · loading models…"),
                            false,
                        );
                        state.dirty = true;
                    }
                }
                KeyCode::Char(c)
                    if !key
                        .modifiers
                        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) =>
                {
                    let f = &mut state.add_provider_form;
                    f.error = None;
                    match f.active_field {
                        0 => {
                            let lc = c.to_ascii_lowercase();
                            if lc.is_ascii_alphanumeric() || lc == '-' || lc == '_' {
                                f.id.push(lc);
                            }
                        }
                        1 => f.display_name.push(c),
                        3 => f.base_url.push(c),
                        4 => f.default_model.push(c),
                        5 => f.api_key.push(c),
                        _ => {}
                    }
                    state.dirty = true;
                }
                _ => {}
            }
        }
        ActiveModal::ExtensionPanel => match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {
                state.modal = ActiveModal::None;
                state.dirty = true;
            }
            KeyCode::Up | KeyCode::Char('k') => {
                state.ext_panel_scroll = state.ext_panel_scroll.saturating_sub(1);
                state.dirty = true;
            }
            KeyCode::Down | KeyCode::Char('j') => {
                state.ext_panel_scroll = state.ext_panel_scroll.saturating_add(1);
                state.dirty = true;
            }
            KeyCode::PageUp => {
                state.ext_panel_scroll = state.ext_panel_scroll.saturating_sub(10);
                state.dirty = true;
            }
            KeyCode::PageDown => {
                state.ext_panel_scroll = state.ext_panel_scroll.saturating_add(10);
                state.dirty = true;
            }
            _ => {}
        },
        ActiveModal::ToolsExt => match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {
                state.modal = ActiveModal::None;
                state.dirty = true;
            }
            KeyCode::Tab => {
                state.tools_ext_tab = (state.tools_ext_tab + 1) % 3;
                state.modal_selected = 0;
                state.dirty = true;
            }
            KeyCode::Up => {
                state.modal_selected = state.modal_selected.saturating_sub(1);
                state.dirty = true;
            }
            KeyCode::Down => {
                let len = match state.tools_ext_tab {
                    0 => state.tool_rows.len(),
                    1 => state.extension_rows.len(),
                    _ => state.mcp_rows.len(),
                };
                if state.modal_selected + 1 < len {
                    state.modal_selected += 1;
                }
                state.dirty = true;
            }
            KeyCode::PageUp => {
                state.modal_selected = state.modal_selected.saturating_sub(8);
                state.dirty = true;
            }
            KeyCode::PageDown => {
                let len = match state.tools_ext_tab {
                    0 => state.tool_rows.len(),
                    1 => state.extension_rows.len(),
                    _ => state.mcp_rows.len(),
                };
                if len > 0 {
                    state.modal_selected = (state.modal_selected + 8).min(len - 1);
                }
                state.dirty = true;
            }
            KeyCode::Home => {
                state.modal_selected = 0;
                state.dirty = true;
            }
            KeyCode::End => {
                let len = match state.tools_ext_tab {
                    0 => state.tool_rows.len(),
                    1 => state.extension_rows.len(),
                    _ => state.mcp_rows.len(),
                };
                if len > 0 {
                    state.modal_selected = len - 1;
                }
                state.dirty = true;
            }
            KeyCode::Enter => {
                if state.tools_ext_tab == 0 {
                    if let Some((name, _, active)) = state.tool_rows.get(state.modal_selected).cloned() {
                        let mut active_names: Vec<String> = state
                            .tool_rows
                            .iter()
                            .filter(|(_, _, on)| *on)
                            .map(|(n, _, _)| n.clone())
                            .collect();
                        if active {
                            active_names.retain(|n| n != &name);
                        } else {
                            active_names.push(name.clone());
                        }
                        {
                            let guard = ctx.agent.lock().await;
                            guard.tools().set_active_tools(Some(active_names), true);
                        }
                        ctx.refresh_tool_rows(state).await;
                        state.push_toast(format!("Toggled tool '{name}'"), false);
                    }
                } else if state.tools_ext_tab == 1 {
                    if let Some(ext) = state.extension_rows.get(state.modal_selected).cloned() {
                        let next = match ext.state.as_str() {
                            "pending" => "acknowledged",
                            "acknowledged" => "trusted",
                            _ => "trusted",
                        };
                        match set_extension_trust_state(&ext.name, next) {
                            Ok(()) => {
                                state.extension_rows = load_extension_rows();
                                reload_extension_ui_state(state).await;
                                state.push_toast(format!("Extension '{}' -> {next}", ext.name), false);
                            }
                            Err(e) => state.push_toast(e, true),
                        }
                    }
                }
            }
            KeyCode::Char('k') if state.tools_ext_tab == 1 => {
                if let Some(ext) = state.extension_rows.get(state.modal_selected).cloned() {
                    if let Ok(()) = set_extension_trust_state(&ext.name, "killed") {
                        state.extension_rows = load_extension_rows();
                        reload_extension_ui_state(state).await;
                        state.push_toast(format!("Killed extension '{}'", ext.name), false);
                    }
                }
            }
            _ => {}
        },
        ActiveModal::Templates => match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {
                state.modal = ActiveModal::None;
                state.dirty = true;
            }
            KeyCode::Up => {
                state.modal_selected = state.modal_selected.saturating_sub(1);
                state.dirty = true;
            }
            KeyCode::Down => {
                if state.modal_selected + 1 < state.templates.len() {
                    state.modal_selected += 1;
                }
                state.dirty = true;
            }
            KeyCode::PageUp => {
                state.modal_selected = state.modal_selected.saturating_sub(8);
                state.dirty = true;
            }
            KeyCode::PageDown => {
                if !state.templates.is_empty() {
                    state.modal_selected = (state.modal_selected + 8).min(state.templates.len() - 1);
                }
                state.dirty = true;
            }
            KeyCode::Home => {
                state.modal_selected = 0;
                state.dirty = true;
            }
            KeyCode::End => {
                if !state.templates.is_empty() {
                    state.modal_selected = state.templates.len() - 1;
                }
                state.dirty = true;
            }
            KeyCode::Enter => {
                if let Some(t) = state.templates.get(state.modal_selected) {
                    state.input.set(t.body.clone());
                    state.push_toast(format!("Loaded template '{}'", t.name), false);
                }
                state.modal = ActiveModal::None;
                state.dirty = true;
            }
            _ => {}
        },
        ActiveModal::CopyPicker => match key.code {
            KeyCode::Esc | KeyCode::Char('q') => {
                state.modal = ActiveModal::None;
                state.dirty = true;
            }
            KeyCode::Up => {
                state.modal_selected = state.modal_selected.saturating_sub(1);
                state.dirty = true;
            }
            KeyCode::Down => {
                if state.modal_selected + 1 < state.copy_entries.len() {
                    state.modal_selected += 1;
                }
                state.dirty = true;
            }
            KeyCode::PageUp => {
                state.modal_selected = state.modal_selected.saturating_sub(8);
                state.dirty = true;
            }
            KeyCode::PageDown => {
                if !state.copy_entries.is_empty() {
                    state.modal_selected = (state.modal_selected + 8).min(state.copy_entries.len() - 1);
                }
                state.dirty = true;
            }
            KeyCode::Home => {
                state.modal_selected = 0;
                state.dirty = true;
            }
            KeyCode::End => {
                if !state.copy_entries.is_empty() {
                    state.modal_selected = state.copy_entries.len() - 1;
                }
                state.dirty = true;
            }
            KeyCode::Enter => {
                if let Some(entry) = state.copy_entries.get(state.modal_selected) {
                    if copy_osc52(&entry.content).is_ok() {
                        state.push_toast(format!("Copied {} bytes via OSC 52", entry.content.len()), false);
                    } else {
                        state.push_toast("Failed to emit OSC 52 sequence", true);
                    }
                }
                state.modal = ActiveModal::None;
            }
            _ => {}
        },
        ActiveModal::Agents => {
            if let Some(mut buf) = state.agent_steer_input.take() {
                match key.code {
                    KeyCode::Esc => {
                        state.dirty = true;
                    }
                    KeyCode::Enter => {
                        let instr = buf.trim().to_string();
                        if !instr.is_empty() {
                            if let Some(rec) = state.subagent_records.get(state.modal_selected).cloned() {
                                let tctx = ToolContext {
                                    workdir: state.session.workdir().to_path_buf(),
                                    session_id: Some(state.session.id),
                                    ask_handler: None,
                                    progress_tx: None,
                                };
                                let args = serde_json::json!({
                                    "id": rec.id,
                                    "instruction": instr,
                                })
                                .to_string();
                                let res = {
                                    let guard = ctx.agent.lock().await;
                                    guard.tools().execute("subagent_steer", &args, &tctx).await
                                };
                                match res {
                                    Ok(_) => state.push_toast(format!("Steered '{}'", rec.name), false),
                                    Err(e) => state.push_toast(format!("Steer failed: {e}"), true),
                                }
                            }
                        }
                        state.dirty = true;
                    }
                    KeyCode::Backspace => {
                        buf.pop();
                        state.agent_steer_input = Some(buf);
                        state.dirty = true;
                    }
                    KeyCode::Char(c) => {
                        buf.push(c);
                        state.agent_steer_input = Some(buf);
                        state.dirty = true;
                    }
                    _ => {
                        state.agent_steer_input = Some(buf);
                    }
                }
                return;
            }
            match key.code {
                KeyCode::Esc | KeyCode::Char('q') => {
                    state.modal = ActiveModal::None;
                    state.dirty = true;
                }
                KeyCode::Enter | KeyCode::Char('d') => {
                    state.agent_detail_open = !state.agent_detail_open;
                    state.dirty = true;
                }
                KeyCode::Up => {
                    state.modal_selected = state.modal_selected.saturating_sub(1);
                    state.dirty = true;
                }
                KeyCode::Down => {
                    if state.modal_selected + 1 < state.subagent_records.len() {
                        state.modal_selected += 1;
                    }
                    state.dirty = true;
                }
                KeyCode::PageUp => {
                    state.modal_selected = state.modal_selected.saturating_sub(8);
                    state.dirty = true;
                }
                KeyCode::PageDown => {
                    if !state.subagent_records.is_empty() {
                        state.modal_selected = (state.modal_selected + 8).min(state.subagent_records.len() - 1);
                    }
                    state.dirty = true;
                }
                KeyCode::Home => {
                    state.modal_selected = 0;
                    state.dirty = true;
                }
                KeyCode::End => {
                    if !state.subagent_records.is_empty() {
                        state.modal_selected = state.subagent_records.len() - 1;
                    }
                    state.dirty = true;
                }
                KeyCode::Char('k') => {
                    if let Some(rec) = state.subagent_records.get(state.modal_selected).cloned() {
                        let tctx = ToolContext {
                            workdir: state.session.workdir().to_path_buf(),
                            session_id: Some(state.session.id),
                            ask_handler: None,
                            progress_tx: None,
                        };
                        let args = serde_json::json!({ "id": rec.id }).to_string();
                        let res = {
                            let guard = ctx.agent.lock().await;
                            guard.tools().execute("subagent_stop", &args, &tctx).await
                        };
                        match res {
                            Ok(_) => state.push_toast(format!("Stop requested for '{}'", rec.name), false),
                            Err(e) => state.push_toast(format!("Stop failed: {e}"), true),
                        }
                    }
                }
                KeyCode::Char('s') => {
                    if state.subagent_records.get(state.modal_selected).is_some() {
                        state.agent_steer_input = Some(String::new());
                        state.dirty = true;
                    }
                }
                KeyCode::Char('c') => {
                    ctx.refresh_catalogs(state);
                    state.modal_selected = 0;
                    state.modal = ActiveModal::AgentProfiles;
                    state.dirty = true;
                }
                _ => {}
            }
        }
        ActiveModal::AgentProfiles => {
            let rows = state.agent_profile_rows();
            let has_ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
            match key.code {
                KeyCode::Esc | KeyCode::Char('q') if !has_ctrl => {
                    state.modal = ActiveModal::None;
                    state.dirty = true;
                }
                KeyCode::Up => {
                    state.modal_selected = state.modal_selected.saturating_sub(1);
                    state.dirty = true;
                }
                KeyCode::Down => {
                    if state.modal_selected + 1 < rows.len() {
                        state.modal_selected += 1;
                    }
                    state.dirty = true;
                }
                KeyCode::PageUp => {
                    state.modal_selected = state.modal_selected.saturating_sub(8);
                    state.dirty = true;
                }
                KeyCode::PageDown => {
                    if !rows.is_empty() {
                        state.modal_selected = (state.modal_selected + 8).min(rows.len() - 1);
                    }
                    state.dirty = true;
                }
                KeyCode::Home => {
                    state.modal_selected = 0;
                    state.dirty = true;
                }
                KeyCode::End => {
                    if !rows.is_empty() {
                        state.modal_selected = rows.len() - 1;
                    }
                    state.dirty = true;
                }
                KeyCode::Char('n') => {
                    state.agent_editor = Some(AgentEditorState::new_agent());
                    state.modal = ActiveModal::AgentEditor;
                    state.dirty = true;
                }
                KeyCode::Char('a') => {
                    let parent_idx = match rows.get(state.modal_selected).map(|r| r.0) {
                        Some(AgentProfileRowKind::Agent(ai)) => Some(ai),
                        Some(AgentProfileRowKind::Subagent(ai, _)) => Some(ai),
                        None if !state.agent_profiles.is_empty() => Some(0),
                        None => None,
                    };
                    if let Some(ai) = parent_idx {
                        if let Some(parent) = state.agent_profiles.get(ai) {
                            state.agent_editor =
                                Some(AgentEditorState::new_subagent(parent.id.clone()));
                            state.modal = ActiveModal::AgentEditor;
                            state.dirty = true;
                        }
                    } else {
                        state.push_toast("Create an agent first (Ctrl+N / n)", true);
                    }
                }
                KeyCode::Enter | KeyCode::Char('e') => {
                    if let Some((kind, _, _, _)) = rows.get(state.modal_selected).cloned() {
                        match kind {
                            AgentProfileRowKind::Agent(ai) => {
                                if let Some(a) = state.agent_profiles.get(ai) {
                                    let mut ed = AgentEditorState::new_agent();
                                    ed.editing_original_id = Some(a.id.clone());
                                    ed.id = a.id.clone();
                                    ed.name = a.name.clone();
                                    ed.description = a.description.clone();
                                    ed.provider = a.provider.clone().unwrap_or_default();
                                    ed.model = a.model.clone().unwrap_or_default();
                                    ed.allowed_tools = a.allowed_tools.join(", ");
                                    ed.prompt.set(a.system_prompt.clone());
                                    ed.active_field = ed.prompt_field_idx();
                                    state.agent_editor = Some(ed);
                                    state.modal = ActiveModal::AgentEditor;
                                    state.dirty = true;
                                }
                            }
                            AgentProfileRowKind::Subagent(ai, si) => {
                                if let Some(parent) = state.agent_profiles.get(ai) {
                                    if let Some(sub) = parent.subagents.get(si) {
                                        let mut ed =
                                            AgentEditorState::new_subagent(parent.id.clone());
                                        ed.editing_original_id = Some(sub.id.clone());
                                        ed.id = sub.id.clone();
                                        ed.name = sub.name.clone();
                                        ed.description = sub.description.clone();
                                        ed.allowed_tools = sub.allowed_tools.join(", ");
                                        ed.prompt.set(sub.system_prompt.clone());
                                        ed.active_field = ed.prompt_field_idx();
                                        state.agent_editor = Some(ed);
                                        state.modal = ActiveModal::AgentEditor;
                                        state.dirty = true;
                                    }
                                }
                            }
                        }
                    } else {
                        state.agent_editor = Some(AgentEditorState::new_agent());
                        state.modal = ActiveModal::AgentEditor;
                        state.dirty = true;
                    }
                }
                KeyCode::Char('u') => {
                    let target_ai = match rows.get(state.modal_selected).map(|r| r.0) {
                        Some(AgentProfileRowKind::Agent(ai)) => Some(ai),
                        Some(AgentProfileRowKind::Subagent(ai, _)) => Some(ai),
                        None => None,
                    };
                    if let Some(ai) = target_ai {
                        if let Some(agent) = state.agent_profiles.get(ai).cloned() {
                            let next = if ctx.cfg.active_agent.as_deref() == Some(agent.id.as_str())
                            {
                                None
                            } else {
                                Some(agent.id.clone())
                            };
                            apply_active_agent_runtime(state, ctx, next, true).await;
                        }
                    }
                }
                KeyCode::Char('d') | KeyCode::Delete => {
                    if let Some((kind, _, _, _)) = rows.get(state.modal_selected).cloned() {
                        match kind {
                            AgentProfileRowKind::Agent(ai) => {
                                if ai < ctx.cfg.custom_agents.len() {
                                    let removed = ctx.cfg.custom_agents.remove(ai);
                                    if ctx.cfg.active_agent.as_deref() == Some(removed.id.as_str())
                                    {
                                        ctx.cfg.active_agent = None;
                                        ctx.save_config();
                                        apply_active_agent_runtime(state, ctx, None, false).await;
                                    } else {
                                        ctx.save_config();
                                        ctx.refresh_catalogs(state);
                                    }
                                    let max_idx =
                                        state.agent_profile_rows().len().saturating_sub(1);
                                    state.modal_selected = state.modal_selected.min(max_idx);
                                    state.push_toast(
                                        format!("Deleted agent '{}'", removed.id),
                                        false,
                                    );
                                }
                            }
                            AgentProfileRowKind::Subagent(ai, si) => {
                                if let Some(parent) = ctx.cfg.custom_agents.get_mut(ai) {
                                    if si < parent.subagents.len() {
                                        let removed = parent.subagents.remove(si);
                                        let parent_id = parent.id.clone();
                                        let is_active_parent = ctx.cfg.active_agent.as_deref()
                                            == Some(parent_id.as_str());
                                        ctx.save_config();
                                        ctx.refresh_catalogs(state);
                                        if is_active_parent {
                                            apply_active_agent_runtime(
                                                state,
                                                ctx,
                                                Some(parent_id),
                                                false,
                                            )
                                            .await;
                                        }
                                        let max_idx =
                                            state.agent_profile_rows().len().saturating_sub(1);
                                        state.modal_selected = state.modal_selected.min(max_idx);
                                        state.push_toast(
                                            format!("Deleted subagent '{}'", removed.id),
                                            false,
                                        );
                                    }
                                }
                            }
                        }
                        state.dirty = true;
                    }
                }
                _ => {}
            }
        }
        ActiveModal::AgentEditor => {
            let has_ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
            let has_alt = key.modifiers.contains(KeyModifiers::ALT);
            let Some(mut ed) = state.agent_editor.take() else {
                state.modal = ActiveModal::AgentProfiles;
                state.dirty = true;
                return;
            };
            let field_count = ed.field_count();
            let in_prompt = ed.is_prompt_focused();

            match key.code {
                KeyCode::Esc => {
                    state.agent_editor = None;
                    state.modal = ActiveModal::AgentProfiles;
                    state.dirty = true;
                    return;
                }
                KeyCode::Char('s') if has_ctrl => {
                    match save_agent_editor(&ed, state, ctx).await {
                        Ok(msg) => {
                            state.agent_editor = None;
                            state.modal = ActiveModal::AgentProfiles;
                            state.push_toast(msg, false);
                            state.dirty = true;
                            return;
                        }
                        Err(err) => {
                            ed.error = Some(err);
                            state.agent_editor = Some(ed);
                            state.dirty = true;
                            return;
                        }
                    }
                }
                KeyCode::Char('y') if has_ctrl => {
                    let body = ed.prompt.as_str().to_string();
                    match termux_clipboard_set(&body) {
                        Ok(()) => state.push_toast(
                            format!("Copied prompt ({} chars)", body.chars().count()),
                            false,
                        ),
                        Err(e) => state.push_toast(format!("Copy failed: {e}"), true),
                    }
                }
                KeyCode::Char('v') if has_ctrl => {
                    match termux_clipboard_get() {
                        Ok(clip) => {
                            paste_into_agent_editor(&mut ed, &clip);
                            state.push_toast("Pasted from clipboard", false);
                        }
                        Err(e) => state.push_toast(format!("Paste failed: {e}"), true),
                    }
                }
                KeyCode::Char('x') if has_ctrl && in_prompt => {
                    ed.prompt.clear();
                    ed.prompt_scroll_y = 0;
                    state.push_toast("Cleared prompt box", false);
                }
                KeyCode::Char('z') if has_ctrl && in_prompt => {
                    ed.prompt.undo();
                }
                KeyCode::Tab => {
                    ed.active_field = (ed.active_field + 1) % field_count;
                }
                KeyCode::BackTab => {
                    ed.active_field = (ed.active_field + field_count - 1) % field_count;
                }
                _ if in_prompt => match key.code {
                    KeyCode::Enter => {
                        ed.error = None;
                        ed.prompt.insert_newline();
                    }
                    KeyCode::Backspace => {
                        ed.error = None;
                        ed.prompt.backspace();
                    }
                    KeyCode::Delete => {
                        ed.error = None;
                        ed.prompt.delete_forward();
                    }
                    KeyCode::Left => ed.prompt.move_left(),
                    KeyCode::Right => ed.prompt.move_right(),
                    KeyCode::Home => ed.prompt.move_home(),
                    KeyCode::End => ed.prompt.move_end(),
                    KeyCode::Up => {
                        ed.prompt.move_visual_up("", 64);
                    }
                    KeyCode::Down => {
                        ed.prompt.move_visual_down("", 64);
                    }
                    KeyCode::PageUp => {
                        ed.prompt_scroll_y = ed.prompt_scroll_y.saturating_sub(5);
                    }
                    KeyCode::PageDown => {
                        ed.prompt_scroll_y = ed.prompt_scroll_y.saturating_add(5);
                    }
                    KeyCode::Char(c) if !has_ctrl && !has_alt => {
                        ed.error = None;
                        ed.prompt.insert_char(c);
                    }
                    _ => {}
                },
                KeyCode::Up => {
                    ed.active_field = (ed.active_field + field_count - 1) % field_count;
                }
                KeyCode::Down | KeyCode::Enter => {
                    ed.active_field = (ed.active_field + 1) % field_count;
                }
                KeyCode::Backspace => {
                    ed.error = None;
                    let target = agent_editor_text_field_mut(&mut ed);
                    if let Some(s) = target {
                        s.pop();
                    }
                }
                KeyCode::Char(c) if !has_ctrl && !has_alt => {
                    ed.error = None;
                    if ed.active_field == 0 {
                        let lc = c.to_ascii_lowercase();
                        if lc.is_ascii_alphanumeric() || lc == '-' || lc == '_' {
                            ed.id.push(lc);
                        }
                    } else if let Some(s) = agent_editor_text_field_mut(&mut ed) {
                        s.push(c);
                    }
                }
                _ => {}
            }
            state.agent_editor = Some(ed);
            state.dirty = true;
        }
        ActiveModal::Pins => {
            let pins = state.pinned_entries();
            match key.code {
                KeyCode::Esc | KeyCode::Char('q') => {
                    state.modal = ActiveModal::None;
                    state.dirty = true;
                }
                KeyCode::Up => {
                    state.modal_selected = state.modal_selected.saturating_sub(1);
                    state.dirty = true;
                }
                KeyCode::Down => {
                    if state.modal_selected + 1 < pins.len() {
                        state.modal_selected += 1;
                    }
                    state.dirty = true;
                }
                KeyCode::PageUp => {
                    state.modal_selected = state.modal_selected.saturating_sub(8);
                    state.dirty = true;
                }
                KeyCode::PageDown => {
                    if !pins.is_empty() {
                        state.modal_selected = (state.modal_selected + 8).min(pins.len() - 1);
                    }
                    state.dirty = true;
                }
                KeyCode::Home => {
                    state.modal_selected = 0;
                    state.dirty = true;
                }
                KeyCode::End => {
                    if !pins.is_empty() {
                        state.modal_selected = pins.len() - 1;
                    }
                    state.dirty = true;
                }
                KeyCode::Enter => {
                    if let Some((idx, _)) = pins.get(state.modal_selected) {
                        let total = state.session.messages().len().max(1);
                        let from_end = total.saturating_sub(idx + 1);
                        state.scroll_from_bottom = ((from_end as f64 / total as f64)
                            * state.last_max_scroll.max(10) as f64)
                            .round() as u16;
                    }
                    state.modal = ActiveModal::None;
                    state.dirty = true;
                }
                _ => {}
            }
        }
        ActiveModal::Ask => match key.code {
            KeyCode::Esc => {
                state.ask_state = None;
                state.modal = ActiveModal::None;
                if let Some(reply) = ctx.pending_ask_reply.take() {
                    let _ = reply.send(Err(CoreError::Cancelled));
                }
                state.dirty = true;
            }
            KeyCode::Up => {
                if let Some(ref mut a) = state.ask_state {
                    a.selected = a.selected.saturating_sub(1);
                    state.dirty = true;
                }
            }
            KeyCode::Down => {
                if let Some(ref mut a) = state.ask_state {
                    if a.selected + 1 < a.choices.len() {
                        a.selected += 1;
                    }
                    state.dirty = true;
                }
            }
            KeyCode::Backspace => {
                if let Some(ref mut a) = state.ask_state {
                    a.input.pop();
                    state.dirty = true;
                }
            }
            KeyCode::Enter => {
                if let Some(a) = state.ask_state.take() {
                    let answer = if !a.choices.is_empty() {
                        a.choices
                            .get(a.selected)
                            .cloned()
                            .unwrap_or_else(|| a.input.clone())
                    } else {
                        a.input
                    };
                    if let Some(reply) = ctx.pending_ask_reply.take() {
                        let _ = reply.send(Ok(answer));
                    }
                }
                state.modal = ActiveModal::None;
                state.dirty = true;
            }
            KeyCode::Char(c) => {
                if let Some(ref mut a) = state.ask_state {
                    a.input.push(c);
                    state.dirty = true;
                }
            }
            _ => {}
        },
        ActiveModal::PlanApproval => match key.code {
            KeyCode::Esc => {
                state.pending_plan = None;
                state.modal = ActiveModal::None;
                state.dirty = true;
            }
            KeyCode::Left => {
                state.modal_selected = state.modal_selected.saturating_sub(1);
                state.dirty = true;
            }
            KeyCode::Right => {
                state.modal_selected = (state.modal_selected + 1).min(2);
                state.dirty = true;
            }
            KeyCode::Enter => {
                let choice = state.modal_selected;
                state.pending_plan = None;
                state.modal = ActiveModal::None;
                match choice {
                    0 => state.push_toast("Plan approved — continuing", false),
                    1 => {
                        state.input.set("Please revise the plan: ");
                        state.push_toast("Describe requested plan changes", false);
                    }
                    _ => {
                        cancel_active_turn(state, ctx);
                        state.push_toast("Plan rejected", false);
                    }
                }
                state.dirty = true;
            }
            _ => {}
        },
        ActiveModal::Approval => {
            let Some(ref mut ap) = state.approval_state else {
                state.modal = ActiveModal::None;
                return;
            };
            match key.code {
                KeyCode::Left | KeyCode::Char('h') => {
                    ap.selected = ap.selected.saturating_sub(1);
                    state.dirty = true;
                }
                KeyCode::Right | KeyCode::Tab | KeyCode::Char('l') => {
                    ap.selected = (ap.selected + 1) % 5;
                    state.dirty = true;
                }
                KeyCode::Char('d') | KeyCode::Char('D') => {
                    ap.show_detail = !ap.show_detail;
                    state.dirty = true;
                }
                KeyCode::Char('y') | KeyCode::Char('Y') => {
                    state.approval_state = None;
                    state.modal = ActiveModal::None;
                    if let Some(tx) = ctx.pending_approval_reply.take() {
                        let _ = tx.send(ApprovalDecision::AllowOnce);
                    }
                    state.dirty = true;
                }
                KeyCode::Char('s') | KeyCode::Char('S') => {
                    let tool = ap.tool.clone();
                    state.session_allowed_tools.insert(tool.clone());
                    state.approval_state = None;
                    state.modal = ActiveModal::None;
                    if let Some(tx) = ctx.pending_approval_reply.take() {
                        let _ = tx.send(ApprovalDecision::AllowSession);
                    }
                    state.push_toast(format!("Allowed '{tool}' for session"), false);
                }
                KeyCode::Char('a') | KeyCode::Char('A') => {
                    let label = jin_core::rule_pattern_for_sensitive(&ap.tool, &ap.detail);
                    state.approval_state = None;
                    state.modal = ActiveModal::None;
                    if let Some(tx) = ctx.pending_approval_reply.take() {
                        let _ = tx.send(ApprovalDecision::AlwaysAllowRule);
                    }
                    state.push_toast(format!("Saved rule '{label}' in .jin/rules.toml"), false);
                }
                KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                    state.approval_state = None;
                    state.modal = ActiveModal::None;
                    if let Some(tx) = ctx.pending_approval_reply.take() {
                        let _ = tx.send(ApprovalDecision::Deny);
                    }
                    state.push_toast("Action denied", true);
                }
                KeyCode::Enter => {
                    let sel = ap.selected;
                    if sel == 4 {
                        ap.show_detail = !ap.show_detail;
                        state.dirty = true;
                        return;
                    }
                    let tool = ap.tool.clone();
                    let rule_label = jin_core::rule_pattern_for_sensitive(&ap.tool, &ap.detail);
                    let decision = match sel {
                        0 => ApprovalDecision::AllowOnce,
                        1 => {
                            state.session_allowed_tools.insert(tool.clone());
                            ApprovalDecision::AllowSession
                        }
                        2 => ApprovalDecision::AlwaysAllowRule,
                        _ => ApprovalDecision::Deny,
                    };
                    state.approval_state = None;
                    state.modal = ActiveModal::None;
                    if let Some(tx) = ctx.pending_approval_reply.take() {
                        let _ = tx.send(decision);
                    }
                    match decision {
                        ApprovalDecision::Deny => state.push_toast("Action denied", true),
                        ApprovalDecision::AllowSession => {
                            state.push_toast(format!("Allowed '{tool}' for session"), false);
                        }
                        ApprovalDecision::AlwaysAllowRule => {
                            state.push_toast(format!("Saved rule '{rule_label}' in .jin/rules.toml"), false);
                        }
                        ApprovalDecision::AllowOnce => {}
                    }
                    state.dirty = true;
                }
                _ => {}
            }
        }
        ActiveModal::Confirm => match key.code {
            KeyCode::Char('y') | KeyCode::Char('Y') | KeyCode::Char('s') | KeyCode::Char('S') => {
                let pending = state.confirm_state.take().and_then(|c| c.pending_prompt);
                state.modal = ActiveModal::None;
                if let Some(p) = pending {
                    if state.is_busy {
                        state.prompt_queue.push_back(p);
                        state.push_toast(
                            format!("Queued ({} waiting)", state.prompt_queue.len()),
                            false,
                        );
                    } else {
                        ctx.start_prompt(state, p);
                    }
                } else {
                    state.push_toast("Action allowed", false);
                }
                state.dirty = true;
            }
            KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                state.confirm_state = None;
                state.modal = ActiveModal::None;
                state.push_toast("Action denied", true);
            }
            _ => {}
        },
        ActiveModal::None => {}
    }
}

async fn apply_provider_model(
    state: &mut AppState,
    ctx: &mut RuntimeCtx,
    provider: String,
    model: String,
) {
    state.provider = provider.clone();
    state.model = model.clone();
    ctx.cfg.default_provider = provider.clone();
    ctx.cfg.default_model = model.clone();
    let ctx_info = ctx.cfg.resolve_model_context(&provider, &model);
    let threshold = ctx.cfg.effective_compaction_threshold(ctx_info.context_window);
    let compat = ctx.cfg.model_compat(&provider, &model);
    ctx.save_config();
    let refreshed_registry = Arc::new(ProviderRegistry::from_config(&ctx.cfg));
    {
        let mut guard = ctx.agent.lock().await;
        guard.set_provider_registry(refreshed_registry);
        guard.update_config(|c| {
            c.provider = provider.clone();
            c.model = model.clone();
            c.compat = compat;
            c.compaction_threshold = threshold;
        });
    }
    state.has_api_key = provider_has_api_key(&state.provider, &ctx.cfg);
    if state.has_api_key {
        state.configured_providers.insert(state.provider.clone());
    } else {
        state.configured_providers.remove(&state.provider);
    }
    state.last_usage_input_tokens = None;
    state.last_usage_output_tokens = 0;
    state.refresh_metrics_with_config(&ctx.cfg);
    state.push_toast(
        format!(
            "Switched to {provider} / {model} ({} ctx)",
            format_tokens_compact(ctx_info.context_window)
        ),
        false,
    );
}

fn agent_editor_text_field_mut(ed: &mut AgentEditorState) -> Option<&mut String> {
    if ed.is_subagent {
        match ed.active_field {
            0 => Some(&mut ed.id),
            1 => Some(&mut ed.name),
            2 => Some(&mut ed.description),
            3 => Some(&mut ed.allowed_tools),
            _ => None,
        }
    } else {
        match ed.active_field {
            0 => Some(&mut ed.id),
            1 => Some(&mut ed.name),
            2 => Some(&mut ed.description),
            3 => Some(&mut ed.provider),
            4 => Some(&mut ed.model),
            5 => Some(&mut ed.allowed_tools),
            _ => None,
        }
    }
}

fn paste_into_agent_editor(ed: &mut AgentEditorState, raw: &str) {
    ed.error = None;
    if ed.is_prompt_focused() {
        let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
        ed.prompt.insert_str(&normalized);
        return;
    }
    let clean = raw.replace(['\r', '\n'], " ");
    let trimmed = clean.trim();
    if ed.active_field == 0 {
        for ch in trimmed.chars() {
            let lc = ch.to_ascii_lowercase();
            if lc.is_ascii_alphanumeric() || lc == '-' || lc == '_' {
                ed.id.push(lc);
            }
        }
    } else if let Some(target) = agent_editor_text_field_mut(ed) {
        target.push_str(trimmed);
    }
}

fn parse_tool_list(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

async fn save_agent_editor(
    ed: &AgentEditorState,
    state: &mut AppState,
    ctx: &mut RuntimeCtx,
) -> Result<String, String> {
    let id = ed.id.trim().to_ascii_lowercase();
    if id.is_empty() || id.contains(' ') {
        return Err("ID is required (lowercase letters, numbers, - or _)".into());
    }
    let name = if ed.name.trim().is_empty() {
        id.clone()
    } else {
        ed.name.trim().to_string()
    };
    let description = ed.description.trim().to_string();
    let allowed_tools = parse_tool_list(&ed.allowed_tools);
    let system_prompt = ed.prompt.as_str().trim().to_string();

    if ed.is_subagent {
        let Some(ref parent_id) = ed.parent_agent_id else {
            return Err("Missing parent agent for subagent".into());
        };
        let Some(parent) = ctx
            .cfg
            .custom_agents
            .iter_mut()
            .find(|a| a.id == *parent_id)
        else {
            return Err(format!("Parent agent '{parent_id}' no longer exists"));
        };
        let sub_cfg = SubagentProfileConfig {
            id: id.clone(),
            name,
            description,
            system_prompt,
            allowed_tools,
        };
        if let Some(ref orig_id) = ed.editing_original_id {
            if let Some(pos) = parent.subagents.iter().position(|s| s.id == *orig_id) {
                parent.subagents[pos] = sub_cfg;
            } else {
                parent.subagents.push(sub_cfg);
            }
        } else if let Some(pos) = parent.subagents.iter().position(|s| s.id == id) {
            parent.subagents[pos] = sub_cfg;
        } else {
            parent.subagents.push(sub_cfg);
        }
        let p_id = parent.id.clone();
        let active_parent = ctx.cfg.active_agent.as_deref() == Some(p_id.as_str());
        ctx.save_config();
        ctx.refresh_catalogs(state);
        if active_parent {
            apply_active_agent_runtime(state, ctx, Some(p_id.clone()), false).await;
        }
        return Ok(format!("Saved subagent '{id}' under '{p_id}'"));
    }

    let provider = {
        let p = ed.provider.trim();
        if p.is_empty() { None } else { Some(p.to_string()) }
    };
    let model = {
        let m = ed.model.trim();
        if m.is_empty() { None } else { Some(m.to_string()) }
    };

    let existing_subagents = ed
        .editing_original_id
        .as_deref()
        .and_then(|orig| ctx.cfg.custom_agents.iter().find(|a| a.id == orig))
        .or_else(|| ctx.cfg.custom_agents.iter().find(|a| a.id == id))
        .map(|a| a.subagents.clone())
        .unwrap_or_default();

    let new_agent = AgentProfileConfig {
        id: id.clone(),
        name,
        description,
        system_prompt,
        provider,
        model,
        allowed_tools,
        subagents: existing_subagents,
    };

    let mut was_active = false;
    if let Some(ref orig_id) = ed.editing_original_id {
        if ctx.cfg.active_agent.as_deref() == Some(orig_id.as_str()) {
            ctx.cfg.active_agent = Some(id.clone());
            was_active = true;
        }
        if let Some(pos) = ctx.cfg.custom_agents.iter().position(|a| a.id == *orig_id) {
            ctx.cfg.custom_agents[pos] = new_agent;
        } else {
            ctx.cfg.custom_agents.push(new_agent);
        }
    } else if let Some(pos) = ctx.cfg.custom_agents.iter().position(|a| a.id == id) {
        if ctx.cfg.active_agent.as_deref() == Some(id.as_str()) {
            was_active = true;
        }
        ctx.cfg.custom_agents[pos] = new_agent;
    } else {
        ctx.cfg.custom_agents.push(new_agent);
    }

    ctx.save_config();
    ctx.refresh_catalogs(state);
    if was_active {
        apply_active_agent_runtime(state, ctx, Some(id.clone()), false).await;
    }
    Ok(format!("Saved agent '{id}'"))
}

async fn apply_active_agent_runtime(
    state: &mut AppState,
    ctx: &mut RuntimeCtx,
    agent_id: Option<String>,
    switch_model: bool,
) {
    ctx.cfg.active_agent = agent_id.clone();
    ctx.save_config();

    let base_fallback = mode_system_prompt(&state.active_mode).unwrap_or(&ctx.cfg.system_prompt);
    let base_prompt = ctx.cfg.effective_system_prompt(base_fallback);
    let full_prompt = if ctx.system_prompt_suffix.is_empty() {
        base_prompt
    } else {
        format!("{base_prompt}{}", ctx.system_prompt_suffix)
    };

    let active_prof = ctx.cfg.active_agent_profile().cloned();
    let subagents = active_prof
        .as_ref()
        .map(|a| a.subagents.clone())
        .unwrap_or_default();
    let allow_tools = active_prof.as_ref().and_then(|a| {
        if a.allowed_tools.is_empty() {
            None
        } else {
            Some(a.allowed_tools.clone())
        }
    });

    {
        let mut guard = ctx.agent.lock().await;
        guard.set_system_prompt(full_prompt);
        guard.tools().set_subagent_profiles(subagents);
        guard.tools().set_active_tools(allow_tools, true);
        state.active_tool_count = guard.tools().active_tool_names().len();
    }

    ctx.refresh_catalogs(state);
    if switch_model {
        if let Some(ref prof) = active_prof {
            let next_p = prof
                .provider
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| state.provider.clone());
            let next_m = prof
                .model
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| state.model.clone());
            if next_p != state.provider || next_m != state.model {
                apply_provider_model(state, ctx, next_p, next_m).await;
            }
        }
    }

    match agent_id {
        Some(id) => {
            let sub_count = active_prof.map(|a| a.subagents.len()).unwrap_or(0);
            state.push_toast(
                format!("Active agent: '{id}' ({sub_count} linked subagent(s))"),
                false,
            );
        }
        None => state.push_toast("Returned to default Jin agent", false),
    }
    state.dirty = true;
}

fn open_tree_modal(state: &mut AppState, ctx: &RuntimeCtx) {
    refresh_session_tree_cache(state, ctx);
    state.tree_confirm_delete = false;
    state.tree_filtering = false;
    let max_idx = state.filtered_session_tree().len().saturating_sub(1);
    state.tree_selected = state.tree_selected.min(max_idx);
    state.modal = ActiveModal::Tree;
    state.dirty = true;
}

fn refresh_session_tree_cache(state: &mut AppState, ctx: &RuntimeCtx) {
    if let Some(mgr) = &ctx.session_manager {
        if let Ok(list) = mgr.list_all() {
            state.session_tree = list
                .into_iter()
                .map(|s| SessionTreeEntry {
                    id: s.id.to_string(),
                    name: s.name,
                    parent_id: s.parent_id.map(|p| p.to_string()),
                    workdir: s.workdir.to_string_lossy().to_string(),
                    message_count: s.messages.len(),
                })
                .collect();
        }
    }
}

pub(crate) fn mode_system_prompt(mode: &str) -> Option<&'static str> {
    match mode {
        "default" => Some("You are Jin Agent, a fast, precise software engineering agent written in Rust."),
        "chat" => Some("You are Jin Agent in chat mode. Respond concisely, clearly, and conversationally without unnecessary tool calls unless asked."),
        "code" => Some("You are Jin Agent in code mode. Focus on minimal, production-grade code changes, verify with tests, and keep explanations brief."),
        "plan" => Some("You are Jin Agent in plan mode. Always analyze requirements, inspect relevant files, and present a clear step-by-step plan before making edits."),
        "review" => Some("You are Jin Agent in code-review mode. Critically inspect diffs and code for bugs, security risks, race conditions, and missing tests without editing files unless asked."),
        _ => None,
    }
}

fn push_system_note(state: &mut AppState, text: String) {
    state.session.add_system_message(&text);
    state.scroll_from_bottom = 0;
    state.unseen_while_scrolled = 0;
    state.recompute_search_matches();
    state.dirty = true;
}

async fn create_new_session(state: &mut AppState, ctx: &RuntimeCtx, raw_name: &str) {
    state.save_current_draft();
    let workdir = state.session.workdir().to_path_buf();
    let name = if raw_name.trim().is_empty() {
        "new session".to_string()
    } else {
        raw_name.trim().to_string()
    };
    let next = if ctx.session_manager.is_some() {
        Session::new(name.clone(), workdir)
    } else {
        Session::ephemeral(name.clone(), workdir)
    };
    {
        let mut guard = ctx.agent.lock().await;
        guard.save_now();
        guard.set_session(next.clone());
        guard.save_now();
    }
    state.session = next;
    state.restore_draft_for(&state.session.id.to_string());
    state.streaming_text.clear();
    state.streaming_thinking.clear();
    state.running_tool = None;
    state.tool_summaries.clear();
    state.file_changes.clear();
    state.inline_diffs.clear();
    state.last_usage_input_tokens = None;
    state.last_usage_output_tokens = 0;
    state.pending_verify_cmd = None;
    state.turn_edited_files = 0;
    state.tool_calls_ok = 0;
    state.tool_calls_err = 0;
    state.search_query = None;
    state.search_matches.clear();
    state.scroll_from_bottom = 0;
    state.unseen_while_scrolled = 0;
    state.refresh_project_info();
    state.refresh_metrics_with_config(&ctx.cfg);
    refresh_session_tree_cache(state, ctx);
    state.push_toast(format!("New session '{name}'"), false);
}

fn resolve_saved_session(mgr: &SessionManager, query: &str) -> Result<Session, String> {
    let q = query.trim();
    if let Ok(s) = mgr.load_by_id_or_path(q) {
        return Ok(s);
    }
    let all = mgr.list_all().map_err(|e| e.to_string())?;
    let ql = q.to_ascii_lowercase();
    if let Some(s) = all.iter().find(|s| s.id.to_string().to_ascii_lowercase().starts_with(&ql)) {
        return Ok(s.clone());
    }
    if let Some(s) = all.iter().find(|s| s.name.eq_ignore_ascii_case(q)) {
        return Ok(s.clone());
    }
    if let Some(s) = all.iter().find(|s| s.name.to_ascii_lowercase().contains(&ql)) {
        return Ok(s.clone());
    }
    Err(format!("No session matched '{q}'"))
}

async fn run_direct_shell_command(state: &mut AppState, cmd: &str) {
    let workdir = state.session.workdir().to_path_buf();
    let mut proc = if cfg!(windows) {
        let mut c = tokio::process::Command::new("cmd");
        c.args(["/C", cmd]);
        c
    } else {
        let mut c = tokio::process::Command::new("sh");
        c.args(["-c", cmd]);
        c
    };
    let fut = proc.current_dir(&workdir).output();
    match tokio::time::timeout(Duration::from_secs(30), fut).await {
        Ok(Ok(out)) => {
            let code = out.status.code().unwrap_or(-1);
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            let mut body = format!("$ {cmd} (exit={code})");
            if !stdout.trim().is_empty() {
                let s: String = stdout.trim_end().chars().take(6000).collect();
                body.push_str("\n");
                body.push_str(&s);
            }
            if !stderr.trim().is_empty() {
                let s: String = stderr.trim_end().chars().take(3000).collect();
                body.push_str("\n[stderr]\n");
                body.push_str(&s);
            }
            push_system_note(state, body);
        }
        Ok(Err(e)) => push_system_note(state, format!("$ {cmd}\nError: {e}")),
        Err(_) => push_system_note(state, format!("$ {cmd}\nError: timed out after 30s")),
    }
}

pub(crate) fn format_context_summary(
    state: &AppState,
    checkpoint_count: usize,
    instruction_files: &[String],
) -> String {
    let tokens = state.active_context_tokens();
    let token_src = if state.last_usage_input_tokens.is_some() {
        "real usage"
    } else {
        "estimated"
    };
    let limit = state.context_limit.max(1);
    let pct = (tokens as f64 / limit as f64) * 100.0;
    let msgs = state.session.messages();
    let user_n = msgs.iter().filter(|m| m.role == Role::User).count();
    let asst_n = msgs.iter().filter(|m| m.role == Role::Assistant).count();
    let tool_n = msgs.iter().filter(|m| m.role == Role::Tool).count();
    let pin_n = msgs.iter().filter(|m| m.pinned).count();
    let branch = state.git_branch.as_deref().unwrap_or("(none)");
    let instr = if instruction_files.is_empty() {
        "none".to_string()
    } else {
        instruction_files.join(", ")
    };
    let cost_line = if state.is_free_model {
        format!("$0.00 (~${:.2} saved)", state.estimated_savings_usd)
    } else {
        format!("${:.4}", state.estimated_cost_usd)
    };
    let adds: usize = state.file_changes.iter().map(|f| f.additions).sum();
    let dels: usize = state.file_changes.iter().map(|f| f.deletions).sum();
    format!(
        "Context summary\n\
         - Session: {} ({})\n\
         - Workdir: {} [{}]\n\
         - Provider / Model: {} / {} (ctx source: {})\n\
         - Mode: {} | Thinking: {}\n\
         - Tokens: {} / {} ({pct:.1}%, {token_src}) | Auto-compact @ {}\n\
         - Cost: {cost_line}\n\
         - Messages: {} (user={user_n}, assistant={asst_n}, tool={tool_n}, pinned={pin_n})\n\
         - Changed files: {} (+{adds} -{dels})\n\
         - Active tools: {} | Checkpoints: {checkpoint_count} | Queue: {}\n\
         - Git: {branch} (dirty={})\n\
         - Instructions: {instr}",
        state.session.name,
        state.session.id,
        state.session.workdir().display(),
        state.project_ecosystem.as_deref().unwrap_or("generic"),
        state.provider,
        state.model,
        state.context_source,
        state.active_mode,
        state.thinking_level,
        format_tokens_compact(tokens),
        format_tokens_compact(limit),
        format_tokens_compact(state.compaction_threshold),
        msgs.len(),
        state.file_changes.len(),
        state.active_tool_count,
        state.prompt_queue.len(),
        state.git_dirty_count,
    )
}

#[cfg(test)]
pub(crate) fn format_stats_summary(active: &Session, all_saved: &[Session]) -> String {
    format_stats_summary_for(active, all_saved, "", "")
}

pub(crate) fn format_stats_summary_for(
    active: &Session,
    all_saved: &[Session],
    provider: &str,
    model: &str,
) -> String {
    let scope_sessions: Vec<Session> = if all_saved.is_empty() {
        vec![active.clone()]
    } else {
        let mut v = all_saved.to_vec();
        if !v.iter().any(|s| s.id == active.id) {
            v.push(active.clone());
        }
        v
    };
    let stats = UsageStats::from_sessions(&scope_sessions);
    let active_tokens = active.token_count();
    let is_free = !provider.is_empty() && is_free_provider_or_model(provider, model);
    let cost_line = if is_free {
        format!("$0.00 (saved ~${:.2} vs $3/1M blended)", stats.estimated_usd())
    } else {
        format!("${:.4} (@$3/1M blended)", stats.estimated_usd())
    };
    let ok_calls = stats.tool_calls.saturating_sub(stats.tool_errors);
    let rate_str = if stats.tool_calls > 0 {
        format!("{:.0}%", (ok_calls as f64 / stats.tool_calls as f64) * 100.0)
    } else {
        "n/a".into()
    };
    let mut top_tools: Vec<(&String, &usize)> = stats.tool_breakdown.iter().collect();
    top_tools.sort_by(|a, b| b.1.cmp(a.1));
    let tools_line = if top_tools.is_empty() {
        "none".to_string()
    } else {
        top_tools
            .iter()
            .take(8)
            .map(|(k, v)| format!("{k}({v})"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    format!(
        "Usage & cost stats\n\
         - Active session: ~{} tokens ({} msgs)\n\
         - Total sessions: {} | Total msgs: {}\n\
         - Total est. tokens: {} | Est. cost: {cost_line}\n\
         - Tool calls: {} (ok: {ok_calls}, errors: {}, success: {rate_str})\n\
         - Top tools: {tools_line}",
        format_tokens_compact(active_tokens),
        active.messages().len(),
        stats.sessions,
        stats.messages,
        format_tokens_compact(stats.estimated_tokens),
        stats.tool_calls,
        stats.tool_errors,
    )
}

async fn handle_slash_command(state: &mut AppState, cmd_line: &str, ctx: &mut RuntimeCtx) {
    let mut parts = cmd_line.splitn(2, ' ');
    let cmd = parts.next().unwrap_or("");
    let arg = parts.next().unwrap_or("").trim();

    match cmd {
        "/help" => {
            state.modal = ActiveModal::Help;
            state.dirty = true;
        }
        "/quit" | "/exit" => update(state, AppEvent::Quit),
        "/clear" => {
            state.input.clear();
            state.search_query = None;
            state.search_matches.clear();
            state.dirty = true;
        }
        "/latest" => update(state, AppEvent::JumpLatest),
        "/focus" => update(state, AppEvent::ToggleFocus),
        "/sidebar" => update(state, AppEvent::ToggleSidebar),
        "/density" => {
            update(state, AppEvent::ToggleDensity);
            ctx.persist_ui_prefs(state);
        }
        "/bell" => {
            state.bell_enabled = !state.bell_enabled;
            ctx.persist_ui_prefs(state);
            state.push_toast(
                if state.bell_enabled {
                    "Bell notifications ON"
                } else {
                    "Bell notifications OFF"
                },
                false,
            );
        }
        "/touchbar" => {
            state.show_touch_bar = !state.show_touch_bar;
            ctx.persist_ui_prefs(state);
            state.push_toast(
                if state.show_touch_bar {
                    "Touch bar ON"
                } else {
                    "Touch bar OFF"
                },
                false,
            );
        }
        "/transparent" => {
            state.transparent_bg = !state.transparent_bg;
            ctx.persist_ui_prefs(state);
            state.push_toast(
                if state.transparent_bg {
                    "Transparent background ON"
                } else {
                    "Transparent background OFF"
                },
                false,
            );
        }
        "/ascii" => {
            state.ascii_mode = !state.ascii_mode;
            ctx.persist_ui_prefs(state);
            state.push_toast(
                if state.ascii_mode {
                    "ASCII mode ON"
                } else {
                    "Unicode mode ON"
                },
                false,
            );
        }
        "/lang" => {
            if arg.is_empty() {
                state.language = state.language.toggle();
                ctx.persist_ui_prefs(state);
                let msg = tr(state.language, "language_set").replace("{lang}", state.language.as_str());
                state.push_toast(msg, false);
            } else if let Some(l) = Lang::from_code(arg) {
                state.language = l;
                ctx.persist_ui_prefs(state);
                let msg = tr(state.language, "language_set").replace("{lang}", l.as_str());
                state.push_toast(msg, false);
            } else {
                state.push_toast(tr(state.language, "lang_usage"), true);
            }
            state.dirty = true;
        }
        "/tools" => {
            if arg == "manage" {
                ctx.refresh_tool_rows(state).await;
                state.tools_ext_tab = 0;
                state.modal_selected = 0;
                state.modal = ActiveModal::ToolsExt;
                state.dirty = true;
            } else {
                update(state, AppEvent::ToggleTools);
            }
        }
        "/ext" => {
            if arg.eq_ignore_ascii_case("refresh") || arg.eq_ignore_ascii_case("reload") {
                state.extension_rows = load_extension_rows();
                reload_extension_ui_state(state).await;
                state.push_toast(
                    format!(
                        "Extensions reloaded ({} cmd, {} widget, {} theme)",
                        state.ext_commands.len(),
                        state.ext_widgets.len(),
                        state.ext_theme_names.len()
                    ),
                    false,
                );
            } else if let Some(panel_id) = arg.strip_prefix("panel ").map(str::trim) {
                let mgr = load_trusted_ext_manager();
                match jin_ext::run_trusted_extension_panel(
                    mgr,
                    panel_id,
                    "{}",
                    state.session.workdir(),
                )
                .await
                {
                    Ok((title, body)) => {
                        state.ext_panel_title = title;
                        state.ext_panel_body = body;
                        state.ext_panel_scroll = 0;
                        state.modal = ActiveModal::ExtensionPanel;
                    }
                    Err(e) => state.push_toast(format!("Extension panel error: {e}"), true),
                }
                state.dirty = true;
            } else {
                state.extension_rows = load_extension_rows();
                state.tools_ext_tab = 1;
                state.modal_selected = 0;
                state.modal = ActiveModal::ToolsExt;
                state.dirty = true;
            }
        }
        "/create" => {
            match parse_create_command_arg(arg) {
                CreateCommandAction::PrefillExtension => {
                    state.input.set("/create extension ".to_string());
                    state.suggestion_idx = 0;
                    state.push_toast(tr(state.language, "create_ext_prefill"), false);
                    state.dirty = true;
                }
                CreateCommandAction::InvalidUsage => {
                    state.push_toast(tr(state.language, "create_ext_usage"), true);
                }
                CreateCommandAction::ExtensionPrompt(ext_prompt) => {
                    let ext_dir = ctx
                        .cfg_path
                        .parent()
                        .map(|p| p.join("extensions"))
                        .unwrap_or_else(JinConfig::default_extensions_dir);
                    let full_prompt =
                        jin_core::build_create_extension_prompt(&ext_prompt, &ext_dir);
                    if state.is_busy {
                        state.prompt_queue.push_back(full_prompt);
                        let msg = tr(state.language, "create_ext_queued")
                            .replace("{n}", &state.prompt_queue.len().to_string());
                        state.push_toast(msg, false);
                    } else {
                        state.push_toast(tr(state.language, "create_ext_started"), false);
                        ctx.start_prompt(state, full_prompt);
                    }
                }
            }
        }
        "/mcp" => {
            state.mcp_rows = load_mcp_summaries();
            state.tools_ext_tab = 2;
            state.modal_selected = 0;
            state.modal = ActiveModal::ToolsExt;
            state.dirty = true;
        }
        "/search" => {
            if arg.is_empty() {
                update(state, AppEvent::SetSearch(None));
                state.push_toast("Search cleared", false);
            } else {
                update(state, AppEvent::SetSearch(Some(arg.to_string())));
                let n = state.search_matches.len();
                state.push_toast(format!("{n} message(s) match '{arg}' (n/N)"), false);
            }
        }
        "/theme" => {
            if arg.is_empty() {
                state.open_theme_picker();
            } else if let Some(kind) = ThemeKind::from_name(arg) {
                state.theme = kind;
                state.custom_theme_palette = None;
                state.custom_theme_name = None;
                state.theme_before_preview = None;
                state.custom_theme_before_preview = None;
                ctx.persist_ui_prefs(state);
                state.push_toast(format!("Theme: {}", kind.as_str()), false);
            } else if let Some(ext) = state
                .ext_themes
                .iter()
                .find(|t| t.name.eq_ignore_ascii_case(arg))
                .cloned()
            {
                state.custom_theme_palette = Some(ext.palette);
                state.custom_theme_name = Some(ext.name.clone());
                state.theme_before_preview = None;
                state.custom_theme_before_preview = None;
                ctx.persist_ui_prefs(state);
                state.push_toast(format!("Extension theme: {}", ext.name), false);
                state.dirty = true;
            } else if let Some(ext_theme) = load_trusted_ext_theme(arg, state.transparent_bg, state.term_caps.truecolor) {
                state.custom_theme_palette = Some(ext_theme);
                state.custom_theme_name = Some(arg.to_string());
                state.theme_before_preview = None;
                state.custom_theme_before_preview = None;
                ctx.persist_ui_prefs(state);
                state.push_toast(format!("Extension theme: {arg}"), false);
                state.dirty = true;
            } else {
                state.push_toast(
                    format!("Unknown theme '{arg}'. Opening /theme picker..."),
                    true,
                );
                state.open_theme_picker();
            }
        }
        "/thinking" => {
            let next = match arg.to_ascii_lowercase().as_str() {
                "off" => ThinkingLevel::Off,
                "low" => ThinkingLevel::Low,
                "medium" => ThinkingLevel::Medium,
                "high" => ThinkingLevel::High,
                _ => match state.thinking_level {
                    ThinkingLevel::Off => ThinkingLevel::Low,
                    ThinkingLevel::Low => ThinkingLevel::Medium,
                    ThinkingLevel::Medium => ThinkingLevel::High,
                    ThinkingLevel::High => ThinkingLevel::Off,
                },
            };
            state.thinking_level = next;
            {
                let mut guard = ctx.agent.lock().await;
                guard.update_config(|cfg| cfg.thinking_level = next);
            }
            ctx.persist_ui_prefs(state);
            state.push_toast(format!("Thinking: {next}"), false);
        }
        "/provider" => {
            if arg.eq_ignore_ascii_case("add") {
                state.add_provider_form.clear();
                state.modal = ActiveModal::AddProvider;
                state.dirty = true;
                return;
            }
            if !arg.is_empty() {
                if let Some((pid, _, dm)) = state
                    .available_providers
                    .iter()
                    .find(|(id, _, _)| id == arg)
                    .cloned()
                {
                    if !provider_has_api_key(&pid, &ctx.cfg) {
                        state.login_provider = pid.clone();
                        state.login_buffer.clear();
                        state.login_from_provider_picker = false;
                        state.provider_key_env_hint = ctx
                            .cfg
                            .all_providers()
                            .into_iter()
                            .find(|p| p.id == pid)
                            .map(|p| p.api_key_env)
                            .unwrap_or_default();
                        state.modal = ActiveModal::Login;
                        state.push_toast(
                            format!("Enter API key for '{pid}' to unlock its models"),
                            false,
                        );
                        state.dirty = true;
                    } else {
                        apply_provider_model(state, ctx, pid.clone(), dm).await;
                        state.model_picker_provider = Some(pid.clone());
                        state.modal_query.clear();
                        state.modal_selected = 0;
                        state.modal = ActiveModal::ModelPicker;
                        ctx.spawn_fetch_provider_models(state, &pid);
                        state.dirty = true;
                    }
                    return;
                }
            }
            state.modal_query.clear();
            state.modal_selected = 0;
            state.modal = ActiveModal::ProviderPicker;
            state.dirty = true;
        }
        "/model" => {
            if !arg.is_empty() {
                apply_provider_model(state, ctx, state.provider.clone(), arg.to_string()).await;
                return;
            }
            state.model_picker_provider = None;
            state.modal_query.clear();
            state.modal_selected = 0;
            state.modal = ActiveModal::ModelPicker;
            if provider_has_api_key(&state.provider, &ctx.cfg)
                && state.provider != "local-echo"
                && state
                    .discovered_models
                    .get(&state.provider)
                    .is_none_or(|v| v.len() <= 1)
            {
                let pid = state.provider.clone();
                ctx.spawn_fetch_provider_models(state, &pid);
            }
            state.dirty = true;
        }
        "/login" => {
            let pid = if arg.is_empty() {
                state.provider.clone()
            } else {
                arg.to_string()
            };
            state.provider_key_env_hint = ctx
                .cfg
                .all_providers()
                .into_iter()
                .find(|p| p.id == pid)
                .map(|p| p.api_key_env)
                .unwrap_or_default();
            state.login_from_provider_picker = false;
            state.login_provider = pid;
            state.login_buffer.clear();
            state.modal = ActiveModal::Login;
            state.dirty = true;
        }
        "/compact" => {
            let mut guard = ctx.agent.lock().await;
            let (before, after) = if arg.eq_ignore_ascii_case("smart") {
                let r = guard.compact_smart().await;
                (r.original_tokens, r.compacted_tokens)
            } else {
                guard.compact_now()
            };
            state.session = guard.session().clone();
            state.refresh_metrics();
            state.push_toast(format!("Compacted {before} -> {after} tokens"), false);
        }
        "/undo" => {
            let (removed, restored_count) = {
                let mut guard = ctx.agent.lock().await;
                let r = guard.session_mut().pop_last_turn();
                let files = guard
                    .rollback_last_checkpoint()
                    .ok()
                    .flatten()
                    .map(|(_, paths)| paths.len())
                    .unwrap_or(0);
                guard.save_now();
                state.session = guard.session().clone();
                (r, files)
            };
            state.refresh_metrics();
            if removed.is_some() {
                if restored_count > 0 {
                    state.push_toast(
                        format!("Removed last turn & restored {restored_count} file(s)"),
                        false,
                    );
                } else {
                    state.push_toast("Removed last turn", false);
                }
            } else {
                state.push_toast("Nothing to undo", true);
            }
        }
        "/retry" => {
            if state.is_busy {
                state.push_toast("Wait or press Esc to cancel first", true);
                return;
            }
            let prompt = {
                let mut guard = ctx.agent.lock().await;
                let p = guard.session_mut().pop_last_turn();
                guard.save_now();
                state.session = guard.session().clone();
                p
            };
            if let Some(p) = prompt {
                ctx.start_prompt(state, p);
            } else {
                state.push_toast("No previous user prompt to retry", true);
            }
        }
        "/rename" => {
            if arg.is_empty() {
                state.push_toast("Usage: /rename <new-name>", true);
            } else {
                let mut guard = ctx.agent.lock().await;
                guard.session_mut().name = arg.to_string();
                guard.save_now();
                state.session.name = arg.to_string();
                state.push_toast(format!("Session renamed to '{arg}'"), false);
            }
        }
        "/export" => {
            let parts: Vec<&str> = arg.split_whitespace().collect();
            let slug = state
                .session
                .name
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' })
                .collect::<String>();
            let (fmt, path) = match parts.as_slice() {
                [] => ("md", state.session.workdir().join(format!("jin-session-{slug}.md"))),
                [one] if one.eq_ignore_ascii_case("json") => (
                    "json",
                    state.session.workdir().join(format!("jin-session-{slug}.json")),
                ),
                [one] if one.eq_ignore_ascii_case("md") => (
                    "md",
                    state.session.workdir().join(format!("jin-session-{slug}.md")),
                ),
                [custom] => {
                    let p = if std::path::Path::new(custom).is_absolute() {
                        PathBuf::from(custom)
                    } else {
                        state.session.workdir().join(custom)
                    };
                    let fmt = if p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("json")) {
                        "json"
                    } else {
                        "md"
                    };
                    (fmt, p)
                }
                [fmt_arg, custom, ..] => {
                    let fmt = if fmt_arg.eq_ignore_ascii_case("json") { "json" } else { "md" };
                    let p = if std::path::Path::new(custom).is_absolute() {
                        PathBuf::from(custom)
                    } else {
                        state.session.workdir().join(custom)
                    };
                    (fmt, p)
                }
            };
            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let payload = if fmt == "json" {
                state.session.export_json().map_err(|e| e.to_string())
            } else {
                Ok(state.session.export_markdown())
            };
            match payload.and_then(|b| std::fs::write(&path, b).map_err(|e| e.to_string())) {
                Ok(()) => state.push_toast(format!("Exported to {}", path.display()), false),
                Err(e) => state.push_toast(format!("Export failed: {e}"), true),
            }
        }
        "/edit-prompt" => {
            state.pending_external_editor = true;
            state.dirty = true;
        }
        "/diff" => {
            open_diff_modal(state, ctx);
        }
        "/templates" => {
            state.templates = load_templates(&JinConfig::default_home_dir().join("templates.toml"));
            state.modal_selected = 0;
            state.modal = ActiveModal::Templates;
            state.dirty = true;
        }
        "/agent" => {
            ctx.refresh_catalogs(state);
            let mut parts = arg.splitn(2, char::is_whitespace);
            let sub = parts.next().unwrap_or("").trim().to_ascii_lowercase();
            let rest = parts.next().unwrap_or("").trim();
            match sub.as_str() {
                "new" | "add" => {
                    state.agent_editor = Some(AgentEditorState::new_agent());
                    state.modal = ActiveModal::AgentEditor;
                    state.dirty = true;
                }
                "sub" | "subagent" => {
                    let parent_id = if rest.is_empty() {
                        ctx.cfg
                            .active_agent
                            .clone()
                            .or_else(|| ctx.cfg.custom_agents.first().map(|a| a.id.clone()))
                    } else {
                        ctx.cfg
                            .custom_agents
                            .iter()
                            .find(|a| a.id.eq_ignore_ascii_case(rest))
                            .map(|a| a.id.clone())
                    };
                    if let Some(pid) = parent_id {
                        state.agent_editor = Some(AgentEditorState::new_subagent(pid));
                        state.modal = ActiveModal::AgentEditor;
                        state.dirty = true;
                    } else {
                        state.push_toast("Create an agent first with /agent new", true);
                    }
                }
                "use" | "activate" => {
                    if rest.is_empty() || rest.eq_ignore_ascii_case("default") || rest.eq_ignore_ascii_case("none") {
                        apply_active_agent_runtime(state, ctx, None, false).await;
                    } else if let Some(found) = ctx
                        .cfg
                        .custom_agents
                        .iter()
                        .find(|a| a.id.eq_ignore_ascii_case(rest))
                        .map(|a| a.id.clone())
                    {
                        apply_active_agent_runtime(state, ctx, Some(found), true).await;
                    } else {
                        state.push_toast(format!("Agent '{rest}' not found"), true);
                    }
                }
                "list" => {
                    if ctx.cfg.custom_agents.is_empty() {
                        push_system_note(
                            state,
                            tr(state.language, "no_custom_agents_note").to_string(),
                        );
                    } else {
                        let mut out = format!("{}\n", tr(state.language, "configured_agents_heading"));
                        for a in &ctx.cfg.custom_agents {
                            let mark = if ctx.cfg.active_agent.as_deref() == Some(a.id.as_str()) {
                                "★"
                            } else {
                                " "
                            };
                            out.push_str(&format!("{mark} {} — {} ({} {})\n", a.id, a.name, a.subagents.len(), tr(state.language, "subagents_unit")));
                            for s in &a.subagents {
                                out.push_str(&format!("    └─ {} — {}\n", s.id, s.name));
                            }
                        }
                        push_system_note(state, out.trim_end().to_string());
                    }
                }
                _ => {
                    state.modal_selected = 0;
                    state.modal = ActiveModal::AgentProfiles;
                    state.dirty = true;
                }
            }
        }
        "/agents" => {
            state.modal_selected = 0;
            state.agent_steer_input = None;
            state.agent_detail_open = true;
            state.modal = ActiveModal::Agents;
            state.dirty = true;
        }
        "/attach" => {
            if arg.is_empty() {
                state.push_toast("Usage: /attach <path>", true);
            } else {
                let p = if std::path::Path::new(arg).is_absolute() {
                    PathBuf::from(arg)
                } else {
                    state.session.workdir().join(arg)
                };
                match Attachment::from_path(p) {
                    Ok(att) => {
                        let label = att.chip_label(state.ascii_mode);
                        state.attachments.push(att);
                        state.push_toast(format!("Attached {label}"), false);
                    }
                    Err(e) => state.push_toast(e, true),
                }
            }
        }
        "/copy" => open_copy_picker(state),
        "/pin" => {
            let res = {
                let mut guard = ctx.agent.lock().await;
                let r = guard.session_mut().toggle_pin_last_assistant();
                guard.save_now();
                state.session = guard.session().clone();
                r
            };
            match res {
                Some((_, true)) => state.push_toast("Pinned last reply", false),
                Some((_, false)) => state.push_toast("Unpinned last reply", false),
                None => state.push_toast("No assistant reply to pin", true),
            }
        }
        "/pins" => {
            state.modal_selected = 0;
            state.modal = ActiveModal::Pins;
            state.dirty = true;
        }
        "/doctor" => {
            state.doctor_lines = collect_doctor_lines(&state.provider, &state.model, &ctx.cfg);
            state.modal = ActiveModal::Doctor;
            state.dirty = true;
        }
        "/bansos" => handle_tui_bansos_command(state, arg, ctx).await,
        "/tree" => {
            state.tree_filter.clear();
            open_tree_modal(state, ctx);
        }
        "/sessions" => {
            state.tree_filter = arg.to_string();
            state.tree_selected = 0;
            open_tree_modal(state, ctx);
        }
        "/new" => {
            if state.is_busy {
                state.push_toast("Wait or press Esc to cancel first", true);
            } else {
                create_new_session(state, ctx, arg).await;
            }
        }
        "/resume" => {
            if state.is_busy {
                state.push_toast("Wait or press Esc to cancel first", true);
                return;
            }
            let Some(ref mgr) = ctx.session_manager else {
                state.push_toast("Session persistence is disabled (--no-session)", true);
                return;
            };
            let target = if arg.is_empty() {
                mgr.load_latest_for_workdir(state.session.workdir())
                    .map_err(|e| e.to_string())
            } else {
                resolve_saved_session(mgr, arg)
            };
            match target {
                Ok(loaded) => {
                    state.save_current_draft();
                    let name = loaded.name.clone();
                    {
                        let mut guard = ctx.agent.lock().await;
                        guard.save_now();
                        guard.set_session(loaded.clone());
                    }
                    state.session = loaded;
                    state.restore_draft_for(&state.session.id.to_string());
                    state.streaming_text.clear();
                    state.streaming_thinking.clear();
                    state.scroll_from_bottom = 0;
                    state.unseen_while_scrolled = 0;
                    state.recompute_search_matches();
                    state.refresh_metrics();
                    refresh_session_tree_cache(state, ctx);
                    state.push_toast(format!("Resumed session '{name}'"), false);
                }
                Err(e) => state.push_toast(e, true),
            }
        }
        "/fork" => {
            state.save_current_draft();
            let fork_name = if arg.is_empty() {
                format!("{}-fork", state.session.name)
            } else {
                arg.to_string()
            };
            let workdir = state.session.workdir().to_path_buf();
            let forked = state.session.fork(&fork_name, &workdir);
            {
                let mut guard = ctx.agent.lock().await;
                guard.save_now();
                guard.set_session(forked.clone());
                guard.save_now();
            }
            state.session = forked;
            state.restore_draft_for(&state.session.id.to_string());
            state.scroll_from_bottom = 0;
            state.refresh_metrics();
            refresh_session_tree_cache(state, ctx);
            state.push_toast(format!("Forked session '{fork_name}'"), false);
        }
        "/delete" => {
            if arg.is_empty() {
                state.push_toast("Usage: /delete <id|name>", true);
                return;
            }
            let Some(ref mgr) = ctx.session_manager else {
                state.push_toast("Session persistence is disabled (--no-session)", true);
                return;
            };
            match resolve_saved_session(mgr, arg) {
                Ok(target) => {
                    let tid = target.id.to_string();
                    match mgr.delete_by_id(&tid) {
                        Ok(true) => {
                            if target.id == state.session.id {
                                create_new_session(state, ctx, "").await;
                            }
                            refresh_session_tree_cache(state, ctx);
                            state.push_toast(format!("Deleted session '{}'", target.name), false);
                        }
                        Ok(false) => state.push_toast("Session file not found", true),
                        Err(e) => state.push_toast(e.to_string(), true),
                    }
                }
                Err(e) => state.push_toast(e, true),
            }
        }
        "/save" => {
            let Some(ref mgr) = ctx.session_manager else {
                state.push_toast("Session persistence is disabled (--no-session)", true);
                return;
            };
            let res = {
                let guard = ctx.agent.lock().await;
                mgr.save(guard.session())
            };
            match res {
                Ok(Some(path)) => {
                    refresh_session_tree_cache(state, ctx);
                    state.push_toast(format!("Saved to {}", path.display()), false);
                }
                Ok(None) => state.push_toast("Active session is ephemeral (not saved)", true),
                Err(e) => state.push_toast(format!("Save failed: {e}"), true),
            }
        }
        "/cd" => {
            if arg.is_empty() {
                push_system_note(state, format!("Current workdir: {}", state.session.workdir().display()));
                return;
            }
            let raw = std::path::Path::new(arg);
            let candidate = if raw.is_absolute() {
                raw.to_path_buf()
            } else {
                state.session.workdir().join(raw)
            };
            if !candidate.is_dir() {
                state.push_toast(format!("Not a directory: {}", candidate.display()), true);
                return;
            }
            let resolved = std::fs::canonicalize(&candidate).unwrap_or(candidate);
            {
                let mut guard = ctx.agent.lock().await;
                guard.set_workdir(resolved.clone());
                state.session = guard.session().clone();
            }
            ctx.refresh_git(state, false);
            state.refresh_project_info();
            state.push_toast(format!("Workdir: {}", resolved.display()), false);
        }
        "/context" => {
            let cp_count = ctx.agent.lock().await.checkpoint_summaries().len();
            let home = JinConfig::default_home_dir();
            let instr: Vec<String> = load_hierarchical_instructions(Some(&home), state.session.workdir())
                .into_iter()
                .map(|f| f.path.display().to_string())
                .collect();
            let summary = format_context_summary(state, cp_count, &instr);
            push_system_note(state, summary);
        }
        "/checkpoints" => {
            let list = ctx.agent.lock().await.checkpoint_summaries();
            if list.is_empty() {
                push_system_note(state, "No turn checkpoints recorded yet.".into());
            } else {
                let mut out = format!("Checkpoints ({} available, newest first):", list.len());
                for (i, (label, paths)) in list.iter().enumerate() {
                    let preview = paths
                        .iter()
                        .take(4)
                        .map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string()))
                        .collect::<Vec<_>>()
                        .join(", ");
                    let more = if paths.len() > 4 { format!(" +{}", paths.len() - 4) } else { String::new() };
                    out.push_str(&format!("\n  #{} {} ({} file(s): {preview}{more})", i + 1, label, paths.len()));
                }
                out.push_str("\nUse /rollback [n] to restore.");
                push_system_note(state, out);
            }
        }
        "/rollback" => {
            let count = if arg.is_empty() {
                1usize
            } else {
                match arg.parse::<usize>() {
                    Ok(n) if n >= 1 => n.min(20),
                    _ => {
                        state.push_toast("Usage: /rollback [1..20]", true);
                        return;
                    }
                }
            };
            let res = ctx.agent.lock().await.rollback_checkpoints(count);
            match res {
                Ok(undone) if undone.is_empty() => state.push_toast("No checkpoints to roll back", true),
                Ok(undone) => {
                    let total_files: usize = undone.iter().map(|(_, p)| p.len()).sum();
                    let lines = undone
                        .iter()
                        .map(|(lbl, p)| format!("  - {lbl} ({} file(s))", p.len()))
                        .collect::<Vec<_>>()
                        .join("\n");
                    push_system_note(state, format!("Rolled back {} checkpoint(s) ({total_files} file(s)):\n{lines}", undone.len()));
                    state.push_toast(format!("Rolled back {} checkpoint(s)", undone.len()), false);
                }
                Err(e) => state.push_toast(format!("Rollback failed: {e}"), true),
            }
        }
        "/mode" => {
            if arg.is_empty() {
                push_system_note(
                    state,
                    format!("Active mode: {}\nAvailable modes: default | chat | code | plan | review", state.active_mode),
                );
                return;
            }
            let lower = arg.to_ascii_lowercase();
            let Some(prompt) = mode_system_prompt(&lower) else {
                state.push_toast("Unknown mode (default|chat|code|plan|review)", true);
                return;
            };
            let base = ctx.cfg.effective_system_prompt(prompt);
            let full_prompt = if ctx.system_prompt_suffix.is_empty() {
                base
            } else {
                format!("{base}{}", ctx.system_prompt_suffix)
            };
            ctx.agent.lock().await.set_system_prompt(full_prompt);
            state.active_mode = lower.clone();
            state.push_toast(format!("Mode: {lower}"), false);
        }
        "/run" => {
            if arg.is_empty() {
                state.push_toast("Usage: /run <command> (or !<command>)", true);
            } else {
                run_direct_shell_command(state, arg).await;
            }
        }
        "/memories" => {
            let bank = MemoryBank::new(JinConfig::default_memory_dir(), None);
            let res = if arg.is_empty() {
                bank.load_all()
            } else {
                bank.recall(arg, 15)
            };
            match res {
                Ok(entries) if entries.is_empty() => {
                    push_system_note(state, if arg.is_empty() { "Memory bank is empty.".into() } else { format!("No memories matched '{arg}'.") });
                }
                Ok(entries) => {
                    let mut out = format!("Memories ({}):", entries.len());
                    for m in entries.iter().take(15) {
                        let short_id: String = m.id.to_string().chars().take(8).collect();
                        let snippet: String = m.content.lines().next().unwrap_or("").chars().take(120).collect();
                        out.push_str(&format!("\n  [{short_id} | {:?} | imp={}] {snippet}", m.kind, m.importance));
                    }
                    push_system_note(state, out);
                }
                Err(e) => state.push_toast(format!("Memory load failed: {e}"), true),
            }
        }
        "/review" => {
            let wd = state.session.workdir().to_path_buf();
            let staged = git_diff_staged(&wd).unwrap_or_default();
            let diff = if !staged.trim().is_empty() {
                staged
            } else {
                git_diff_working(&wd).unwrap_or_default()
            };
            if diff.trim().is_empty() {
                push_system_note(state, "Local review: no Git diff changes to inspect.".into());
            } else {
                let findings = review_diff_findings(&diff);
                if findings.is_empty() {
                    push_system_note(state, "Local review: no issues detected in current diff.".into());
                } else {
                    let mut out = format!("Local review ({} finding(s)):", findings.len());
                    for f in findings.iter().take(25) {
                        out.push_str(&format!("\n  [{}] {}: {}", f.severity, f.file, f.message));
                    }
                    push_system_note(state, out);
                }
            }
        }
        "/commit" => {
            let wd = state.session.workdir().to_path_buf();
            let staged = git_diff_staged(&wd).unwrap_or_default();
            if arg.is_empty() {
                let diff = if !staged.trim().is_empty() {
                    staged
                } else {
                    git_diff_working(&wd).unwrap_or_default()
                };
                if diff.trim().is_empty() {
                    push_system_note(state, "Nothing to commit: working tree diff is empty.".into());
                } else {
                    let suggestion = suggest_conventional_commit(&diff);
                    push_system_note(
                        state,
                        format!("Suggested commit:\n  {suggestion}\n\nStage files and run:\n  /commit {suggestion}"),
                    );
                }
                return;
            }
            if staged.trim().is_empty() {
                state.push_toast("No staged changes. Run `!git add <files>` first.", true);
                return;
            }
            match tokio::process::Command::new("git")
                .arg("-C")
                .arg(&wd)
                .args(["commit", "-m", arg])
                .output()
                .await
            {
                Ok(out) if out.status.success() => {
                    let msg = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    push_system_note(state, format!("Committed:\n{msg}"));
                    ctx.refresh_git(state, false);
                    state.push_toast("Git commit created", false);
                }
                Ok(out) => {
                    let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                    state.push_toast(format!("Commit failed: {err}"), true);
                }
                Err(e) => state.push_toast(format!("git failed: {e}"), true),
            }
        }
        "/stats" | "/cost" => {
            let all = ctx
                .session_manager
                .as_ref()
                .and_then(|m| m.list_all().ok())
                .unwrap_or_default();
            let summary = format_stats_summary_for(&state.session, &all, &state.provider, &state.model);
            push_system_note(state, summary);
        }
        "/logs" => {
            let n = if arg.is_empty() {
                20usize
            } else {
                arg.parse::<usize>().unwrap_or(20).clamp(1, 200)
            };
            let lines = jin_core::bansos::recent_logs(n);
            if lines.is_empty() {
                push_system_note(state, "No recent diagnostic logs recorded.".into());
            } else {
                push_system_note(state, format!("Recent logs (last {}):\n{}", lines.len(), lines.join("\n")));
            }
        }
        "/queue" => {
            if arg.eq_ignore_ascii_case("clear") {
                let n = state.prompt_queue.len();
                state.prompt_queue.clear();
                state.dirty = true;
                state.push_toast(format!("Cleared {n} queued prompt(s)"), false);
            } else if state.prompt_queue.is_empty() {
                push_system_note(state, "Prompt queue is empty.".into());
            } else {
                let list = state
                    .prompt_queue
                    .iter()
                    .enumerate()
                    .map(|(i, p)| format!("  {}. {}", i + 1, p.chars().take(100).collect::<String>()))
                    .collect::<Vec<_>>()
                    .join("\n");
                push_system_note(state, format!("Queued prompts ({}):\n{list}\nUse /queue clear to empty.", state.prompt_queue.len()));
            }
        }
        other => {
            let norm = other.trim();
            let matched = state
                .ext_commands
                .iter()
                .find(|c| c.name.eq_ignore_ascii_case(norm))
                .cloned();
            if let Some(ext_cmd) = matched {
                execute_extension_slash_command(state, &ext_cmd, arg, ctx).await;
            } else {
                state.push_toast(format!("Unknown command: {other}"), true);
            }
        }
    }
}

async fn handle_tui_bansos_command(state: &mut AppState, arg: &str, ctx: &mut RuntimeCtx) {
    use jin_core::bansos::{
        commit_relay_state, deploy_cloudflare_relay, deploy_vercel_relay, full_status_summary,
        get_alive_catalog, hop_and_track, install_embedded_extension_at, install_warp_binaries,
        models_from_cache, proactive_policy, refresh_catalog_cache, refresh_opencode_ua,
        remove_relay, resolve_relay_state, set_alive_catalog, set_relay, set_warp_auto_activated,
        uninstall_embedded_extension_at, warp_engine, StatusBar,
    };

    let tokens: Vec<&str> = arg.split_whitespace().collect();
    let sub = tokens.first().copied().unwrap_or("status").to_ascii_lowercase();

    let push_system_note = |state: &mut AppState, text: String| {
        state.session.add_system_message(&text);
        state.scroll_from_bottom = 0;
        state.unseen_while_scrolled = 0;
        state.recompute_search_matches();
        state.dirty = true;
    };

    match sub.as_str() {
        "install" => {
            let home = ctx
                .cfg_path
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(JinConfig::default_home_dir);
            match install_embedded_extension_at(&home, Some(&ctx.cfg_path), true) {
                Ok(report) => {
                    if let Ok(reloaded) = JinConfig::load_from(&ctx.cfg_path) {
                        ctx.cfg = reloaded;
                    }
                    let reg = Arc::new(ProviderRegistry::from_config(&ctx.cfg));
                    ctx.agent.lock().await.set_provider_registry(reg);
                    ctx.refresh_catalogs(state);
                    push_system_note(
                        state,
                        format!(
                            "Installed jin-bansos to {}\nSHA-256: {}\nUse `/provider bansos` or `/model` to select free OpenCode/KiloCode models.",
                            report.dest_dir.display(),
                            report.sha256
                        ),
                    );
                    state.push_toast("jin-bansos installed & trusted", false);
                }
                Err(e) => state.push_toast(format!("Install failed: {e}"), true),
            }
        }
        "uninstall" => {
            let home = ctx
                .cfg_path
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(JinConfig::default_home_dir);
            match uninstall_embedded_extension_at(&home, Some(&ctx.cfg_path)) {
                Ok(removed) => {
                    if let Ok(reloaded) = JinConfig::load_from(&ctx.cfg_path) {
                        ctx.cfg = reloaded;
                    }
                    let reg = Arc::new(ProviderRegistry::from_config(&ctx.cfg));
                    ctx.agent.lock().await.set_provider_registry(reg);
                    ctx.refresh_catalogs(state);
                    state.push_toast(
                        if removed {
                            "Uninstalled jin-bansos"
                        } else {
                            "jin-bansos was not installed"
                        },
                        false,
                    );
                }
                Err(e) => state.push_toast(format!("Uninstall failed: {e}"), true),
            }
        }
        "status" | "help" => {
            let summary = full_status_summary().await;
            let help_footer = "\nSubcommands: install | uninstall | status | on | off | list | url <U> | use <U> | remove <U> | refresh-models | deploy [vercel] <TOKEN> [NAME] | warp [setup|on|off|hop|proactive on|proactive off|status] | show | hide";
            push_system_note(state, format!("{summary}{help_footer}"));
            state.refresh_bansos_indicator();
        }
        "on" => match commit_relay_state(|s| {
            if s.url.is_empty() {
                if let Some(first) = s.relays.first().cloned() {
                    s.url = first.url;
                }
            }
            s.enabled = !s.url.is_empty();
        }) {
            Ok(next) => {
                state.refresh_bansos_indicator();
                if next.enabled {
                    state.push_toast(format!("Relay ON -> {}", next.url), false);
                } else {
                    state.push_toast("No relay URL saved (use /bansos deploy or /bansos url)", true);
                }
            }
            Err(e) => state.push_toast(e, true),
        },
        "off" => match commit_relay_state(|s| s.enabled = false) {
            Ok(_) => {
                state.refresh_bansos_indicator();
                state.push_toast("Relay OFF (direct/WARP)", false);
            }
            Err(e) => state.push_toast(e, true),
        },
        "show" => {
            let _ = commit_relay_state(|s| s.status_bar = StatusBar::Shown);
            state.refresh_bansos_indicator();
            state.push_toast("Bansos status indicator shown", false);
        }
        "hide" => {
            let _ = commit_relay_state(|s| s.status_bar = StatusBar::Hidden);
            state.refresh_bansos_indicator();
            state.push_toast("Bansos status indicator hidden", false);
        }
        "list" => {
            let s = resolve_relay_state();
            if s.relays.is_empty() {
                state.push_toast("No saved relays", false);
            } else {
                let mut lines = vec![format!("Saved relays (status: {}):", if s.enabled { "ON" } else { "OFF" })];
                for r in &s.relays {
                    let star = if r.url == s.url { "★" } else { " " };
                    lines.push(format!("  {star} {} ({})", r.url, r.label.as_deref().unwrap_or("manual")));
                }
                push_system_note(state, lines.join("\n"));
            }
        }
        "url" | "use" => {
            let Some(url) = tokens.get(1).copied().filter(|s| !s.is_empty()) else {
                state.push_toast(format!("Usage: /bansos {sub} <https://relay-url>"), true);
                return;
            };
            let label = tokens.get(2).copied().unwrap_or("manual");
            match commit_relay_state(|s| set_relay(s, true, url, Some(label), None)) {
                Ok(next) => {
                    state.refresh_bansos_indicator();
                    state.push_toast(format!("Relay ON -> {}", next.url), false);
                }
                Err(e) => state.push_toast(e, true),
            }
        }
        "remove" => {
            let Some(url) = tokens.get(1).copied().filter(|s| !s.is_empty()) else {
                state.push_toast("Usage: /bansos remove <https://relay-url>", true);
                return;
            };
            match commit_relay_state(|s| {
                remove_relay(s, url);
                if s.url == url {
                    if let Some(first) = s.relays.first() {
                        s.url = first.url.clone();
                    } else {
                        s.url.clear();
                        s.enabled = false;
                    }
                }
            }) {
                Ok(next) => {
                    state.refresh_bansos_indicator();
                    state.push_toast(format!("Removed relay ({} left)", next.relays.len()), false);
                }
                Err(e) => state.push_toast(e, true),
            }
        }
        "refresh-models" | "models" => {
            refresh_opencode_ua().await;
            let live = refresh_catalog_cache().await;
            set_alive_catalog(models_from_cache(&live));
            let models = get_alive_catalog();
            let names: Vec<String> = models.iter().map(|m| m.def.id.clone()).collect();
            push_system_note(
                state,
                format!("Active jin-bansos free models ({}):\n  {}", models.len(), names.join("\n  ")),
            );
            state.refresh_bansos_indicator();
            state.push_toast(format!("Refreshed {} free models", models.len()), false);
        }
        "deploy" => {
            let (target, idx) = match tokens.get(1).copied() {
                Some("vercel") => ("vercel", 2),
                Some("cloudflare") | Some("cf") => ("cloudflare", 2),
                _ => ("cloudflare", 1),
            };
            let env_tok = std::env::var(if target == "vercel" { "VERCEL_TOKEN" } else { "CLOUDFLARE_API_TOKEN" }).ok();
            let tok = tokens
                .get(idx)
                .map(|s| s.to_string())
                .or(env_tok)
                .unwrap_or_default();
            if tok.trim().is_empty() {
                state.push_toast(
                    "Usage: /bansos deploy [vercel] <TOKEN> [name]",
                    true,
                );
                return;
            }
            let name = tokens
                .get(idx + 1)
                .map(|s| s.to_string())
                .unwrap_or_else(|| format!("bansos-relay-{}", chrono::Utc::now().timestamp()));
            let res = if target == "vercel" {
                deploy_vercel_relay(tok.trim(), &name, |_| {}).await.map(|u| (u, None))
            } else {
                deploy_cloudflare_relay(tok.trim(), &name, |_| {})
                    .await
                    .map(|(u, a)| (u, Some(a)))
            };
            match res {
                Ok((url, auth)) => {
                    let _ = commit_relay_state(|s| {
                        set_relay(s, true, &url, Some(&format!("deployed {name}")), auth.as_deref())
                    });
                    state.refresh_bansos_indicator();
                    push_system_note(state, format!("Deployed {target} relay -> {url}"));
                    state.push_toast(format!("Relay live: {url}"), false);
                }
                Err(e) => state.push_toast(format!("Deploy failed: {e}"), true),
            }
        }
        "warp" => {
            let wsub = tokens.get(1).copied().unwrap_or("status").to_ascii_lowercase();
            match wsub.as_str() {
                "setup" => {
                    let bin_dir = warp_engine().lock().await.bin_dir.clone();
                    match install_warp_binaries(&bin_dir, |_| {}).await {
                        Ok((wgcf, wireproxy)) => {
                            push_system_note(
                                state,
                                format!("WARP binaries ready:\n  wgcf: {}\n  wireproxy: {}", wgcf.display(), wireproxy.display()),
                            );
                            state.push_toast("WARP binaries installed", false);
                        }
                        Err(e) => state.push_toast(format!("WARP setup failed: {e}"), true),
                    }
                }
                "on" => {
                    let (ok, proxy_url, err_opt) = {
                        let mut eng = warp_engine().lock().await;
                        let ok = eng.ensure_started().await;
                        let st = eng.status();
                        (ok, st.proxy_url, st.last_error)
                    };
                    if ok {
                        let _ = commit_relay_state(|s| {
                            let mut w = s.warp.take().unwrap_or_default();
                            w.enabled = true;
                            s.warp = Some(w);
                        });
                        state.refresh_bansos_indicator();
                        state.push_toast(format!("WARP ON ({proxy_url})"), false);
                    } else {
                        state.push_toast(
                            format!("WARP start failed: {}", err_opt.unwrap_or_else(|| "unknown error".to_string())),
                            true,
                        );
                    }
                }
                "off" => {
                    warp_engine().lock().await.stop().await;
                    set_warp_auto_activated(false);
                    let _ = commit_relay_state(|s| {
                        let mut w = s.warp.take().unwrap_or_default();
                        w.enabled = false;
                        s.warp = Some(w);
                    });
                    state.refresh_bansos_indicator();
                    state.push_toast("WARP OFF", false);
                }
                "hop" => {
                    let prev_ip = warp_engine().lock().await.last_ip().map(str::to_string);
                    let res = hop_and_track(true).await;
                    state.refresh_bansos_indicator();
                    if res.ok {
                        state.push_toast(
                            format!(
                                "WARP hopped {} -> {}",
                                prev_ip.as_deref().unwrap_or("?"),
                                res.ip.as_deref().unwrap_or("?")
                            ),
                            false,
                        );
                    } else {
                        state.push_toast(
                            format!("WARP hop failed: {}", res.error.unwrap_or_default()),
                            true,
                        );
                    }
                }
                "proactive" => {
                    let mode = tokens.get(2).copied().unwrap_or("");
                    match mode {
                        "on" => {
                            let _ = commit_relay_state(|s| {
                                let mut w = s.warp.take().unwrap_or_default();
                                w.proactive = Some(true);
                                s.warp = Some(w);
                            });
                            if let Ok(mut p) = proactive_policy().lock() {
                                p.set_enabled(true);
                            }
                            state.push_toast("WARP proactive /64 rotation ON", false);
                        }
                        "off" => {
                            let _ = commit_relay_state(|s| {
                                let mut w = s.warp.take().unwrap_or_default();
                                w.proactive = Some(false);
                                s.warp = Some(w);
                            });
                            if let Ok(mut p) = proactive_policy().lock() {
                                p.set_enabled(false);
                            }
                            state.push_toast("WARP proactive /64 rotation OFF", false);
                        }
                        _ => state.push_toast("Usage: /bansos warp proactive on|off", true),
                    }
                }
                _ => {
                    let ws = warp_engine().lock().await.status();
                    push_system_note(
                        state,
                        format!(
                            "WARP status: installed={} running={} proxy={} ip={:?} hops={} burnt_today={}",
                            ws.installed, ws.running, ws.proxy_url, ws.last_ip, ws.hops, ws.burnt_blocks_today
                        ),
                    );
                }
            }
        }
        other => {
            state.push_toast(format!("Unknown /bansos subcommand: {other}"), true);
        }
    }
}

/// Emits an OSC 52 escape sequence to copy `text` to the host clipboard.
pub fn copy_osc52(text: &str) -> io::Result<()> {
    let encoded = base64::engine::general_purpose::STANDARD.encode(text.as_bytes());
    let mut stdout = io::stdout();
    write!(stdout, "\x1b]52;c;{encoded}\x07")?;
    stdout.flush()
}

fn open_diff_modal(state: &mut AppState, ctx: &RuntimeCtx) {
    ctx.refresh_git(state, true);
    state.diff_files = parse_diff_files(&state.git_diff_text);
    state.diff_conflicts = find_workspace_conflicts(state.session.workdir());
    state.diff_selected_file = 0;
    state.diff_scroll = 0;
    state.modal = ActiveModal::Diff;
    state.dirty = true;
}

fn run_external_editor_for_prompt<B: ratatui::backend::Backend + io::Write>(
    state: &mut AppState,
    terminal: &mut Terminal<B>,
    term_paused: &Arc<AtomicBool>,
) {
    let editor = std::env::var("VISUAL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| std::env::var("EDITOR").ok().filter(|s| !s.trim().is_empty()))
        .unwrap_or_else(|| {
            if std::process::Command::new("nano")
                .arg("--version")
                .output()
                .is_ok()
            {
                "nano".to_string()
            } else {
                "vi".to_string()
            }
        });

    let tmp_path = std::env::temp_dir().join(format!(
        "jin-prompt-{}-{}.md",
        std::process::id(),
        chrono::Utc::now().timestamp_millis()
    ));
    if let Err(e) = std::fs::write(&tmp_path, state.input.as_str()) {
        state.push_toast(format!("Failed to create temp prompt file: {e}"), true);
        return;
    }

    term_paused.store(true, Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(95));
    let _ = execute!(
        io::stdout(),
        DisableBracketedPaste,
        DisableMouseCapture,
        LeaveAlternateScreen
    );
    let _ = disable_raw_mode();

    let status = if let Some((prog, rest)) = editor
        .split_whitespace()
        .collect::<Vec<_>>()
        .split_first()
    {
        std::process::Command::new(prog)
            .args(rest)
            .arg(&tmp_path)
            .status()
    } else {
        Err(io::Error::new(io::ErrorKind::NotFound, "empty editor"))
    };

    let _ = enable_raw_mode();
    let _ = execute!(
        io::stdout(),
        EnterAlternateScreen,
        EnableMouseCapture,
        EnableBracketedPaste
    );
    let _ = terminal.clear();
    term_paused.store(false, Ordering::SeqCst);

    match status {
        Ok(st) if st.success() => match std::fs::read_to_string(&tmp_path) {
            Ok(edited) => {
                let trimmed = edited.trim_end_matches(['\r', '\n']).to_string();
                state.input.clear();
                state.input.insert_str(&trimmed);
                state.push_toast(
                    format!("Loaded {} chars from {}", trimmed.len(), editor),
                    false,
                );
            }
            Err(e) => state.push_toast(format!("Failed to read edited prompt: {e}"), true),
        },
        Ok(st) => state.push_toast(format!("Editor '{editor}' exited with {st}"), true),
        Err(e) => state.push_toast(format!("Could not launch editor '{editor}': {e}"), true),
    }
    let _ = std::fs::remove_file(&tmp_path);
    state.dirty = true;
}

fn load_trusted_ext_manager() -> Arc<std::sync::RwLock<jin_ext::ExtensionManager>> {
    let mut mgr = jin_ext::ExtensionManager::new();
    let _ = mgr.discover_dir_for_target(
        &JinConfig::default_extensions_dir(),
        jin_ext::ExtensionTarget::Tui,
    );
    let trust_path = JinConfig::default_home_dir().join("extensions_trust.toml");
    if let Ok(store) = jin_ext::ExtensionTrustStore::load_from(&trust_path) {
        store.apply_to(&mut mgr);
    }
    Arc::new(std::sync::RwLock::new(mgr))
}

fn load_trusted_ext_theme(name: &str, transparent_bg: bool, truecolor: bool) -> Option<crate::themes::ThemePalette> {
    let mgr = load_trusted_ext_manager();
    let guard = mgr.read().ok()?;
    let target = name.trim().to_ascii_lowercase();
    let (_, spec) = guard
        .trusted_themes()
        .into_iter()
        .find(|(_, t)| t.name.to_ascii_lowercase() == target)?;
    Some(crate::themes::ThemePalette::from_hex_colors(
        &spec.bg,
        &spec.panel_bg,
        &spec.border,
        &spec.border_focused,
        &spec.accent,
        &spec.accent_alt,
        &spec.fg,
        &spec.muted,
        &spec.tool_ok,
        &spec.tool_err,
        &spec.thinking,
        &spec.user_bg,
        transparent_bg,
        truecolor,
    ))
}

async fn reload_extension_ui_state(state: &mut AppState) {
    let mgr = load_trusted_ext_manager();
    let (ui_cfg, cmds, widgets, touch_btns, keybindings, themes) = {
        let Ok(guard) = mgr.read() else {
            return;
        };
        (
            guard.merged_ui_config(),
            guard.trusted_commands(),
            guard.trusted_widgets(),
            guard.trusted_touch_buttons(),
            guard.trusted_keybindings(),
            guard.trusted_themes(),
        )
    };

    state.ext_ui = crate::state::ExtUiOverrides {
        brand_title: ui_cfg.brand_title,
        welcome_subtitle: ui_cfg.welcome_subtitle,
        input_placeholder: ui_cfg.input_placeholder,
        status_ready: ui_cfg.status_ready,
        header_position: ui_cfg.header_position.unwrap_or_else(|| "top".into()),
        sidebar_position: ui_cfg.sidebar_position.unwrap_or_else(|| "right".into()),
        input_position: ui_cfg.input_position.unwrap_or_else(|| "bottom".into()),
        hide_default_welcome: ui_cfg.hide_default_welcome,
        modal_title_overrides: ui_cfg.modal_title_overrides,
        modal_footer_banner: ui_cfg.modal_footer_banner,
    };

    state.ext_commands = cmds
        .into_iter()
        .map(|(ext_name, c)| {
            let trimmed = c.name.trim();
            let norm = if trimmed.starts_with('/') {
                trimmed.to_string()
            } else {
                format!("/{trimmed}")
            };
            crate::state::ExtCommandItem {
                ext_name,
                name: norm,
                description: c.description,
                command: c.command,
                wasm_module: c.wasm_module,
                wasm_export: c.wasm_export,
                open_panel: c.open_panel,
                output_mode: c.output_mode,
            }
        })
        .collect();

    state.ext_touch_buttons = touch_btns
        .into_iter()
        .map(|(_, b)| crate::state::ExtTouchButtonItem {
            label: b.label,
            command: b.command,
            color_hex: b.color,
        })
        .collect();

    state.ext_keybindings = keybindings
        .into_iter()
        .map(|(_, k)| crate::state::ExtKeybindingItem {
            key: k.key,
            command: k.command,
            description: k.description,
        })
        .collect();

    let built_ext_themes: Vec<crate::state::ExtThemeItem> = themes
        .into_iter()
        .map(|(ext_name, spec)| {
            let palette = crate::themes::ThemePalette::from_hex_colors(
                &spec.bg,
                &spec.panel_bg,
                &spec.border,
                &spec.border_focused,
                &spec.accent,
                &spec.accent_alt,
                &spec.fg,
                &spec.muted,
                &spec.tool_ok,
                &spec.tool_err,
                &spec.thinking,
                &spec.user_bg,
                state.transparent_bg,
                state.term_caps.truecolor,
            );
            let is_light = crate::themes::is_hex_light(&spec.bg);
            crate::state::ExtThemeItem {
                ext_name,
                name: spec.name,
                description: spec.description,
                palette,
                is_light,
            }
        })
        .collect();
    state.ext_theme_names = built_ext_themes.iter().map(|t| t.name.clone()).collect();
    state.ext_themes = built_ext_themes;
    if let Some(ref active_custom) = state.custom_theme_name.clone() {
        if let Some(found) = state
            .ext_themes
            .iter()
            .find(|t| t.name.eq_ignore_ascii_case(active_custom))
        {
            state.custom_theme_palette = Some(found.palette);
        } else {
            state.custom_theme_palette = None;
            state.custom_theme_name = None;
        }
    }

    let wd = state.session.workdir().to_path_buf();
    let args_json = serde_json::json!({
        "provider": state.provider,
        "model": state.model,
        "workdir": wd.display().to_string(),
    })
    .to_string();

    let mut evaluated_widgets = Vec::with_capacity(widgets.len());
    for (ext_name, w) in widgets {
        let template = if w.command.is_some() || w.wasm_module.is_some() {
            match jin_ext::run_trusted_extension_command(
                Arc::clone(&mgr),
                &ext_name,
                w.command.as_deref(),
                w.wasm_module.as_deref(),
                w.wasm_export.as_deref(),
                &args_json,
                &wd,
            )
            .await
            {
                Ok(out) if !out.trim().is_empty() => out,
                _ => w.text.clone(),
            }
        } else {
            w.text.clone()
        };
        evaluated_widgets.push(crate::state::ExtWidgetItem {
            ext_name,
            id: w.id,
            slot: w.slot,
            title: w.title,
            template,
            color_hex: w.color,
            order: w.order,
        });
    }
    state.ext_widgets = evaluated_widgets;
    state.dirty = true;
}

async fn execute_extension_slash_command(
    state: &mut AppState,
    spec: &crate::state::ExtCommandItem,
    arg: &str,
    ctx: &mut RuntimeCtx,
) {
    let mgr = load_trusted_ext_manager();
    if let Some(ref panel_id) = spec.open_panel {
        let args_json = serde_json::json!({ "args": arg }).to_string();
        match jin_ext::run_trusted_extension_panel(
            mgr,
            panel_id,
            &args_json,
            state.session.workdir(),
        )
        .await
        {
            Ok((title, body)) => {
                state.ext_panel_title = title;
                state.ext_panel_body = body;
                state.ext_panel_scroll = 0;
                state.modal = ActiveModal::ExtensionPanel;
                state.dirty = true;
            }
            Err(e) => state.push_toast(format!("Extension panel error: {e}"), true),
        }
        return;
    }

    let args_json = serde_json::json!({
        "args": arg,
        "provider": state.provider,
        "model": state.model,
        "workdir": state.session.workdir().display().to_string(),
    })
    .to_string();

    match jin_ext::run_trusted_extension_command(
        mgr,
        &spec.ext_name,
        spec.command.as_deref(),
        spec.wasm_module.as_deref(),
        spec.wasm_export.as_deref(),
        &args_json,
        state.session.workdir(),
    )
    .await
    {
        Ok(out) => match spec.output_mode.trim().to_ascii_lowercase().as_str() {
            "toast" => {
                let msg = if out.trim().is_empty() {
                    format!("Ran {}", spec.name)
                } else {
                    out.lines().next().unwrap_or("").to_string()
                };
                state.push_toast(msg, false);
            }
            "panel" => {
                state.ext_panel_title = spec.name.clone();
                state.ext_panel_body = out;
                state.ext_panel_scroll = 0;
                state.modal = ActiveModal::ExtensionPanel;
                state.dirty = true;
            }
            "prompt" => {
                let cleaned = out.trim().to_string();
                if cleaned.is_empty() {
                    state.push_toast(format!("{} returned empty prompt", spec.name), true);
                } else if state.is_busy {
                    state.prompt_queue.push_back(cleaned);
                    state.push_toast(format!("Queued prompt from {}", spec.name), false);
                } else {
                    ctx.start_prompt(state, cleaned);
                }
            }
            _ => {
                let text = if out.trim().is_empty() {
                    format!("Extension command {} completed.", spec.name)
                } else {
                    out
                };
                state.session.add_system_message(&text);
                state.scroll_from_bottom = 0;
                state.unseen_while_scrolled = 0;
                state.recompute_search_matches();
                state.dirty = true;
            }
        },
        Err(e) => state.push_toast(format!("{} error: {e}", spec.name), true),
    }
}



