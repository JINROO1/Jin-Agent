//! Domain error types for `jin-core`.

use thiserror::Error;

/// Errors returned by configuration, sessions, providers, tools, or the agent loop.
#[derive(Debug, Error)]
pub enum CoreError {
    /// Configuration file read/parse/write error.
    #[error("configuration error: {0}")]
    Config(String),

    /// Session persistence or lookup failure.
    #[error("session error: {0}")]
    Session(String),

    /// Provider lookup, authentication, or streaming error.
    #[error("provider error ({provider}): {message}")]
    Provider {
        /// Provider identifier.
        provider: String,
        /// Error detail.
        message: String,
    },

    /// Tool lookup or execution failure.
    #[error("tool '{tool}' error: {message}")]
    Tool {
        /// Tool identifier.
        tool: String,
        /// Error detail.
        message: String,
    },

    /// Security policy rejection forwarded from `jin-security`.
    #[error(transparent)]
    Security(#[from] jin_security::SecurityError),

    /// Subagent error forwarded from `jin-subagent`.
    #[error(transparent)]
    Subagent(#[from] jin_subagent::SubagentError),

    /// Agent loop hit the maximum tool iteration ceiling.
    #[error("maximum tool iterations ({0}) exceeded")]
    MaxIterations(usize),

    /// Operation was cancelled by the user or caller.
    #[error("operation cancelled")]
    Cancelled,

    /// Standard I/O error.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}
