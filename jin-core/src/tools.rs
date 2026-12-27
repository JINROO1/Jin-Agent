//! Dynamic tool registry and complete built-in tool suite (20 built-in + 9 subagent bridge tools).

use crate::config::{JinConfig, SubagentProfileConfig};
use crate::error::CoreError;
use crate::memory::MemoryBank;
use crate::providers::ToolSchema;
use async_trait::async_trait;
use base64::Engine;
use chrono::{Local, Utc};
use globset::{Glob, GlobSetBuilder};
use ignore::WalkBuilder;
use jin_subagent::{SubagentManager, SubagentToolRegistry, WorkflowSpec};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use uuid::Uuid;

/// Execution context passed to every tool call.
#[derive(Clone)]
pub struct ToolContext {
    /// Active working directory.
    pub workdir: PathBuf,
    /// Active session ID.
    pub session_id: Option<Uuid>,
    /// Optional interactive user-prompt callback for `ask`.
    pub ask_handler: Option<Arc<dyn AskHandler>>,
    /// Optional live line-progress channel (used by streaming tools such as `bash`).
    pub progress_tx: Option<tokio::sync::mpsc::Sender<String>>,
}

impl ToolContext {
    /// Creates a minimal execution context for `workdir`.
    pub fn for_workdir(workdir: PathBuf) -> Self {
        Self {
            workdir,
            session_id: None,
            ask_handler: None,
            progress_tx: None,
        }
    }
}

/// Callback invoked by the `ask` tool.
#[async_trait]
pub trait AskHandler: Send + Sync {
    /// Collects user input for `question`.
    async fn ask(&self, question: &str, choices: &[String]) -> Result<String, CoreError>;
}

/// Structured output returned by a tool.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolResult {
    /// Text output.
    pub output: String,
    /// Optional metadata.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<Value>,
}

impl ToolResult {
    /// Builds a plain-text result.
    pub fn text(output: impl Into<String>) -> Self {
        Self { output: output.into(), metadata: None }
    }
}

/// Trait implemented by built-in, extension, MCP, and subagent tools.
#[async_trait]
pub trait Tool: Send + Sync {
    /// Unique tool name.
    fn name(&self) -> &str;
    /// Short description.
    fn description(&self) -> &str;
    /// JSON Schema for arguments.
    fn schema(&self) -> Value;
    /// True for essential tools always enabled by default.
    fn is_essential(&self) -> bool { false }
    /// Executes the tool.
    async fn execute(&self, args_json: &str, ctx: &ToolContext) -> Result<ToolResult, CoreError>;
}

/// Todo item managed by the `todo` tool.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TodoItem {
    /// Item ID.
    pub id: usize,
    /// Item text.
    pub title: String,
    /// Status (`pending`, `in_progress`, `done`).
    pub status: String,
}

/// Dynamic thread-safe tool registry with `set_active_tools`.
pub struct ToolRegistry {
    tools: RwLock<HashMap<String, Arc<dyn Tool>>>,
    active: RwLock<Option<HashSet<String>>>,
    subagent_profiles: Arc<RwLock<Vec<SubagentProfileConfig>>>,
}

impl ToolRegistry {
    /// Creates an empty registry.
    pub fn empty() -> Self {
        Self {
            tools: RwLock::new(HashMap::new()),
            active: RwLock::new(None),
            subagent_profiles: Arc::new(RwLock::new(Vec::new())),
        }
    }

    /// Populates all 20 built-in tools plus optional 9 subagent bridge tools.
    pub fn with_builtins(memory: Arc<MemoryBank>, skills_dir: PathBuf, subagents: Option<Arc<SubagentManager>>) -> Self {
        let reg = Self::empty();
        reg.register(Arc::new(ReadTool));
        reg.register(Arc::new(WriteTool));
        reg.register(Arc::new(EditTool));
        reg.register(Arc::new(BashTool));
        reg.register(Arc::new(GrepTool));
        reg.register(Arc::new(FindTool));
        reg.register(Arc::new(LsTool));
        reg.register(Arc::new(HashlineEditTool));
        reg.register(Arc::new(AskTool));
        reg.register(Arc::new(TodoTool::default()));
        reg.register(Arc::new(WebSearchTool));
        reg.register(Arc::new(SubmitPlanTool::default()));
        reg.register(Arc::new(CurrentTimeTool));
        reg.register(Arc::new(AstGrepTool));
        reg.register(Arc::new(ManageSkillTool { skills_dir }));
        reg.register(Arc::new(RetainTool { memory: Arc::clone(&memory) }));
        reg.register(Arc::new(RecallTool { memory: Arc::clone(&memory) }));
        reg.register(Arc::new(ReflectTool { memory: Arc::clone(&memory) }));
        reg.register(Arc::new(MemoryEditTool { memory: Arc::clone(&memory) }));
        reg.register(Arc::new(LearnTool { memory }));
        reg.register(Arc::new(crate::tools_ext::WebFetchTool));
        reg.register(Arc::new(crate::tools_ext::MultiEditTool));
        reg.register(Arc::new(crate::tools_ext::DeleteFileTool));
        reg.register(Arc::new(crate::tools_ext::MoveFileTool));
        reg.register(Arc::new(crate::tools_ext::GitStatusTool));
        reg.register(Arc::new(crate::tools_ext::GitDiffTool));
        reg.register(Arc::new(crate::tools_ext::GitLogTool));
        reg.register(Arc::new(crate::tools_ext::GitCommitTool));
        reg.register(Arc::new(crate::tools_ext::SymbolOutlineTool));
        reg.register(Arc::new(crate::tools_ext::RunTestsTool));
        reg.register(Arc::new(crate::tools_ext::TermuxApiTool));
        reg.register(Arc::new(crate::self_docs::SelfDocsTool));
        if let Some(mgr) = subagents {
            for spec in SubagentToolRegistry::specs() {
                reg.register(Arc::new(SubagentBridgeTool {
                    name: spec.name,
                    description: spec.description,
                    schema: spec.schema,
                    manager: Arc::clone(&mgr),
                    profiles: Arc::clone(&reg.subagent_profiles),
                }));
            }
        }
        reg
    }

    /// Creates a registry using default `JinConfig` paths.
    pub fn default_with_subagents(subagents: Option<Arc<SubagentManager>>) -> Self {
        let memory = Arc::new(MemoryBank::new(JinConfig::default_memory_dir(), None));
        Self::with_builtins(memory, JinConfig::default_skills_dir(), subagents)
    }

    /// Registers or replaces a tool.
    pub fn register(&self, tool: Arc<dyn Tool>) {
        if let Ok(mut map) = self.tools.write() { map.insert(tool.name().to_string(), tool); }
    }

    /// Updates the active tool allowlist (`--tools`, `setActiveTools`).
    pub fn set_active_tools(&self, names: Option<Vec<String>>, include_essentials: bool) {
        if let Ok(mut active) = self.active.write() {
            *active = names.map(|list| {
                let mut set: HashSet<String> = list.into_iter().collect();
                if include_essentials {
                    if let Ok(map) = self.tools.read() {
                        for (n, t) in map.iter() { if t.is_essential() { set.insert(n.clone()); } }
                    }
                }
                set
            });
        }
    }

