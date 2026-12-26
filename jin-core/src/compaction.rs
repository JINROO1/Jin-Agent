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
    /// Returns `true` when session exceeds token threshold.
    pub fn should_compact(&self, session: &Session) -> bool {
        session.token_count() > self.threshold_tokens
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
            let cut = session.messages.len() - self.keep_recent;
            let older: Vec<_> = session.messages.drain(..cut).collect();
            folded_messages = older.len();
            let topics: Vec<String> = older.iter().filter(|m| m.role == Role::User).map(|m| m.content.chars().take(60).collect()).take(5).collect();
            let summary = format!("[context-projection summary: folded {folded_messages} earlier messages; key user prompts: {}]", if topics.is_empty() { "(none)".to_string() } else { topics.join(" | ") });
            session.messages.insert(0, crate::session::Message { id: uuid::Uuid::new_v4().to_string(), role: Role::System, content: summary, thinking: None, tool_calls: Vec::new(), tool_name: None, tool_call_id: None, tool_success: None, compacted: true, pinned: false, timestamp: chrono::Utc::now() });
        }

        CompactionReport { original_tokens, compacted_tokens: session.token_count(), projected_tool_results, folded_messages }
    }
}
