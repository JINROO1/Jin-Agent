//! Runtime bridges connecting trusted extensions, MCP servers (all 5 exposure
//! modes), persistent trust state (`extensions_trust.toml`), and `codemode`
//! directly into `jin_core::ToolRegistry`.

use crate::codemode::CodemodeRunner;
use crate::error::ExtError;
use crate::manager::{ExtensionManager, ExtensionToolSpec};
use crate::mcp::{McpClient, McpServerConfig, McpToolSpec};
use async_trait::async_trait;
use jin_core::{CoreError, Tool, ToolContext, ToolRegistry, ToolResult};
use jin_security::ExtensionTrustState;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, RwLock};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::process::Command;

/// Persisted trust decisions stored in `~/.jin/agent/extensions_trust.toml`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExtensionTrustStore {
    /// Map of extension name -> persisted lifecycle state.
    #[serde(default)]
    pub states: HashMap<String, ExtensionTrustState>,
    /// Optional SHA-256 directory digest pinned when an extension is trusted or installed with `--sha256`.
    #[serde(default)]
    pub hashes: HashMap<String, String>,
}

impl ExtensionTrustStore {
    /// Loads a trust store from TOML (returns empty default if missing).
    pub fn load_from(path: &Path) -> Result<Self, ExtError> {
        if !path.exists() { return Ok(Self::default()); }
        let raw = std::fs::read_to_string(path)?;
        Ok(toml::from_str(&raw)?)
    }
    /// Saves the trust store atomically to `path` with owner-only (`0600`) permissions on Unix.
    pub fn save_to(&self, path: &Path) -> Result<(), ExtError> {
        if let Some(parent) = path.parent() { std::fs::create_dir_all(parent)?; }
        let rendered = toml::to_string_pretty(self).map_err(|e| ExtError::Extension(format!("failed to serialize trust store: {e}")))?;
        let tmp = path.with_extension(format!("toml.{}.tmp", std::process::id()));
        let write_res = (|| -> std::io::Result<()> {
            use std::io::Write;
            let mut opts = std::fs::OpenOptions::new();
            opts.create(true).truncate(true).write(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                opts.mode(0o600);
            }
            let mut f = opts.open(&tmp)?;
            f.write_all(rendered.as_bytes())?;
            f.flush()
        })();
        if let Err(err) = write_res {
            let _ = std::fs::remove_file(&tmp);
            return Err(err.into());
        }
        if let Err(err) = std::fs::rename(&tmp, path) {
            let _ = std::fs::remove_file(&tmp);
            return Err(err.into());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }
    /// Replays persisted trust states onto a freshly discovered [`ExtensionManager`].
    pub fn apply_to(&self, manager: &mut ExtensionManager) {
        for (name, state) in &self.states {
            match state {
                ExtensionTrustState::Pending => {}
                ExtensionTrustState::Acknowledged => { let _ = manager.acknowledge(name, "restored from trust store"); }
                ExtensionTrustState::Trusted => { let _ = manager.acknowledge(name, "restored from trust store"); let _ = manager.trust(name, "restored from trust store"); }
                ExtensionTrustState::Killed => { let _ = manager.kill(name, "restored killed state from trust store"); }
            }
        }
    }
    /// Records the current state of `name` from `manager`.
    pub fn sync_from(&mut self, manager: &ExtensionManager, name: &str) {
        if let Some(rec) = manager.record(name) { self.states.insert(name.to_string(), rec.state); }
    }
    /// Stores a SHA-256 integrity pin for `name`.
    pub fn set_hash_pin(&mut self, name: impl Into<String>, sha256: impl Into<String>) {
        self.hashes.insert(name.into(), sha256.into());
    }
    /// Returns the pinned SHA-256 digest for `name`, if any.
    pub fn hash_pin(&self, name: &str) -> Option<&str> {
        self.hashes.get(name).map(String::as_str)
    }
}

/// Tool adapter wrapping a trusted extension tool command with live kill-switch enforcement.
pub struct ExtensionToolAdapter {
    extension_name: String,
    spec: ExtensionToolSpec,
    schema_json: Value,
    manager: Arc<RwLock<ExtensionManager>>,
}

impl ExtensionToolAdapter {
    /// Creates an adapter bound to `manager` so `ensure_trusted` is re-checked on every call.
    pub fn new(extension_name: String, spec: ExtensionToolSpec, manager: Arc<RwLock<ExtensionManager>>) -> Self {
        let schema_json = spec.schema.as_ref().and_then(|v| serde_json::to_value(v).ok()).unwrap_or_else(|| json!({ "type": "object", "properties": {} }));
        Self { extension_name, spec, schema_json, manager }
    }
}

#[async_trait]
impl Tool for ExtensionToolAdapter {
    fn name(&self) -> &str { &self.spec.name }
    fn description(&self) -> &str { &self.spec.description }
    fn schema(&self) -> Value { self.schema_json.clone() }
    async fn execute(&self, args_json: &str, ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let ext_root = {
            let guard = self.manager.read().map_err(|_| CoreError::Tool { tool: self.spec.name.clone(), message: "extension manager lock poisoned".to_string() })?;
            guard.ensure_trusted(&self.extension_name).map_err(|e| CoreError::Tool { tool: self.spec.name.clone(), message: format!("extension '{}' blocked: {e}", self.extension_name) })?;
            guard.root_dir(&self.extension_name)
        };
        let redactor = jin_security::SecretRedactor::new();
        if let Some(ref wasm_rel) = self.spec.wasm_module {
            let root = ext_root.ok_or_else(|| CoreError::Tool { tool: self.spec.name.clone(), message: format!("missing root directory for extension '{}'", self.extension_name) })?;
            let out = run_wasm_tool(&root, wasm_rel, self.spec.wasm_export.as_deref(), self.spec.wasm_fuel, args_json)
                .map_err(|e| CoreError::Tool { tool: self.spec.name.clone(), message: e })?;
            return Ok(ToolResult::text(redactor.redact(&out)));
        }
        let Some(ref command) = self.spec.command else {
            return Err(CoreError::Tool { tool: self.spec.name.clone(), message: format!("extension tool '{}' has no executable command or wasm_module declared", self.spec.name) });
        };
        let mediator = jin_security::CommandMediator::new().map_err(|e| CoreError::Tool { tool: self.spec.name.clone(), message: e.to_string() })?;
        mediator.validate_command(command).map_err(|e| CoreError::Tool { tool: self.spec.name.clone(), message: format!("extension command blocked by security policy: {e}") })?;
        let mut child = if cfg!(windows) {
            let mut c = Command::new("cmd");
            c.args(["/C", command]);
            c
        } else {
            let mut c = Command::new("sh");
            c.args(["-c", command]);
            c
        }
        .current_dir(&ctx.workdir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| CoreError::Tool { tool: self.spec.name.clone(), message: format!("failed to spawn extension command: {e}") })?;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(args_json.as_bytes()).await;
            let _ = stdin.shutdown().await;
        }
        let out = tokio::time::timeout(Duration::from_secs(30), child.wait_with_output()).await.map_err(|_| CoreError::Tool { tool: self.spec.name.clone(), message: "extension tool timed out after 30s".to_string() })?.map_err(|e| CoreError::Tool { tool: self.spec.name.clone(), message: format!("extension command failed: {e}") })?;
        let stdout = redactor.redact(&String::from_utf8_lossy(&out.stdout));
        let stderr = redactor.redact(&String::from_utf8_lossy(&out.stderr));
        if !out.status.success() {
            return Err(CoreError::Tool { tool: self.spec.name.clone(), message: format!("exit {:?}: {}{}", out.status.code(), stdout, stderr) });
        }
        Ok(ToolResult::text(if stdout.is_empty() { stderr } else { stdout }))
    }
}

