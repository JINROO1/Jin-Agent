//! Main async agent loop with token streaming, thinking blocks, dynamic tool
//! schema injection, security mediation, automatic compaction, and cancellation.

use crate::checkpoint::CheckpointManager;
use crate::compaction::{extract_engineering_state, CompactionReport, ContextCompactor};
use crate::config::{rule_pattern_for_sensitive, save_allow_rule_for_workdir, ModelCompatFlags, ThinkingLevel};
use crate::error::CoreError;
use crate::memory::MemoryBank;
use crate::project::{build_workspace_snapshot, detect_project_verifier, format_verification_summary};
use crate::providers::{ChatRequest, ProviderRegistry, StreamChunk};
use crate::resilience::{
    fuzzy_tool_name, is_read_only_tool, repair_tool_call_json, run_hooks, HookConfig, HookEvent,
    LoopDetector,
};
use crate::session::{ImageAttachment, Message, Role, Session, SessionManager, ToolCallRecord};
use crate::tools::{AskHandler, ToolContext, ToolRegistry};
use futures_util::future::join_all;
use jin_security::{CapabilityGate, PermissionDecision, PermissionRules, SecretRedactor};
use jin_subagent::SubagentEvent;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use tokio::sync::{mpsc, watch};

/// Runtime settings controlling an [`Agent`] instance.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentConfig {
    /// Model identifier.
    pub model: String,
    /// Provider identifier.
    pub provider: String,
    /// Maximum tool-call iterations per user turn (default 50).
    pub max_tool_iterations: usize,
    /// Sampling temperature.
    pub temperature: f32,
    /// Thinking level.
    pub thinking_level: ThinkingLevel,
    /// System prompt.
    pub system_prompt: String,
    /// Token threshold triggering automatic compaction.
    pub compaction_threshold: usize,
    /// Recent messages kept verbatim during compaction.
    pub compaction_keep_recent: usize,
    /// Model compatibility flags.
    pub compat: ModelCompatFlags,
}

impl Default for AgentConfig {
    fn default() -> Self {
        Self {
            model: "claude-sonnet-4-20250514".to_string(),
            provider: "anthropic".to_string(),
            max_tool_iterations: 0,
            temperature: 0.4,
            thinking_level: ThinkingLevel::Medium,
            system_prompt: "You are Jin Agent, a fast, precise software engineering agent written in Rust.".to_string(),
            compaction_threshold: 100_000,
            compaction_keep_recent: 6,
            compat: ModelCompatFlags::default(),
        }
    }
}

/// Real-time events streamed from [`Agent::run_prompt`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AgentEvent {
    /// New LLM iteration started.
    ThinkingStarted {
        /// 1-based iteration number.
        iteration: usize,
    },
    /// Visible response text delta.
    TokenChunk {
        /// Text delta.
        text: String,
    },
    /// Reasoning/thinking block delta.
    ThinkingChunk {
        /// Thinking delta.
        text: String,
    },
    /// Tool execution started.
    ToolExecutionStarted {
        /// Call ID.
        call_id: String,
        /// Tool name.
        tool: String,
        /// JSON arguments.
        args: String,
    },
    /// Incremental progress line streamed from a running tool (e.g. `bash`).
    ToolProgress {
        /// Call ID.
        call_id: String,
        /// Tool name.
        tool: String,
        /// Single line of live tool output.
        line: String,
    },
    /// Tool execution finished or blocked.
    ToolExecutionFinished {
        /// Call ID.
        call_id: String,
        /// Tool name.
        tool: String,
        /// Result text.
        result: String,
        /// Success flag.
        success: bool,
    },
    /// Real token usage reported by the LLM provider for the active turn.
    UsageUpdated {
        /// Prompt/input tokens processed (includes cached tokens when reported).
        input_tokens: usize,
        /// Output/completion tokens generated.
        output_tokens: usize,
    },
    /// A file was modified, created, or deleted by a tool, with a compact unified diff.
    FileChanged {
        /// File path relative to workdir (or absolute if outside).
        path: String,
        /// Tool that performed the change.
        tool: String,
        /// Added lines count.
        additions: usize,
        /// Deleted lines count.
        deletions: usize,
        /// Compact unified diff snippet.
        diff: String,
    },
    /// Automatic context compaction triggered.
    CompactionTriggered {
        /// Tokens before.
        original_tokens: usize,
        /// Tokens after.
        new_tokens: usize,
        /// Projected tool outputs count.
        projected_tools: usize,
    },
    /// Background subagent wakeup event.
    SubagentWakeup {
        /// Wakeup payload.
        event: SubagentEvent,
    },
    /// Completed one iteration.
    IterationFinished {
        /// 1-based iteration number.
        iteration: usize,
    },
    /// Prompt finished.
    Finished {
        /// Final assistant reply.
        response: String,
        /// Estimated or real total session tokens.
        total_tokens: usize,
    },
    /// Turn-ending error.
    Error {
        /// Error message.
        message: String,
    },
}

/// Decision returned by an interactive [`ApprovalHandler`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalDecision {
    /// Permit this single invocation.
    AllowOnce,
    /// Permit this tool for the rest of the current session.
    AllowSession,
    /// Permit and persist a matching rule to `<workdir>/.jin/rules.toml`.
    AlwaysAllowRule,
    /// Deny execution and report denial back to the model.
    Deny,
}

/// Metadata passed to [`ApprovalHandler::request_approval`] for sensitive actions.
#[derive(Debug, Clone)]
pub struct ApprovalRequest {
    /// Tool name requesting execution.
    pub tool: String,
    /// Short one-line summary (e.g. target path or shell command).
    pub summary: String,
    /// Full arguments JSON for detail view.
    pub detail: String,
}

