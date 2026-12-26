//! Data structures for subagent lifecycle, messaging, wakeup events, and workflows.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fmt;
use uuid::Uuid;

/// Unique identifier for a subagent task.
pub type SubagentId = Uuid;

/// Execution lifecycle state of a subagent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SubagentState {
    /// Queued and not yet started.
    Pending,
    /// Actively executing in the background.
    Running,
    /// Paused awaiting resume or inspection.
    Paused,
    /// Finished successfully.
    Completed,
    /// Terminated externally.
    Stopped,
    /// Terminated with an error.
    Failed,
}

impl fmt::Display for SubagentState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            SubagentState::Pending => "pending",
            SubagentState::Running => "running",
            SubagentState::Paused => "paused",
            SubagentState::Completed => "completed",
            SubagentState::Stopped => "stopped",
            SubagentState::Failed => "failed",
        })
    }
}

/// Steering or reply message delivered to a subagent.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentMessage {
    /// Origin (`parent`, `steer`, `reply`, `resume`).
    pub sender: String,
    /// Message text.
    pub content: String,
    /// Delivery timestamp.
    pub timestamp: DateTime<Utc>,
}

/// Full record describing a subagent task.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentRecord {
    /// Unique identifier.
    pub id: SubagentId,
    /// Label.
    pub name: String,
    /// Initial prompt.
    pub prompt: String,
    /// Inherited tool names from parent.
    pub inherited_tools: Vec<String>,
    /// Current state.
    pub state: SubagentState,
    /// Output text if completed.
    pub result: Option<String>,
    /// Error text if failed.
    pub error: Option<String>,
    /// Delivered steering and reply messages.
    pub inbox: Vec<SubagentMessage>,
    /// Creation timestamp.
    pub created_at: DateTime<Utc>,
    /// Last update timestamp.
    pub updated_at: DateTime<Utc>,
    /// Parent session ID (for `/tree`).
    pub parent_session_id: Option<Uuid>,
    /// Optional workflow ID.
    pub workflow_id: Option<Uuid>,
}

/// Wakeup event emitted to the parent session when a background subagent changes state.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SubagentEvent {
    /// Subagent started.
    Started {
        /// Subagent ID.
        id: SubagentId,
        /// Subagent label.
        name: String,
    },
    /// Subagent completed successfully.
    Completed {
        /// Subagent ID.
        id: SubagentId,
        /// Subagent label.
        name: String,
        /// Final result.
        result: String,
    },
    /// Subagent failed.
    Failed {
        /// Subagent ID.
        id: SubagentId,
        /// Subagent label.
        name: String,
        /// Error detail.
        error: String,
    },
    /// Subagent was stopped.
    Stopped {
        /// Subagent ID.
        id: SubagentId,
        /// Subagent label.
        name: String,
    },
}

/// Execution strategy for multi-step workflows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WorkflowMode {
    /// Run steps sequentially, substituting `{{prev}}` with prior output.
    Sequential,
    /// Run all steps in parallel.
    Parallel,
}

/// Single step in a [`WorkflowSpec`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowStep {
    /// Step label.
    pub name: String,
    /// Step prompt template.
    pub prompt: String,
    /// Optional tool subset.
    pub tools: Option<Vec<String>>,
}

/// Multi-step subagent workflow specification.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowSpec {
    /// Workflow name.
    pub name: String,
    /// Execution mode.
    pub mode: WorkflowMode,
    /// Ordered steps.
    pub steps: Vec<WorkflowStep>,
}