    /// Returns sorted active tool names.
    pub fn active_tool_names(&self) -> Vec<String> {
        let Ok(map) = self.tools.read() else { return Vec::new(); };
        let g = self.active.read().ok();
        let mut names: Vec<String> = map.keys().filter(|n| match g.as_deref() { Some(Some(s)) => s.contains(*n), _ => true }).cloned().collect();
        names.sort();
        names
    }

    /// Dynamically generates active [`ToolSchema`] definitions.
    pub fn active_schemas(&self) -> Vec<ToolSchema> {
        let Ok(map) = self.tools.read() else { return Vec::new(); };
        let g = self.active.read().ok();
        let mut out: Vec<ToolSchema> = map.values().filter(|t| match g.as_deref() { Some(Some(s)) => s.contains(t.name()), _ => true }).map(|t| ToolSchema { name: t.name().to_string(), description: t.description().to_string(), parameters: t.schema() }).collect();
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    /// Lists all registered tools.
    pub fn list_tools(&self) -> Vec<(String, String)> {
        let Ok(map) = self.tools.read() else { return Vec::new(); };
        let mut out: Vec<(String, String)> = map.iter().map(|(k, v)| (k.clone(), v.description().to_string())).collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    /// Attaches or replaces the 9 subagent bridge tools after registry creation.
    pub fn attach_subagent_manager(&self, manager: Arc<SubagentManager>) {
        for spec in SubagentToolRegistry::specs() {
            self.register(Arc::new(SubagentBridgeTool {
                name: spec.name,
                description: spec.description,
                schema: spec.schema,
                manager: Arc::clone(&manager),
                profiles: Arc::clone(&self.subagent_profiles),
            }));
        }
    }

    /// Updates configured subagent profiles used when the main agent spawns named subagents.
    pub fn set_subagent_profiles(&self, profiles: Vec<SubagentProfileConfig>) {
        if let Ok(mut guard) = self.subagent_profiles.write() {
            *guard = profiles;
        }
    }

    /// Returns a cloned handle to a registered tool by name (ignoring allowlist).
    pub fn get_tool(&self, name: &str) -> Option<Arc<dyn Tool>> {
        self.tools.read().ok().and_then(|map| map.get(name).cloned())
    }

    /// Executes an active tool by name.
    pub async fn execute(&self, name: &str, args_json: &str, ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let is_active = self.active.read().ok().and_then(|g| g.as_ref().map(|s| s.contains(name))).unwrap_or(true);
        if !is_active { return Err(CoreError::Tool { tool: name.to_string(), message: "tool is currently disabled".to_string() }); }
        let tool = self.tools.read().ok().and_then(|map| map.get(name).cloned()).ok_or_else(|| CoreError::Tool { tool: name.to_string(), message: "tool not found".to_string() })?;
        tool.execute(args_json, ctx).await
    }
}

pub(crate) fn parse_args(tool: &str, args_json: &str) -> Result<Value, CoreError> {
    if args_json.trim().is_empty() { return Ok(json!({})); }
    serde_json::from_str(args_json).map_err(|e| CoreError::Tool { tool: tool.to_string(), message: format!("invalid JSON arguments: {e}") })
}
fn resolve_path(workdir: &Path, raw: &str) -> PathBuf { let p = Path::new(raw); if p.is_absolute() { p.to_path_buf() } else { workdir.join(p) } }
fn line_hash(line: &str) -> String { let mut h = Sha256::new(); h.update(line.as_bytes()); h.finalize().iter().take(3).map(|b| format!("{b:02x}")).collect() }
fn is_image_ext(path: &Path) -> bool { path.extension().and_then(|e| e.to_str()).map(|s| matches!(s.to_ascii_lowercase().as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp")).unwrap_or(false) }

struct ReadTool;
#[async_trait]
impl Tool for ReadTool {
    fn name(&self) -> &str { "read" }
    fn description(&self) -> &str { "Read file contents with optional line range; detects and encodes images." }
    fn is_essential(&self) -> bool { true }
    fn schema(&self) -> Value { json!({ "type": "object", "properties": { "path": { "type": "string" }, "start_line": { "type": "integer" }, "end_line": { "type": "integer" }, "with_hashes": { "type": "boolean" } }, "required": ["path"] }) }
    async fn execute(&self, args_json: &str, ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let v = parse_args(self.name(), args_json)?;
        let path_str = v.get("path").and_then(|p| p.as_str()).ok_or_else(|| CoreError::Tool { tool: "read".into(), message: "missing 'path'".into() })?;
        let full = resolve_path(&ctx.workdir, path_str);
        if is_image_ext(&full) {
            let bytes = tokio::fs::read(&full).await?;
            let encoded = base64::engine::general_purpose::STANDARD.encode(&bytes);
            let ext = full.extension().and_then(|e| e.to_str()).unwrap_or("bin");
            return Ok(ToolResult { output: format!("[image: {path_str} ({} bytes, mime: image/{ext})]", bytes.len()), metadata: Some(json!({ "type": "image", "bytes": bytes.len(), "base64": encoded })) });
        }
        let content = tokio::fs::read_to_string(&full).await?;
        let start = v.get("start_line").and_then(|n| n.as_u64()).unwrap_or(1) as usize;
        let end = v.get("end_line").and_then(|n| n.as_u64()).map(|n| n as usize);
        let with_hashes = v.get("with_hashes").and_then(|b| b.as_bool()).unwrap_or(false);
        let lines: Vec<String> = content.lines().enumerate().filter(|(i, _)| { let ln = i + 1; ln >= start && end.is_none_or(|e| ln <= e) }).map(|(i, l)| if with_hashes { format!("{}:{}|{l}", i + 1, line_hash(l)) } else { format!("{:>4}| {l}", i + 1) }).collect();
        Ok(ToolResult::text(lines.join("\n")))
    }
}

struct WriteTool;
#[async_trait]
impl Tool for WriteTool {
    fn name(&self) -> &str { "write" }
    fn description(&self) -> &str { "Atomically write or create a file via temp file and rename." }
    fn is_essential(&self) -> bool { true }
    fn schema(&self) -> Value { json!({ "type": "object", "properties": { "path": { "type": "string" }, "content": { "type": "string" } }, "required": ["path", "content"] }) }
    async fn execute(&self, args_json: &str, ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let v = parse_args(self.name(), args_json)?;
        let path_str = v.get("path").and_then(|p| p.as_str()).ok_or_else(|| CoreError::Tool { tool: "write".into(), message: "missing 'path'".into() })?;
        let content = v.get("content").and_then(|c| c.as_str()).ok_or_else(|| CoreError::Tool { tool: "write".into(), message: "missing 'content'".into() })?;
        let full = resolve_path(&ctx.workdir, path_str);
        if let Some(parent) = full.parent() { tokio::fs::create_dir_all(parent).await?; }
        let tmp = full.with_extension(format!("jin_tmp_{}", Uuid::new_v4()));
        tokio::fs::write(&tmp, content).await?;
        tokio::fs::rename(&tmp, &full).await?;
        Ok(ToolResult::text(format!("Wrote {} bytes atomically to {path_str}", content.len())))
    }
}

struct EditTool;
#[async_trait]
impl Tool for EditTool {
    fn name(&self) -> &str { "edit" }
    fn description(&self) -> &str { "Replace an exact string inside a file (single or all occurrences)." }
    fn is_essential(&self) -> bool { true }
    fn schema(&self) -> Value { json!({ "type": "object", "properties": { "path": { "type": "string" }, "old": { "type": "string" }, "new": { "type": "string" }, "replace_all": { "type": "boolean" } }, "required": ["path", "old", "new"] }) }
    async fn execute(&self, args_json: &str, ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let v = parse_args(self.name(), args_json)?;
        let path_str = v.get("path").and_then(|p| p.as_str()).ok_or_else(|| CoreError::Tool { tool: "edit".into(), message: "missing 'path'".into() })?;
        let old = v.get("old").and_then(|s| s.as_str()).ok_or_else(|| CoreError::Tool { tool: "edit".into(), message: "missing 'old'".into() })?;
        let new = v.get("new").and_then(|s| s.as_str()).ok_or_else(|| CoreError::Tool { tool: "edit".into(), message: "missing 'new'".into() })?;
        let replace_all = v.get("replace_all").and_then(|b| b.as_bool()).unwrap_or(false);
        let full = resolve_path(&ctx.workdir, path_str);
        let content = tokio::fs::read_to_string(&full).await?;
        let matches = content.matches(old).count();
        if matches == 0 { return Err(CoreError::Tool { tool: "edit".into(), message: "target string not found".into() }); }
        if !replace_all && matches > 1 { return Err(CoreError::Tool { tool: "edit".into(), message: format!("target matched {matches} times; pass replace_all=true") }); }
        let updated = if replace_all { content.replace(old, new) } else { content.replacen(old, new, 1) };
        let full_clone = full.clone();
        tokio::task::spawn_blocking(move || crate::checkpoint::atomic_write_file(&full_clone, updated.as_bytes()))
            .await
            .map_err(|e| CoreError::Tool { tool: "edit".into(), message: e.to_string() })??;
        Ok(ToolResult::text(format!("Replaced {matches} occurrence(s) in {path_str}")))
    }
}

struct BgJob {
    id: String,
    command: String,
    started_at: std::time::Instant,
    output: Arc<Mutex<std::collections::VecDeque<String>>>,
    exit_code: Arc<Mutex<Option<i32>>>,
    kill_tx: Option<tokio::sync::oneshot::Sender<()>>,
}

static BG_JOBS: std::sync::OnceLock<Mutex<HashMap<String, BgJob>>> = std::sync::OnceLock::new();
static BG_JOB_SEQ: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1);

fn bg_jobs() -> &'static Mutex<HashMap<String, BgJob>> {
    BG_JOBS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn push_bg_line(buf: &Arc<Mutex<std::collections::VecDeque<String>>>, line: String) {
    if let Ok(mut guard) = buf.lock() {
        while guard.len() >= 400 {
            guard.pop_front();
        }
        guard.push_back(line);
    }
}

fn shell_command(cmd: &str, workdir: &Path) -> tokio::process::Command {
    let mut proc_cmd = if cfg!(windows) {
        let mut c = tokio::process::Command::new("cmd");
        c.args(["/C", cmd]);
        c
    } else {
        let mut c = tokio::process::Command::new("sh");
        c.args(["-c", cmd]);
        c
    };
    proc_cmd
        .current_dir(workdir)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    proc_cmd
}

struct BashTool;
#[async_trait]
impl Tool for BashTool {
    fn name(&self) -> &str { "bash" }
    fn description(&self) -> &str {
        "Execute a shell command in the working directory (supports live streaming, timeout, and background jobs via background=true or bg_action='list'|'tail'|'kill')."
    }
    fn is_essential(&self) -> bool { true }
    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "command": { "type": "string" },
                "timeout_secs": { "type": "integer", "default": 60 },
                "background": { "type": "boolean", "default": false, "description": "Spawn command in background and immediately return a job_id." },
                "bg_action": { "type": "string", "enum": ["list", "tail", "kill"], "description": "Manage background jobs started with background=true." },
                "job_id": { "type": "string", "description": "Background job ID for bg_action 'tail' or 'kill'." }
            }
        })
    }
    async fn execute(&self, args_json: &str, ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        use tokio::io::{AsyncBufReadExt, BufReader};

        let v = parse_args(self.name(), args_json)?;
        if let Some(action) = v.get("bg_action").and_then(|a| a.as_str()) {
            match action {
                "list" => {
                    let guard = bg_jobs().lock().map_err(|_| CoreError::Tool {
                        tool: "bash".into(),
                        message: "bg job lock poisoned".into(),
                    })?;
                    if guard.is_empty() {
                        return Ok(ToolResult::text("No background jobs."));
                    }
                    let mut lines: Vec<String> = guard
                        .values()
                        .map(|j| {
                            let status = match j.exit_code.lock().ok().and_then(|e| *e) {
                                Some(code) => format!("exit={code}"),
                                None => "running".to_string(),
                            };
                            format!(
                                "{} [{}] ({:.1}s): {}",
                                j.id,
                                status,
                                j.started_at.elapsed().as_secs_f64(),
                                j.command
                            )
                        })
                        .collect();
                    lines.sort();
                    return Ok(ToolResult::text(lines.join("\n")));
                }
                "tail" => {
                    let id = v.get("job_id").and_then(|s| s.as_str()).ok_or_else(|| CoreError::Tool {
                        tool: "bash".into(),
                        message: "missing 'job_id' for bg_action='tail'".into(),
                    })?;
                    let (cmd, status, tail) = {
                        let guard = bg_jobs().lock().map_err(|_| CoreError::Tool {
                            tool: "bash".into(),
                            message: "bg job lock poisoned".into(),
                        })?;
                        let job = guard.get(id).ok_or_else(|| CoreError::Tool {
                            tool: "bash".into(),
                            message: format!("unknown background job '{id}'"),
                        })?;
                        let status = match job.exit_code.lock().ok().and_then(|e| *e) {
                            Some(code) => format!("exit={code}"),
                            None => "running".to_string(),
                        };
                        let lines = job
                            .output
                            .lock()
                            .map(|dq| dq.iter().rev().take(40).cloned().collect::<Vec<_>>())
                            .unwrap_or_default()
                            .into_iter()
                            .rev()
                            .collect::<Vec<_>>()
                            .join("\n");
                        (job.command.clone(), status, lines)
                    };
                    return Ok(ToolResult::text(format!(
                        "{id} [{status}] `{cmd}`\n{tail}"
                    )));
                }
                "kill" => {
                    let id = v.get("job_id").and_then(|s| s.as_str()).ok_or_else(|| CoreError::Tool {
                        tool: "bash".into(),
                        message: "missing 'job_id' for bg_action='kill'".into(),
                    })?;
                    let kill_tx = {
                        let mut guard = bg_jobs().lock().map_err(|_| CoreError::Tool {
                            tool: "bash".into(),
                            message: "bg job lock poisoned".into(),
                        })?;
                        let job = guard.get_mut(id).ok_or_else(|| CoreError::Tool {
                            tool: "bash".into(),
                            message: format!("unknown background job '{id}'"),
                        })?;
                        job.kill_tx.take()
                    };
                    if let Some(tx) = kill_tx {
                        let _ = tx.send(());
                        return Ok(ToolResult::text(format!("Kill signal sent to {id}.")));
                    }
                    return Ok(ToolResult::text(format!("Job {id} already finished or killed.")));
                }
                other => {
                    return Err(CoreError::Tool {
                        tool: "bash".into(),
                        message: format!("unknown bg_action '{other}' (expected list|tail|kill)"),
                    });
                }
            }
        }

        let cmd = v
            .get("command")
            .and_then(|c| c.as_str())
            .ok_or_else(|| CoreError::Tool {
                tool: "bash".into(),
                message: "missing 'command'".into(),
            })?;
        let background = v.get("background").and_then(|b| b.as_bool()).unwrap_or(false);
        let timeout_secs = v.get("timeout_secs").and_then(|t| t.as_u64()).unwrap_or(60).min(300);

        if background {
            let seq = BG_JOB_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let job_id = format!("bg-{seq}");
            let mut child = shell_command(cmd, &ctx.workdir).spawn()?;
            let stdout = child.stdout.take();
            let stderr = child.stderr.take();
            let out_buf = Arc::new(Mutex::new(std::collections::VecDeque::new()));
            let exit_slot = Arc::new(Mutex::new(None));
            let (kill_tx, mut kill_rx) = tokio::sync::oneshot::channel::<()>();

            {
                let mut guard = bg_jobs().lock().map_err(|_| CoreError::Tool {
                    tool: "bash".into(),
                    message: "bg job lock poisoned".into(),
                })?;
                guard.insert(
                    job_id.clone(),
                    BgJob {
                        id: job_id.clone(),
                        command: cmd.to_string(),
                        started_at: std::time::Instant::now(),
                        output: Arc::clone(&out_buf),
                        exit_code: Arc::clone(&exit_slot),
                        kill_tx: Some(kill_tx),
                    },
                );
            }

            let out_for_stdout = Arc::clone(&out_buf);
            let out_for_stderr = Arc::clone(&out_buf);
            tokio::spawn(async move {
                let h_out = tokio::spawn(async move {
                    if let Some(s) = stdout {
                        let mut lines = BufReader::new(s).lines();
                        while let Ok(Some(line)) = lines.next_line().await {
                            push_bg_line(&out_for_stdout, line);
                        }
                    }
                });
                let h_err = tokio::spawn(async move {
                    if let Some(s) = stderr {
                        let mut lines = BufReader::new(s).lines();
                        while let Ok(Some(line)) = lines.next_line().await {
                            push_bg_line(&out_for_stderr, format!("[stderr] {line}"));
                        }
                    }
                });
                let code = tokio::select! {
                    status = child.wait() => status.ok().and_then(|s| s.code()).unwrap_or(-1),
                    _ = &mut kill_rx => {
                        let _ = child.kill().await;
                        -9
                    }
                };
                let _ = h_out.await;
                let _ = h_err.await;
                if let Ok(mut g) = exit_slot.lock() {
                    *g = Some(code);
                }
            });

            return Ok(ToolResult {
                output: format!("Started background job {job_id}: {cmd}"),
                metadata: Some(json!({ "job_id": job_id, "background": true })),
            });
        }

        let mut child = shell_command(cmd, &ctx.workdir).spawn()?;
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let ptx_out = ctx.progress_tx.clone();
        let ptx_err = ctx.progress_tx.clone();

        let out_task = tokio::spawn(async move {
            let mut acc = String::new();
            if let Some(s) = stdout {
                let mut lines = BufReader::new(s).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    if let Some(ref tx) = ptx_out {
                        let _ = tx.try_send(line.clone());
                    }
                    if acc.len() < 262_144 {
                        if !acc.is_empty() {
                            acc.push('\n');
                        }
                        acc.push_str(&line);
                    }
                }
            }
            acc
        });

