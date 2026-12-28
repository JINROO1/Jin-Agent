//! Command-line entrypoint for Jin Agent v1.0.2 (pure Rust single binary `jin`).

mod bansos_cmd;
mod extras;

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use crossterm::terminal::{disable_raw_mode, enable_raw_mode};
use extras::{
    generate_completions, run_commit_helper, run_doctor, run_mcp_command, run_remote_ssh,
    run_repo_map, run_review, run_self_update, run_stats, run_watch,
};
use jin_core::{
    builtin_provider_presets, format_instructions_prompt, load_hierarchical_instructions,
    prune_sessions, validate_json_schema_subset, Agent, AgentConfig, AgentEvent,
    AgentSubagentRunner, JinConfig, MemoryBank, ProviderRegistry, Session, SessionManager,
    SubagentAgentTemplate, ThinkingLevel, ToolRegistry,
};
use jin_ext::{
    activate_global_skills, ensure_builtin_global_skills, install_extension_source,
    load_mcp_configs, register_mcp_server, register_trusted_extensions, CodemodeRunner,
    CodemodeTool, ExtensionManager, ExtensionTrustStore, SkillLoader,
};
use jin_rpc::{run_stdio_rpc, serve_rpc, RpcClient, RpcRuntime, AUTH_TOKEN_ENV};
use jin_security::{compute_dir_sha256, CapabilityGate, KeyringStore};
use jin_subagent::{SubagentEvent, SubagentManager};
use jin_tui::{run_tui_with_options, Keybindings, ThemeKind, TuiLaunchOptions};
use serde_json::json;
use std::io::{self, BufRead, IsTerminal, Read, Write};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use tokio::sync::{mpsc, Mutex};

/// Prints a line to stdout, returning `false` gracefully on `BrokenPipe`.
fn println_safe(line: &str) -> bool {
    let mut out = io::stdout().lock();
    writeln!(out, "{line}").is_ok()
}

/// Execution mode for the primary `jin` invocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum RunMode {
    Interactive,
    Json,
    Rpc,
}

