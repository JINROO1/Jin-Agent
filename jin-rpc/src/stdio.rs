//! Shared RPC command dispatcher and JSON-lines stdin/stdout server (`--mode rpc`).

use crate::error::RpcError;
use crate::protocol::{RpcRequest, RpcResponse};
use jin_core::{Agent, AgentEvent, SessionManager, ThinkingLevel};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, watch, Mutex};

/// Shared runtime state backing both stdio RPC and HTTP server RPC.
pub struct RpcRuntime {
    /// Active agent instance.
    pub agent: Mutex<Agent>,
    /// Queued pending prompts (`enqueue`, `clear_queue`).
    pub queue: Mutex<VecDeque<String>>,
    /// Cancellation sender for active prompt runs.
    pub cancel_tx: watch::Sender<bool>,
    /// Optional session manager for cross-directory forking.
    pub session_manager: Option<SessionManager>,
}

impl RpcRuntime {
    /// Creates a new RPC runtime wrapping `agent`.
    pub fn new(agent: Agent, session_manager: Option<SessionManager>) -> Self {
        let (cancel_tx, _) = watch::channel(false);
        Self {
            agent: Mutex::new(agent),
            queue: Mutex::new(VecDeque::new()),
            cancel_tx,
            session_manager,
        }
    }
}

