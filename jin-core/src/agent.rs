//! Main async agent loop with token streaming, thinking blocks, dynamic tool
//! schema injection, security mediation, automatic compaction, and cancellation.

use crate::checkpoint::CheckpointManager;
use crate::compaction::ContextCompactor;
use crate::config::{ModelCompatFlags, ThinkingLevel};
use crate::error::CoreError;
use crate::providers::{ChatRequest, ProviderRegistry, StreamChunk};
use crate::resilience::{fuzzy_tool_name, is_read_only_tool, repair_tool_call_json, LoopDetector};
use crate::session::{Session, SessionManager, ToolCallRecord};
use crate::tools::{AskHandler, ToolContext, ToolRegistry};
use futures_util::future::join_all;
use jin_security::{CapabilityGate, SecretRedactor};
use jin_subagent::SubagentEvent;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;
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
            max_tool_iterations: 50,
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

/// Core stateful agent orchestrating sessions, providers, tools, security, and compaction.
pub struct Agent {
    config: AgentConfig,
    session: Session,
    session_manager: Option<SessionManager>,
    tool_registry: Arc<ToolRegistry>,
    provider_registry: Arc<ProviderRegistry>,
    capability_gate: Arc<CapabilityGate>,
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

    /// Runs a user prompt through the streaming tool-execution loop.
    pub async fn run_prompt(
        &mut self,
        prompt: &str,
        tx: mpsc::Sender<AgentEvent>,
        cancel_rx: Option<watch::Receiver<bool>>,
    ) -> Result<String, CoreError> {
        let sanitized_prompt = self.redactor.redact(prompt);
        self.session.auto_title_if_untitled(&sanitized_prompt);
        self.session.add_user_message(&sanitized_prompt);
        self.checkpoints.begin_turn(sanitized_prompt.chars().take(40).collect::<String>());
        let mut loop_detector = LoopDetector::default();
        self.auto_save();

        let mut iteration = 0usize;
        let final_response: String;

        loop {
            if cancel_rx.as_ref().is_some_and(|rx| *rx.borrow()) {
                self.checkpoints.commit_turn();
                return Err(CoreError::Cancelled);
            }
            iteration += 1;
            if iteration > self.config.max_tool_iterations {
                let err = CoreError::MaxIterations(self.config.max_tool_iterations);
                let _ = tx.send(AgentEvent::Error { message: err.to_string() }).await;
                self.checkpoints.commit_turn();
                return Err(err);
            }
            let _ = tx.send(AgentEvent::ThinkingStarted { iteration }).await;
            let active_tokens = self.effective_context_tokens();
            if self.compactor.should_compact_with_tokens(active_tokens) {
                let report = self.compactor.compact(&mut self.session);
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
                system_prompt: self.config.system_prompt.clone(),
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
                final_response = assistant_text;
                let _ = tx.send(AgentEvent::Finished { response: final_response.clone(), total_tokens: self.effective_context_tokens() }).await;
                break;
            }
            if cancel_rx.as_ref().is_some_and(|rx| *rx.borrow()) {
                self.checkpoints.commit_turn();
                return Err(CoreError::Cancelled);
            }
            let tool_ctx = ToolContext { workdir: self.session.workdir().to_path_buf(), session_id: Some(self.session.id), ask_handler: self.ask_handler.clone() };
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

            let all_read_only = normalized_calls.len() > 1
                && normalized_calls.iter().all(|tc| is_read_only_tool(&tc.name));

            if all_read_only {
                let mut futs = Vec::with_capacity(normalized_calls.len());
                for tc in normalized_calls {
                    let _ = tx.send(AgentEvent::ToolExecutionStarted { call_id: tc.id.clone(), tool: tc.name.clone(), args: tc.arguments.clone() }).await;
                    if loop_detector.observe(&tc.name, &tc.arguments) {
                        let msg = format!("Loop detector stopped repeated identical call to '{}'", tc.name);
                        self.session.add_tool_result(&tc.id, &tc.name, &msg, false);
                        let _ = tx.send(AgentEvent::ToolExecutionFinished { call_id: tc.id, tool: tc.name, result: msg, success: false }).await;
                        loop_detector.reset();
                        continue;
                    }
                    let gate = Arc::clone(&self.capability_gate);
                    let reg = Arc::clone(&self.tool_registry);
                    let ctx_clone = tool_ctx.clone();
                    let redactor = self.redactor.clone();
                    futs.push(async move {
                        if let Err(sec_err) = gate.check(&tc.name, &tc.arguments) {
                            let msg = format!("Security policy blocked '{}': {sec_err}", tc.name);
                            return (tc.id, tc.name, msg, false);
                        }
                        match reg.execute(&tc.name, &tc.arguments, &ctx_clone).await {
                            Ok(res) => (tc.id, tc.name, redactor.redact(&res.output), true),
                            Err(err) => (tc.id, tc.name, redactor.redact(&err.to_string()), false),
                        }
                    });
                }
                for (call_id, tool, result, success) in join_all(futs).await {
                    self.session.add_tool_result(&call_id, &tool, &result, success);
                    let _ = tx.send(AgentEvent::ToolExecutionFinished { call_id, tool, result, success }).await;
                }
            } else {
                for tc in normalized_calls {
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
                    if let Some(ref approver) = self.approval_handler {
                        if let Some(req) = sensitive_action_for(&tc.name, &tc.arguments) {
                            if approver.request_approval(req).await == ApprovalDecision::Deny {
                                let msg = format!("Action '{}' denied by user approval policy", tc.name);
                                self.session.add_tool_result(&tc.id, &tc.name, &msg, false);
                                let _ = tx.send(AgentEvent::ToolExecutionFinished { call_id: tc.id, tool: tc.name, result: msg, success: false }).await;
                                continue;
                            }
                        }
                    }
                    let mut pre_snapshots: Vec<(String, PathBuf, String)> = Vec::new();
                    if matches!(tc.name.as_str(), "write" | "edit" | "hashline_edit" | "delete_file" | "move_file" | "multi_edit") {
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
                    match self.tool_registry.execute(&tc.name, &tc.arguments, &tool_ctx).await {
                        Ok(res) => {
                            let safe = self.redactor.redact(&res.output);
                            self.session.add_tool_result(&tc.id, &tc.name, &safe, true);
                            let _ = tx.send(AgentEvent::ToolExecutionFinished { call_id: tc.id, tool: tc.name.clone(), result: safe, success: true }).await;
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
    }
    /// Updates the active session working directory and persists if enabled.
    pub fn set_workdir(&mut self, workdir: PathBuf) {
        self.session.set_workdir(workdir);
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
    fn auto_save(&self) { if let Some(mgr) = &self.session_manager { let _ = mgr.save(&self.session); } }
}