        let err_task = tokio::spawn(async move {
            let mut acc = String::new();
            if let Some(s) = stderr {
                let mut lines = BufReader::new(s).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    if let Some(ref tx) = ptx_err {
                        let _ = tx.try_send(format!("[err] {line}"));
                    }
                    if acc.len() < 262_144 {
                        if !acc.is_empty() {
                            acc.push('\n');
                        }
                        acc.push_str(&line);
                    }
                }
            }
            acc
        });

        let status = match tokio::time::timeout(Duration::from_secs(timeout_secs), child.wait()).await {
            Ok(res) => res?,
            Err(_) => {
                let _ = child.kill().await;
                let _ = out_task.await;
                let _ = err_task.await;
                return Err(CoreError::Tool {
                    tool: "bash".into(),
                    message: format!("timed out after {timeout_secs}s"),
                });
            }
        };
        let stdout_str = out_task.await.unwrap_or_default();
        let stderr_str = err_task.await.unwrap_or_default();
        let code = status.code().unwrap_or(-1);
        Ok(ToolResult {
            output: format!("exit={code}\n--- stdout ---\n{stdout_str}\n--- stderr ---\n{stderr_str}"),
            metadata: Some(json!({ "exit_code": code })),
        })
    }
}

struct GrepTool;
#[async_trait]
impl Tool for GrepTool {
    fn name(&self) -> &str { "grep" }
    fn description(&self) -> &str { "Regex search across files while respecting .gitignore." }
    fn is_essential(&self) -> bool { true }
    fn schema(&self) -> Value { json!({ "type": "object", "properties": { "pattern": { "type": "string" }, "path": { "type": "string" }, "max_results": { "type": "integer", "default": 100 } }, "required": ["pattern"] }) }
    async fn execute(&self, args_json: &str, ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let v = parse_args(self.name(), args_json)?;
        let pattern = v.get("pattern").and_then(|p| p.as_str()).ok_or_else(|| CoreError::Tool { tool: "grep".into(), message: "missing 'pattern'".into() })?;
        let regex = Regex::new(pattern).map_err(|e| CoreError::Tool { tool: "grep".into(), message: format!("invalid regex: {e}") })?;
        let root = v.get("path").and_then(|p| p.as_str()).map(|p| resolve_path(&ctx.workdir, p)).unwrap_or_else(|| ctx.workdir.clone());
        let max_results = v.get("max_results").and_then(|m| m.as_u64()).unwrap_or(100) as usize;
        let workdir = ctx.workdir.clone();
        let hits = tokio::task::spawn_blocking(move || {
            let mut hits = Vec::new();
            for entry in WalkBuilder::new(&root).hidden(false).build().flatten() {
                if hits.len() >= max_results { break; }
                if !entry.file_type().is_some_and(|ft| ft.is_file()) { continue; }
                let Ok(text) = std::fs::read_to_string(entry.path()) else { continue; };
                let rel = entry.path().strip_prefix(&workdir).unwrap_or(entry.path()).display();
                for (idx, line) in text.lines().enumerate() {
                    if regex.is_match(line) {
                        hits.push(format!("{rel}:{}: {}", idx + 1, line.trim()));
                        if hits.len() >= max_results { break; }
                    }
                }
            }
            hits
        }).await.map_err(|e| CoreError::Tool { tool: "grep".into(), message: e.to_string() })?;
        Ok(ToolResult::text(if hits.is_empty() { "No matches found.".into() } else { hits.join("\n") }))
    }
}

