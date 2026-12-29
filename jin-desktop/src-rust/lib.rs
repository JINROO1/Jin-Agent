//! Pure-Rust Jin Desktop server crate.
//!
//! Serves the compiled Jin Desktop React workbench (`jin-desktop/dist`) and
//! documentation vector assets (`docs/assets`) directly from memory, wired
//! in-process to `jin_desktop_host::DesktopHost` over authenticated loopback
//! HTTP + SSE with zero Tauri, GTK, or WebKit dependency.

use jin_desktop_host::{
    ApprovalDecisionDto, DesktopConfigPatch, DesktopHost, ExtensionTrustAction, HostEvent,
};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::PathBuf;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use uuid::Uuid;

include!(concat!(env!("OUT_DIR"), "/embedded_assets.rs"));

const MAX_BODY_BYTES: usize = 16 * 1024 * 1024;
const SESSION_COOKIE_NAME: &str = "jin_desktop_token";

#[derive(Debug, Clone)]
pub struct ServerConfig {
    pub port: u16,
    pub workdir: PathBuf,
    pub auth_token: Option<String>,
}

pub struct RunningServer {
    pub addr: SocketAddr,
    pub token: String,
    shutdown_tx: Option<oneshot::Sender<()>>,
    task: JoinHandle<()>,
}

impl RunningServer {
    pub fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.addr.port())
    }

    pub fn launch_url(&self) -> String {
        format!("http://127.0.0.1:{}/?token={}", self.addr.port(), self.token)
    }

    pub async fn shutdown(mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        let task = std::mem::replace(&mut self.task, tokio::spawn(async {}));
        let _ = task.await;
    }
}

impl Drop for RunningServer {
    fn drop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
    }
}

pub async fn start_server(host: DesktopHost, config: ServerConfig) -> Result<RunningServer, String> {
    let listener = TcpListener::bind(("127.0.0.1", config.port))
        .await
        .map_err(|e| format!("Failed to bind Jin Desktop on 127.0.0.1:{}: {e}", config.port))?;
    let addr = listener
        .local_addr()
        .map_err(|e| format!("Failed to read bound socket address: {e}"))?;
    let token = config
        .auth_token
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| Uuid::new_v4().simple().to_string());

    let (shutdown_tx, mut shutdown_rx) = oneshot::channel::<()>();
    let token_clone = token.clone();
    let task = tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = &mut shutdown_rx => {
                    break;
                }
                accepted = listener.accept() => {
                    let Ok((stream, _)) = accepted else {
                        continue;
                    };
                    let host_c = host.clone();
                    let tok_c = token_clone.clone();
                    let port = addr.port();
                    tokio::spawn(async move {
                        let _ = handle_connection(stream, host_c, tok_c, port).await;
                    });
                }
            }
        }
    });

    Ok(RunningServer {
        addr,
        token,
        shutdown_tx: Some(shutdown_tx),
        task,
    })
}

pub fn lookup_embedded_asset<'a>(
    table: &'a [(&'a str, &'a str, &'a [u8])],
    raw_rel: &str,
) -> Option<(&'a str, &'a [u8])> {
    let clean = raw_rel.trim().trim_start_matches('/');
    if clean.is_empty() || clean.contains('\0') {
        return None;
    }
    if clean.split('/').any(|seg| seg == ".." || seg == "." || seg.is_empty()) {
        return None;
    }
    table
        .iter()
        .find(|(path, _, _)| *path == clean)
        .map(|(_, mime, bytes)| (*mime, *bytes))
}

fn extract_cookie<'a>(cookie_header: &'a str, name: &str) -> Option<&'a str> {
    for part in cookie_header.split(';') {
        let trimmed = part.trim();
        if let Some((k, v)) = trimmed.split_once('=') {
            if k.trim() == name {
                return Some(v.trim());
            }
        }
    }
    None
}

fn is_authorized(headers: &[(String, String)], expected_token: &str) -> bool {
    if expected_token.is_empty() {
        return true;
    }
    if let Some(auth) = header_value(headers, "authorization") {
        if let Some(bearer) = auth.strip_prefix("Bearer ") {
            if bearer.trim() == expected_token {
                return true;
            }
        }
    }
    if let Some(cookie) = header_value(headers, "cookie") {
        if extract_cookie(cookie, SESSION_COOKIE_NAME) == Some(expected_token) {
            return true;
        }
    }
    false
}

