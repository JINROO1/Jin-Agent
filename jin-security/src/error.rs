//! Domain error types for `jin-security`.

use thiserror::Error;

/// Errors produced by security checks, mediation, quotas, or extension lifecycle management.
#[derive(Debug, Error)]
pub enum SecurityError {
    /// A tool invocation was denied by the capability gate.
    #[error("capability violation for tool '{tool}': {reason}")]
    CapabilityViolation {
        /// Tool name.
        tool: String,
        /// Denial explanation.
        reason: String,
    },

    /// A shell command matched a forbidden pattern in the mediator.
    #[error("command blocked by mediator ({rule}): {command}")]
    CommandBlocked {
        /// Name of the rule that matched.
        rule: String,
        /// Command snippet that triggered the rule.
        command: String,
    },

    /// A compiled security regex failed to initialize.
    #[error("invalid security pattern '{pattern}': {source}")]
    InvalidPattern {
        /// Pattern text.
        pattern: String,
        /// Underlying regex error.
        source: regex::Error,
    },

    /// A runtime resource quota was exceeded.
    #[error("resource quota exceeded: {resource} ({used}/{limit})")]
    QuotaExceeded {
        /// Resource name.
        resource: String,
        /// Current usage.
        used: u64,
        /// Configured ceiling.
        limit: u64,
    },

    /// An extension attempted an illegal trust-state transition.
    #[error("invalid extension lifecycle transition for '{extension}': {from} -> {to}")]
    InvalidTransition {
        /// Extension identifier.
        extension: String,
        /// Previous state.
        from: String,
        /// Target state.
        to: String,
    },

    /// An extension is unknown or has been killed.
    #[error("extension '{extension}' blocked: {reason}")]
    ExtensionBlocked {
        /// Extension identifier.
        extension: String,
        /// Reason it cannot run.
        reason: String,
    },
}
