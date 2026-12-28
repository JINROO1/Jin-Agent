//! Model Context Protocol (MCP) client supporting `stdio` and HTTP streamable
//! transports plus all five exposure modes: `Direct`, `ModelOnly`, `Codemode`,
//! `Deferred`, and `Hidden`.

use crate::error::ExtError;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::Mutex;

/// How an MCP tool is exposed to the agent and user interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum McpExposureMode {
    /// Visible in UI and directly callable by the model.
    #[default]
    Direct,
    /// Callable by the model but omitted from standard UI listings.
    ModelOnly,
    /// Exposed exclusively inside `codemode` scripts.
    Codemode,
    /// Schema loaded lazily on demand.
    Deferred,
    /// Registered internally without exposing to model or UI.
    Hidden,
}

impl McpExposureMode {
    /// Returns true if the tool schema should be sent directly to the LLM.
    pub fn visible_to_model(self) -> bool {
        matches!(self, Self::Direct | Self::ModelOnly)
    }

    /// Returns true if the tool should appear in UI listings.
    pub fn visible_in_ui(self) -> bool {
        matches!(self, Self::Direct | Self::Deferred)
    }

    /// Returns true if callable from codemode scripts.
    pub fn available_in_codemode(self) -> bool {
        !matches!(self, Self::Hidden)
    }
}

/// Metadata describing an MCP server tool.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpToolSpec {
    /// Tool name on the server.
    pub name: String,
    /// Human-readable description.
    #[serde(default)]
    pub description: String,
    /// JSON Schema of input arguments.
    #[serde(default = "default_schema")]
    pub input_schema: Value,
    /// Exposure mode policy.
    #[serde(default)]
    pub exposure: McpExposureMode,
}

fn default_schema() -> Value {
    json!({ "type": "object", "properties": {} })
}

/// Transport configuration for connecting to an MCP server.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "transport", rename_all = "lowercase")]
pub enum McpServerConfig {
    /// Spawn a local process speaking JSON-RPC 2.0 over stdin/stdout.
    Stdio {
        /// Server identifier.
        name: String,
        /// Command executable.
        command: String,
        /// Command arguments.
        #[serde(default)]
        args: Vec<String>,
        /// Default exposure mode for tools discovered on this server.
        #[serde(default)]
        exposure: McpExposureMode,
    },
    /// Communicate with a remote HTTP streamable MCP endpoint.
    Http {
        /// Server identifier.
        name: String,
        /// Endpoint URL.
        url: String,
        /// Optional Bearer token.
        #[serde(default)]
        auth_token: Option<String>,
        /// Default exposure mode for tools discovered on this server.
        #[serde(default)]
        exposure: McpExposureMode,
    },
}

struct StdioState {
    _child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

/// Connected MCP client speaking JSON-RPC 2.0 over `stdio` or HTTP streamable.
pub struct McpClient {
    name: String,
    exposure: McpExposureMode,
    next_id: AtomicU64,
    transport: McpTransport,
}

enum McpTransport {
    Stdio(Arc<Mutex<StdioState>>),
    Http {
        client: reqwest::Client,
        url: String,
        auth_token: Option<String>,
    },
}

impl McpClient {
    /// Connects to an MCP server described by `config`.
    pub async fn connect(config: McpServerConfig) -> Result<Self, ExtError> {
        match config {
            McpServerConfig::Stdio {
                name,
                command,
                args,
                exposure,
            } => {
                let mut child = Command::new(&command)
                    .args(&args)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .stderr(Stdio::null())
                    .spawn()?;
                let stdin = child.stdin.take().ok_or_else(|| {
                    ExtError::Mcp(format!("failed to capture stdin for MCP server '{name}'"))
                })?;
                let stdout = child.stdout.take().ok_or_else(|| {
                    ExtError::Mcp(format!("failed to capture stdout for MCP server '{name}'"))
                })?;
                Ok(Self {
                    name,
                    exposure,
                    next_id: AtomicU64::new(1),
                    transport: McpTransport::Stdio(Arc::new(Mutex::new(StdioState {
                        _child: child,
                        stdin,
                        stdout: BufReader::new(stdout),
                    }))),
                })
            }
            McpServerConfig::Http {
                name,
                url,
                auth_token,
                exposure,
            } => {
                let client = reqwest::Client::builder()
                    .timeout(std::time::Duration::from_secs(30))
                    .build()?;
                Ok(Self {
                    name,
                    exposure,
                    next_id: AtomicU64::new(1),
                    transport: McpTransport::Http {
                        client,
                        url,
                        auth_token,
                    },
                })
            }
        }
    }

    /// Server identifier.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Default exposure mode for tools from this server.
    pub fn exposure(&self) -> McpExposureMode {
        self.exposure
    }