/// Optional async callback authorizing sensitive tool executions (`delete_file`, `git_commit`, risky `bash`).
#[async_trait::async_trait]
pub trait ApprovalHandler: Send + Sync {
    /// Prompts the user to approve or deny a sensitive tool action.
    async fn request_approval(&self, req: ApprovalRequest) -> ApprovalDecision;
}

/// Returns `Some(ApprovalRequest)` if `(tool, args)` is considered sensitive and warrants confirmation.
pub fn sensitive_action_for(tool: &str, args: &str) -> Option<ApprovalRequest> {
    let parsed = serde_json::from_str::<serde_json::Value>(args).ok();
    match tool {
        "delete_file" => {
            let path = parsed
                .as_ref()
                .and_then(|v| v.get("path"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or("<file>");
            Some(ApprovalRequest {
                tool: tool.to_string(),
                summary: format!("Delete file: {path}"),
                detail: args.to_string(),
            })
        }
        "git_commit" => {
            let msg = parsed
                .as_ref()
                .and_then(|v| v.get("message"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or("<commit>");
            Some(ApprovalRequest {
                tool: tool.to_string(),
                summary: format!("Create git commit: {msg}"),
                detail: args.to_string(),
            })
        }
        "bash" => {
            let cmd = parsed
                .as_ref()
                .and_then(|v| v.get("command"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let lower = cmd.to_ascii_lowercase();
            let risky = ["rm -rf", "rm -r ", "git push", "git reset --hard", "git clean -f", "chmod -R", "drop table", "curl ", "wget "]
                .iter()
                .any(|m| lower.contains(m));
            if risky {
                let short: String = cmd.chars().take(72).collect();
                Some(ApprovalRequest {
                    tool: tool.to_string(),
                    summary: format!("Run shell: {short}"),
                    detail: args.to_string(),
                })
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Computes `(additions, deletions, compact_diff)` between two text snapshots.
pub fn compute_compact_diff(old: &str, new: &str, max_lines: usize) -> (usize, usize, String) {
    if old == new {
        return (0, 0, String::new());
    }
    let old_lines: Vec<&str> = if old.is_empty() { Vec::new() } else { old.lines().collect() };
    let new_lines: Vec<&str> = if new.is_empty() { Vec::new() } else { new.lines().collect() };

    let mut prefix = 0usize;
    let max_prefix = old_lines.len().min(new_lines.len());
    while prefix < max_prefix && old_lines[prefix] == new_lines[prefix] {
        prefix += 1;
    }

    let mut suffix = 0usize;
    let old_rem = old_lines.len() - prefix;
    let new_rem = new_lines.len() - prefix;
    let max_suffix = old_rem.min(new_rem);
    while suffix < max_suffix
        && old_lines[old_lines.len() - 1 - suffix] == new_lines[new_lines.len() - 1 - suffix]
    {
        suffix += 1;
    }

    let old_end = old_lines.len() - suffix;
    let new_end = new_lines.len() - suffix;
    let additions = new_end.saturating_sub(prefix);
    let deletions = old_end.saturating_sub(prefix);

    let mut diff_lines = Vec::new();
    diff_lines.push(format!("@@ -{},{} +{},{} @@", prefix + 1, deletions, prefix + 1, additions));
    if prefix > 0 {
        diff_lines.push(format!(" {}", old_lines[prefix - 1]));
    }
    for line in &old_lines[prefix..old_end] {
        diff_lines.push(format!("-{line}"));
    }
    for line in &new_lines[prefix..new_end] {
        diff_lines.push(format!("+{line}"));
    }
    if suffix > 0 {
        diff_lines.push(format!(" {}", old_lines[old_end]));
    }

    let limit = max_lines.max(4);
    if diff_lines.len() > limit {
        let hidden = diff_lines.len() - limit;
        diff_lines.truncate(limit);
        diff_lines.push(format!("… ({hidden} more lines)"));
    }
    (additions, deletions, diff_lines.join("\n"))
}

/// Maximum automatic check/lint retry cycles allowed before stopping a turn.
pub const MAX_AUTO_VERIFY_RETRIES: usize = 3;

/// Core stateful agent orchestrating sessions, providers, tools, security, and compaction.
pub struct Agent {
    config: AgentConfig,
    session: Session,
    session_manager: Option<SessionManager>,
    tool_registry: Arc<ToolRegistry>,
    provider_registry: Arc<ProviderRegistry>,
    capability_gate: Arc<CapabilityGate>,
    permission_rules: Arc<RwLock<PermissionRules>>,
    hooks: Vec<HookConfig>,
    auto_verify: bool,
    auto_workspace_context: bool,
    workspace_injected: bool,
    memory_bank: Option<Arc<MemoryBank>>,
    memory_injected: bool,
    compactor: ContextCompactor,
    ask_handler: Option<Arc<dyn AskHandler>>,
    approval_handler: Option<Arc<dyn ApprovalHandler>>,
    checkpoints: CheckpointManager,
    redactor: SecretRedactor,
    last_usage_input_tokens: Option<usize>,
    last_usage_output_tokens: usize,
}

impl Agent {
    /// Creates a new agent instance.
    pub fn new(
        config: AgentConfig,
        session: Session,
        tool_registry: Arc<ToolRegistry>,
        provider_registry: Arc<ProviderRegistry>,
        capability_gate: Arc<CapabilityGate>,
    ) -> Self {
        let compactor = ContextCompactor::new(config.compaction_threshold, config.compaction_keep_recent);
        Self {
            config,
            session,
            session_manager: None,
            tool_registry,
            provider_registry,
            capability_gate,
            permission_rules: Arc::new(RwLock::new(PermissionRules::default())),
            hooks: Vec::new(),
            auto_verify: false,
            auto_workspace_context: true,
            workspace_injected: false,
            memory_bank: None,
            memory_injected: false,
            compactor,
            ask_handler: None,
            approval_handler: None,
            checkpoints: CheckpointManager::default(),
            redactor: SecretRedactor::new(),
            last_usage_input_tokens: None,
            last_usage_output_tokens: 0,
        }
    }
    /// Attaches a [`SessionManager`] for auto-save.
    pub fn with_session_manager(mut self, manager: SessionManager) -> Self { self.session_manager = Some(manager); self }
    /// Attaches an [`AskHandler`].
    pub fn with_ask_handler(mut self, handler: Arc<dyn AskHandler>) -> Self { self.ask_handler = Some(handler); self }
    /// Attaches an optional interactive [`ApprovalHandler`].
    pub fn with_approval_handler(mut self, handler: Arc<dyn ApprovalHandler>) -> Self { self.approval_handler = Some(handler); self }
    /// Attaches persistent [`PermissionRules`].
    pub fn with_permission_rules(mut self, rules: Arc<RwLock<PermissionRules>>) -> Self { self.permission_rules = rules; self }
    /// Configures lifecycle shell hooks (`PreEdit`, `PostEdit`, `PreCommand`, `PostTurn`).
    pub fn with_hooks(mut self, hooks: Vec<HookConfig>) -> Self { self.hooks = hooks; self }
    /// Enables or disables automatic project verification (`cargo check`, `tsc`, lint) after edits.
    pub fn with_auto_verify(mut self, enabled: bool) -> Self { self.auto_verify = enabled; self }
    /// Enables or disables one-time workspace snapshot injection per session (default `true`).
    pub fn with_auto_workspace_context(mut self, enabled: bool) -> Self { self.auto_workspace_context = enabled; self }
    /// Attaches a [`MemoryBank`] for automatic project memory recall on new sessions.
    pub fn with_memory_bank(mut self, memory: Arc<MemoryBank>) -> Self { self.memory_bank = Some(memory); self }

    /// Runs a user prompt through the streaming tool-execution loop.
    pub async fn run_prompt(
        &mut self,
        prompt: &str,
        tx: mpsc::Sender<AgentEvent>,
        cancel_rx: Option<watch::Receiver<bool>>,
    ) -> Result<String, CoreError> {
        self.run_prompt_with_attachments(prompt, Vec::new(), tx, cancel_rx).await
    }

    /// Runs a user prompt with optional multimodal image attachments.
    pub async fn run_prompt_with_attachments(
        &mut self,
        prompt: &str,
        attachments: Vec<ImageAttachment>,
        tx: mpsc::Sender<AgentEvent>,
        cancel_rx: Option<watch::Receiver<bool>>,
    ) -> Result<String, CoreError> {
        let sanitized_prompt = self.redactor.redact(prompt);
        self.session.auto_title_if_untitled(&sanitized_prompt);
        self.session.add_user_message_with_attachments(&sanitized_prompt, attachments);
        self.checkpoints.begin_turn(sanitized_prompt.chars().take(40).collect::<String>());
        let mut loop_detector = LoopDetector::default();
        self.auto_save();

        let mut turn_system_prompt = self.config.system_prompt.clone();
        if self.auto_workspace_context && !self.workspace_injected {
            self.workspace_injected = true;
            let snapshot = build_workspace_snapshot(self.session.workdir(), 24);
            if !snapshot.is_empty() {
                turn_system_prompt.push_str("\n\n");
                turn_system_prompt.push_str(&snapshot);
            }
        }
        if !self.memory_injected {
            self.memory_injected = true;
            if let Some(ref bank) = self.memory_bank {
                let query: String = sanitized_prompt
                    .split_whitespace()
                    .take(8)
                    .collect::<Vec<_>>()
                    .join(" ");
                let hits = bank.recall(&query, 3).unwrap_or_default();
                if !hits.is_empty() {
                    turn_system_prompt.push_str("\n\nRelevant recalled project memories:");
                    for m in hits {
                        turn_system_prompt.push_str(&format!("\n- [{}] {}", m.tags.join(", "), m.content));
                    }
                }
            }
        }

        let mut iteration = 0usize;
        let mut edited_any_file = false;
        let mut verified_after_last_edit = false;
        let mut auto_verify_attempts = 0usize;
        let final_response: String;

        loop {
            if cancel_rx.as_ref().is_some_and(|rx| *rx.borrow()) {
                self.checkpoints.commit_turn();
                return Err(CoreError::Cancelled);
            }
            iteration += 1;
            if self.config.max_tool_iterations > 0 && iteration > self.config.max_tool_iterations {
                let err = CoreError::MaxIterations(self.config.max_tool_iterations);
                let _ = tx.send(AgentEvent::Error { message: err.to_string() }).await;
                self.checkpoints.commit_turn();
                return Err(err);
            }
            let _ = tx.send(AgentEvent::ThinkingStarted { iteration }).await;
            let active_tokens = self.effective_context_tokens();
            if self.compactor.should_compact_with_tokens(active_tokens) {
                let report = self.compact_smart().await;
                self.last_usage_input_tokens = None;
                let _ = tx.send(AgentEvent::CompactionTriggered { original_tokens: active_tokens.max(report.original_tokens), new_tokens: report.compacted_tokens, projected_tools: report.projected_tool_results }).await;
            }
            let provider = match self.provider_registry.get(&self.config.provider) {
                Ok(p) => p,
                Err(e) => {
                    let _ = tx.send(AgentEvent::Error { message: e.to_string() }).await;
                    self.checkpoints.commit_turn();
                    return Err(e);
                }
            };
            let request = ChatRequest {
                model: self.config.model.clone(),
                system_prompt: turn_system_prompt.clone(),
                messages: self.session.messages().to_vec(),
                tools: self.tool_registry.active_schemas(),
                temperature: self.config.temperature,
                thinking_level: self.config.thinking_level,
                compat: self.config.compat.clone(),
            };
            let mut stream = match provider.stream_chat(request).await {
                Ok(rx) => rx,
                Err(e) => {
                    let _ = tx.send(AgentEvent::Error { message: e.to_string() }).await;
                    self.checkpoints.commit_turn();
                    return Err(e);
                }
            };
            let mut assistant_text = String::new();
            let mut thinking_text = String::new();
            let mut tool_calls: Vec<ToolCallRecord> = Vec::new();
            while let Some(chunk_res) = stream.recv().await {
                if cancel_rx.as_ref().is_some_and(|rx| *rx.borrow()) {
                    if !assistant_text.is_empty() || !thinking_text.is_empty() {
                        let partial = if assistant_text.is_empty() {
                            String::new()
                        } else {
                            format!("{assistant_text}\n\n_(cancelled)_")
                        };
                        self.session.add_assistant_message(&partial, if thinking_text.is_empty() { None } else { Some(thinking_text) }, Vec::new());
                        self.auto_save();
                    }
                    self.checkpoints.commit_turn();
                    return Err(CoreError::Cancelled);
                }
                match chunk_res {
                    Ok(StreamChunk::Text(text)) => { assistant_text.push_str(&text); let _ = tx.send(AgentEvent::TokenChunk { text }).await; }
                    Ok(StreamChunk::Thinking(text)) => { thinking_text.push_str(&text); let _ = tx.send(AgentEvent::ThinkingChunk { text }).await; }
                    Ok(StreamChunk::ToolCall { id, name, arguments }) => tool_calls.push(ToolCallRecord { id, name, arguments }),
                    Ok(StreamChunk::Usage { input_tokens, output_tokens }) => {
                        if input_tokens > 0 {
                            self.last_usage_input_tokens = Some(input_tokens);
                        }
                        if output_tokens > 0 {
                            self.last_usage_output_tokens = output_tokens;
                        }
                        let _ = tx.send(AgentEvent::UsageUpdated {
                            input_tokens: self.last_usage_input_tokens.unwrap_or(input_tokens),
                            output_tokens: self.last_usage_output_tokens,
                        }).await;
                    }
                    Ok(StreamChunk::Done) => break,
                    Err(e) => {
                        if !assistant_text.is_empty() || !thinking_text.is_empty() {
                            let partial = if assistant_text.is_empty() {
                                String::new()
                            } else {
                                format!("{assistant_text}\n\n_(incomplete: stream interrupted)_")
                            };
                            self.session.add_assistant_message(&partial, if thinking_text.is_empty() { None } else { Some(thinking_text) }, Vec::new());
                            self.auto_save();
                        }
                        let _ = tx.send(AgentEvent::Error { message: e.to_string() }).await;
                        self.checkpoints.commit_turn();
                        return Err(e);
                    }
                }
            }
            self.session.add_assistant_message(&assistant_text, if thinking_text.is_empty() { None } else { Some(thinking_text) }, tool_calls.clone());
            self.auto_save();
            if tool_calls.is_empty() {
                if self.auto_verify
                    && edited_any_file
                    && !verified_after_last_edit
                    && auto_verify_attempts < MAX_AUTO_VERIFY_RETRIES
                {
                    if let Some(verifier) = detect_project_verifier(self.session.workdir()) {
                        auto_verify_attempts += 1;
                        let mut verify_cmds: Vec<Vec<String>> = Vec::new();
                        if !verifier.check_cmd.is_empty() {
                            verify_cmds.push(verifier.check_cmd.clone());
                        }
                        if let Some(lint) = verifier.lint_cmd.clone() {
                            if !lint.is_empty() {
                                verify_cmds.push(lint);
                            }
                        }
                        let mut all_ok = true;
                        let mut summary_parts = Vec::new();
                        let mut last_failed_label = String::new();
                        let mut last_failed_output = String::new();

                        for cmd in verify_cmds {
                            let label = cmd.join(" ");
                            let wd = self.session.workdir().to_path_buf();
                            let (ok, snippet) = tokio::task::spawn_blocking(move || {
                                let out = std::process::Command::new(&cmd[0])
                                    .args(&cmd[1..])
                                    .current_dir(&wd)
                                    .output();
                                match out {
                                    Ok(o) => {
                                        let combined = format!(
                                            "{}\n{}",
                                            String::from_utf8_lossy(&o.stdout),
                                            String::from_utf8_lossy(&o.stderr)
                                        );
                                        (o.status.success(), format_verification_summary(&combined, 2000))
                                    }
                                    Err(e) => (false, e.to_string()),
                                }
                            })
                            .await
                            .unwrap_or((false, "auto-verify join error".to_string()));
                            if ok {
                                summary_parts.push(format!("Passed `{label}`"));
                            } else {
                                all_ok = false;
                                last_failed_label = label;
                                last_failed_output = snippet;
                                break;
                            }
                        }
                        let _ = tx.send(AgentEvent::ToolExecutionFinished {
                            call_id: format!("auto-verify-{auto_verify_attempts}"),
                            tool: "auto_verify".into(),
                            result: if all_ok {
                                summary_parts.join(" | ")
                            } else {
                                format!("Failed `{last_failed_label}`:\n{last_failed_output}")
                            },
                            success: all_ok,
                        }).await;
                        if !all_ok {
                            self.session.add_system_message(&format!(
                                "[auto-verify failed `{last_failed_label}` (attempt {auto_verify_attempts}/{MAX_AUTO_VERIFY_RETRIES})]\n{last_failed_output}\nPlease diagnose and fix the root cause above."
                            ));
                            continue;
                        }
                    }
                }
                if !self.hooks.is_empty() {
                    let hooks = self.hooks.clone();
                    let wd = self.session.workdir().to_path_buf();
                    let _ = tokio::task::spawn_blocking(move || run_hooks(&hooks, HookEvent::PostTurn, &wd)).await;
                }
                final_response = assistant_text;
                let _ = tx.send(AgentEvent::Finished { response: final_response.clone(), total_tokens: self.effective_context_tokens() }).await;
                break;
            }
            if cancel_rx.as_ref().is_some_and(|rx| *rx.borrow()) {
                self.checkpoints.commit_turn();
                return Err(CoreError::Cancelled);
            }
            let tool_ctx = ToolContext {
                workdir: self.session.workdir().to_path_buf(),
                session_id: Some(self.session.id),
                ask_handler: self.ask_handler.clone(),
                progress_tx: None,
            };
            let available_names = self.tool_registry.active_tool_names();
            let normalized_calls: Vec<ToolCallRecord> = tool_calls
                .into_iter()
                .map(|mut tc| {
                    if let Some(fixed) = fuzzy_tool_name(&tc.name, &available_names) {
                        tc.name = fixed.to_string();
                    }
                    tc.arguments = repair_tool_call_json(&tc.arguments);
                    tc
                })
                .collect();

            // Partition into contiguous runs so batches of >=2 read-only calls always execute
            // concurrently even when mixed with mutating calls in the same model turn.
            let mut idx = 0usize;
            while idx < normalized_calls.len() {
                if cancel_rx.as_ref().is_some_and(|rx| *rx.borrow()) {
                    self.checkpoints.commit_turn();
                    return Err(CoreError::Cancelled);
                }
                let run_start = idx;
                let is_ro = is_read_only_tool(&normalized_calls[idx].name);
                if is_ro {
                    while idx < normalized_calls.len() && is_read_only_tool(&normalized_calls[idx].name) {
                        idx += 1;
                    }
                } else {
                    idx += 1;
                }
                let slice = &normalized_calls[run_start..idx];

                if is_ro && slice.len() >= 2 {
                    let mut futs = Vec::with_capacity(slice.len());
                    for tc in slice.iter().cloned() {
                        let _ = tx.send(AgentEvent::ToolExecutionStarted { call_id: tc.id.clone(), tool: tc.name.clone(), args: tc.arguments.clone() }).await;
                        if loop_detector.observe(&tc.name, &tc.arguments) {
                            let msg = format!("Loop detector stopped repeated identical call to '{}'", tc.name);
                            loop_detector.reset();
                            futs.push(futures_util::future::Either::Left(std::future::ready((tc.id, tc.name, msg, false))));
                            continue;
                        }
                        let denied_by_rule = serde_json::from_str::<serde_json::Value>(&tc.arguments)
                            .ok()
                            .and_then(|v| v.get("path").and_then(serde_json::Value::as_str).map(PathBuf::from))
                            .is_some_and(|p| {
                                let full = if p.is_absolute() { p } else { tool_ctx.workdir.join(p) };
                                self.permission_rules
                                    .read()
                                    .ok()
                                    .is_some_and(|rules| rules.check_path(&full, false) == PermissionDecision::Deny)
                            });
                        if denied_by_rule {
                            let msg = format!("Permission rules denied '{}'", tc.name);
                            futs.push(futures_util::future::Either::Left(std::future::ready((tc.id, tc.name, msg, false))));
                            continue;
                        }
                        let gate = Arc::clone(&self.capability_gate);
                        let reg = Arc::clone(&self.tool_registry);
                        let ctx_clone = tool_ctx.clone();
                        let redactor = self.redactor.clone();
                        futs.push(futures_util::future::Either::Right(async move {
                            if let Err(sec_err) = gate.check(&tc.name, &tc.arguments) {
                                let msg = format!("Security policy blocked '{}': {sec_err}", tc.name);
                                return (tc.id, tc.name, msg, false);
                            }
                            match reg.execute(&tc.name, &tc.arguments, &ctx_clone).await {
                                Ok(res) => (tc.id, tc.name, redactor.redact(&res.output), true),
                                Err(err) => (tc.id, tc.name, redactor.redact(&err.to_string()), false),
                            }
                        }));
                    }
                    for (call_id, tool, result, success) in join_all(futs).await {
                        self.session.add_tool_result(&call_id, &tool, &result, success);
                        let _ = tx.send(AgentEvent::ToolExecutionFinished { call_id, tool, result, success }).await;
                    }
                    continue;
                }

                for tc in slice.iter().cloned() {
                    if cancel_rx.as_ref().is_some_and(|rx| *rx.borrow()) {
                        self.checkpoints.commit_turn();
                        return Err(CoreError::Cancelled);
                    }
                    let _ = tx.send(AgentEvent::ToolExecutionStarted { call_id: tc.id.clone(), tool: tc.name.clone(), args: tc.arguments.clone() }).await;
                    if loop_detector.observe(&tc.name, &tc.arguments) {
                        let msg = format!("Loop detector stopped repeated identical call to '{}'", tc.name);
                        self.session.add_tool_result(&tc.id, &tc.name, &msg, false);
                        let _ = tx.send(AgentEvent::ToolExecutionFinished { call_id: tc.id, tool: tc.name, result: msg, success: false }).await;
                        loop_detector.reset();
                        continue;
                    }
                    if let Err(sec_err) = self.capability_gate.check(&tc.name, &tc.arguments) {
                        let msg = format!("Security policy blocked '{}': {sec_err}", tc.name);
                        self.session.add_tool_result(&tc.id, &tc.name, &msg, false);
                        let _ = tx.send(AgentEvent::ToolExecutionFinished { call_id: tc.id, tool: tc.name, result: msg, success: false }).await;
                        continue;
                    }
                    // Persistent PermissionRules check & interactive approval gate
                    let rule_decision = if let Ok(rules) = self.permission_rules.read() {
                        if tc.name == "bash" {
                            let cmd = serde_json::from_str::<serde_json::Value>(&tc.arguments)
                                .ok()
                                .and_then(|v| v.get("command").and_then(serde_json::Value::as_str).map(str::to_string))
                                .unwrap_or_default();
                            Some(rules.check_command(&cmd))
                        } else if rules.is_tool_allowed(&tc.name) {
                            Some(PermissionDecision::Allow)
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    if rule_decision == Some(PermissionDecision::Deny) {
                        let msg = format!("Permission rules denied '{}'", tc.name);
                        self.session.add_tool_result(&tc.id, &tc.name, &msg, false);
                        let _ = tx.send(AgentEvent::ToolExecutionFinished { call_id: tc.id, tool: tc.name, result: msg, success: false }).await;
                        continue;
                    }
                    if rule_decision != Some(PermissionDecision::Allow) {
                        if let Some(ref approver) = self.approval_handler {
                            if let Some(req) = sensitive_action_for(&tc.name, &tc.arguments) {
                                match approver.request_approval(req).await {
                                    ApprovalDecision::Deny => {
                                        let msg = format!("Action '{}' denied by user approval policy", tc.name);
                                        self.session.add_tool_result(&tc.id, &tc.name, &msg, false);
                                        let _ = tx.send(AgentEvent::ToolExecutionFinished { call_id: tc.id, tool: tc.name, result: msg, success: false }).await;
                                        continue;
                                    }
                                    ApprovalDecision::AlwaysAllowRule => {
                                        let label = rule_pattern_for_sensitive(&tc.name, &tc.arguments);
                                        if let Ok(mut rules) = self.permission_rules.write() {
                                            if let Some(prefix) = label.strip_prefix("bash:") {
                                                if !rules.allow_commands.iter().any(|c| c == prefix) {
                                                    rules.allow_commands.push(prefix.to_string());
                                                }
                                            } else if !rules.allow_tools.iter().any(|t| t == &tc.name) {
                                                rules.allow_tools.push(tc.name.clone());
                                            }
                                        }
                                        let _ = save_allow_rule_for_workdir(self.session.workdir(), &tc.name, &tc.arguments);
                                    }
                                    ApprovalDecision::AllowOnce | ApprovalDecision::AllowSession => {}
                                }
                            }
                        }
                    }

                    let is_edit_tool = matches!(tc.name.as_str(), "write" | "edit" | "hashline_edit" | "delete_file" | "move_file" | "multi_edit");
                    if !self.hooks.is_empty() && (tc.name == "bash" || is_edit_tool) {
                        let ev = if tc.name == "bash" { HookEvent::PreCommand } else { HookEvent::PreEdit };
                        let hooks = self.hooks.clone();
                        let wd = tool_ctx.workdir.clone();
                        let hook_res = tokio::task::spawn_blocking(move || run_hooks(&hooks, ev, &wd)).await.unwrap_or_default();
                        if let Some((cmd, _, out)) = hook_res.into_iter().find(|(_, ok, _)| !*ok) {
                            let msg = format!("Hook `{cmd}` blocked '{}': {out}", tc.name);
                            self.session.add_tool_result(&tc.id, &tc.name, &msg, false);
                            let _ = tx.send(AgentEvent::ToolExecutionFinished { call_id: tc.id, tool: tc.name, result: msg, success: false }).await;
                            continue;
                        }
                    }

                    let mut pre_snapshots: Vec<(String, PathBuf, String)> = Vec::new();
                    if is_edit_tool {
                        if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(&tc.arguments) {
                            let mut to_snap: Vec<PathBuf> = Vec::new();
                            for key in ["path", "source", "dest"] {
                                if let Some(rel) = parsed.get(key).and_then(serde_json::Value::as_str) {
                                    to_snap.push(PathBuf::from(rel));
                                }
                            }
                            if let Some(edits) = parsed.get("edits").and_then(serde_json::Value::as_array) {
                                for item in edits {
                                    if let Some(rel) = item.get("path").and_then(serde_json::Value::as_str) {
                                        to_snap.push(PathBuf::from(rel));
                                    }
                                }
                            }
                            let mut seen = std::collections::HashSet::new();
                            for p in to_snap {
                                let full = if p.is_absolute() { p.clone() } else { tool_ctx.workdir.join(&p) };
                                self.checkpoints.snapshot_file(&full);
                                let display_path = p.to_string_lossy().to_string();
                                if seen.insert(display_path.clone())
                                    && matches!(tc.name.as_str(), "write" | "edit" | "hashline_edit" | "delete_file" | "multi_edit")
                                {
                                    let old_text = std::fs::read_to_string(&full).unwrap_or_default();
                                    pre_snapshots.push((display_path, full, old_text));
                                }
                            }
                        }
                    }
                    let (ptx, mut prx) = mpsc::channel::<String>(64);
                    let mut live_ctx = tool_ctx.clone();
                    live_ctx.progress_tx = Some(ptx);
                    let outer_tx = tx.clone();
                    let p_call_id = tc.id.clone();
                    let p_tool = tc.name.clone();
                    let pump = tokio::spawn(async move {
                        while let Some(line) = prx.recv().await {
                            let _ = outer_tx
                                .send(AgentEvent::ToolProgress {
                                    call_id: p_call_id.clone(),
                                    tool: p_tool.clone(),
                                    line,
                                })
                                .await;
                        }
                    });
                    let exec_res = self.tool_registry.execute(&tc.name, &tc.arguments, &live_ctx).await;
                    drop(live_ctx);
                    let _ = pump.await;
                    match exec_res {
                        Ok(res) => {
                            let safe = self.redactor.redact(&res.output);
                            self.session.add_tool_result(&tc.id, &tc.name, &safe, true);
                            let _ = tx.send(AgentEvent::ToolExecutionFinished { call_id: tc.id, tool: tc.name.clone(), result: safe, success: true }).await;
                            if is_edit_tool {
                                edited_any_file = true;
                                verified_after_last_edit = false;
                                if !self.hooks.is_empty() {
                                    let hooks = self.hooks.clone();
                                    let wd = tool_ctx.workdir.clone();
                                    let _ = tokio::task::spawn_blocking(move || run_hooks(&hooks, HookEvent::PostEdit, &wd)).await;
                                }
                            } else if tc.name == "run_tests" {
                                verified_after_last_edit = true;
                            }
                            for (display_path, full, old_text) in pre_snapshots {
                                let new_text = std::fs::read_to_string(&full).unwrap_or_default();
                                let (additions, deletions, diff) = compute_compact_diff(&old_text, &new_text, 48);
                                if additions > 0 || deletions > 0 {
                                    let _ = tx.send(AgentEvent::FileChanged {
                                        path: display_path,
                                        tool: tc.name.clone(),
                                        additions,
                                        deletions,
                                        diff,
                                    }).await;
                                }
                            }
                        }
                        Err(err) => {
                            let msg = self.redactor.redact(&err.to_string());
                            self.session.add_tool_result(&tc.id, &tc.name, &msg, false);
                            let _ = tx.send(AgentEvent::ToolExecutionFinished { call_id: tc.id, tool: tc.name, result: msg, success: false }).await;
                        }
                    }
                }
            }
            self.auto_save();
            let _ = tx.send(AgentEvent::IterationFinished { iteration }).await;
        }
        self.checkpoints.commit_turn();
        Ok(final_response)
    }

    /// Restores files modified during the most recent committed turn checkpoint.
    pub fn rollback_last_checkpoint(&mut self) -> Result<Option<(String, Vec<PathBuf>)>, CoreError> {
        self.checkpoints
            .rollback_last()
            .map_err(CoreError::Io)
    }
    /// Returns `(label, paths)` summaries for committed checkpoints, newest first.
    pub fn checkpoint_summaries(&self) -> Vec<(String, Vec<PathBuf>)> {
        self.checkpoints.summaries()
    }
    /// Rolls back up to `count` recent committed checkpoints, newest first.
    pub fn rollback_checkpoints(&mut self, count: usize) -> Result<Vec<(String, Vec<PathBuf>)>, CoreError> {
        self.checkpoints.rollback_n(count).map_err(CoreError::Io)
    }
    /// Triggers manual context compaction.
    pub fn compact_now(&mut self) -> (usize, usize) {
        let r = self.compactor.compact(&mut self.session);
        self.last_usage_input_tokens = None;
        self.auto_save();
        (r.original_tokens, r.compacted_tokens)
    }

    /// Performs LLM-assisted context compaction with deterministic fallback when offline or unavailable.
    pub async fn compact_smart(&mut self) -> CompactionReport {
        let original_tokens = self.session.token_count();
        let keep_recent = self.config.compaction_keep_recent.max(2);
        let msgs = self.session.messages();
        if msgs.len() <= keep_recent + 2 || self.config.provider == "local-echo" {
            let r = self.compactor.compact(&mut self.session);
            self.last_usage_input_tokens = None;
            self.auto_save();
            return r;
        }
        let mut cut = msgs.len() - keep_recent;
        while cut > 0 && cut < msgs.len() && msgs[cut].role == Role::Tool {
            cut -= 1;
        }
        if cut < 2 {
            let r = self.compactor.compact(&mut self.session);
            self.last_usage_input_tokens = None;
            self.auto_save();
            return r;
        }
        let eng_state = extract_engineering_state(&msgs[..cut]);
        let mut transcript = String::new();
        for m in &msgs[..cut] {
            let role = match m.role {
                Role::User => "User",
                Role::Assistant => "Assistant",
                Role::Tool => m.tool_name.as_deref().unwrap_or("Tool"),
                Role::System => "System",
            };
            let snippet: String = m.content.chars().take(400).collect();
            transcript.push_str(&format!("[{role}]: {snippet}\n"));
            if transcript.len() > 14_000 {
                break;
            }
        }
        if let Ok(provider) = self.provider_registry.get(&self.config.provider) {
            let mut sum_session = Session::ephemeral("compact", self.session.workdir());
            sum_session.add_user_message(&format!(
                "Summarize the conversation above into concise bullet points preserving: \
                 (1) active user goals, (2) modified file paths, (3) verification/test status, \
                 (4) key decisions, (5) unresolved errors, (6) exact next step.\n\n{transcript}"
            ));
            let req = ChatRequest {
                model: self.config.model.clone(),
                system_prompt: "You are a concise engineering memory compressor. Output bullet points only.".into(),
                messages: sum_session.messages().to_vec(),
                tools: Vec::new(),
                temperature: 0.1,
                thinking_level: ThinkingLevel::Off,
                compat: self.config.compat.clone(),
            };
            if let Ok(mut rx) = provider.stream_chat(req).await {
                let mut summary = String::new();
                while let Some(chunk) = rx.recv().await {
                    match chunk {
                        Ok(StreamChunk::Text(t)) => summary.push_str(&t),
                        Ok(StreamChunk::Done) => break,
                        Err(_) => {
                            summary.clear();
                            break;
                        }
                        _ => {}
                    }
                }
                let trimmed = summary.trim();
                if !trimmed.is_empty() {
                    let older: Vec<_> = self.session.messages.drain(..cut).collect();
                    let mut pinned = Vec::new();
                    let mut folded = 0usize;
                    for m in older {
                        if m.pinned {
                            pinned.push(m);
                        } else {
                            folded += 1;
                        }
                    }
                    let det_block = eng_state.format_block();
                    let full_summary = if det_block.is_empty() {
                        format!("[smart-compaction summary of {folded} earlier messages]\n{trimmed}")
                    } else {
                        format!(
                            "[smart-compaction summary of {folded} earlier messages]\n{trimmed}\n\n### Preserved Engineering State\n{det_block}"
                        )
                    };
                    let summary_msg = Message {
                        id: uuid::Uuid::new_v4().to_string(),
                        role: Role::System,
                        content: full_summary,
                        thinking: None,
                        tool_calls: Vec::new(),
                        tool_name: None,
                        tool_call_id: None,
                        tool_success: None,
                        compacted: true,
                        pinned: false,
                        attachments: Vec::new(),
                        timestamp: chrono::Utc::now(),
                    };
                    let mut prefix = Vec::with_capacity(1 + pinned.len());
                    prefix.push(summary_msg);
                    prefix.extend(pinned);
                    prefix.append(&mut self.session.messages);
                    self.session.messages = prefix;
                    self.last_usage_input_tokens = None;
                    self.auto_save();
                    return CompactionReport {
                        original_tokens,
                        compacted_tokens: self.session.token_count(),
                        projected_tool_results: 0,
                        folded_messages: folded,
                    };
                }
            }
        }
        let r = self.compactor.compact(&mut self.session);
        self.last_usage_input_tokens = None;
        self.auto_save();
        r
    }
    /// Returns the most accurate current context token count (real provider usage if known, else heuristic).
    pub fn effective_context_tokens(&self) -> usize {
        self.last_usage_input_tokens
            .map(|u| u.saturating_add(self.last_usage_output_tokens))
            .filter(|&v| v > 0)
            .unwrap_or_else(|| self.session.token_count())
    }
    /// Returns the last real prompt/input token count reported by the provider, if any.
    pub fn last_usage_input_tokens(&self) -> Option<usize> {
        self.last_usage_input_tokens
    }
    /// Returns the active compaction threshold in tokens.
    pub fn compaction_threshold(&self) -> usize {
        self.compactor.threshold_tokens()
    }
    /// Updates the active compaction threshold dynamically.
    pub fn set_compaction_threshold(&mut self, threshold: usize) {
        self.config.compaction_threshold = threshold;
        self.compactor.set_threshold(threshold);
    }
    /// Session ref.
    pub fn session(&self) -> &Session { &self.session }
    /// Mutable session ref.
    pub fn session_mut(&mut self) -> &mut Session { &mut self.session }
    /// Replace session.
    pub fn set_session(&mut self, session: Session) {
        self.session = session;
        self.last_usage_input_tokens = None;
        self.last_usage_output_tokens = 0;
        self.memory_injected = false;
        self.workspace_injected = false;
    }
    /// Updates the active session working directory and persists if enabled.
    pub fn set_workdir(&mut self, workdir: PathBuf) {
        self.session.set_workdir(workdir);
        self.workspace_injected = false;
        self.auto_save();
    }
    /// Returns the active system prompt.
    pub fn system_prompt(&self) -> &str { &self.config.system_prompt }
    /// Updates the active system prompt (e.g. for `/mode`).
    pub fn set_system_prompt(&mut self, prompt: String) { self.config.system_prompt = prompt; }
    /// Config ref.
    pub fn config(&self) -> &AgentConfig { &self.config }
    /// Dynamically update config.
    pub fn update_config<F: FnOnce(&mut AgentConfig)>(&mut self, f: F) { f(&mut self.config); self.compactor = ContextCompactor::new(self.config.compaction_threshold, self.config.compaction_keep_recent); }
    /// Tool registry handle.
    pub fn tools(&self) -> Arc<ToolRegistry> { Arc::clone(&self.tool_registry) }
    /// Provider registry handle.
    pub fn providers(&self) -> Arc<ProviderRegistry> { Arc::clone(&self.provider_registry) }
    /// Replaces the provider registry at runtime (e.g. after `/bansos install` or `/login`).
    pub fn set_provider_registry(&mut self, registry: Arc<ProviderRegistry>) { self.provider_registry = registry; }
    /// Installs or replaces the interactive [`AskHandler`] at runtime.
    pub fn set_ask_handler(&mut self, handler: Option<Arc<dyn AskHandler>>) { self.ask_handler = handler; }
    /// Installs or replaces the interactive [`ApprovalHandler`] at runtime.
    pub fn set_approval_handler(&mut self, handler: Option<Arc<dyn ApprovalHandler>>) { self.approval_handler = handler; }
    /// Persists the current session immediately when a [`SessionManager`] is attached.
    pub fn save_now(&self) { self.auto_save(); }
    /// Session manager reference.
    pub fn session_manager(&self) -> Option<&SessionManager> { self.session_manager.as_ref() }
    /// Security gate handle.
    pub fn capability_gate(&self) -> Arc<CapabilityGate> { Arc::clone(&self.capability_gate) }
    /// Permission rules handle.
    pub fn permission_rules(&self) -> Arc<RwLock<PermissionRules>> { Arc::clone(&self.permission_rules) }
    /// Replaces hooks at runtime.
    pub fn set_hooks(&mut self, hooks: Vec<HookConfig>) { self.hooks = hooks; }
    /// Enables or disables `auto_verify` at runtime.
    pub fn set_auto_verify(&mut self, enabled: bool) { self.auto_verify = enabled; }
    fn auto_save(&self) { if let Some(mgr) = &self.session_manager { let _ = mgr.save(&self.session); } }
}
