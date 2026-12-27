//! Native Rust `jin-bansos` extension tools & built-in package installer bridge
//! for `jin-ext`, enforcing live [`ExtensionManager`] trust and kill-switch checks.

pub use jin_core::bansos::*;

use crate::manager::ExtensionManager;
use async_trait::async_trait;
use jin_core::bansos::installer::{
    BANSOS_EXTENSION_NAME, BANSOS_EXTENSION_README, BANSOS_EXTENSION_SKILL,
    BANSOS_EXTENSION_TOML,
};
use jin_core::bansos::relay::{VERCEL_RELAY_WORKER, build_cloudflare_relay_worker};
use jin_core::{CoreError, Tool, ToolContext, ToolRegistry, ToolResult};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

/// Installs a built-in embedded extension (currently `"jin-bansos"`) into `extensions_dir`.
/// Returns `Ok(Some(dest))` if `source` matches a built-in extension, or `Ok(None)` otherwise.
pub fn install_builtin_extension(source: &str, extensions_dir: &Path) -> Result<Option<PathBuf>, String> {
    let key = source.trim().to_ascii_lowercase();
    if !matches!(key.as_str(), "jin-bansos" | "builtin:jin-bansos" | "bansos") {
        return Ok(None);
    }

    let dest = extensions_dir.join(BANSOS_EXTENSION_NAME);
    let templates = dest.join("templates");
    std::fs::create_dir_all(&templates).map_err(|e| e.to_string())?;
    std::fs::write(dest.join("extension.toml"), BANSOS_EXTENSION_TOML)
        .map_err(|e| e.to_string())?;
    std::fs::write(dest.join("README.md"), BANSOS_EXTENSION_README)
        .map_err(|e| e.to_string())?;
    std::fs::write(dest.join("SKILL.md"), BANSOS_EXTENSION_SKILL)
        .map_err(|e| e.to_string())?;
    std::fs::write(templates.join("vercel-relay.js"), VERCEL_RELAY_WORKER)
        .map_err(|e| e.to_string())?;
    std::fs::write(
        templates.join("cloudflare-worker.js"),
        build_cloudflare_relay_worker("REPLACE_WITH_RELAY_AUTH"),
    )
    .map_err(|e| e.to_string())?;

    if extensions_dir.file_name().and_then(|n| n.to_str()) == Some("extensions") {
        if let Some(home) = extensions_dir.parent() {
            let skill_dir = home.join("skills").join(BANSOS_EXTENSION_NAME);
            if std::fs::create_dir_all(&skill_dir).is_ok() {
                let _ = std::fs::write(skill_dir.join("SKILL.md"), BANSOS_EXTENSION_SKILL);
            }
        }
    }

    Ok(Some(dest))
}

fn check_trusted(manager: &Arc<RwLock<ExtensionManager>>, tool: &str) -> Result<(), CoreError> {
    let guard = manager.read().map_err(|_| CoreError::Tool {
        tool: tool.to_string(),
        message: "extension manager lock poisoned".to_string(),
    })?;
    guard
        .ensure_trusted(BANSOS_EXTENSION_NAME)
        .map_err(|e| CoreError::Tool {
            tool: tool.to_string(),
            message: format!("extension '{BANSOS_EXTENSION_NAME}' blocked: {e}"),
        })
}

/// Registers the native Rust `jin-bansos` tool matching `tool_name` into `registry`.
/// Returns `true` if `tool_name` is a known built-in `jin-bansos` tool.
pub fn register_native_bansos_tool(
    tool_name: &str,
    manager: Arc<RwLock<ExtensionManager>>,
    registry: &ToolRegistry,
) -> bool {
    let tool: Option<Arc<dyn Tool>> = match tool_name {
        "bansos_status" => Some(Arc::new(BansosStatusTool { manager })),
        "bansos_models" => Some(Arc::new(BansosModelsTool { manager })),
        "bansos_relay" => Some(Arc::new(BansosRelayTool { manager })),
        "bansos_warp" => Some(Arc::new(BansosWarpTool { manager })),
        "bansos_proxy" => Some(Arc::new(BansosProxyTool { manager })),
        _ => None,
    };
    if let Some(t) = tool {
        registry.register(t);
        true
    } else {
        false
    }
}

