//! Context projection compaction engine replacing older tool outputs with concise notices.

use crate::session::{Role, Session};
use serde::{Deserialize, Serialize};

/// Statistics returned after context compaction.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactionReport {
    /// Tokens before compaction.
    pub original_tokens: usize,
    /// Tokens after compaction.
    pub compacted_tokens: usize,
    /// Tool results projected to summaries.
    pub projected_tool_results: usize,
    /// Older turns folded into summary.
    pub folded_messages: usize,
}

/// Structured engineering state extracted before folding older messages.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct EngineeringStateSummary {
    /// Recent user goals/requests.
    pub goals: Vec<String>,
    /// Unique file paths modified by edit tools.
    pub modified_files: Vec<String>,
    /// Recent verification/test tool outcomes.
    pub verifications: Vec<String>,
    /// Recent unresolved tool errors.
    pub unresolved_errors: Vec<String>,
}

impl EngineeringStateSummary {
    /// Returns `true` when at least one state field was captured.
    pub fn is_empty(&self) -> bool {
        self.goals.is_empty()
            && self.modified_files.is_empty()
            && self.verifications.is_empty()
            && self.unresolved_errors.is_empty()
    }

    /// Formats the summary as compact markdown lines for the compacted system message.
    pub fn format_block(&self) -> String {
        let mut lines = Vec::new();
        if !self.goals.is_empty() {
            lines.push(format!("Goals: {}", self.goals.join(" | ")));
        }
        if !self.modified_files.is_empty() {
            lines.push(format!("Modified files: {}", self.modified_files.join(", ")));
        }
        if !self.verifications.is_empty() {
            lines.push(format!("Verification: {}", self.verifications.join(" | ")));
        }
        if !self.unresolved_errors.is_empty() {
            lines.push(format!("Unresolved errors: {}", self.unresolved_errors.join(" | ")));
        }
        lines.join("\n")
    }
}