    /// Sends the MCP `initialize` handshake.
    pub async fn initialize(&self) -> Result<Value, ExtError> {
        self.request(
            "initialize",
            json!({
                "protocolVersion": "2024-11-05",
                "clientInfo": { "name": "jin-agent-rs", "version": env!("CARGO_PKG_VERSION") },
                "capabilities": {}
            }),
        )
        .await
    }

    /// Discovers tools from the server and applies the configured [`McpExposureMode`].
    pub async fn list_tools(&self) -> Result<Vec<McpToolSpec>, ExtError> {
        let result = self.request("tools/list", json!({})).await?;
        let mut specs = Vec::new();
        if let Some(arr) = result.get("tools").and_then(|v| v.as_array()) {
            for item in arr {
                let Some(name) = item.get("name").and_then(|v| v.as_str()) else {
                    continue;
                };
                specs.push(McpToolSpec {
                    name: name.to_string(),
                    description: item
                        .get("description")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string(),
                    input_schema: item
                        .get("inputSchema")
                        .cloned()
                        .unwrap_or_else(default_schema),
                    exposure: self.exposure,
                });
            }
        }
        Ok(specs)
    }

    /// Calls a tool on the remote MCP server.
    pub async fn call_tool(&self, tool: &str, arguments: Value) -> Result<Value, ExtError> {
        self.request(
            "tools/call",
            json!({
                "name": tool,
                "arguments": arguments,
            }),
        )
        .await
    }

    /// Sends a raw JSON-RPC 2.0 request over the active transport.
    pub async fn request(&self, method: &str, params: Value) -> Result<Value, ExtError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let payload = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        });

        let response: Value = match &self.transport {
            McpTransport::Stdio(state) => {
                let mut guard = state.lock().await;
                let mut line = serde_json::to_string(&payload)?;
                line.push('\n');
                guard.stdin.write_all(line.as_bytes()).await?;
                guard.stdin.flush().await?;

                let deadline = std::time::Duration::from_secs(30);
                loop {
                    let mut resp_line = String::new();
                    let read = tokio::time::timeout(deadline, guard.stdout.read_line(&mut resp_line))
                        .await
                        .map_err(|_| {
                            ExtError::Mcp(format!(
                                "MCP stdio server '{}' timed out waiting for '{method}' response",
                                self.name
                            ))
                        })??;
                    if read == 0 {
                        return Err(ExtError::Mcp(format!(
                            "MCP stdio server '{}' closed stream unexpectedly",
                            self.name
                        )));
                    }
                    let trimmed = resp_line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    let parsed: Value = serde_json::from_str(trimmed)?;
                    // Skip server-initiated JSON-RPC notifications (no id).
                    if parsed.get("id").is_none() {
                        continue;
                    }
                    if parsed.get("id").and_then(Value::as_u64) == Some(id) {
                        break parsed;
                    }
                }
            }
            McpTransport::Http {
                client,
                url,
                auth_token,
            } => {
                let mut req = client
                    .post(url)
                    .header("content-type", "application/json")
                    .header("accept", "application/json, text/event-stream")
                    .json(&payload);
                if let Some(token) = auth_token {
                    req = req.bearer_auth(token);
                }
                let resp = req.send().await?;
                let status = resp.status();
                let body = resp.text().await?;
                if !status.is_success() {
                    return Err(ExtError::Mcp(format!(
                        "MCP HTTP server '{}' returned {status}: {body}",
                        self.name
                    )));
                }
                parse_http_or_sse_json(&body)?
            }
        };

        if let Some(err) = response.get("error") {
            return Err(ExtError::Mcp(format!(
                "MCP '{}' error on '{method}': {err}",
                self.name
            )));
        }
        Ok(response.get("result").cloned().unwrap_or(Value::Null))
    }
}

/// Parses either plain JSON or streamable SSE `data: {...}` payloads.
fn parse_http_or_sse_json(body: &str) -> Result<Value, ExtError> {
    let trimmed = body.trim();
    if trimmed.starts_with('{') {
        return Ok(serde_json::from_str(trimmed)?);
    }
    let mut last_json = None;
    for line in trimmed.lines() {
        if let Some(data) = line.strip_prefix("data:") {
            let candidate = data.trim();
            if candidate.starts_with('{') {
                last_json = Some(serde_json::from_str::<Value>(candidate)?);
            }
        }
    }
    last_json.ok_or_else(|| ExtError::Mcp("empty or non-JSON MCP HTTP response".to_string()))
}

/// Filters MCP tool specs according to their exposure policy for a target context.
pub fn filter_tools_for_model(specs: &[McpToolSpec]) -> Vec<&McpToolSpec> {
    specs.iter().filter(|s| s.exposure.visible_to_model()).collect()
}

/// Filters MCP tool specs available inside codemode scripts.
pub fn filter_tools_for_codemode(specs: &[McpToolSpec]) -> Vec<&McpToolSpec> {
    specs.iter().filter(|s| s.exposure.available_in_codemode()).collect()
}
