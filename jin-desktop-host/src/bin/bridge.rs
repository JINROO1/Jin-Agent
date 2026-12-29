//! Headless loopback HTTP + SSE bridge exposing `jin_desktop_host::DesktopHost`
//! so the web preview and local tooling execute the real `jin-core` Rust agent
//! with per-process bearer-token authentication (`JIN_BRIDGE_TOKEN`).

use jin_desktop_host::{
    ApprovalDecisionDto, DesktopConfigPatch, DesktopHost, ExtensionTrustAction, HostEvent,
};
use serde_json::{json, Value};
use std::path::PathBuf;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const MAX_BODY_BYTES: usize = 16 * 1024 * 1024;

#[tokio::main]
async fn main() {
    let port: u16 = std::env::var("JIN_BRIDGE_PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(3089);
    let token = std::env::var("JIN_BRIDGE_TOKEN").unwrap_or_default();
    let workspace = std::env::var("JIN_WORKSPACE_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    let host = match DesktopHost::new(workspace) {
        Ok(h) => h,
        Err(err) => {
            eprintln!("Failed to initialize Jin DesktopHost: {err}");
            std::process::exit(1);
        }
    };

    let listener = match TcpListener::bind(("127.0.0.1", port)).await {
        Ok(l) => l,
        Err(err) => {
            eprintln!("Failed to bind jin-desktop-bridge on 127.0.0.1:{port}: {err}");
            std::process::exit(1);
        }
    };
    eprintln!("jin-desktop-bridge listening on http://127.0.0.1:{port}");

    loop {
        let Ok((stream, _)) = listener.accept().await else {
            continue;
        };
        let host_clone = host.clone();
        let token_clone = token.clone();
        tokio::spawn(async move {
            let _ = handle_connection(stream, host_clone, token_clone).await;
        });
    }
}

async fn read_http_request(stream: &mut TcpStream) -> Option<(String, String, Vec<(String, String)>, Vec<u8>)> {
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    let header_end = loop {
        let n = stream.read(&mut chunk).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        if buf.len() > 64 * 1024 {
            return None;
        }
    };
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.lines();
    let first = lines.next()?;
    let mut parts = first.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?.to_string();
    let mut headers = Vec::new();
    let mut content_len = 0usize;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().to_string();
            if key == "content-length" {
                content_len = val.parse().unwrap_or(0).min(MAX_BODY_BYTES);
            }
            headers.push((key, val));
        }
    }
    let mut body = buf[header_end + 4..].to_vec();
    while body.len() < content_len {
        let n = stream.read(&mut chunk).await.ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&chunk[..n]);
        if body.len() > MAX_BODY_BYTES {
            break;
        }
    }
    body.truncate(content_len);
    Some((method, target, headers, body))
}

fn header_value<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

fn parse_query(target: &str) -> (&str, Vec<(String, String)>) {
    if let Some((path, q)) = target.split_once('?') {
        let params = q
            .split('&')
            .filter_map(|pair| {
                let (k, v) = pair.split_once('=')?;
                Some((url_decode(k), url_decode(v)))
            })
            .collect();
        (path, params)
    } else {
        (target, Vec::new())
    }
}

fn url_decode(s: &str) -> String {
    let mut out = Vec::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    out.push(v);
                    i += 3;
                    continue;
                }
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn query_param<'a>(params: &'a [(String, String)], name: &str) -> Option<&'a str> {
    params
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

async fn write_json(stream: &mut TcpStream, status: &str, payload: &Value) {
    let body = serde_json::to_string(payload).unwrap_or_else(|_| "{}".into());
    let resp = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = stream.write_all(resp.as_bytes()).await;
}

async fn write_bytes(stream: &mut TcpStream, status: &str, content_type: &str, body: &[u8]) {
    let hdr = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(hdr.as_bytes()).await;
    let _ = stream.write_all(body).await;
}