/// Extracts goals, modified file paths, verification status, and recent errors from `messages`.
pub fn extract_engineering_state(messages: &[crate::session::Message]) -> EngineeringStateSummary {
    let mut state = EngineeringStateSummary::default();
    for msg in messages {
        match msg.role {
            Role::User => {
                let snippet: String = msg.content.trim().chars().take(72).collect();
                if !snippet.is_empty() && !state.goals.contains(&snippet) {
                    state.goals.push(snippet);
                }
            }
            Role::Assistant => {
                for tc in &msg.tool_calls {
                    if matches!(
                        tc.name.as_str(),
                        "write" | "edit" | "hashline_edit" | "delete_file" | "move_file" | "multi_edit"
                    ) {
                        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&tc.arguments) {
                            for key in ["path", "source", "dest"] {
                                if let Some(p) = v.get(key).and_then(serde_json::Value::as_str) {
                                    if !p.is_empty() && !state.modified_files.contains(&p.to_string()) {
                                        state.modified_files.push(p.to_string());
                                    }
                                }
                            }
                            if let Some(arr) = v.get("edits").and_then(serde_json::Value::as_array) {
                                for item in arr {
                                    if let Some(p) = item.get("path").and_then(serde_json::Value::as_str) {
                                        if !p.is_empty() && !state.modified_files.contains(&p.to_string()) {
                                            state.modified_files.push(p.to_string());
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Role::Tool => {
                let name = msg.tool_name.as_deref().unwrap_or("tool");
                let ok = msg.tool_success.unwrap_or(true);
                let first_line: String = msg.content.lines().next().unwrap_or("").trim().chars().take(72).collect();
                if matches!(name, "run_tests" | "auto_verify") {
                    let status = if ok { "ok" } else { "error" };
                    let entry = format!("{name}({status}): {first_line}");
                    state.verifications.push(entry);
                } else if !ok && !first_line.is_empty() {
                    state.unresolved_errors.push(format!("{name}: {first_line}"));
                }
            }
            Role::System => {
                if msg.content.contains("[auto-verify failed") {
                    let first_line: String = msg.content.lines().next().unwrap_or("").trim().chars().take(72).collect();
                    state.verifications.push(first_line);
                }
            }
        }
    }
    if state.goals.len() > 5 {
        let first = state.goals[0].clone();
        let tail_start = state.goals.len() - 4;
        let mut kept = Vec::with_capacity(5);
        kept.push(first);
        kept.extend(state.goals.drain(tail_start..));
        state.goals = kept;
    }
    if state.modified_files.len() > 20 {
        let keep = state.modified_files.len() - 20;
        state.modified_files.drain(..keep);
    }
    if state.verifications.len() > 4 {
        let keep = state.verifications.len() - 4;
        state.verifications.drain(..keep);
    }
    if state.unresolved_errors.len() > 3 {
        let keep = state.unresolved_errors.len() - 3;
        state.unresolved_errors.drain(..keep);
    }
    state
}

/// Performs deterministic `context-projection` compaction on a [`Session`].
#[derive(Debug, Clone)]
pub struct ContextCompactor {
    threshold_tokens: usize,
    keep_recent: usize,
}

impl ContextCompactor {
    /// Creates a new compactor triggered above `threshold_tokens`.
    pub fn new(threshold_tokens: usize, keep_recent: usize) -> Self {
        Self { threshold_tokens, keep_recent: keep_recent.max(2) }
    }
    /// Returns the active compaction threshold in tokens.
    pub fn threshold_tokens(&self) -> usize {
        self.threshold_tokens
    }
    /// Updates the compaction threshold dynamically (e.g. after model switch).
    pub fn set_threshold(&mut self, threshold_tokens: usize) {
        self.threshold_tokens = threshold_tokens.max(1_024);
    }
    /// Returns `true` when session exceeds token threshold.
    pub fn should_compact(&self, session: &Session) -> bool {
        session.token_count() > self.threshold_tokens
    }
    /// Returns `true` when the provided token estimate (e.g. real provider usage) exceeds threshold.
    pub fn should_compact_with_tokens(&self, current_tokens: usize) -> bool {
        current_tokens > self.threshold_tokens
    }
    /// Projects older tool outputs and folds oldest turns if still above budget.
    pub fn compact(&self, session: &mut Session) -> CompactionReport {
        let original_tokens = session.token_count();
        let keep_start = session.messages.len().saturating_sub(self.keep_recent);
        let mut projected_tool_results = 0;

        for msg in session.messages.iter_mut().take(keep_start) {
            if msg.role == Role::Tool && !msg.compacted && msg.content.len() > 200 {
                let tool = msg.tool_name.as_deref().unwrap_or("tool");
                let ok = if msg.tool_success.unwrap_or(true) { "ok" } else { "error" };
                let lines = msg.content.lines().count();
                let preview: String = msg.content.lines().next().unwrap_or("").chars().take(80).collect();
                msg.content = format!("[context-projection: tool '{tool}' ({ok}, {lines} lines, {} bytes) — preview: {preview}]", msg.content.len());
                msg.compacted = true;
                projected_tool_results += 1;
            }
        }

        let mut folded_messages = 0;
        if session.token_count() > self.threshold_tokens && session.messages.len() > self.keep_recent + 2 {
            let mut cut = session.messages.len() - self.keep_recent;
            // Never split an assistant tool_calls message from its following tool results.
            while cut > 0 && cut < session.messages.len() && session.messages[cut].role == Role::Tool {
                cut -= 1;
            }
            if cut > 0 {
                let older: Vec<_> = session.messages.drain(..cut).collect();
                let eng_state = extract_engineering_state(&older);
                let mut pinned = Vec::new();
                for msg in older {
                    if msg.pinned {
                        pinned.push(msg);
                    } else {
                        folded_messages += 1;
                    }
                }
                if folded_messages > 0 {
                    let body = eng_state.format_block();
                    let summary = if body.is_empty() {
                        format!("[context-projection summary: folded {folded_messages} earlier messages]")
                    } else {
                        format!("[context-projection summary: folded {folded_messages} earlier messages]\n{body}")
                    };
                    let summary_msg = crate::session::Message {
                        id: uuid::Uuid::new_v4().to_string(),
                        role: Role::System,
                        content: summary,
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
                    prefix.append(&mut session.messages);
                    session.messages = prefix;
                } else {
                    let mut prefix = pinned;
                    prefix.append(&mut session.messages);
                    session.messages = prefix;
                }
            }
        }

        CompactionReport { original_tokens, compacted_tokens: session.token_count(), projected_tool_results, folded_messages }
    }
}