/// Safely loads and executes a `.wasm` plugin module located inside `ext_root`.
pub fn run_wasm_tool(
    ext_root: &Path,
    wasm_rel: &str,
    export_name: Option<&str>,
    fuel_override: Option<u64>,
    args_json: &str,
) -> Result<String, String> {
    if wasm_rel.trim().is_empty() || wasm_rel.contains("..") || Path::new(wasm_rel).is_absolute() {
        return Err(format!("invalid wasm_module path '{wasm_rel}'"));
    }
    let wasm_path = ext_root.join(wasm_rel);
    let canon_root = std::fs::canonicalize(ext_root).map_err(|e| format!("extension root error: {e}"))?;
    let canon_wasm = std::fs::canonicalize(&wasm_path).map_err(|e| format!("missing wasm_module '{}': {e}", wasm_path.display()))?;
    if !canon_wasm.starts_with(&canon_root) {
        return Err("wasm_module path escapes extension directory".into());
    }
    let bytes = std::fs::read(&canon_wasm).map_err(|e| format!("failed to read wasm_module: {e}"))?;
    let module = crate::wasm_runtime::WasmModule::parse(&bytes)?;
    let fuel = fuel_override.unwrap_or(crate::wasm_runtime::DEFAULT_WASM_FUEL);
    let mut inst = crate::wasm_runtime::WasmInstance::new(module, fuel)?;
    inst.call_tool_json(export_name.unwrap_or("run"), args_json)
}