fn is_same_origin_mutation(headers: &[(String, String)], port: u16) -> bool {
    if let Some(origin) = header_value(headers, "origin") {
        let allowed_loopback = format!("http://127.0.0.1:{port}");
        let allowed_localhost = format!("http://localhost:{port}");
        return origin == allowed_loopback || origin == allowed_localhost;
    }
    // Native/CLI/same-origin requests without Origin header are allowed once Bearer/Cookie auth passed,
    // or explicitly marked via X-Jin-Client.
    header_value(headers, "x-jin-client") == Some("desktop") || header_value(headers, "origin").is_none()
}

async fn read_http_request(
    stream: &mut TcpStream,
) -> Option<(String, String, Vec<(String, String)>, Vec<u8>)> {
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

async fn write_bytes(
    stream: &mut TcpStream,
    status: &str,
    content_type: &str,
    cache_control: &str,
    extra_header: Option<&str>,
    body: &[u8],
    send_body: bool,
) {
    let mut hdr = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nCache-Control: {cache_control}\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    if let Some(extra) = extra_header {
        hdr.push_str(extra);
        hdr.push_str("\r\n");
    }
    hdr.push_str("\r\n");
    let _ = stream.write_all(hdr.as_bytes()).await;
    if send_body {
        let _ = stream.write_all(body).await;
    }
}

async fn write_session_redirect(stream: &mut TcpStream, token: &str) {
    let resp = format!(
        "HTTP/1.1 302 Found\r\nLocation: /\r\nSet-Cookie: {SESSION_COOKIE_NAME}={token}; HttpOnly; SameSite=Strict; Path=/\r\nCache-Control: no-store\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    );
    let _ = stream.write_all(resp.as_bytes()).await;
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
    port: u16,
) -> Result<(), ()> {
    let Some((method, target, headers, body)) = read_http_request(&mut stream).await else {
        return Ok(());
    };
    let (path, params) = parse_query(&target);

    if path == "/health" || path == "/healthz" {
        write_json(
            &mut stream,
            "200 OK",
            &json!({
                "ok": true,
                "running": host.is_turn_running(),
                "mode": "pure-rust",
                "embeddedUi": !DIST_ASSETS.is_empty(),
            }),
        )
        .await;
        return Ok(());
    }

    // Bootstrap authenticated session cookie when launched with `?token=...`.
    if method == "GET" && (path == "/" || path == "/index.html") {
        if let Some(tok) = query_param(&params, "token") {
            if !expected_token.is_empty() && tok == expected_token {
                write_session_redirect(&mut stream, &expected_token).await;
                return Ok(());
            }
        }
    }

    // Protected backend + preview endpoints.
    let is_api = path.starts_with("/api/") || path == "/api" || path.starts_with("/preview-fs/");
    if is_api {
        if !is_authorized(&headers, &expected_token) {
            write_json(
                &mut stream,
                "401 Unauthorized",
                &json!({ "error": "Unauthorized Jin Desktop session" }),
            )
            .await;
            return Ok(());
        }
        let is_mutation = matches!(method.as_str(), "POST" | "PUT" | "PATCH" | "DELETE");
        if is_mutation && !is_same_origin_mutation(&headers, port) {
            write_json(
                &mut stream,
                "403 Forbidden",
                &json!({ "error": "Cross-origin mutation rejected" }),
            )
            .await;
            return Ok(());
        }
    }

    if method == "GET" && path == "/api/events" {
        handle_sse(stream, host).await;
        return Ok(());
    }

    if (method == "GET" || method == "HEAD") && path.starts_with("/preview-fs/") {
        let rel = url_decode(&path["/preview-fs/".len()..]);
        let rel_trimmed = if rel.is_empty() { "index.html" } else { rel.as_str() };
        match host.read_preview_asset(rel_trimmed) {
            Ok((bytes, mime)) => {
                write_bytes(
                    &mut stream,
                    "200 OK",
                    mime,
                    "no-store",
                    None,
                    &bytes,
                    method == "GET",
                )
                .await
            }
            Err(err) => {
                write_json(&mut stream, "404 Not Found", &json!({ "error": err })).await
            }
        }
        return Ok(());
    }

    if path.starts_with("/api/") {
        let api_path = &path["/api".len()..];
        let result: Result<Value, String> = match (method.as_str(), api_path) {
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
            ("GET", "/providers") => {
                serde_json::to_value(host.list_providers()).map_err(|e| e.to_string())
            }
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
                host.delete_session(id)
                    .await
                    .map(|deleted| json!({ "deleted": deleted }))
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
                    host.export_session_json(id)
                        .map(|json_text| json!({ "json": json_text }))
                } else {
                    host.export_session_markdown(id)
                        .map(|md| json!({ "markdown": md }))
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
                    let answer = v
                        .get("answer")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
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
                    let allow = v
                        .get("allowRemoteHttps")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    host.validate_preview_url(url, allow)
                        .map(|u| json!({ "url": u }))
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
            ("POST", "/mcp") => {
                match serde_json::from_slice::<jin_desktop_host::McpAddRequest>(&body) {
                    Ok(req) => host
                        .add_mcp_server(req)
                        .await
                        .and_then(|v| serde_json::to_value(v).map_err(|e| e.to_string())),
                    Err(e) => Err(format!("Invalid MCP request: {e}")),
                }
            }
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
                write_json(
                    &mut stream,
                    "404 Not Found",
                    &json!({ "error": format!("Unknown route {method} {path}") }),
                )
                .await;
                return Ok(());
            }
        };

        match result {
            Ok(val) => write_json(&mut stream, "200 OK", &val).await,
            Err(err) => write_json(&mut stream, "400 Bad Request", &json!({ "error": err })).await,
        }
        return Ok(());
    }

    if method != "GET" && method != "HEAD" {
        write_json(&mut stream, "405 Method Not Allowed", &json!({ "error": "Method not allowed" })).await;
        return Ok(());
    }

    // Serve embedded documentation vector assets (/docs/assets/*).
    if let Some(rel) = path.strip_prefix("/docs/assets/") {
        let decoded = url_decode(rel);
        if let Some((mime, bytes)) = lookup_embedded_asset(DOC_ASSETS, &decoded) {
            write_bytes(
                &mut stream,
                "200 OK",
                mime,
                "public, max-age=300",
                None,
                bytes,
                method == "GET",
            )
            .await;
            return Ok(());
        }
        write_json(&mut stream, "404 Not Found", &json!({ "error": "Asset not found" })).await;
        return Ok(());
    }

    // Serve embedded React/Vite static bundle (`jin-desktop/dist/`).
    if path != "/" && path != "/index.html" {
        let decoded = url_decode(path.trim_start_matches('/'));
        if let Some((mime, bytes)) = lookup_embedded_asset(DIST_ASSETS, &decoded) {
            let cache = if mime.starts_with("text/html") {
                "no-store"
            } else {
                "public, max-age=300"
            };
            write_bytes(
                &mut stream,
                "200 OK",
                mime,
                cache,
                None,
                bytes,
                method == "GET",
            )
            .await;
            return Ok(());
        }
    }

    if let Some((mime, bytes)) = lookup_embedded_asset(DIST_ASSETS, "index.html") {
        write_bytes(
            &mut stream,
            "200 OK",
            mime,
            "no-store",
            None,
            bytes,
            method == "GET",
        )
        .await;
        return Ok(());
    }

    write_json(
        &mut stream,
        "503 Service Unavailable",
        &json!({
            "error": "Jin Desktop frontend bundle was not embedded at build time. Run `npm run build:desktop` before `cargo build -p jin-desktop`.",
        }),
    )
    .await;
    Ok(())
}

#[allow(dead_code)]
fn _uses_host_event(_e: &HostEvent) {}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    #[test]
    fn lookup_embedded_asset_blocks_traversal_and_empty_paths() {
        let sample: &[(&str, &str, &[u8])] = &[
            ("index.html", "text/html; charset=utf-8", b"<html></html>"),
            ("assets/app.js", "text/javascript; charset=utf-8", b"console.log(1)"),
        ];
        assert!(lookup_embedded_asset(sample, "").is_none());
        assert!(lookup_embedded_asset(sample, "../etc/passwd").is_none());
        assert!(lookup_embedded_asset(sample, "assets/../secret").is_none());
        assert!(lookup_embedded_asset(sample, "foo\0bar").is_none());

        let hit = lookup_embedded_asset(sample, "/assets/app.js").expect("hit");
        assert_eq!(hit.0, "text/javascript; charset=utf-8");
        assert_eq!(hit.1, b"console.log(1)");
    }

    #[test]
    fn auth_and_same_origin_checks_enforce_session_security() {
        let hdrs_bearer = vec![("authorization".into(), "Bearer tok-123".into())];
        assert!(is_authorized(&hdrs_bearer, "tok-123"));
        assert!(!is_authorized(&hdrs_bearer, "tok-999"));

        let hdrs_cookie = vec![("cookie".into(), "foo=bar; jin_desktop_token=tok-123".into())];
        assert!(is_authorized(&hdrs_cookie, "tok-123"));

        let cross_origin = vec![("origin".into(), "https://evil.example".into())];
        assert!(!is_same_origin_mutation(&cross_origin, 4040));

        let same_origin = vec![("origin".into(), "http://127.0.0.1:4040".into())];
        assert!(is_same_origin_mutation(&same_origin, 4040));
    }

    async fn raw_http(addr: SocketAddr, req: &str) -> (u16, String, String) {
        let mut s = TcpStream::connect(addr).await.expect("connect");
        s.write_all(req.as_bytes()).await.expect("write");
        let mut buf = Vec::new();
        s.read_to_end(&mut buf).await.expect("read");
        let raw = String::from_utf8_lossy(&buf).to_string();
        let (head, body) = raw.split_once("\r\n\r\n").unwrap_or((&raw, ""));
        let status = head
            .lines()
            .next()
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|c| c.parse::<u16>().ok())
            .unwrap_or(0);
        (status, head.to_string(), body.to_string())
    }

    #[tokio::test]
    async fn pure_rust_server_serves_health_auth_workspace_docs_and_extensions() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let ws = tmp.path().join("workspace");
        let home = tmp.path().join("jin-home");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(ws.join("index.html"), "<h1>Pure Rust Jin</h1>").unwrap();

        let host = DesktopHost::with_home(ws.clone(), home).expect("DesktopHost");
        let server = start_server(
            host,
            ServerConfig {
                port: 0,
                workdir: ws,
                auth_token: Some("secret-test-token".into()),
            },
        )
        .await
        .expect("start_server");

        let (status, _, health_body) =
            raw_http(server.addr, "GET /health HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").await;
        assert_eq!(status, 200);
        assert!(health_body.contains("pure-rust"));

        let (unauth_status, _, _) = raw_http(
            server.addr,
            "GET /api/workspace HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
        )
        .await;
        assert_eq!(unauth_status, 401);

        let (redirect_status, redirect_head, _) = raw_http(
            server.addr,
            "GET /?token=secret-test-token HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
        )
        .await;
        assert_eq!(redirect_status, 302);
        assert!(redirect_head.contains("jin_desktop_token=secret-test-token"));

        let (docs_status, _, docs_body) = raw_http(
            server.addr,
            "GET /api/docs HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer secret-test-token\r\n\r\n",
        )
        .await;
        assert_eq!(docs_status, 200);
        assert!(docs_body.contains("desktop"));

        let (ext_status, _, ext_body) = raw_http(
            server.addr,
            "GET /api/extensions HTTP/1.1\r\nHost: 127.0.0.1\r\nCookie: jin_desktop_token=secret-test-token\r\n\r\n",
        )
        .await;
        assert_eq!(ext_status, 200);
        assert!(ext_body.contains("desktop-extensions"));

        let (preview_status, _, preview_body) = raw_http(
            server.addr,
            "GET /preview-fs/index.html HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer secret-test-token\r\n\r\n",
        )
        .await;
        assert_eq!(preview_status, 200);
        assert!(preview_body.contains("Pure Rust Jin"));

        server.shutdown().await;
    }
}