/// CLI options for Jin Agent v1.0.2.
#[derive(Debug, Parser)]
#[command(name = "jin", version = env!("CARGO_PKG_VERSION"), about = "Jin Agent v1.0.2 rewritten in pure Rust with Neo-Terminal TUI")]
struct Cli {
    #[arg(short = 'p', long = "print")] prompt: Option<String>,
    #[arg(long = "mode", value_enum, default_value_t = RunMode::Interactive)] mode: RunMode,
    #[arg(short = 'c', long = "continue")] continue_last: bool,
    #[arg(short = 's', long = "session")] session: Option<String>,
    #[arg(long = "no-session")] no_session: bool,
    #[arg(long = "name")] name: Option<String>,
    #[arg(long = "fork")] fork: Option<String>,
    #[arg(long = "provider")] provider: Option<String>,
    #[arg(long = "model")] model: Option<String>,
    #[arg(long = "profile")] profile: Option<String>,
    #[arg(long = "tools")] tools: Option<String>,
    #[arg(long = "max-iterations")] max_iterations: Option<usize>,
    #[arg(long = "thinking")] thinking: Option<String>,
    #[arg(long = "theme")] theme: Option<String>,
    #[arg(long = "config")] config: Option<PathBuf>,
    #[arg(long = "output-schema")] output_schema: Option<PathBuf>,
    #[command(subcommand)] command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
enum Commands {
    Server { #[arg(long, default_value = "127.0.0.1:8787")] bind: String },
    Client { #[arg(long, default_value = "http://127.0.0.1:8787")] url: String, #[arg(long)] prompt: Option<String>, #[arg(long)] clear_queue: bool },
    Sessions { action: Option<String>, #[arg(long)] days: Option<u64>, #[arg(long)] max: Option<usize> },
    Tools,
    Providers,
    Extensions { action: Option<String>, name: Option<String>, #[arg(long)] sha256: Option<String> },
    Skills,
    Login { provider: Option<String> },
    Auth,
    Doctor { #[arg(long)] fix: bool },
    Stats { #[arg(long)] reset: bool },
    Commit { #[arg(long)] apply: bool },
    Review,
    Mcp { action: String, name: Option<String>, target: Option<String> },
    Watch { #[arg(long, default_value_t = 2)] interval: u64 },
    RepoMap { #[arg(long, default_value_t = 120)] max: usize },
    Remote { host: String, cmd: String },
    SelfUpdate { #[arg(long)] check: bool },
    Completions { shell: String },
    /// Manage the bundled jin-bansos free OpenCode/KiloCode proxy, relays & WARP /64 hop
    Bansos { #[arg(trailing_var_arg = true, allow_hyphen_values = true)] args: Vec<String> },
    /// Inspect built-in documentation embedded directly inside the Jin binary
    Docs { topic: Option<String>, #[arg(long)] list: bool },
}

struct RawModeGuard;
impl RawModeGuard { fn enter() -> io::Result<Self> { enable_raw_mode()?; Ok(Self) } }
impl Drop for RawModeGuard { fn drop(&mut self) { let _ = disable_raw_mode(); } }

fn default_trust_store_path() -> PathBuf { JinConfig::default_home_dir().join("extensions_trust.toml") }
fn default_mcp_config_path() -> PathBuf { JinConfig::default_home_dir().join("mcp.json") }

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let config_path = cli.config.clone().unwrap_or_else(JinConfig::default_config_path);
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut cfg = JinConfig::load_for_workdir(&config_path, &cwd).with_context(|| format!("failed to load config from {}", config_path.display()))?;

    if let Some(ref prof_name) = cli.profile {
        let Some(prof) = cfg.profiles.get(prof_name).cloned() else {
            bail!("profile '{prof_name}' not found in {}", config_path.display());
        };
        if let Some(p) = prof.provider { cfg.default_provider = p; }
        if let Some(m) = prof.model { cfg.default_model = m; }
        if let Some(t) = prof.thinking_level { cfg.thinking_level = t; }
        if let Some(temp) = prof.temperature { cfg.temperature = temp; }
        if let Some(suffix) = prof.system_prompt_suffix {
            cfg.system_prompt.push_str("\n\n");
            cfg.system_prompt.push_str(&suffix);
        }
    }

    if let Some(ref cmd) = cli.command {
        match cmd {
            Commands::Docs { topic, list } => {
                if *list || topic.as_deref().map(str::trim).unwrap_or("").is_empty() {
                    println_safe("Embedded Jin Agent documentation:");
                    for d in jin_core::list_embedded_docs() {
                        if !println_safe(&format!("  {:<12} {:<26} {}", d.alias, d.path, d.title)) {
                            return Ok(());
                        }
                    }
                    return Ok(());
                }
                let q = topic.as_deref().unwrap_or("extension");
                let Some(doc) = jin_core::get_embedded_doc(q) else {
                    bail!("unknown embedded doc '{q}' (use `jin docs --list`)");
                };
                println_safe(doc.content);
                return Ok(());
            }
            Commands::Providers => {
                let mut presets = cfg.all_providers();
                if !presets.iter().any(|p| p.id == "bansos") && jin_core::bansos::is_extension_installed() {
                    presets.push(jin_core::bansos::default_bansos_provider_preset());
                }
                if let Ok(ext_mgr) = load_extension_manager() {
                    if let Ok(guard) = ext_mgr.read() {
                        for (_, ep) in guard.trusted_providers() {
                            if !presets.iter().any(|p| p.id == ep.id) {
                                presets.push(jin_core::ProviderPreset {
                                    id: ep.id,
                                    display_name: "Extension Provider".into(),
                                    protocol: jin_core::ProviderProtocol::OpenAiCompat,
                                    base_url: ep.base_url,
                                    default_model: ep.default_model,
                                    api_key_env: ep.api_key_env,
                                    compat: jin_core::ModelCompatFlags::default(),
                                });
                            }
                        }
                    }
                }
                if presets.is_empty() {
                    presets = builtin_provider_presets();
                }
                if !println_safe(&format!("Jin Agent providers ({}):", presets.len())) { return Ok(()); }
                for p in presets {
                    if !println_safe(&format!("  {:<22} {:<14} {:<30} {}", p.id, format!("{:?}", p.protocol), p.default_model, p.api_key_env)) { return Ok(()); }
                }
                return Ok(());
            }
            Commands::Tools => {
                let memory = Arc::new(MemoryBank::new(JinConfig::default_memory_dir(), cfg.cass_endpoint.clone()));
                let subagents = Arc::new(SubagentManager::standalone());
                let registry = Arc::new(ToolRegistry::with_builtins(Arc::clone(&memory), JinConfig::default_skills_dir(), Some(subagents)));
                let codemode_pool = Arc::new(ToolRegistry::with_builtins(memory, JinConfig::default_skills_dir(), None));
                let ext_mgr = load_extension_manager()?;
                let _ = register_trusted_extensions(Arc::clone(&ext_mgr), &registry);
                let _ = register_trusted_extensions(ext_mgr, &codemode_pool);
                let runner = Arc::new(CodemodeRunner::new(codemode_pool).context("failed to initialize codemode runner")?);
                registry.register(Arc::new(CodemodeTool::new(runner)));
                let list = registry.list_tools();
                if !println_safe(&format!("Jin Agent registered tools ({}):", list.len())) { return Ok(()); }
                for (name, desc) in list { if !println_safe(&format!("  {:<20} {desc}", name)) { return Ok(()); } }
                return Ok(());
            }
            Commands::Sessions { action, days, max } => {
                let dir = JinConfig::default_sessions_dir();
                if action.as_deref() == Some("prune") {
                    let removed = prune_sessions(&dir, *days, *max)?;
                    println_safe(&format!("Pruned {removed} session file(s) from {}", dir.display()));
                    return Ok(());
                }
                let mgr = SessionManager::new(dir.clone());
                let list = mgr.list_all()?;
                if list.is_empty() { println_safe(&format!("No saved sessions under {}", dir.display())); }
                else if println_safe(&format!("Saved sessions ({}):", list.len())) {
                    for s in list { if !println_safe(&format!("  {}  {:<20}  {:>3} msgs  {}", s.id, s.name, s.messages.len(), s.workdir.display())) { break; } }
                }
                return Ok(());
            }
            Commands::Extensions { action, name, sha256 } => {
                return handle_extensions_command(action.as_deref(), name.as_deref(), sha256.as_deref());
            }
            Commands::Skills => {
                let mut loader = SkillLoader::new();
                let dir = JinConfig::default_skills_dir();
                let _ = ensure_builtin_global_skills(&dir);
                loader.load_dir(&dir)?;
                let _ = activate_global_skills(&mut loader);
                let list = loader.list();
                if list.is_empty() { println_safe(&format!("No skills found in {}", dir.display())); }
                else if println_safe(&format!("Discovered skills ({}):", list.len())) {
                    for s in list {
                        let status = if loader.is_active(&s.name) { "[active]" } else { "        " };
                        if !println_safe(&format!("  {:<20} {} {}", s.name, status, s.description)) { break; }
                    }
                }
                return Ok(());
            }
            Commands::Login { provider } => return run_login(&mut cfg, &config_path, provider.clone()),
            Commands::Auth => {
                println_safe(&format!("Keyring backend: {}", KeyringStore::detected_backend()));
                let configured: Vec<_> = cfg.all_providers().into_iter().filter(|p| cfg.resolve_api_key(p).is_some()).collect();
                if configured.is_empty() {
                    println_safe("No API keys configured yet. Run `jin login <provider>`.");
                } else {
                    for p in configured {
                        println_safe(&format!("  [OK] {:<20} ({})", p.id, p.display_name));
                    }
                }
                return Ok(());
            }
            Commands::Doctor { fix } => return run_doctor(&cfg, &config_path, *fix),
            Commands::Stats { reset } => return run_stats(*reset),
            Commands::Commit { apply } => return run_commit_helper(*apply),
            Commands::Review => return run_review(),
            Commands::Mcp { action, name, target } => {
                let memory = Arc::new(MemoryBank::new(JinConfig::default_memory_dir(), cfg.cass_endpoint.clone()));
                let tools = Arc::new(ToolRegistry::with_builtins(memory, JinConfig::default_skills_dir(), None));
                return run_mcp_command(action, name.as_deref(), target.as_deref(), &default_mcp_config_path(), tools).await;
            }
            Commands::Watch { interval } => return run_watch(*interval).await,
            Commands::RepoMap { max } => { run_repo_map(*max); return Ok(()); }
            Commands::Remote { host, cmd } => return run_remote_ssh(host, cmd),
            Commands::SelfUpdate { check } => return run_self_update(*check).await,
            Commands::Completions { shell } => {
                let script = generate_completions(shell)?;
                print!("{script}");
                return Ok(());
            }
            Commands::Bansos { args } => return bansos_cmd::run_bansos_command(args).await,
            Commands::Server { bind } => {
                let token = std::env::var(AUTH_TOKEN_ENV).unwrap_or_default();
                if token.trim().is_empty() { bail!("missing required environment variable {AUTH_TOKEN_ENV}"); }
                let (agent, session_mgr, _rx) = build_agent(&cli, &cfg, false).await?;
                eprintln!("Jin Agent server listening on http://{bind}");
                serve_rpc(bind, token, Arc::new(RpcRuntime::new(agent, session_mgr))).await?;
                return Ok(());
            }
            Commands::Client { url, prompt, clear_queue } => {
                let token = std::env::var(AUTH_TOKEN_ENV).unwrap_or_default();
                if token.trim().is_empty() { bail!("missing required environment variable {AUTH_TOKEN_ENV}"); }
                let client = RpcClient::new(url.clone(), token)?;
                let resp = if *clear_queue { client.clear_queue().await? } else if let Some(text) = prompt { client.prompt(text).await? } else { client.get_state().await? };
                println_safe(&serde_json::to_string_pretty(&resp)?);
                return Ok(());
            }
        }
    }

    let interactive = cli.mode == RunMode::Interactive && cli.prompt.is_none();
    let (mut agent, session_mgr, subagent_rx) = build_agent(&cli, &cfg, interactive).await?;
    if cli.mode == RunMode::Rpc {
        run_stdio_rpc(Arc::new(RpcRuntime::new(agent, session_mgr))).await?;
        return Ok(());
    }
    if let Some(mut prompt) = cli.prompt {
        if !io::stdin().is_terminal() {
            let mut piped = String::new();
            let _ = io::stdin().read_to_string(&mut piped);
            if !piped.trim().is_empty() {
                prompt.push_str("\n\n---\n");
                prompt.push_str(&piped);
            }
        }
        let (tx, mut rx) = mpsc::channel::<AgentEvent>(128);
        let json_mode = cli.mode == RunMode::Json;
        let printer = tokio::spawn(async move {
            let mut events = Vec::new();
            while let Some(evt) = rx.recv().await {
                if json_mode { events.push(evt); }
                else if let AgentEvent::TokenChunk { text } = evt { print!("{text}"); let _ = io::stdout().flush(); }
            }
            events
        });
        let response = agent.run_prompt(&prompt, tx, None).await?;
        let events = printer.await.unwrap_or_default();
        if let Some(ref schema_path) = cli.output_schema {
            let schema_raw = std::fs::read_to_string(schema_path)?;
            let schema: serde_json::Value = serde_json::from_str(&schema_raw)?;
            let parsed: serde_json::Value = serde_json::from_str(&response).context("response is not valid JSON for --output-schema")?;
            validate_json_schema_subset(&parsed, &schema).map_err(|e| anyhow::anyhow!("output schema validation failed: {e}"))?;
        }
        if json_mode {
            let payload = json!({ "session_id": agent.session().id.to_string(), "provider": agent.config().provider, "model": agent.config().model, "response": response, "tokens": agent.session().token_count(), "events": events });
            println_safe(&serde_json::to_string_pretty(&payload)?);
        } else { println_safe(""); }
        return Ok(());
    }

    let mut tui_cfg = cfg.clone();
    if let Some(max_it) = cli.max_iterations {
        tui_cfg.max_tool_iterations = max_it;
    }
    let prompt_suffix = {
        let base_len = tui_cfg.system_prompt.len();
        let full = agent.system_prompt();
        if full.len() > base_len {
            Some(full[base_len..].to_string())
        } else {
            None
        }
    };
    let theme = ThemeKind::from_name(cli.theme.as_deref().unwrap_or(&cfg.theme)).unwrap_or(ThemeKind::NeoTerminal);
    let keybindings = Keybindings::load_from(&JinConfig::default_home_dir().join("keybindings.toml"));
    run_tui_with_options(
        Arc::new(Mutex::new(agent)),
        session_mgr,
        theme,
        keybindings,
        TuiLaunchOptions {
            config: Some(tui_cfg),
            config_path: Some(config_path),
            subagent_rx,
            system_prompt_suffix: prompt_suffix,
        },
    )
    .await
}

fn load_extension_manager() -> Result<Arc<RwLock<ExtensionManager>>> {
    let mut mgr = ExtensionManager::new();
    mgr.discover_dir(&JinConfig::default_extensions_dir())?;
    let store = ExtensionTrustStore::load_from(&default_trust_store_path())?;
    store.apply_to(&mut mgr);
    let to_kill: Vec<(String, String)> = mgr
        .list()
        .into_iter()
        .filter_map(|(ext, state)| {
            if state != jin_security::ExtensionTrustState::Trusted {
                return None;
            }
            let pinned = store.hash_pin(&ext.manifest.name)?;
            match compute_dir_sha256(&ext.root_dir) {
                Ok(actual) if actual.eq_ignore_ascii_case(pinned) => None,
                Ok(actual) => Some((
                    ext.manifest.name.clone(),
                    format!("SHA-256 pin mismatch (expected {pinned}, got {actual})"),
                )),
                Err(e) => Some((
                    ext.manifest.name.clone(),
                    format!("failed to verify SHA-256 pin: {e}"),
                )),
            }
        })
        .collect();
    for (name, reason) in to_kill {
        eprintln!("warning: disabling extension '{name}': {reason}");
        let _ = mgr.kill(&name, &reason);
    }
    Ok(Arc::new(RwLock::new(mgr)))
}

fn handle_extensions_command(action: Option<&str>, name: Option<&str>, expected_sha: Option<&str>) -> Result<()> {
    let dir = JinConfig::default_extensions_dir();
    let trust_path = default_trust_store_path();
    if action == Some("install") {
        let Some(src) = name else { bail!("usage: jin extensions install <path-or-url|jin-bansos> [--sha256 <hex>]"); };
        if matches!(src.trim().to_ascii_lowercase().as_str(), "jin-bansos" | "builtin:jin-bansos" | "bansos") {
            let report = jin_core::bansos::install_embedded_extension(true).map_err(|e| anyhow::anyhow!(e))?;
            if let Some(want) = expected_sha {
                if !report.sha256.eq_ignore_ascii_case(want) {
                    let _ = jin_core::bansos::uninstall_embedded_extension();
                    bail!("SHA-256 mismatch: expected {want}, got {}", report.sha256);
                }
                let mut store = ExtensionTrustStore::load_from(&trust_path)?;
                store.set_hash_pin(jin_core::bansos::BANSOS_EXTENSION_NAME, report.sha256.clone());
                store.save_to(&trust_path)?;
            }
            println_safe(&format!(
                "Installed embedded jin-bansos to {} (sha256: {}, trusted: {}, provider 'bansos': {})",
                report.dest_dir.display(),
                report.sha256,
                report.trusted,
                if report.provider_registered { "registered" } else { "present" }
            ));
            return Ok(());
        }
        let dest = install_extension_source(src, &dir).map_err(|e| anyhow::anyhow!(e))?;
        let digest = compute_dir_sha256(&dest)?;
        if let Some(want) = expected_sha {
            if !digest.eq_ignore_ascii_case(want) {
                let _ = std::fs::remove_dir_all(&dest);
                bail!("SHA-256 mismatch: expected {want}, got {digest}");
            }
            let mut tmp_mgr = ExtensionManager::new();
            let _ = tmp_mgr.discover_dir(&dir);
            let ext_name = tmp_mgr
                .list()
                .into_iter()
                .find(|(ext, _)| ext.root_dir == dest)
                .map(|(ext, _)| ext.manifest.name.clone())
                .or_else(|| dest.file_name().map(|n| n.to_string_lossy().into_owned()))
                .unwrap_or_default();
            if !ext_name.is_empty() {
                let mut store = ExtensionTrustStore::load_from(&trust_path)?;
                store.set_hash_pin(ext_name, digest.clone());
                store.save_to(&trust_path)?;
            }
        }
        println_safe(&format!("Installed extension to {} (sha256: {digest})", dest.display()));
        return Ok(());
    }
    let mut mgr = ExtensionManager::new();
    mgr.discover_dir(&dir)?;
    let mut store = ExtensionTrustStore::load_from(&trust_path)?;
    store.apply_to(&mut mgr);
    if let Some(act) = action {
        let Some(target) = name else { bail!("usage: jin extensions {act} <extension-name>"); };
        match act {
            "ack" | "acknowledge" => { mgr.acknowledge(target, "acknowledged via CLI")?; store.sync_from(&mgr, target); store.save_to(&trust_path)?; println_safe(&format!("Acknowledged extension '{target}'")); }
            "trust" => {
                let digest = mgr
                    .list()
                    .into_iter()
                    .find(|(ext, _)| ext.manifest.name == target)
                    .map(|(ext, _)| compute_dir_sha256(&ext.root_dir))
                    .transpose()?;
                mgr.trust(target, "trusted via CLI")?;
                store.sync_from(&mgr, target);
                if let Some(sha) = digest {
                    store.set_hash_pin(target, sha);
                }
                store.save_to(&trust_path)?;
                println_safe(&format!("Trusted extension '{target}'"));
            }
            "kill" => { mgr.kill(target, "killed via CLI")?; store.sync_from(&mgr, target); store.save_to(&trust_path)?; println_safe(&format!("Killed extension '{target}'")); }
            other => bail!("unknown extensions action '{other}' (expected ack|trust|kill|install)"),
        }
        return Ok(());
    }
    let list = mgr.list();
    if list.is_empty() { println_safe(&format!("No extensions found in {}", dir.display())); }
    else if println_safe(&format!("Discovered extensions ({}):", list.len())) {
        for (ext, state) in list { if !println_safe(&format!("  {:<20} v{:<8} [{}]  {}", ext.manifest.name, ext.manifest.version, state, ext.manifest.description)) { break; } }
    }
    Ok(())
}

async fn build_agent(cli: &Cli, cfg: &JinConfig, with_wakeup_rx: bool) -> Result<(Agent, Option<SessionManager>, Option<mpsc::Receiver<SubagentEvent>>)> {
    let workdir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let provider = cli.provider.clone().unwrap_or_else(|| cfg.default_provider.clone());
    let model = cli.model.clone().unwrap_or_else(|| cfg.default_model.clone());
    let thinking_level = match cli.thinking.as_deref().map(str::to_ascii_lowercase).as_deref() {
        Some("off") => ThinkingLevel::Off,
        Some("low") => ThinkingLevel::Low,
        Some("medium") => ThinkingLevel::Medium,
        Some("high") => ThinkingLevel::High,
        Some(other) => bail!("invalid --thinking value '{other}' (expected off|low|medium|high)"),
        None => cfg.thinking_level,
    };
    let session_mgr = SessionManager::new(JinConfig::default_sessions_dir());
    let session = if cli.no_session { Session::ephemeral(cli.name.as_deref().unwrap_or("ephemeral"), &workdir) }
        else if let Some(ref src) = cli.fork { session_mgr.fork_to_workdir(src, cli.name.as_deref().unwrap_or("forked"), &workdir)? }
        else if let Some(ref id_or_path) = cli.session { session_mgr.load_by_id_or_path(id_or_path)? }
        else if cli.continue_last { session_mgr.load_latest_for_workdir(&workdir)? }
        else { Session::new(cli.name.as_deref().unwrap_or("default"), &workdir) };

    let mut system_prompt = cfg.effective_system_prompt(&cfg.system_prompt);
    system_prompt.push_str("\n\nSelf-Documentation: Use the built-in `self_docs` tool (`list` / `read` / `search`) to inspect Jin's embedded documentation (README.md, docs/EXTENSION_GUIDE.md, docs/USER_GUIDE.md, docs/TUI_DESIGN.md) before creating extensions, WASM plugins, custom themes, UI panels, skills, or MCP configs for Jin.");
    let home_dir = JinConfig::default_home_dir();
    let skills_dir = JinConfig::default_skills_dir();
    let _ = ensure_builtin_global_skills(&skills_dir);
    let instr_files = load_hierarchical_instructions(Some(&home_dir), &workdir);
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

    let compat = cfg.model_compat(&provider, &model);
    let agent_cfg = AgentConfig {
        provider: provider.clone(), model: model.clone(),
        max_tool_iterations: cli.max_iterations.unwrap_or(cfg.max_tool_iterations),
        temperature: cfg.temperature, thinking_level, system_prompt: system_prompt.clone(),
        compaction_threshold: cfg.compaction_threshold, compaction_keep_recent: cfg.compaction_keep_recent,
        compat: compat.clone(),
    };

    let memory = Arc::new(MemoryBank::new(JinConfig::default_memory_dir(), cfg.cass_endpoint.clone()));
    let tools = Arc::new(ToolRegistry::with_builtins(Arc::clone(&memory), skills_dir.clone(), None));
    let codemode_pool = Arc::new(ToolRegistry::with_builtins(Arc::clone(&memory), skills_dir.clone(), None));
    let ext_mgr = load_extension_manager()?;
    let _ = register_trusted_extensions(Arc::clone(&ext_mgr), &tools);
    let _ = register_trusted_extensions(ext_mgr, &codemode_pool);

    let mcp_path = default_mcp_config_path();
    match load_mcp_configs(&mcp_path) {
        Ok(mcp_servers) => {
            for srv in mcp_servers {
                if let Err(err) = register_mcp_server(srv, &tools, &codemode_pool).await {
                    eprintln!("warning: failed to connect MCP server: {err}");
                }
            }
        }
        Err(err) => {
            eprintln!("warning: failed to parse MCP config {}: {err}", mcp_path.display());
        }
    }

    let gate = Arc::new(CapabilityGate::new()?);
    let codemode_pool_ref = Arc::clone(&codemode_pool);
    let codemode_runner = Arc::new(
        CodemodeRunner::new(codemode_pool)
            .context("failed to initialize codemode runner")?
            .with_gate(Arc::clone(&gate)),
    );
    tools.register(Arc::new(CodemodeTool::new(codemode_runner)));

    if provider == "bansos" {
        jin_core::bansos::refresh_opencode_ua().await;
        let _ = jin_core::bansos::ensure_alive_catalog().await;
    }

    let providers = Arc::new(ProviderRegistry::from_config(cfg));
    let (wakeup_tx, wakeup_rx) = if with_wakeup_rx { let (tx, rx) = mpsc::channel::<SubagentEvent>(64); (Some(tx), Some(rx)) } else { (None, None) };
    let subagent_runner = Arc::new(AgentSubagentRunner::new(
        SubagentAgentTemplate { provider, model, max_tool_iterations: agent_cfg.max_tool_iterations, temperature: agent_cfg.temperature, thinking_level, system_prompt, compaction_threshold: agent_cfg.compaction_threshold, compaction_keep_recent: agent_cfg.compaction_keep_recent, compat, workdir: workdir.clone(), skills_dir },
        Arc::clone(&providers), Arc::clone(&gate), Arc::clone(&memory), Arc::clone(&tools), None,
    ));
    tools.attach_subagent_manager(Arc::new(SubagentManager::new(subagent_runner, wakeup_tx)));
    if let Some(active) = cfg.active_agent_profile() {
        tools.set_subagent_profiles(active.subagents.clone());
    }

    if let Some(ref raw_tools) = cli.tools {
        let list: Vec<String> = raw_tools.split(',').map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect();
        tools.set_active_tools(Some(list.clone()), true);
        codemode_pool_ref.set_active_tools(Some(list), true);
    } else if let Some(active) = cfg.active_agent_profile() {
        if !active.allowed_tools.is_empty() {
            tools.set_active_tools(Some(active.allowed_tools.clone()), true);
            codemode_pool_ref.set_active_tools(Some(active.allowed_tools.clone()), true);
        }
    }

    let rules = jin_core::load_rules_for_workdir(cfg, &workdir);
    let mut agent = Agent::new(agent_cfg, session, tools, providers, gate)
        .with_permission_rules(Arc::new(std::sync::RwLock::new(rules)))
        .with_hooks(cfg.hooks.clone())
        .with_auto_verify(cfg.auto_verify)
        .with_memory_bank(memory);
    let mgr_opt = if cli.no_session { None } else { agent = agent.with_session_manager(session_mgr.clone()); Some(session_mgr) };
    Ok((agent, mgr_opt, wakeup_rx))
}

fn run_login(cfg: &mut JinConfig, config_path: &PathBuf, provider_arg: Option<String>) -> Result<()> {
    let provider = match provider_arg {
        Some(p) => p,
        None => {
            print!("Provider ID (e.g. anthropic, openai, deepseek, gemini): ");
            io::stdout().flush()?;
            let mut line = String::new();
            io::stdin().lock().read_line(&mut line)?;
            let trimmed = line.trim().to_string();
            if trimmed.is_empty() { bail!("provider ID cannot be empty"); }
            trimmed
        }
    };
    let key = read_masked_secret(&format!("API key for '{provider}': "))?;
    if key.trim().is_empty() { bail!("API key cannot be empty"); }
    let store = KeyringStore::new("jin-agent", JinConfig::default_home_dir().join("keys.vault"));
    let backend = store
        .set(&provider, key.trim())
        .map_err(|e| anyhow::anyhow!("failed to store API key for '{provider}' in keyring: {e}"))?;
    cfg.remove_api_key(&provider);
    cfg.save_to(config_path)?;
    println_safe(&format!("Stored API key for '{provider}' in keyring ({backend})"));
    Ok(())
}

fn read_masked_secret(prompt: &str) -> Result<String> {
    print!("{prompt}");
    io::stdout().flush()?;
    let _raw = RawModeGuard::enter()?;
    let mut secret = String::new();
    loop {
        if let Event::Key(key) = event::read()? {
            if key.kind != KeyEventKind::Press { continue; }
            if key.modifiers.contains(KeyModifiers::CONTROL) && matches!(key.code, KeyCode::Char('c') | KeyCode::Char('C')) {
                print!("\r\n");
                io::stdout().flush()?;
                bail!("login cancelled");
            }
            if key.modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT) {
                continue;
            }
            match key.code {
                KeyCode::Enter => { print!("\r\n"); io::stdout().flush()?; break; }
                KeyCode::Backspace => { if secret.pop().is_some() { print!("\x08 \x08"); io::stdout().flush()?; } }
                KeyCode::Esc => { print!("\r\n"); io::stdout().flush()?; bail!("login cancelled"); }
                KeyCode::Char(c) => { secret.push(c); print!("*"); io::stdout().flush()?; }
                _ => {}
            }
        }
    }
    Ok(secret)
}