/// Dispatches a single [`RpcRequest`] against `runtime` and optionally emits
/// streaming [`AgentEvent`] values to `event_tx`.
pub async fn handle_request(
    runtime: &Arc<RpcRuntime>,
    req: RpcRequest,
    event_tx: Option<mpsc::Sender<AgentEvent>>,
) -> RpcResponse {
    let cmd = req.kind.as_str();
    match cmd {
        "ping" => RpcResponse::ok(req.id, cmd, Some(json!({ "pong": true }))),
        "enqueue" => {
            let prompt = req
                .payload
                .get("prompt")
                .or_else(|| req.payload.get("message"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            if prompt.is_empty() {
                return RpcResponse::err(req.id, cmd, "missing 'prompt' field");
            }
            let mut q = runtime.queue.lock().await;
            q.push_back(prompt);
            RpcResponse::ok(req.id, cmd, Some(json!({ "queued": q.len() })))
        }
        "clear_queue" => {
            let mut q = runtime.queue.lock().await;
            let cleared = q.len();
            q.clear();
            RpcResponse::ok(req.id, cmd, Some(json!({ "cleared": cleared })))
        }
        "abort" => {
            let _ = runtime.cancel_tx.send(true);
            RpcResponse::ok(req.id, cmd, Some(json!({ "aborted": true })))
        }
        "prompt" => {
            let prompt = req
                .payload
                .get("prompt")
                .or_else(|| req.payload.get("message"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            if prompt.trim().is_empty() {
                return RpcResponse::err(req.id, cmd, "missing 'prompt' field");
            }
            let _ = runtime.cancel_tx.send(false);
            let cancel_rx = runtime.cancel_tx.subscribe();
            let (tx, mut rx) = mpsc::channel::<AgentEvent>(128);
            let forward = tokio::spawn(async move {
                let mut captured = Vec::new();
                while let Some(evt) = rx.recv().await {
                    if let Some(ref outer) = event_tx {
                        let _ = outer.send(evt.clone()).await;
                    }
                    captured.push(evt);
                }
                captured
            });
            let mut agent = runtime.agent.lock().await;
            let result = agent.run_prompt(&prompt, tx, Some(cancel_rx)).await;
            let total_tokens = agent.session().token_count();
            drop(agent);
            let _ = forward.await;
            match result {
                Ok(text) => RpcResponse::ok(
                    req.id,
                    cmd,
                    Some(json!({ "response": text, "total_tokens": total_tokens })),
                ),
                Err(err) => RpcResponse::err(req.id, cmd, err.to_string()),
            }
        }
        "get_state" => {
            let agent = runtime.agent.lock().await;
            let queued = runtime.queue.lock().await.len();
            let cfg = agent.config();
            let session = agent.session();
            RpcResponse::ok(
                req.id,
                cmd,
                Some(json!({
                    "session_id": session.id.to_string(),
                    "session_name": session.name,
                    "workdir": session.workdir().to_string_lossy(),
                    "provider": cfg.provider,
                    "model": cfg.model,
                    "thinking_level": cfg.thinking_level.to_string(),
                    "message_count": session.messages().len(),
                    "token_count": session.token_count(),
                    "queued_prompts": queued,
                    "active_tools": agent.tools().active_tool_names(),
                })),
            )
        }
        "list_tools" => {
            let agent = runtime.agent.lock().await;
            let active = agent.tools().active_tool_names();
            let all: Vec<Value> = agent
                .tools()
                .list_tools()
                .into_iter()
                .map(|(name, desc)| {
                    json!({
                        "name": name,
                        "description": desc,
                        "active": active.contains(&name),
                    })
                })
                .collect();
            RpcResponse::ok(req.id, cmd, Some(json!({ "tools": all })))
        }
        "set_active_tools" => {
            let include_essentials = req
                .payload
                .get("include_essentials")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            let names: Option<Vec<String>> = req
                .payload
                .get("tools")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str().map(ToString::to_string))
                        .collect()
                });
            let agent = runtime.agent.lock().await;
            agent.tools().set_active_tools(names, include_essentials);
            let active = agent.tools().active_tool_names();
            RpcResponse::ok(req.id, cmd, Some(json!({ "active_tools": active })))
        }
        "set_model" => {
            let provider = req
                .payload
                .get("provider")
                .and_then(|v| v.as_str())
                .map(ToString::to_string);
            let model = req
                .payload
                .get("model")
                .and_then(|v| v.as_str())
                .map(ToString::to_string);
            let mut agent = runtime.agent.lock().await;
            agent.update_config(|cfg| {
                if let Some(p) = provider.clone() {
                    cfg.provider = p;
                }
                if let Some(m) = model.clone() {
                    cfg.model = m;
                }
            });
            RpcResponse::ok(
                req.id,
                cmd,
                Some(json!({
                    "provider": agent.config().provider,
                    "model": agent.config().model,
                })),
            )
        }
        "set_thinking" => {
            let raw = req
                .payload
                .get("level")
                .and_then(|v| v.as_str())
                .unwrap_or("medium")
                .to_ascii_lowercase();
            let level = match raw.as_str() {
                "off" => ThinkingLevel::Off,
                "low" => ThinkingLevel::Low,
                "medium" => ThinkingLevel::Medium,
                "high" => ThinkingLevel::High,
                other => {
                    return RpcResponse::err(
                        req.id,
                        cmd,
                        format!("unknown thinking level '{other}' (expected off|low|medium|high)"),
                    );
                }
            };
            let mut agent = runtime.agent.lock().await;
            agent.update_config(|cfg| cfg.thinking_level = level);
            RpcResponse::ok(req.id, cmd, Some(json!({ "thinking_level": level.to_string() })))
        }
        "compact" => {
            let mut agent = runtime.agent.lock().await;
            let (before, after) = agent.compact_now();
            RpcResponse::ok(
                req.id,
                cmd,
                Some(json!({ "original_tokens": before, "compacted_tokens": after })),
            )
        }
        "fork_session" => {
            let new_name = req
                .payload
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("forked-session")
                .to_string();
            let target_dir = req
                .payload
                .get("workdir")
                .and_then(|v| v.as_str())
                .map(PathBuf::from);
            let mut agent = runtime.agent.lock().await;
            let workdir = target_dir.unwrap_or_else(|| agent.session().workdir().to_path_buf());
            let forked = agent.session().fork(new_name, workdir);
            let forked_id = forked.id.to_string();
            if let Some(ref mgr) = runtime.session_manager {
                if let Err(err) = mgr.save(&forked) {
                    return RpcResponse::err(req.id, cmd, err.to_string());
                }
            }
            agent.set_session(forked);
            RpcResponse::ok(req.id, cmd, Some(json!({ "session_id": forked_id })))
        }
        other => RpcResponse::err(req.id, other, format!("unknown RPC command: {other}")),
    }
}

/// Runs the JSON-lines RPC loop reading from stdin and writing responses/events to stdout.
pub async fn run_stdio_rpc(runtime: Arc<RpcRuntime>) -> Result<(), RpcError> {
    let stdin = tokio::io::stdin();
    let stdout = Arc::new(Mutex::new(tokio::io::stdout()));
    let mut lines = BufReader::new(stdin).lines();

    while let Some(line) = lines.next_line().await? {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: RpcRequest = match serde_json::from_str(trimmed) {
            Ok(r) => r,
            Err(err) => {
                let resp = RpcResponse::err(None, "parse", format!("invalid JSON request: {err}"));
                write_json_line(&stdout, &resp).await?;
                continue;
            }
        };

        if req.kind == "prompt" {
            let rt = Arc::clone(&runtime);
            let out = Arc::clone(&stdout);
            tokio::spawn(async move {
                let (evt_tx, mut evt_rx) = mpsc::channel::<AgentEvent>(128);
                let out_events = Arc::clone(&out);
                let event_writer = tokio::spawn(async move {
                    while let Some(evt) = evt_rx.recv().await {
                        if let Ok(mut buf) = serde_json::to_string(&evt) {
                            buf.push('\n');
                            let mut guard = out_events.lock().await;
                            let _ = guard.write_all(buf.as_bytes()).await;
                            let _ = guard.flush().await;
                        }
                    }
                });
                let response = handle_request(&rt, req, Some(evt_tx)).await;
                let _ = event_writer.await;
                let _ = write_json_line(&out, &response).await;
            });
            continue;
        }

        let (evt_tx, mut evt_rx) = mpsc::channel::<AgentEvent>(128);
        let out_events = Arc::clone(&stdout);
        let event_writer = tokio::spawn(async move {
            while let Some(evt) = evt_rx.recv().await {
                if let Ok(mut buf) = serde_json::to_string(&evt) {
                    buf.push('\n');
                    let mut guard = out_events.lock().await;
                    let _ = guard.write_all(buf.as_bytes()).await;
                    let _ = guard.flush().await;
                }
            }
        });

        let response = handle_request(&runtime, req, Some(evt_tx)).await;
        let _ = event_writer.await;
        write_json_line(&stdout, &response).await?;
    }

    Ok(())
}

async fn write_json_line(
    stdout: &Arc<Mutex<tokio::io::Stdout>>,
    value: &RpcResponse,
) -> Result<(), RpcError> {
    let mut line = serde_json::to_string(value)?;
    line.push('\n');
    let mut guard = stdout.lock().await;
    guard.write_all(line.as_bytes()).await?;
    guard.flush().await?;
    Ok(())
}