struct FindTool;
#[async_trait]
impl Tool for FindTool {
    fn name(&self) -> &str { "find" }
    fn description(&self) -> &str { "Find files matching a glob pattern while respecting .gitignore." }
    fn is_essential(&self) -> bool { true }
    fn schema(&self) -> Value { json!({ "type": "object", "properties": { "glob": { "type": "string" }, "path": { "type": "string" }, "max_results": { "type": "integer", "default": 200 } }, "required": ["glob"] }) }
    async fn execute(&self, args_json: &str, ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let v = parse_args(self.name(), args_json)?;
        let pattern = v.get("glob").and_then(|g| g.as_str()).ok_or_else(|| CoreError::Tool { tool: "find".into(), message: "missing 'glob'".into() })?;
        let glob = Glob::new(pattern).map_err(|e| CoreError::Tool { tool: "find".into(), message: format!("invalid glob: {e}") })?;
        let mut builder = GlobSetBuilder::new();
        builder.add(glob);
        let matcher = builder.build().map_err(|e| CoreError::Tool { tool: "find".into(), message: e.to_string() })?;
        let root = v.get("path").and_then(|p| p.as_str()).map(|p| resolve_path(&ctx.workdir, p)).unwrap_or_else(|| ctx.workdir.clone());
        let max_results = v.get("max_results").and_then(|m| m.as_u64()).unwrap_or(200) as usize;
        let workdir = ctx.workdir.clone();
        let matches = tokio::task::spawn_blocking(move || {
            let mut matches = Vec::new();
            for entry in WalkBuilder::new(&root).build().flatten() {
                if matches.len() >= max_results { break; }
                let rel = entry.path().strip_prefix(&workdir).unwrap_or(entry.path());
                if matcher.is_match(rel) || entry.path().file_name().is_some_and(|n| matcher.is_match(n)) {
                    matches.push(rel.display().to_string());
                }
            }
            matches.sort();
            matches
        }).await.map_err(|e| CoreError::Tool { tool: "find".into(), message: e.to_string() })?;
        Ok(ToolResult::text(if matches.is_empty() { "No files matched.".into() } else { matches.join("\n") }))
    }
}

