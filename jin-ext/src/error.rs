//! Domain error types for extensions, skills, codemode, and MCP transports.

use thiserror::Error;

/// Errors returned by `jin-ext` components.
#[derive(Debug, Error)]
pub enum ExtError {
    /// I/O error reading manifests, skills, or stdio pipes.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    /// HTTP transport error during streamable MCP calls.
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    /// JSON serialization or deserialization failure.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    /// TOML manifest parse failure.
    #[error("TOML error: {0}")]
    Toml(#[from] toml::de::Error),

    /// Underlying security policy rejected an extension.
    #[error("security error: {0}")]
    Security(#[from] jin_security::SecurityError),

    /// Underlying core tool execution failure.
    #[error("core error: {0}")]
    Core(#[from] jin_core::CoreError),

    /// Extension manifest or lookup failure.
    #[error("extension error: {0}")]
    Extension(String),

    /// Skill discovery or parsing failure.
    #[error("skill error: {0}")]
    Skill(String),

    /// Codemode script parsing or execution failure.
    #[error("codemode error: {0}")]
    Codemode(String),

    /// MCP protocol or transport failure.
    #[error("MCP error: {0}")]
    Mcp(String),
}
