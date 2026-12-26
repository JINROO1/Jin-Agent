//! HTTP client (`jin client`) talking to a remote `jin server` using Bearer authentication.

use crate::error::RpcError;
use crate::protocol::{RpcRequest, RpcResponse, AUTH_TOKEN_ENV};
use serde_json::{json, Value};

/// Client for invoking commands on a remote `jin server` instance.
#[derive(Debug, Clone)]
pub struct RpcClient {
    base_url: String,
    auth_token: String,
    http: reqwest::Client,
}

impl RpcClient {
    /// Creates a new RPC client targeting `base_url` with `auth_token`.
    pub fn new(base_url: impl Into<String>, auth_token: impl Into<String>) -> Result<Self, RpcError> {
        let auth_token = auth_token.into();
        if auth_token.trim().is_empty() {
            return Err(RpcError::Unauthorized(format!(
                "client requires non-empty auth token (set {AUTH_TOKEN_ENV})"
            )));
        }
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(120))
            .build()?;
        Ok(Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            auth_token,
            http,
        })
    }

    /// Sends a typed [`RpcRequest`] to `POST /rpc`.
    pub async fn call(&self, kind: &str, payload: Value) -> Result<RpcResponse, RpcError> {
        let req = RpcRequest::new(Some("cli-1".to_string()), kind, payload);
        let url = format!("{}/rpc", self.base_url);
        let resp = self
            .http
            .post(&url)
            .bearer_auth(&self.auth_token)
            .json(&req)
            .send()
            .await?;
        let status = resp.status();
        let text = resp.text().await?;
        if status == reqwest::StatusCode::UNAUTHORIZED {
            return Err(RpcError::Unauthorized(text));
        }
        if !status.is_success() {
            return Err(RpcError::Protocol(format!("server returned {status}: {text}")));
        }
        let parsed: RpcResponse = serde_json::from_str(&text)?;
        Ok(parsed)
    }

    /// Checks remote `/health`.
    pub async fn health(&self) -> Result<Value, RpcError> {
        let url = format!("{}/health", self.base_url);
        let resp = self.http.get(&url).send().await?;
        let text = resp.text().await?;
        Ok(serde_json::from_str(&text)?)
    }

    /// Convenience wrapper sending a prompt to the remote server.
    pub async fn prompt(&self, text: &str) -> Result<RpcResponse, RpcError> {
        self.call("prompt", json!({ "prompt": text })).await
    }

    /// Convenience wrapper fetching remote agent state.
    pub async fn get_state(&self) -> Result<RpcResponse, RpcError> {
        self.call("get_state", json!({})).await
    }

    /// Convenience wrapper clearing the remote prompt queue.
    pub async fn clear_queue(&self) -> Result<RpcResponse, RpcError> {
        self.call("clear_queue", json!({})).await
    }
}
