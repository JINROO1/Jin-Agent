//! JSON-lines RPC wire types compatible with Python SDKs and remote `jin server`/`jin client`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Environment variable storing the Bearer authentication token for `jin server` and `jin client`.
pub const AUTH_TOKEN_ENV: &str = "JIN_SERVER_AUTH_TOKEN";

/// Incoming RPC request message.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcRequest {
    /// Optional caller-assigned correlation ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// RPC command type (e.g. `prompt`, `clear_queue`, `get_state`, `compact`).
    #[serde(rename = "type")]
    pub kind: String,
    /// Optional command payload fields.
    #[serde(default)]
    pub payload: Value,
}

impl RpcRequest {
    /// Builds a new request with optional correlation ID.
    pub fn new(id: Option<String>, kind: impl Into<String>, payload: Value) -> Self {
        Self {
            id,
            kind: kind.into(),
            payload,
        }
    }
}

/// Outgoing RPC response message.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RpcResponse {
    /// Correlation ID copied from the request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Discriminator (`response`).
    #[serde(rename = "type")]
    pub kind: String,
    /// Original command name.
    pub command: String,
    /// Whether the command succeeded.
    pub success: bool,
    /// Optional JSON result body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
    /// Optional error message when `success` is false.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl RpcResponse {
    /// Builds a successful RPC response.
    pub fn ok(id: Option<String>, command: impl Into<String>, data: Option<Value>) -> Self {
        Self {
            id,
            kind: "response".to_string(),
            command: command.into(),
            success: true,
            data,
            error: None,
        }
    }

    /// Builds an error RPC response.
    pub fn err(
        id: Option<String>,
        command: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            id,
            kind: "response".to_string(),
            command: command.into(),
            success: false,
            data: None,
            error: Some(message.into()),
        }
    }
}

/// Constant-time comparison used for Bearer token validation.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Validates an HTTP `Authorization: Bearer <token>` header against `expected`.
pub fn verify_bearer_token(auth_header: Option<&str>, expected: &str) -> bool {
    if expected.is_empty() {
        return false;
    }
    let Some(header) = auth_header else {
        return false;
    };
    let Some(provided) = header
        .strip_prefix("Bearer ")
        .or_else(|| header.strip_prefix("bearer "))
    else {
        return false;
    };
    constant_time_eq(provided.trim().as_bytes(), expected.as_bytes())
}
