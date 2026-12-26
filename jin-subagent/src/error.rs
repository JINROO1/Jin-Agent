//! Error types for `jin-subagent`.

use crate::types::SubagentId;
use thiserror::Error;

/// Errors raised while managing or invoking subagents.
#[derive(Debug, Error)]
pub enum SubagentError {
    /// Requested subagent ID does not exist.
    #[error("subagent not found: {0}")]
    NotFound(SubagentId),

    /// Operation is invalid for the subagent's current state.
    #[error("invalid state for subagent {id}: expected {expected}, got {actual}")]
    InvalidState {
        /// Subagent ID.
        id: SubagentId,
        /// Expected state.
        expected: String,
        /// Actual state.
        actual: String,
    },

    /// Workflow specification was invalid.
    #[error("invalid workflow specification: {0}")]
    InvalidWorkflow(String),

    /// Underlying execution failed.
    #[error("subagent execution failed: {0}")]
    ExecutionFailed(String),

    /// Waiting for completion exceeded the timeout.
    #[error("timed out waiting for subagent {0}")]
    Timeout(SubagentId),
}
