//! Domain errors for JSON-lines RPC stdio, server, and client transports.

use thiserror::Error;

/// Errors returned by `jin-rpc`.
#[derive(Debug, Error)]
pub enum RpcError {
    /// I/O error reading/writing stdio or TCP streams.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// JSON serialization or deserialization failure.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    /// HTTP client request failure.
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    /// Core agent error.
    #[error("core error: {0}")]
    Core(#[from] jin_core::CoreError),

    /// Authentication failed (missing/invalid Bearer token).
    #[error("unauthorized: {0}")]
    Unauthorized(String),

    /// Protocol framing or unknown RPC command error.
    #[error("protocol error: {0}")]
    Protocol(String),
}