fn parse_json(body: &[u8]) -> Result<Value, String> {
    if body.is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_slice(body).map_err(|e| format!("Invalid JSON body: {e}"))
}

async fn handle_sse(mut stream: TcpStream, host: DesktopHost) {
    let hdr = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: keep-alive\r\n\r\n: connected\n\n";
    if stream.write_all(hdr.as_bytes()).await.is_err() {
        return;
    }
    let mut rx = host.subscribe();
    let mut keepalive = tokio::time::interval(std::time::Duration::from_secs(15));
    loop {
        tokio::select! {
            _ = keepalive.tick() => {
                if stream.write_all(b": ping\n\n").await.is_err() {
                    break;
                }
            }
            evt = rx.recv() => {
                match evt {
                    Ok(ev) => {
                        if let Ok(line) = serde_json::to_string(&ev) {
                            let frame = format!("data: {line}\n\n");
                            if stream.write_all(frame.as_bytes()).await.is_err() {
                                break;
                            }
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                }
            }
        }
    }
}

async fn handle_connection(
    mut stream: TcpStream,
    host: DesktopHost,
    expected_token: String,
) -> Result<(), ()> {
    let Some((method, target, headers, body)) = read_http_request(&mut stream).await else {
        return Ok(());
    };
    let (path, params) = parse_query(&target);

    if path == "/health" {
        write_json(&mut stream, "200 OK", &json!({ "ok": true, "running": host.is_turn_running() })).await;
        return Ok(());
    }

    // Require bearer token when JIN_BRIDGE_TOKEN is configured.
    if !expected_token.is_empty() {
        let auth = header_value(&headers, "authorization").unwrap_or("");
        let expected = format!("Bearer {expected_token}");
        if auth != expected {
            write_json(&mut stream, "401 Unauthorized", &json!({ "error": "Unauthorized bridge request" })).await;
            return Ok(());
        }
    }

    if method == "GET" && path == "/events" {
        handle_sse(stream, host).await;
        return Ok(());
    }

    if method == "GET" && path == "/preview/asset" {
        let rel = query_param(&params, "path").unwrap_or("index.html");
        match host.read_preview_asset(rel) {
            Ok((bytes, mime)) => write_bytes(&mut stream, "200 OK", mime, &bytes).await,
            Err(err) => write_json(&mut stream, "404 Not Found", &json!({ "error": err })).await,
        }
        return Ok(());
    }

    let result: Result<Value, String> = match (method.as_str(), path) {
        ("GET", "/workspace") => host
            .get_workspace_summary()
            .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
        ("POST", "/workspace/root") => match parse_json(&body) {
            Ok(v) => {
                let p = v.get("path").and_then(Value::as_str).unwrap_or("");
                host.set_workspace_root(p).await.map(|r| json!({ "root": r }))
            }
            Err(e) => Err(e),
        },
        ("GET", "/file") => {
            let p = query_param(&params, "path").unwrap_or("");
            host.read_workspace_file(p)
                .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
        }
        ("GET", "/file/attachment") => {
            let p = query_param(&params, "path").unwrap_or("");
            host.read_workspace_attachment(p)
                .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
        }
        ("GET", "/docs") => serde_json::to_value(host.list_docs()).map_err(|e| e.to_string()),
        ("GET", "/doc") => {
            let key = query_param(&params, "key").unwrap_or("");
            host.read_doc(key).map(|content| json!({ "content": content }))
        }
        ("GET", "/config") => host
            .get_config()
            .await
            .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
        ("PUT", "/config") => match serde_json::from_slice::<DesktopConfigPatch>(&body) {
            Ok(patch) => host
                .update_config(patch)
                .await
                .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
            Err(e) => Err(format!("Invalid config patch: {e}")),
        },
        ("GET", "/providers") => serde_json::to_value(host.list_providers()).map_err(|e| e.to_string()),
        ("POST", "/providers/key") => match parse_json(&body) {
            Ok(v) => {
                let id = v.get("providerId").and_then(Value::as_str).unwrap_or("");
                let key = v.get("apiKey").and_then(Value::as_str).unwrap_or("");
                host.set_provider_api_key(id, key)
                    .await
                    .and_then(|p| serde_json::to_value(p).map_err(|e| e.to_string()))
            }
            Err(e) => Err(e),
        },
        ("DELETE", "/providers/key") => {
            let id = query_param(&params, "providerId").unwrap_or("");
            host.remove_provider_api_key(id)
                .await
                .and_then(|p| serde_json::to_value(p).map_err(|e| e.to_string()))
        }
        ("POST", "/providers/models") => match parse_json(&body) {
            Ok(v) => {
                let id = v.get("providerId").and_then(Value::as_str).unwrap_or("");
                let key = v.get("apiKey").and_then(Value::as_str);
                host.discover_provider_models(id, key)
                    .await
                    .and_then(|r| serde_json::to_value(r).map_err(|e| e.to_string()))
            }
            Err(e) => Err(e),
        },
        ("GET", "/sessions") => host
            .list_sessions()
            .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
        ("GET", "/sessions/active") => {
            serde_json::to_value(host.active_session().await).map_err(|e| e.to_string())
        }
        ("POST", "/sessions") => match parse_json(&body) {
            Ok(v) => {
                let name = v.get("name").and_then(Value::as_str);
                host.create_session(name)
                    .await
                    .and_then(|s| serde_json::to_value(s).map_err(|e| e.to_string()))
            }
            Err(e) => Err(e),
        },
        ("POST", "/sessions/open") => match parse_json(&body) {
            Ok(v) => {
                let id = v.get("id").and_then(Value::as_str).unwrap_or("");
                host.open_session(id)
                    .await
                    .and_then(|s| serde_json::to_value(s).map_err(|e| e.to_string()))
            }
            Err(e) => Err(e),
        },
        ("PATCH", "/sessions") => match parse_json(&body) {
            Ok(v) => {
                let id = v.get("id").and_then(Value::as_str).unwrap_or("");
                let name = v.get("name").and_then(Value::as_str).unwrap_or("");
                host.rename_session(id, name)
                    .await
                    .and_then(|s| serde_json::to_value(s).map_err(|e| e.to_string()))
            }
            Err(e) => Err(e),
        },
        ("DELETE", "/sessions") => {
            let id = query_param(&params, "id").unwrap_or("");
            host.delete_session(id).await.map(|deleted| json!({ "deleted": deleted }))
        }
        ("POST", "/sessions/fork") => match parse_json(&body) {
            Ok(v) => {
                let id = v.get("id").and_then(Value::as_str).unwrap_or("");
                let name = v.get("name").and_then(Value::as_str);
                host.fork_session(id, name)
                    .await
                    .and_then(|s| serde_json::to_value(s).map_err(|e| e.to_string()))
            }
            Err(e) => Err(e),
        },
        ("GET", "/sessions/export") => {
            let id = query_param(&params, "id").unwrap_or("");
            let fmt = query_param(&params, "format").unwrap_or("md");
            if fmt.eq_ignore_ascii_case("json") {
                host.export_session_json(id).map(|json_text| json!({ "json": json_text }))
            } else {
                host.export_session_markdown(id).map(|md| json!({ "markdown": md }))
            }
        }
        ("POST", "/sessions/pin") => {
            match serde_json::from_slice::<jin_desktop_host::SessionPinRequest>(&body) {
                Ok(req) => host
                    .toggle_session_pin(req.message_id.as_deref())
                    .await
                    .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
                Err(e) => Err(format!("Invalid session pin request: {e}")),
            }
        }
        ("GET", "/templates") => {
            serde_json::to_value(host.list_custom_templates()).map_err(|e| e.to_string())
        }
        ("GET", "/history") => {
            serde_json::to_value(host.get_prompt_history()).map_err(|e| e.to_string())
        }
        ("POST", "/history") => {
            match serde_json::from_slice::<jin_desktop_host::AppendHistoryRequest>(&body) {
                Ok(req) => serde_json::to_value(host.append_prompt_history(req))
                    .map_err(|e| e.to_string()),
                Err(e) => Err(format!("Invalid history request: {e}")),
            }
        }
        ("GET", "/checkpoints") => {
            serde_json::to_value(host.list_checkpoints().await).map_err(|e| e.to_string())
        }
        ("POST", "/checkpoints/rollback") => {
            let steps = query_param(&params, "steps")
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(1);
            if steps > 1 {
                host.rollback_checkpoints(steps)
                    .await
                    .and_then(|r| serde_json::to_value(r).map_err(|e| e.to_string()))
            } else {
                host.rollback_last_checkpoint()
                    .await
                    .and_then(|r| serde_json::to_value(r).map_err(|e| e.to_string()))
            }
        }
        ("POST", "/agent/compact") => host
            .compact_session()
            .await
            .map(|(before, after)| json!({ "originalTokens": before, "compactedTokens": after })),
        ("POST", "/agent/prompt") => match serde_json::from_slice::<jin_desktop_host::SendPromptRequest>(&body) {
            Ok(req) => host
                .send_prompt_with_attachments(req.prompt, req.attachments)
                .await
                .map(|_| json!({ "ok": true })),
            Err(e) => Err(format!("Invalid prompt request: {e}")),
        },
        ("POST", "/agent/cancel") => {
            host.cancel_turn();
            Ok(json!({ "ok": true }))
        }
        ("POST", "/agent/approval") => match parse_json(&body) {
            Ok(v) => {
                let id = v.get("id").and_then(Value::as_str).unwrap_or("");
                let dec: ApprovalDecisionDto = serde_json::from_value(
                    v.get("decision").cloned().unwrap_or(json!("deny")),
                )
                .unwrap_or(ApprovalDecisionDto::Deny);
                Ok(json!({ "resolved": host.resolve_approval(id, dec) }))
            }
            Err(e) => Err(e),
        },
        ("POST", "/agent/ask") => match parse_json(&body) {
            Ok(v) => {
                let id = v.get("id").and_then(Value::as_str).unwrap_or("");
                let answer = v.get("answer").and_then(Value::as_str).unwrap_or("").to_string();
                Ok(json!({ "resolved": host.resolve_ask(id, answer) }))
            }
            Err(e) => Err(e),
        },
        ("GET", "/extensions") => {
            serde_json::to_value(host.list_extensions_separated()).map_err(|e| e.to_string())
        }
        ("POST", "/extensions/trust") => match parse_json(&body) {
            Ok(v) => {
                let name = v.get("name").and_then(Value::as_str).unwrap_or("");
                match serde_json::from_value::<ExtensionTrustAction>(
                    v.get("action").cloned().unwrap_or(json!("acknowledge")),
                ) {
                    Ok(action) => host
                        .set_extension_trust(name, action)
                        .and_then(|r| serde_json::to_value(r).map_err(|e| e.to_string())),
                    Err(e) => Err(format!("Invalid trust action: {e}")),
                }
            }
            Err(e) => Err(e),
        },
        ("GET", "/preview/detect") => {
            serde_json::to_value(host.detect_preview_targets()).map_err(|e| e.to_string())
        }
        ("GET", "/preview/status") => {
            serde_json::to_value(host.preview_status()).map_err(|e| e.to_string())
        }
        ("POST", "/preview/start") => match parse_json(&body) {
            Ok(v) => {
                let dir = v.get("dir").and_then(Value::as_str).unwrap_or(".");
                let script = v.get("script").and_then(Value::as_str).unwrap_or("dev");
                host.start_preview_server(dir, script)
                    .and_then(|st| serde_json::to_value(st).map_err(|e| e.to_string()))
            }
            Err(e) => Err(e),
        },
        ("POST", "/preview/stop") => {
            serde_json::to_value(host.stop_preview_server()).map_err(|e| e.to_string())
        }
        ("POST", "/preview/validate-url") => match parse_json(&body) {
            Ok(v) => {
                let url = v.get("url").and_then(Value::as_str).unwrap_or("");
                let allow = v.get("allowRemoteHttps").and_then(Value::as_bool).unwrap_or(false);
                host.validate_preview_url(url, allow).map(|u| json!({ "url": u }))
            }
            Err(e) => Err(e),
        },
        ("GET", "/git/status") => {
            serde_json::to_value(host.git_status()).map_err(|e| e.to_string())
        }
        ("GET", "/git/diff") => {
            serde_json::to_value(host.git_diff()).map_err(|e| e.to_string())
        }
        ("GET", "/git/review") => {
            serde_json::to_value(host.git_review()).map_err(|e| e.to_string())
        }
        ("POST", "/git/commit") => {
            match serde_json::from_slice::<jin_desktop_host::GitCommitRequest>(&body) {
                Ok(req) => host
                    .git_commit(req)
                    .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
                Err(e) => Err(format!("Invalid git commit request: {e}")),
            }
        }
        ("POST", "/git/revert") => {
            match serde_json::from_slice::<jin_desktop_host::GitRevertRequest>(&body) {
                Ok(req) => host
                    .git_revert_file(&req.path)
                    .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
                Err(e) => Err(format!("Invalid git revert request: {e}")),
            }
        }
        ("POST", "/shell/run") => {
            match serde_json::from_slice::<jin_desktop_host::ShellRunRequest>(&body) {
                Ok(req) => host
                    .run_shell_command(&req.command)
                    .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
                Err(e) => Err(format!("Invalid shell request: {e}")),
            }
        }
        ("GET", "/memories") => {
            let q = query_param(&params, "q");
            host.list_memories(q)
                .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
        }
        ("POST", "/memories") => {
            match serde_json::from_slice::<jin_desktop_host::MemoryCreateRequest>(&body) {
                Ok(req) => host
                    .add_memory(req)
                    .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
                Err(e) => Err(format!("Invalid memory request: {e}")),
            }
        }
        ("DELETE", "/memories") => {
            let id = query_param(&params, "id").unwrap_or("");
            host.delete_memory(id).map(|deleted| json!({ "deleted": deleted }))
        }
        ("GET", "/stats") => {
            serde_json::to_value(host.get_stats().await).map_err(|e| e.to_string())
        }
        ("GET", "/logs") => {
            let limit = query_param(&params, "n")
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(100);
            serde_json::to_value(host.list_logs(limit)).map_err(|e| e.to_string())
        }
        ("GET", "/agents/profiles") => {
            serde_json::to_value(host.list_agent_profiles()).map_err(|e| e.to_string())
        }
        ("POST", "/agents/profiles") => {
            match serde_json::from_slice::<jin_desktop_host::AgentProfileDto>(&body) {
                Ok(req) => host
                    .upsert_agent_profile(req)
                    .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
                Err(e) => Err(format!("Invalid agent profile: {e}")),
            }
        }
        ("DELETE", "/agents/profiles") => {
            let id = query_param(&params, "id").unwrap_or("");
            host.delete_agent_profile(id)
                .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
        }
        ("POST", "/providers/custom") => {
            match serde_json::from_slice::<jin_desktop_host::CustomProviderRequest>(&body) {
                Ok(req) => host
                    .add_custom_provider(req)
                    .await
                    .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
                Err(e) => Err(format!("Invalid custom provider request: {e}")),
            }
        }
        ("GET", "/mcp") => host
            .list_mcp_servers()
            .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
        ("POST", "/mcp") => match serde_json::from_slice::<jin_desktop_host::McpAddRequest>(&body) {
            Ok(req) => host
                .add_mcp_server(req)
                .await
                .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
            Err(e) => Err(format!("Invalid MCP request: {e}")),
        },
        ("DELETE", "/mcp") => {
            let id = query_param(&params, "id").unwrap_or("");
            host.remove_mcp_server(id)
                .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
        }
        ("POST", "/mcp/test") => host
            .test_mcp_servers()
            .await
            .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
        ("GET", "/tools") => {
            serde_json::to_value(host.list_tools_status()).map_err(|e| e.to_string())
        }
        ("POST", "/tools/toggle") => {
            match serde_json::from_slice::<jin_desktop_host::ToolToggleRequest>(&body) {
                Ok(req) => host
                    .toggle_tool(&req.name, req.active)
                    .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
                Err(e) => Err(format!("Invalid tool toggle request: {e}")),
            }
        }
        ("GET", "/subagents") => {
            let profiles = host.list_subagent_profiles();
            host.list_subagents()
                .await
                .map(|items| json!({ "profiles": profiles, "subagents": items }))
        }
        ("POST", "/subagents") => {
            match serde_json::from_slice::<jin_desktop_host::SubagentSpawnRequest>(&body) {
                Ok(req) => host
                    .spawn_subagent(req)
                    .await
                    .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
                Err(e) => Err(format!("Invalid subagent spawn request: {e}")),
            }
        }
        ("POST", "/subagents/stop") => match parse_json(&body) {
            Ok(v) => {
                let id = v.get("id").and_then(Value::as_str).unwrap_or("");
                host.stop_subagent(id)
                    .await
                    .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string()))
            }
            Err(e) => Err(e),
        },
        ("POST", "/subagents/steer") => {
            match serde_json::from_slice::<jin_desktop_host::SubagentSteerRequest>(&body) {
                Ok(req) => host
                    .steer_subagent(req)
                    .await
                    .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
                Err(e) => Err(format!("Invalid subagent steer request: {e}")),
            }
        }
        ("GET", "/doctor") => {
            serde_json::to_value(host.run_doctor()).map_err(|e| e.to_string())
        }
        ("POST", "/agent/undo") => host
            .undo_last_turn()
            .await
            .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
        ("POST", "/extensions/create") => {
            match serde_json::from_slice::<jin_desktop_host::ExtensionCreateRequest>(&body) {
                Ok(req) => host
                    .create_extension_scaffold(req)
                    .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
                Err(e) => Err(format!("Invalid extension create request: {e}")),
            }
        }
        ("POST", "/extensions/create-prompt") => {
            match serde_json::from_slice::<jin_desktop_host::CreateExtensionPromptRequest>(&body) {
                Ok(req) => host
                    .create_extension_prompt(req)
                    .await
                    .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
                Err(e) => Err(format!("Invalid extension prompt request: {e}")),
            }
        }
        ("GET", "/bansos/status") => {
            serde_json::to_value(host.get_bansos_status().await).map_err(|e| e.to_string())
        }
        ("POST", "/bansos/action") => {
            match serde_json::from_slice::<jin_desktop_host::BansosActionRequest>(&body) {
                Ok(req) => host
                    .run_bansos_action(req)
                    .await
                    .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
                Err(e) => Err(format!("Invalid bansos action request: {e}")),
            }
        }
        _ => {
            write_json(&mut stream, "404 Not Found", &json!({ "error": format!("Unknown route {method} {path}") })).await;
            return Ok(());
        }
    };

    match result {
        Ok(val) => write_json(&mut stream, "200 OK", &val).await,
        Err(err) => write_json(&mut stream, "400 Bad Request", &json!({ "error": err })).await,
    }
    Ok(())
}

// Unused import sanity check marker kept clean.
#[allow(dead_code)]
fn _uses_host_event(_e: &HostEvent) {}
