//! Security primitives for Jin Agent: two-stage capability gate, command
//! mediation, extension trust lifecycle with kill-switch, and runtime resource quotas.

pub mod error;
pub mod extension_lifecycle;
pub mod gate;
pub mod mediation;
pub mod quota;

pub use error::SecurityError;
pub use extension_lifecycle::{
    AuditEntry, ExtensionLifecycleManager, ExtensionRecord, ExtensionTrustState,
};
pub use gate::{CapabilityDecision, CapabilityGate, CapabilityPolicy, RiskLevel};
pub use mediation::CommandMediator;
pub use quota::{QuotaSnapshot, QuotaTracker, ResourceQuota};