struct LsTool;
#[async_trait]
impl Tool for LsTool {
    fn name(&self) -> &str { "ls" }
    fn description(&self) -> &str { "List directory entries with type and size." }
    fn is_essential(&self) -> bool { true }
    fn schema(&self) -> Value { json!({ "type": "object", "properties": { "path": { "type": "string" } } }) }
    async fn execute(&self, args_json: &str, ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let v = parse_args(self.name(), args_json)?;
        let target = v.get("path").and_then(|p| p.as_str()).map(|p| resolve_path(&ctx.workdir, p)).unwrap_or_else(|| ctx.workdir.clone());
        let mut entries = tokio::fs::read_dir(&target).await?;
        let mut rows = Vec::new();
        while let Some(entry) = entries.next_entry().await? {
            let meta = entry.metadata().await?;
            rows.push(format!("{} [{}, {} B]", entry.file_name().to_string_lossy(), if meta.is_dir() { "dir" } else { "file" }, meta.len()));
        }
        rows.sort();
        Ok(ToolResult::text(rows.join("\n")))
    }
}

struct HashlineEditTool;
#[async_trait]
impl Tool for HashlineEditTool {
    fn name(&self) -> &str { "hashline_edit" }
    fn description(&self) -> &str { "Edit a specific line only if its 6-hex content hash matches." }
    fn schema(&self) -> Value { json!({ "type": "object", "properties": { "path": { "type": "string" }, "line": { "type": "integer" }, "expected_hash": { "type": "string" }, "new_content": { "type": "string" } }, "required": ["path", "line", "expected_hash", "new_content"] }) }
    async fn execute(&self, args_json: &str, ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let v = parse_args(self.name(), args_json)?;
        let path_str = v.get("path").and_then(|p| p.as_str()).ok_or_else(|| CoreError::Tool { tool: "hashline_edit".into(), message: "missing 'path'".into() })?;
        let line_no = v.get("line").and_then(|n| n.as_u64()).ok_or_else(|| CoreError::Tool { tool: "hashline_edit".into(), message: "missing 'line'".into() })? as usize;
        let expected = v.get("expected_hash").and_then(|s| s.as_str()).ok_or_else(|| CoreError::Tool { tool: "hashline_edit".into(), message: "missing 'expected_hash'".into() })?;
        let new_line = v.get("new_content").and_then(|s| s.as_str()).ok_or_else(|| CoreError::Tool { tool: "hashline_edit".into(), message: "missing 'new_content'".into() })?;
        let full = resolve_path(&ctx.workdir, path_str);
        let content = tokio::fs::read_to_string(&full).await?;
        let mut lines: Vec<&str> = content.lines().collect();
        if line_no == 0 || line_no > lines.len() { return Err(CoreError::Tool { tool: "hashline_edit".into(), message: format!("line {line_no} out of range") }); }
        let actual = line_hash(lines[line_no - 1]);
        if actual != expected { return Err(CoreError::Tool { tool: "hashline_edit".into(), message: format!("hash mismatch on line {line_no}: expected {expected}, got {actual}") }); }
        lines[line_no - 1] = new_line;
        let mut updated = lines.join("\n");
        if content.ends_with('\n') { updated.push('\n'); }
        let full_clone = full.clone();
        tokio::task::spawn_blocking(move || crate::checkpoint::atomic_write_file(&full_clone, updated.as_bytes()))
            .await
            .map_err(|e| CoreError::Tool { tool: "hashline_edit".into(), message: e.to_string() })??;
        Ok(ToolResult::text(format!("Updated line {line_no} in {path_str} (new hash: {})", line_hash(new_line))))
    }
}