/// Executes a trusted extension UI panel (`[[panels]]`) and returns its redacted display text.
pub async fn run_trusted_extension_panel(
    manager: Arc<RwLock<ExtensionManager>>,
    panel_id: &str,
    args_json: &str,
    workdir: &Path,
) -> Result<(String, String), String> {
    let (ext_name, spec, root) = {
        let guard = manager.read().map_err(|_| "extension manager lock poisoned".to_string())?;
        let found = guard
            .trusted_panels()
            .into_iter()
            .find(|(_, p)| p.id == panel_id)
            .ok_or_else(|| format!("trusted extension panel '{panel_id}' not found"))?;
        guard.ensure_trusted(&found.0).map_err(|e| format!("extension '{}' blocked: {e}", found.0))?;
        let root = guard.root_dir(&found.0);
        (found.0, found.1, root)
    };
    let redactor = jin_security::SecretRedactor::new();
    if let Some(ref wasm_rel) = spec.wasm_module {
        let root = root.ok_or_else(|| format!("missing root directory for extension '{ext_name}'"))?;
        let body = run_wasm_tool(&root, wasm_rel, spec.wasm_export.as_deref(), None, args_json)?;
        return Ok((spec.title, redactor.redact(&body)));
    }
    let Some(ref command) = spec.command else {
        return Err(format!("extension panel '{}' has no command or wasm_module", spec.id));
    };
    let mediator = jin_security::CommandMediator::new().map_err(|e| e.to_string())?;
    mediator.validate_command(command).map_err(|e| format!("panel command blocked by security policy: {e}"))?;
    let mut child = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", command]);
        c
    } else {
        let mut c = Command::new("sh");
        c.args(["-c", command]);
        c
    }
    .current_dir(workdir)
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .map_err(|e| format!("failed to spawn panel command: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(args_json.as_bytes()).await;
        let _ = stdin.shutdown().await;
    }
    let out = tokio::time::timeout(Duration::from_secs(15), child.wait_with_output())
        .await
        .map_err(|_| "extension panel timed out after 15s".to_string())?
        .map_err(|e| format!("extension panel failed: {e}"))?;
    let text = if out.stdout.is_empty() {
        String::from_utf8_lossy(&out.stderr).into_owned()
    } else {
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    Ok((spec.title, redactor.redact(&text)))
}

/// Executes a trusted extension slash command (`[[commands]]`) or widget script safely.
pub async fn run_trusted_extension_command(
    manager: Arc<RwLock<ExtensionManager>>,
    ext_name: &str,
    command: Option<&str>,
    wasm_module: Option<&str>,
    wasm_export: Option<&str>,
    args_json: &str,
    workdir: &Path,
) -> Result<String, String> {
    let root = {
        let guard = manager.read().map_err(|_| "extension manager lock poisoned".to_string())?;
        guard
            .ensure_trusted(ext_name)
            .map_err(|e| format!("extension '{ext_name}' blocked: {e}"))?;
        guard.root_dir(ext_name)
    };
    let redactor = jin_security::SecretRedactor::new();
    if let Some(wasm_rel) = wasm_module {
        let r = root.ok_or_else(|| format!("missing root directory for extension '{ext_name}'"))?;
        let out = run_wasm_tool(&r, wasm_rel, wasm_export, None, args_json)?;
        return Ok(redactor.redact(&out));
    }
    let Some(cmd) = command else {
        return Ok(String::new());
    };
    let mediator = jin_security::CommandMediator::new().map_err(|e| e.to_string())?;
    mediator
        .validate_command(cmd)
        .map_err(|e| format!("extension command blocked by security policy: {e}"))?;
    let mut child = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", cmd]);
        c
    } else {
        let mut c = Command::new("sh");
        c.args(["-c", cmd]);
        c
    }
    .current_dir(workdir)
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .map_err(|e| format!("failed to spawn extension command: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(args_json.as_bytes()).await;
        let _ = stdin.shutdown().await;
    }
    let out = tokio::time::timeout(Duration::from_secs(15), child.wait_with_output())
        .await
        .map_err(|_| "extension command timed out after 15s".to_string())?
        .map_err(|e| format!("extension command failed: {e}"))?;
    let text = if out.stdout.is_empty() {
        String::from_utf8_lossy(&out.stderr).into_owned()
    } else {
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    Ok(redactor.redact(text.trim_end()))
}

/// Registers every tool declared by `Trusted` extensions into `registry`.
pub fn register_trusted_extensions(manager: Arc<RwLock<ExtensionManager>>, registry: &ToolRegistry) -> Result<Vec<String>, ExtError> {
    let tools = { manager.read().map_err(|_| ExtError::Extension("extension manager lock poisoned".to_string()))?.trusted_tools() };
    let mut registered = Vec::with_capacity(tools.len());
    for (ext_name, spec) in tools {
        let name = spec.name.clone();
        if ext_name == jin_core::bansos::BANSOS_EXTENSION_NAME
            && spec.command.is_none()
            && crate::bansos::register_native_bansos_tool(&name, Arc::clone(&manager), registry)
        {
            registered.push(name);
            continue;
        }
        registry.register(Arc::new(ExtensionToolAdapter::new(ext_name, spec, Arc::clone(&manager))));
        registered.push(name);
    }
    Ok(registered)
}

/// Tool adapter exposing a remote MCP tool inside `jin_core::ToolRegistry`.
pub struct McpToolAdapter {
    client: Arc<McpClient>,
    spec: McpToolSpec,
    registered_name: String,
    description: String,
}

impl McpToolAdapter {
    /// Creates an adapter for `spec` hosted on `client`.
    pub fn new(client: Arc<McpClient>, spec: McpToolSpec) -> Self {
        let registered_name = format!("mcp_{}_{}", client.name(), spec.name);
        let description = if spec.description.is_empty() { format!("MCP tool '{}' from server '{}'", spec.name, client.name()) } else { spec.description.clone() };
        Self { client, spec, registered_name, description }
    }
}

#[async_trait]
impl Tool for McpToolAdapter {
    fn name(&self) -> &str { &self.registered_name }
    fn description(&self) -> &str { &self.description }
    fn schema(&self) -> Value { self.spec.input_schema.clone() }
    async fn execute(&self, args_json: &str, _ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let parsed: Value = if args_json.trim().is_empty() { json!({}) } else { serde_json::from_str(args_json).map_err(|e| CoreError::Tool { tool: self.registered_name.clone(), message: format!("invalid JSON arguments: {e}") })? };
        let result = self.client.call_tool(&self.spec.name, parsed).await.map_err(|e| CoreError::Tool { tool: self.registered_name.clone(), message: e.to_string() })?;
        Ok(ToolResult::text(serde_json::to_string_pretty(&result).unwrap_or_else(|_| result.to_string())))
    }
}

/// Report summarizing tools registered from an MCP server.
#[derive(Debug, Clone, Default)]
pub struct McpRegistrationReport {
    /// Tools exposed directly to the model (`Direct`, `ModelOnly`).
    pub model_tools: Vec<String>,
    /// Tools exposed inside `codemode` (`Direct`, `ModelOnly`, `Codemode`, `Deferred`).
    pub codemode_tools: Vec<String>,
    /// Tools intentionally withheld (`Hidden`).
    pub hidden_tools: Vec<String>,
}

/// Connects to an MCP server, runs `initialize` + `tools/list`, and registers tools
/// honoring all 5 [`crate::McpExposureMode`] variants.
pub async fn register_mcp_server(config: McpServerConfig, model_registry: &ToolRegistry, codemode_registry: &ToolRegistry) -> Result<McpRegistrationReport, ExtError> {
    let client = Arc::new(McpClient::connect(config).await?);
    let _ = client.initialize().await?;
    let specs = client.list_tools().await?;
    let mut report = McpRegistrationReport::default();
    for spec in specs {
        let exposure = spec.exposure;
        let adapter = Arc::new(McpToolAdapter::new(Arc::clone(&client), spec));
        let name = adapter.name().to_string();
        if exposure.visible_to_model() { model_registry.register(Arc::clone(&adapter) as Arc<dyn Tool>); report.model_tools.push(name.clone()); }
        if exposure.available_in_codemode() { codemode_registry.register(adapter); report.codemode_tools.push(name); }
        else { report.hidden_tools.push(name); }
    }
    Ok(report)
}

#[derive(Debug, Deserialize)]
struct McpConfigFile { #[serde(default)] servers: Vec<McpServerConfig> }

/// Loads MCP server definitions from `~/.jin/agent/mcp.json`.
pub fn load_mcp_configs(path: &Path) -> Result<Vec<McpServerConfig>, ExtError> {
    if !path.exists() { return Ok(Vec::new()); }
    let raw = std::fs::read_to_string(path)?;
    if raw.trim_start().starts_with('[') { Ok(serde_json::from_str(&raw)?) } else { Ok(serde_json::from_str::<McpConfigFile>(&raw)?.servers) }
}

/// First-class `codemode` tool exposed to the LLM for parallel sandboxed JS tool scripts.
pub struct CodemodeTool { runner: Arc<CodemodeRunner> }

impl CodemodeTool {
    /// Creates a `codemode` tool backed by `runner`.
    pub fn new(runner: Arc<CodemodeRunner>) -> Self { Self { runner } }
}

#[async_trait]
impl Tool for CodemodeTool {
    fn name(&self) -> &str { "codemode" }
    fn description(&self) -> &str { "Execute a sandboxed JavaScript snippet with variables, loops, arrow functions, `await tools.<name>(args)`, and concurrent `await Promise.all([...])`." }
    fn schema(&self) -> Value {
        json!({ "type": "object", "properties": { "script": { "type": "string", "description": "JavaScript snippet to execute in the Jin Agent codemode sandbox." } }, "required": ["script"] })
    }
    async fn execute(&self, args_json: &str, ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let parsed: Value = serde_json::from_str(args_json).map_err(|e| CoreError::Tool { tool: "codemode".to_string(), message: format!("invalid JSON arguments: {e}") })?;
        let script = parsed.get("script").and_then(|v| v.as_str()).unwrap_or("").trim();
        if script.is_empty() { return Err(CoreError::Tool { tool: "codemode".to_string(), message: "missing required 'script' parameter".to_string() }); }
        let report = self.runner.execute(script, ctx).await.map_err(|e| CoreError::Tool { tool: "codemode".to_string(), message: e.to_string() })?;
        Ok(ToolResult::text(serde_json::to_string_pretty(&report).unwrap_or_else(|_| format!("{:?}", report.return_value))))
    }
}