struct BansosStatusTool {
    manager: Arc<RwLock<ExtensionManager>>,
}

#[async_trait]
impl Tool for BansosStatusTool {
    fn name(&self) -> &str {
        "bansos_status"
    }
    fn description(&self) -> &str {
        "Inspect jin-bansos proxy, relay pool, WARP /64 hop status, and active free models."
    }
    fn schema(&self) -> Value {
        json!({ "type": "object", "properties": {} })
    }
    async fn execute(&self, _args_json: &str, _ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        check_trusted(&self.manager, self.name())?;
        Ok(ToolResult::text(full_status_summary().await))
    }
}

struct BansosModelsTool {
    manager: Arc<RwLock<ExtensionManager>>,
}

#[async_trait]
impl Tool for BansosModelsTool {
    fn name(&self) -> &str {
        "bansos_models"
    }
    fn description(&self) -> &str {
        "List or refresh live OpenCode Zen and KiloCode free models served by jin-bansos."
    }
    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "refresh": { "type": "boolean", "description": "Fetch live /zen/v1/models and gateway/models catalogs." }
            }
        })
    }
    async fn execute(&self, args_json: &str, _ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        check_trusted(&self.manager, self.name())?;
        let parsed: Value = serde_json::from_str(args_json).unwrap_or_else(|_| json!({}));
        let refresh = parsed.get("refresh").and_then(Value::as_bool).unwrap_or(false);
        let models = if refresh {
            let live_ids = refresh_catalog_cache().await;
            set_alive_catalog(models_from_cache(&live_ids));
            get_alive_catalog()
        } else {
            ensure_alive_catalog().await
        };
        let mut lines = vec![format!("jin-bansos active free models ({}):", models.len())];
        for m in models {
            lines.push(format!(
                "  {:<32} [{}] ctx={} max={} reasoning={}",
                m.def.id,
                m.source.as_str(),
                m.def.context_window,
                m.def.max_tokens,
                m.def.reasoning
            ));
        }
        Ok(ToolResult::text(lines.join("\n")))
    }
}

struct BansosRelayTool {
    manager: Arc<RwLock<ExtensionManager>>,
}

