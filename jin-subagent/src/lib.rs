//! Subagent orchestration crate for Jin Agent v0.91+.

pub mod error;
pub mod orchestrator;
pub mod tools;
pub mod types;

pub use error::SubagentError;
pub use orchestrator::{SubagentManager, SubagentRunner};
pub use tools::{SubagentToolRegistry, SubagentToolSpec};
pub use types::{
    SubagentEvent, SubagentId, SubagentMessage, SubagentRecord, SubagentState, WorkflowMode,
    WorkflowSpec, WorkflowStep,
};
