//! Security primitives for Jin Agent: two-stage capability gate, command
//! mediation, extension trust lifecycle with kill-switch, runtime resource quotas,
//! secret redaction, granular permissions, SHA-256 pinning, budgets, and keyring.

pub mod error;
pub mod extension_lifecycle;
pub mod gate;
pub mod mediation;
pub mod quota;
pub mod secrets;

pub use error::SecurityError;
pub use extension_lifecycle::{
    AuditEntry, ExtensionLifecycleManager, ExtensionRecord, ExtensionTrustState,
};
pub use gate::{CapabilityDecision, CapabilityGate, CapabilityPolicy, RiskLevel};
pub use mediation::CommandMediator;
pub use quota::{QuotaSnapshot, QuotaTracker, ResourceQuota};
pub use secrets::{
    compute_dir_sha256, compute_sha256_hex, verify_extension_hash, BudgetCheck, BudgetLedger,
    BudgetPolicy, ExtensionHashPin, KeyringStore, PermissionDecision, PermissionRules,
    SecretRedactor,
};