#[async_trait]
impl Tool for BansosRelayTool {
    fn name(&self) -> &str {
        "bansos_relay"
    }
    fn description(&self) -> &str {
        "Manage jin-bansos relay pool (status, list, on, off, url, use, remove, show, hide)."
    }
    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["status", "list", "on", "off", "url", "use", "remove", "show", "hide"] },
                "url": { "type": "string", "description": "Relay URL for url/use/remove actions." },
                "label": { "type": "string", "description": "Optional relay label." }
            },
            "required": ["action"]
        })
    }
    async fn execute(&self, args_json: &str, _ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        check_trusted(&self.manager, self.name())?;
        let parsed: Value = serde_json::from_str(args_json).map_err(|e| CoreError::Tool {
            tool: self.name().to_string(),
            message: format!("invalid JSON: {e}"),
        })?;
        let action = parsed.get("action").and_then(Value::as_str).unwrap_or("status");
        let url_arg = parsed.get("url").and_then(Value::as_str).unwrap_or("").trim().to_string();
        let label_arg = parsed.get("label").and_then(Value::as_str).map(str::to_string);

        let msg = match action {
            "status" | "list" => {
                let s = resolve_relay_state();
                if s.relays.is_empty() {
                    format!("Relay: {} (no saved relays)", if s.enabled { "ON" } else { "OFF" })
                } else {
                    let mut out = vec![format!("Relay: {} | active={}", if s.enabled { "ON" } else { "OFF" }, s.url)];
                    for r in &s.relays {
                        let star = if r.url == s.url { "★" } else { " " };
                        out.push(format!("  {star} {} ({})", r.url, r.label.as_deref().unwrap_or("manual")));
                    }
                    out.join("\n")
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
                })
                .map_err(|e| CoreError::Tool { tool: self.name().to_string(), message: e })?;
                if next.enabled {
                    format!("Relay ON -> {}", next.url)
                } else {
                    "No relay URL configured yet. Add one with action='url' or deploy via CLI/TUI.".to_string()
                }
            }
            "off" => {
                commit_relay_state(|s| s.enabled = false)
                    .map_err(|e| CoreError::Tool { tool: self.name().to_string(), message: e })?;
                "Relay OFF (direct egress)".to_string()
            }
            "show" => {
                commit_relay_state(|s| s.status_bar = StatusBar::Shown)
                    .map_err(|e| CoreError::Tool { tool: self.name().to_string(), message: e })?;
                "Status bar shown".to_string()
            }
            "hide" => {
                commit_relay_state(|s| s.status_bar = StatusBar::Hidden)
                    .map_err(|e| CoreError::Tool { tool: self.name().to_string(), message: e })?;
                "Status bar hidden".to_string()
            }
            "url" | "use" => {
                if url_arg.is_empty() {
                    return Err(CoreError::Tool {
                        tool: self.name().to_string(),
                        message: "missing 'url' parameter".to_string(),
                    });
                }
                let lbl = label_arg.unwrap_or_else(|| "manual".to_string());
                let next = commit_relay_state(|s| set_relay(s, true, &url_arg, Some(&lbl), None))
                    .map_err(|e| CoreError::Tool { tool: self.name().to_string(), message: e })?;
                format!("Relay ON -> {}", next.url)
            }
            "remove" => {
                if url_arg.is_empty() {
                    return Err(CoreError::Tool {
                        tool: self.name().to_string(),
                        message: "missing 'url' parameter".to_string(),
                    });
                }
                let next = commit_relay_state(|s| {
                    remove_relay(s, &url_arg);
                    if s.url == url_arg {
                        if let Some(first) = s.relays.first() {
                            s.url = first.url.clone();
                        } else {
                            s.url.clear();
                            s.enabled = false;
                        }
                    }
                })
                .map_err(|e| CoreError::Tool { tool: self.name().to_string(), message: e })?;
                format!("Removed relay '{url_arg}'. Saved relays: {}", next.relays.len())
            }
            other => {
                return Err(CoreError::Tool {
                    tool: self.name().to_string(),
                    message: format!("unknown relay action '{other}'"),
                });
            }
        };
        Ok(ToolResult::text(msg))
    }
}

struct BansosWarpTool {
    manager: Arc<RwLock<ExtensionManager>>,
}