struct AskTool;
#[async_trait]
impl Tool for AskTool {
    fn name(&self) -> &str { "ask" }
    fn description(&self) -> &str { "Ask the user a structured question with optional choices." }
    fn schema(&self) -> Value { json!({ "type": "object", "properties": { "question": { "type": "string" }, "choices": { "type": "array", "items": { "type": "string" } } }, "required": ["question"] }) }
    async fn execute(&self, args_json: &str, ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let v = parse_args(self.name(), args_json)?;
        let q = v.get("question").and_then(|x| x.as_str()).ok_or_else(|| CoreError::Tool { tool: "ask".into(), message: "missing 'question'".into() })?;
        let choices: Vec<String> = v.get("choices").and_then(|c| c.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
        if let Some(h) = &ctx.ask_handler { Ok(ToolResult::text(h.ask(q, &choices).await?)) }
        else { Ok(ToolResult::text(format!("[ask pending input]: {q} (choices: {})", choices.join(", ")))) }
    }
}

#[derive(Default)]
struct TodoTool { items: Mutex<Vec<TodoItem>> }
#[async_trait]
impl Tool for TodoTool {
    fn name(&self) -> &str { "todo" }
    fn description(&self) -> &str { "Manage an ordered checklist (list, add, update, clear)." }
    fn schema(&self) -> Value { json!({ "type": "object", "properties": { "action": { "type": "string", "enum": ["list", "add", "update", "clear"] }, "id": { "type": "integer" }, "title": { "type": "string" }, "status": { "type": "string", "enum": ["pending", "in_progress", "done"] } }, "required": ["action"] }) }
    async fn execute(&self, args_json: &str, _ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let v = parse_args(self.name(), args_json)?;
        let action = v.get("action").and_then(|a| a.as_str()).unwrap_or("list");
        let mut items = self.items.lock().map_err(|_| CoreError::Tool { tool: "todo".into(), message: "lock poisoned".into() })?;
        match action {
            "add" => { let id = items.last().map(|i| i.id + 1).unwrap_or(1); items.push(TodoItem { id, title: v.get("title").and_then(|t| t.as_str()).unwrap_or("Untitled").into(), status: "pending".into() }); }
            "update" => {
                let id = v.get("id").and_then(|n| n.as_u64()).unwrap_or(0) as usize;
                let item = items.iter_mut().find(|i| i.id == id).ok_or_else(|| CoreError::Tool { tool: "todo".into(), message: format!("todo {id} not found") })?;
                if let Some(st) = v.get("status").and_then(|s| s.as_str()) { item.status = st.into(); }
                if let Some(t) = v.get("title").and_then(|s| s.as_str()) { item.title = t.into(); }
            }
            "clear" => items.clear(),
            _ => {}
        }
        Ok(ToolResult::text(if items.is_empty() { "(empty todo list)".into() } else { items.iter().map(|i| format!("[{}] #{}: {}", i.status, i.id, i.title)).collect::<Vec<_>>().join("\n") }))
    }
}

struct WebSearchTool;
#[async_trait]
impl Tool for WebSearchTool {
    fn name(&self) -> &str { "web_search" }
    fn description(&self) -> &str { "Search the web via DuckDuckGo Instant Answer API." }
    fn schema(&self) -> Value { json!({ "type": "object", "properties": { "query": { "type": "string" } }, "required": ["query"] }) }
    async fn execute(&self, args_json: &str, _ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let v = parse_args(self.name(), args_json)?;
        let query = v.get("query").and_then(|q| q.as_str()).ok_or_else(|| CoreError::Tool { tool: "web_search".into(), message: "missing 'query'".into() })?;
        static HTTP_CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
        let client = HTTP_CLIENT
            .get_or_init(|| {
                reqwest::Client::builder()
                    .timeout(Duration::from_secs(15))
                    .build()
                    .unwrap_or_default()
            });
        let data: Value = client.get("https://api.duckduckgo.com/").query(&[("q", query), ("format", "json"), ("no_html", "1")]).send().await.map_err(|e| CoreError::Tool { tool: "web_search".into(), message: e.to_string() })?.json().await.map_err(|e| CoreError::Tool { tool: "web_search".into(), message: e.to_string() })?;
        let mut lines = Vec::new();
        if let Some(abs) = data.get("AbstractText").and_then(|s| s.as_str()) { if !abs.is_empty() { lines.push(abs.to_string()); } }
        if let Some(topics) = data.get("RelatedTopics").and_then(|a| a.as_array()) {
            for t in topics.iter().take(5) {
                if let Some(text) = t.get("Text").and_then(|s| s.as_str()) { lines.push(format!("- {text} ({})", t.get("FirstURL").and_then(|s| s.as_str()).unwrap_or(""))); }
            }
        }
        Ok(ToolResult::text(if lines.is_empty() { format!("No instant answers for '{query}'.") } else { lines.join("\n") }))
    }
}

#[derive(Default)]
struct SubmitPlanTool { plans: Mutex<Vec<Value>> }
#[async_trait]
impl Tool for SubmitPlanTool {
    fn name(&self) -> &str { "submit_plan" }
    fn description(&self) -> &str { "Submit a structured multi-step engineering plan." }
    fn schema(&self) -> Value { json!({ "type": "object", "properties": { "title": { "type": "string" }, "steps": { "type": "array", "items": { "type": "string" } } }, "required": ["title", "steps"] }) }
    async fn execute(&self, args_json: &str, _ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let v = parse_args(self.name(), args_json)?;
        let title = v.get("title").and_then(|t| t.as_str()).unwrap_or("Plan");
        let n = v.get("steps").and_then(|s| s.as_array()).map(|a| a.len()).unwrap_or(0);
        if let Ok(mut p) = self.plans.lock() { p.push(v.clone()); }
        Ok(ToolResult { output: format!("Plan '{title}' submitted with {n} steps."), metadata: Some(v) })
    }
}

struct CurrentTimeTool;
#[async_trait]
impl Tool for CurrentTimeTool {
    fn name(&self) -> &str { "current_time" }
    fn description(&self) -> &str { "Return current UTC and local timestamps in RFC3339 format." }
    fn schema(&self) -> Value { json!({ "type": "object", "properties": {} }) }
    async fn execute(&self, _args_json: &str, _ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        Ok(ToolResult::text(format!("UTC: {}\nLocal: {}", Utc::now().to_rfc3339(), Local::now().to_rfc3339())))
    }
}

struct AstGrepTool;
#[async_trait]
impl Tool for AstGrepTool {
    fn name(&self) -> &str { "ast_grep" }
    fn description(&self) -> &str { "Structural code pattern search supporting $VAR wildcards." }
    fn schema(&self) -> Value { json!({ "type": "object", "properties": { "pattern": { "type": "string" }, "lang": { "type": "string" }, "path": { "type": "string" } }, "required": ["pattern"] }) }
    async fn execute(&self, args_json: &str, ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let v = parse_args(self.name(), args_json)?;
        let pattern = v.get("pattern").and_then(|p| p.as_str()).ok_or_else(|| CoreError::Tool { tool: "ast_grep".into(), message: "missing 'pattern'".into() })?;
        let lang = v.get("lang").and_then(|l| l.as_str());
        let root = v.get("path").and_then(|p| p.as_str()).map(|p| resolve_path(&ctx.workdir, p)).unwrap_or_else(|| ctx.workdir.clone());
        let matches = crate::ast_match::search_dir(&root, &ctx.workdir, pattern, lang, 100);
        if matches.is_empty() {
            return Ok(ToolResult::text("No structural matches found."));
        }
        let lines: Vec<String> = matches.into_iter().map(|m| format!("{}:{}: {}", m.path, m.line, m.snippet)).collect();
        Ok(ToolResult::text(lines.join("\n")))
    }
}

struct ManageSkillTool { skills_dir: PathBuf }
#[async_trait]
impl Tool for ManageSkillTool {
    fn name(&self) -> &str { "manage_skill" }
    fn description(&self) -> &str { "List, read, or create SKILL.md knowledge packages on demand." }
    fn schema(&self) -> Value { json!({ "type": "object", "properties": { "action": { "type": "string", "enum": ["list", "read", "create"] }, "name": { "type": "string" }, "content": { "type": "string" } }, "required": ["action"] }) }
    async fn execute(&self, args_json: &str, _ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let v = parse_args(self.name(), args_json)?;
        match v.get("action").and_then(|a| a.as_str()).unwrap_or("list") {
            "list" => {
                if !self.skills_dir.exists() { return Ok(ToolResult::text("No skills directory yet.")); }
                let mut names: Vec<String> = std::fs::read_dir(&self.skills_dir)?.flatten().filter(|e| e.path().join("SKILL.md").is_file()).map(|e| e.file_name().to_string_lossy().to_string()).collect();
                names.sort();
                Ok(ToolResult::text(if names.is_empty() { "No skills installed.".into() } else { names.join("\n") }))
            }
            "read" => {
                let name = v.get("name").and_then(|n| n.as_str()).ok_or_else(|| CoreError::Tool { tool: "manage_skill".into(), message: "missing 'name'".into() })?;
                let dir = validate_skill_dir(&self.skills_dir, name)?;
                Ok(ToolResult::text(tokio::fs::read_to_string(dir.join("SKILL.md")).await?))
            }
            "create" => {
                let name = v.get("name").and_then(|n| n.as_str()).ok_or_else(|| CoreError::Tool { tool: "manage_skill".into(), message: "missing 'name'".into() })?;
                let dir = validate_skill_dir(&self.skills_dir, name)?;
                tokio::fs::create_dir_all(&dir).await?;
                let content = v.get("content").and_then(|c| c.as_str()).unwrap_or("# Skill\n").to_string();
                let target = dir.join("SKILL.md");
                tokio::task::spawn_blocking(move || crate::checkpoint::atomic_write_file(&target, content.as_bytes()))
                    .await
                    .map_err(|e| CoreError::Tool { tool: "manage_skill".into(), message: e.to_string() })??;
                Ok(ToolResult::text(format!("Created skill '{name}'.")))
            }
            other => Err(CoreError::Tool { tool: "manage_skill".into(), message: format!("unknown action '{other}'") }),
        }
    }
}

fn validate_skill_dir(skills_dir: &Path, name: &str) -> Result<PathBuf, CoreError> {
    let trimmed = name.trim();
    let valid_name = !trimmed.is_empty()
        && trimmed != "."
        && trimmed != ".."
        && !trimmed.contains(['/', '\\', '\0'])
        && !trimmed.contains("..");
    if !valid_name {
        return Err(CoreError::Tool {
            tool: "manage_skill".into(),
            message: format!("invalid skill name '{name}'"),
        });
    }
    let dir = skills_dir.join(trimmed);
    if dir.parent() != Some(skills_dir) {
        return Err(CoreError::Tool {
            tool: "manage_skill".into(),
            message: format!("skill path escapes skills directory: '{name}'"),
        });
    }
    Ok(dir)
}

fn parse_tags(v: &Value) -> Vec<String> { v.get("tags").and_then(|t| t.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default() }

struct RetainTool { memory: Arc<MemoryBank> }
#[async_trait]
impl Tool for RetainTool {
    fn name(&self) -> &str { "retain" }
    fn description(&self) -> &str { "Store a fact in the persistent Memory Bank." }
    fn schema(&self) -> Value { json!({ "type": "object", "properties": { "content": { "type": "string" }, "tags": { "type": "array", "items": { "type": "string" } }, "importance": { "type": "integer", "default": 5 } }, "required": ["content"] }) }
    async fn execute(&self, args_json: &str, _ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let v = parse_args(self.name(), args_json)?;
        let c = v.get("content").and_then(|x| x.as_str()).ok_or_else(|| CoreError::Tool { tool: "retain".into(), message: "missing 'content'".into() })?;
        Ok(ToolResult::text(format!("Retained memory {}", self.memory.retain_async(c, parse_tags(&v), v.get("importance").and_then(|n| n.as_u64()).unwrap_or(5) as u8).await?.id)))
    }
}

struct RecallTool { memory: Arc<MemoryBank> }
#[async_trait]
impl Tool for RecallTool {
    fn name(&self) -> &str { "recall" }
    fn description(&self) -> &str { "Search the Memory Bank for relevant facts and lessons." }
    fn schema(&self) -> Value { json!({ "type": "object", "properties": { "query": { "type": "string" }, "limit": { "type": "integer", "default": 10 } } }) }
    async fn execute(&self, args_json: &str, _ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let v = parse_args(self.name(), args_json)?;
        let items = self.memory.recall_async(v.get("query").and_then(|q| q.as_str()).unwrap_or(""), v.get("limit").and_then(|n| n.as_u64()).unwrap_or(10) as usize).await?;
        Ok(ToolResult::text(if items.is_empty() { "No matching memories found.".into() } else { items.iter().map(|m| format!("[{} | {:?} | imp={}] {}", m.id, m.kind, m.importance, m.content)).collect::<Vec<_>>().join("\n") }))
    }
}

struct ReflectTool { memory: Arc<MemoryBank> }
#[async_trait]
impl Tool for ReflectTool {
    fn name(&self) -> &str { "reflect" }
    fn description(&self) -> &str { "Synthesize a higher-level reflection from stored memories." }
    fn schema(&self) -> Value { json!({ "type": "object", "properties": { "topic": { "type": "string" } }, "required": ["topic"] }) }
    async fn execute(&self, args_json: &str, _ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let v = parse_args(self.name(), args_json)?;
        let t = v.get("topic").and_then(|x| x.as_str()).ok_or_else(|| CoreError::Tool { tool: "reflect".into(), message: "missing 'topic'".into() })?;
        Ok(ToolResult::text(self.memory.reflect_async(t).await?.content))
    }
}

struct MemoryEditTool { memory: Arc<MemoryBank> }
#[async_trait]
impl Tool for MemoryEditTool {
    fn name(&self) -> &str { "memory_edit" }
    fn description(&self) -> &str { "Update or delete an existing memory entry by UUID." }
    fn schema(&self) -> Value { json!({ "type": "object", "properties": { "id": { "type": "string" }, "content": { "type": "string" }, "tags": { "type": "array", "items": { "type": "string" } }, "delete": { "type": "boolean" } }, "required": ["id"] }) }
    async fn execute(&self, args_json: &str, _ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let v = parse_args(self.name(), args_json)?;
        let id = Uuid::parse_str(v.get("id").and_then(|s| s.as_str()).unwrap_or("")).map_err(|e| CoreError::Tool { tool: "memory_edit".into(), message: format!("invalid UUID: {e}") })?;
        match self.memory.edit_async(id, v.get("content").and_then(|s| s.as_str()).map(str::to_string), v.get("tags").map(|_| parse_tags(&v)), v.get("delete").and_then(|b| b.as_bool()).unwrap_or(false)).await? {
            Some(u) => Ok(ToolResult::text(format!("Updated memory {}", u.id))),
            None => Ok(ToolResult::text(format!("Deleted memory {id}"))),
        }
    }
}

struct LearnTool { memory: Arc<MemoryBank> }
#[async_trait]
impl Tool for LearnTool {
    fn name(&self) -> &str { "learn" }
    fn description(&self) -> &str { "Record a learned engineering lesson or preference." }
    fn schema(&self) -> Value { json!({ "type": "object", "properties": { "content": { "type": "string" }, "tags": { "type": "array", "items": { "type": "string" } }, "importance": { "type": "integer", "default": 7 } }, "required": ["content"] }) }
    async fn execute(&self, args_json: &str, _ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let v = parse_args(self.name(), args_json)?;
        let c = v.get("content").and_then(|x| x.as_str()).ok_or_else(|| CoreError::Tool { tool: "learn".into(), message: "missing 'content'".into() })?;
        Ok(ToolResult::text(format!("Learned lesson {}", self.memory.learn_async(c, parse_tags(&v), v.get("importance").and_then(|n| n.as_u64()).unwrap_or(7) as u8).await?.id)))
    }
}

struct SubagentBridgeTool {
    name: &'static str,
    description: &'static str,
    schema: Value,
    manager: Arc<SubagentManager>,
    profiles: Arc<RwLock<Vec<SubagentProfileConfig>>>,
}
#[async_trait]
impl Tool for SubagentBridgeTool {
    fn name(&self) -> &str { self.name }
    fn description(&self) -> &str { self.description }
    fn schema(&self) -> Value { self.schema.clone() }
    async fn execute(&self, args_json: &str, ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let v = parse_args(self.name, args_json)?;
        let parse_id = |val: &Value| Uuid::parse_str(val.get("id").and_then(|x| x.as_str()).unwrap_or("")).map_err(|e| CoreError::Tool { tool: self.name.into(), message: format!("invalid subagent UUID: {e}") });
        match self.name {
            "subagent" => {
                let raw_prompt = v.get("prompt").and_then(|p| p.as_str()).ok_or_else(|| CoreError::Tool { tool: "subagent".into(), message: "missing 'prompt'".into() })?;
                let label = v.get("name").and_then(|n| n.as_str()).unwrap_or("subagent");
                let mut inherited: Vec<String> = v.get("tools").and_then(|a| a.as_array()).map(|arr| arr.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
                let matched_profile = self
                    .profiles
                    .read()
                    .ok()
                    .and_then(|list| {
                        list.iter()
                            .find(|p| p.id.eq_ignore_ascii_case(label) || (!p.name.is_empty() && p.name.eq_ignore_ascii_case(label)))
                            .cloned()
                    });
                let prompt = if let Some(ref prof) = matched_profile {
                    if inherited.is_empty() && !prof.allowed_tools.is_empty() {
                        inherited = prof.allowed_tools.clone();
                    }
                    if prof.system_prompt.trim().is_empty() {
                        raw_prompt.to_string()
                    } else {
                        let title = if prof.name.trim().is_empty() { &prof.id } else { &prof.name };
                        format!(
                            "[Subagent Profile: {title} ({})]\n{}\n\n[Assigned Task]\n{raw_prompt}",
                            prof.id,
                            prof.system_prompt.trim()
                        )
                    }
                } else {
                    raw_prompt.to_string()
                };
                let id = self.manager.spawn(label, &prompt, inherited, ctx.session_id, None).await;
                if v.get("wait").and_then(|b| b.as_bool()).unwrap_or(false) {
                    let rec = self.manager.wait(&id, Duration::from_secs(v.get("timeout_secs").and_then(|n| n.as_u64()).unwrap_or(120))).await?;
                    Ok(ToolResult::text(serde_json::to_string_pretty(&rec).unwrap_or_else(|_| id.to_string())))
                } else { Ok(ToolResult::text(format!("Spawned background subagent {id} ({label})"))) }
            }
            "subagent_agents" => Ok(ToolResult::text(serde_json::to_string_pretty(&self.manager.list_all().await).unwrap_or_else(|_| "[]".into()))),
            "subagent_status" => Ok(ToolResult::text(serde_json::to_string_pretty(&self.manager.status(&parse_id(&v)?).await?).unwrap_or_default())),
            "subagent_steer" => { let id = parse_id(&v)?; self.manager.steer(&id, v.get("instruction").and_then(|s| s.as_str()).unwrap_or("")).await?; Ok(ToolResult::text(format!("Steered subagent {id}"))) }
            "subagent_resume" => { let id = parse_id(&v)?; self.manager.resume(&id, v.get("prompt").and_then(|s| s.as_str()).map(str::to_string)).await?; Ok(ToolResult::text(format!("Resumed subagent {id}"))) }
            "subagent_stop" => { let id = parse_id(&v)?; self.manager.stop(&id).await?; Ok(ToolResult::text(format!("Stopped subagent {id}"))) }
            "subagent_wait" => { let id = parse_id(&v)?; Ok(ToolResult::text(serde_json::to_string_pretty(&self.manager.wait(&id, Duration::from_secs(v.get("timeout_secs").and_then(|n| n.as_u64()).unwrap_or(120))).await?).unwrap_or_default())) }
            "subagent_reply" => { let id = parse_id(&v)?; self.manager.reply(&id, v.get("message").and_then(|s| s.as_str()).unwrap_or("")).await?; Ok(ToolResult::text(format!("Delivered reply to subagent {id}"))) }
            "subagent_workflow" => {
                let spec: WorkflowSpec = serde_json::from_value(v).map_err(|e| CoreError::Tool { tool: "subagent_workflow".into(), message: e.to_string() })?;
                Ok(ToolResult::text(serde_json::to_string_pretty(&self.manager.run_workflow(spec, vec![], ctx.session_id, Duration::from_secs(120)).await?).unwrap_or_default()))
            }
            _ => Err(CoreError::Tool { tool: self.name.into(), message: "unknown subagent tool".into() }),
        }
    }
}
