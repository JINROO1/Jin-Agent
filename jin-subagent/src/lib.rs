//! Subagent orchestration crate for Jin Agent v1.0.2.

pub mod error;
pub mod orchestrator;
pub mod profiles;
pub mod tools;
pub mod types;

pub use error::SubagentError;
pub use orchestrator::{SubagentManager, SubagentRunner};
pub use profiles::{
    builtin_subagent_profiles, load_subagent_records, save_subagent_records, SubagentBudget,
    SubagentProfile,
};
pub use tools::{SubagentToolRegistry, SubagentToolSpec};
pub use types::{
    SubagentEvent, SubagentId, SubagentMessage, SubagentRecord, SubagentState, WorkflowMode,
    WorkflowSpec, WorkflowStep,
};