#[async_trait]
impl Tool for BansosWarpTool {
    fn name(&self) -> &str {
        "bansos_warp"
    }
    fn description(&self) -> &str {
        "Manage jin-bansos WARP /64 IPv6 WireGuard egress (status, setup, on, off, hop, proactive_on, proactive_off)."
    }
    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["status", "setup", "on", "off", "hop", "proactive_on", "proactive_off"] }
            },
            "required": ["action"]
        })
    }
    async fn execute(&self, args_json: &str, _ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        check_trusted(&self.manager, self.name())?;
        let parsed: Value = serde_json::from_str(args_json).unwrap_or_else(|_| json!({}));
        let action = parsed.get("action").and_then(Value::as_str).unwrap_or("status");
        let msg = match action {
            "setup" => {
                let bin_dir = warp_engine().lock().await.bin_dir.clone();
                let (wgcf, wireproxy) = install_warp_binaries(&bin_dir, |_| {})
                    .await
                    .map_err(|e| CoreError::Tool {
                        tool: self.name().to_string(),
                        message: e,
                    })?;
                format!("WARP binaries installed: wgcf={}, wireproxy={}", wgcf.display(), wireproxy.display())
            }
            "on" => {
                let (started, proxy_url, err_opt) = {
                    let mut eng = warp_engine().lock().await;
                    let ok = eng.ensure_started().await;
                    let st = eng.status();
                    (ok, st.proxy_url, st.last_error)
                };
                if !started {
                    return Err(CoreError::Tool {
                        tool: self.name().to_string(),
                        message: err_opt.unwrap_or_else(|| "WARP failed to start".to_string()),
                    });
                }
                let _ = commit_relay_state(|s| {
                    let mut w = s.warp.take().unwrap_or_default();
                    w.enabled = true;
                    s.warp = Some(w);
                });
                format!("WARP ON via {proxy_url}")
            }
            "off" => {
                warp_engine().lock().await.stop().await;
                set_warp_auto_activated(false);
                let _ = commit_relay_state(|s| {
                    let mut w = s.warp.take().unwrap_or_default();
                    w.enabled = false;
                    s.warp = Some(w);
                });
                "WARP OFF".to_string()
            }
            "hop" => {
                let prev_ip = warp_engine().lock().await.last_ip().map(str::to_string);
                let res = hop_and_track(true).await;
                format!(
                    "WARP hop ok={} from={:?} to={:?} same_prefix={:?} err={:?}",
                    res.ok, prev_ip, res.ip, res.same_prefix, res.error
                )
            }
            "proactive_on" => {
                let _ = commit_relay_state(|s| {
                    let mut w = s.warp.take().unwrap_or_default();
                    w.proactive = Some(true);
                    s.warp = Some(w);
                });
                if let Ok(mut p) = proactive_policy().lock() {
                    p.set_enabled(true);
                }
                "WARP proactive /64 rotation ON".to_string()
            }
            "proactive_off" => {
                let _ = commit_relay_state(|s| {
                    let mut w = s.warp.take().unwrap_or_default();
                    w.proactive = Some(false);
                    s.warp = Some(w);
                });
                if let Ok(mut p) = proactive_policy().lock() {
                    p.set_enabled(false);
                }
                "WARP proactive /64 rotation OFF".to_string()
            }
            "status" => {
                let ws = warp_engine().lock().await.status();
                format!(
                    "installed={} running={} proxy={} ip={:?} hops={} burnt_today={}",
                    ws.installed, ws.running, ws.proxy_url, ws.last_ip, ws.hops, ws.burnt_blocks_today
                )
            }
            other => {
                return Err(CoreError::Tool {
                    tool: self.name().to_string(),
                    message: format!("unknown warp action '{other}'"),
                });
            }
        };
        Ok(ToolResult::text(msg))
    }
}

struct BansosProxyTool {
    manager: Arc<RwLock<ExtensionManager>>,
}

#[async_trait]
impl Tool for BansosProxyTool {
    fn name(&self) -> &str {
        "bansos_proxy"
    }
    fn description(&self) -> &str {
        "Start/inspect the jin-bansos local OpenAI-compatible loopback proxy and view recent debug logs."
    }
    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["status", "start", "logs"] },
                "limit": { "type": "integer", "description": "Maximum log lines when action=logs (default 25)." }
            }
        })
    }
    async fn execute(&self, args_json: &str, _ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        check_trusted(&self.manager, self.name())?;
        let parsed: Value = serde_json::from_str(args_json).unwrap_or_else(|_| json!({}));
        let action = parsed.get("action").and_then(Value::as_str).unwrap_or("status");
        let msg = match action {
            "start" => {
                let port = shared_proxy().await.map_err(|e| CoreError::Tool {
                    tool: self.name().to_string(),
                    message: e,
                })?;
                format!("jin-bansos proxy listening at http://{HOST}:{port}/v1")
            }
            "logs" => {
                let limit = parsed.get("limit").and_then(Value::as_u64).unwrap_or(25) as usize;
                let logs = recent_logs(limit);
                if logs.is_empty() {
                    "(no recent bansos logs)".to_string()
                } else {
                    logs.join("\n")
                }
            }
            _ => describe_proxy(),
        };
        Ok(ToolResult::text(msg))
    }
}
