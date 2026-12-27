//! Local OpenAI-compatible HTTP/1.1 + SSE proxy server (`127.0.0.1:18080`,
//! auto-bumping up to +20 ports), routing between OpenCode Zen/Inference,
//! KiloCode gateway, cloud relays, and WARP `/64` egress.

use crate::bansos::core::{
    bansos_log, configured_port, now_ms, LocalRateLimiter, Upstream, HOST, KILO_CHAT_URL,
    RELAY_MAX_TOKENS, UPSTREAM_OPENCODE,
};
use crate::bansos::health::{
    clamp_retry_after_seconds, classify_upstream_error, client_retry_after_header,
    UpstreamErrorKind, UpstreamHealth,
};
use crate::bansos::models::{
    ensure_alive_catalog, get_alive_catalog, is_kilo_model, kilo_max_tokens_for,
};
use crate::bansos::relay::{auto_deploy_relay_if_env_available, get_relay_state, relay_fetch};
use crate::bansos::stream::{
    build_kilo_fallback_body, rewrite_model_in_json, StreamLineRestorer, ToolAliasRestorer,
};
use crate::bansos::warp::{
    ensure_warp_binaries_for_auto_hop, hop_and_track, is_warp_auto_activated,
    is_warp_auto_recovery_env, note_warp_hit, proactive_turn_opening, set_warp_auto_activated,
    warp_engine, warp_recovery_available, DEFAULT_MAX_HOPS,
};
use crate::bansos::wire::{
    burn_opencode_session, client_session_key, current_opencode_session, opencode_headers,
    refresh_opencode_ua, transform_opencode_body,
};
use futures_util::StreamExt;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use reqwest::Method;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock, RwLock};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{oneshot, Mutex};

const MAX_BODY_BYTES: usize = 32 * 1024 * 1024;
const OPENCODE_OVERLOAD_MAX_RETRIES: usize = 7;
const OPENCODE_OVERLOAD_BASE_MS: u64 = 800;
const OPENCODE_OVERLOAD_MAX_MS: u64 = 4_000;
const OPENCODE_FALLBACK_TTL_MS: u64 = 5 * 60_000;

/// Configuration for starting a `jin-bansos` HTTP proxy instance.
#[derive(Debug, Clone)]
pub struct ProxyConfig {
    /// Port to bind on `127.0.0.1` (`0` = ephemeral OS-assigned port; default tries `BANSOS_PORT` / `18080..=18100`).
    pub port: Option<u16>,
    /// Upstream OpenCode origin (default: `https://opencode.ai`).
    pub opencode_origin: String,
    /// Upstream KiloCode chat endpoint (default: `https://api.kilo.ai/api/gateway/chat/completions`).
    pub kilo_chat_url: String,
    /// Fallback model on KiloCode (default: `kilo-auto/free` or `BANSOS_KILO_FALLBACK_MODEL`).
    pub kilo_fallback_model: String,
    /// Enables automatic KiloCode fallback on OpenCode quota 429 (`BANSOS_KILO_FALLBACK != "0"`).
    pub kilo_fallback_enabled: bool,
    /// Enables automatic WARP `/64` hop recovery on quota/IP-flag (`BANSOS_WARP_AUTO != "0"`).
    pub warp_auto_recovery: bool,
}

impl Default for ProxyConfig {
    fn default() -> Self {
        let kilo_fallback_model = std::env::var("BANSOS_KILO_FALLBACK_MODEL")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| crate::bansos::core::DEFAULT_KILO_FALLBACK_MODEL.to_string());
        Self {
            port: None,
            opencode_origin: UPSTREAM_OPENCODE.to_string(),
            kilo_chat_url: KILO_CHAT_URL.to_string(),
            kilo_fallback_model,
            kilo_fallback_enabled: std::env::var("BANSOS_KILO_FALLBACK").ok().as_deref()
                != Some("0"),
            warp_auto_recovery: is_warp_auto_recovery_env(),
        }
    }
}

/// Lifecycle state of the shared loopback proxy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProxyState {
    /// Proxy has not been started yet.
    Idle,
    /// Proxy is starting.
    Starting,
    /// Proxy is listening on `127.0.0.1:<port>`.
    Listening {
        /// Bound loopback TCP port.
        port: u16,
    },
    /// Proxy failed to bind.
    Failed(String),
}

/// Handle controlling a running `jin-bansos` proxy server.
pub struct ProxyHandle {
    /// Bound loopback port.
    pub port: u16,
    shutdown_tx: Option<oneshot::Sender<()>>,
}

impl ProxyHandle {
    /// Stops the proxy listener loop cleanly.
    pub fn shutdown(&mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
    }
}

struct RuntimeShared {
    cfg: ProxyConfig,
    rate_limiter: Mutex<LocalRateLimiter>,
    health: Mutex<UpstreamHealth>,
    opencode_fallback_until: Mutex<HashMap<String, u64>>,
}

static PROXY_STATE: OnceLock<RwLock<ProxyState>> = OnceLock::new();
static SHARED_HANDLE: OnceLock<Mutex<Option<ProxyHandle>>> = OnceLock::new();

fn proxy_state_lock() -> &'static RwLock<ProxyState> {
    PROXY_STATE.get_or_init(|| RwLock::new(ProxyState::Idle))
}

fn shared_handle_lock() -> &'static Mutex<Option<ProxyHandle>> {
    SHARED_HANDLE.get_or_init(|| Mutex::new(None))
}

/// Returns the current shared proxy state.
pub fn get_proxy_state() -> ProxyState {
    match proxy_state_lock().read() {
        Ok(guard) => guard.clone(),
        Err(_) => ProxyState::Idle,
    }
}

fn set_proxy_state(next: ProxyState) {
    if let Ok(mut g) = proxy_state_lock().write() {
        *g = next;
    }
}

/// Returns a human-readable proxy description string matching `pi-bansos`.
pub fn describe_proxy() -> String {
    match get_proxy_state() {
        ProxyState::Idle => "proxy: not started".to_string(),
        ProxyState::Starting => "proxy: starting".to_string(),
        ProxyState::Listening { port } => format!("proxy: {HOST}:{port}"),
        ProxyState::Failed(err) => format!("proxy: bind failed ({err})"),
    }
}

/// Validates inbound proxy request path against `/v1/...` pattern and rejects `..` traversal.
pub fn validate_proxy_path(raw_path: &str) -> Option<String> {
    let clean = raw_path.trim_start_matches('/');
    let full = format!("/{clean}");
    if full.contains("..") {
        return None;
    }
    if !full.starts_with("/v1/") {
        return None;
    }
    let valid_chars = full.chars().all(|c| {
        c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '.' | ',' | '-' | '?' | '&' | '=')
    });
    if !valid_chars {
        return None;
    }
    Some(full)
}

/// Strips sensitive/hop-by-hop inbound headers and injects OpenCode v3 wire headers.
pub fn sanitize_opencode_headers(
    incoming: &HashMap<String, String>,
    target_host: &str,
    client_key: &str,
) -> HeaderMap {
    const STRIP: &[&str] = &[
        "authorization",
        "host",
        "x-forwarded-for",
        "x-forwarded-host",
        "x-forwarded-proto",
        "x-real-ip",
        "x-client-ip",
        "x-originate-ip",
        "cookie",
        "set-cookie",
        "proxy-connection",
        "proxy-authorization",
        "content-length",
        "transfer-encoding",
    ];
    let mut map = HeaderMap::new();
    for (k, v) in incoming {
        let lower = k.to_ascii_lowercase();
        if STRIP.contains(&lower.as_str()) || lower.starts_with(':') {
            continue;
        }
        if let (Ok(hn), Ok(hv)) = (
            HeaderName::from_bytes(lower.as_bytes()),
            HeaderValue::from_str(v),
        ) {
            map.insert(hn, hv);
        }
    }
    if let Ok(hv) = HeaderValue::from_str(target_host) {
        map.insert(reqwest::header::HOST, hv);
    }
    for (k, v) in opencode_headers(client_key) {
        if let (Ok(hn), Ok(hv)) = (
            HeaderName::from_bytes(k.as_bytes()),
            HeaderValue::from_str(&v),
        ) {
            map.insert(hn, hv);
        }
    }
    map.insert(
        HeaderName::from_static("accept-encoding"),
        HeaderValue::from_static("identity"),
    );
    map.insert(
        HeaderName::from_static("connection"),
        HeaderValue::from_static("close"),
    );
    map.insert(
        reqwest::header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    map
}

/// Starts a `jin-bansos` HTTP proxy with the given [`ProxyConfig`].
pub async fn start_proxy_with_config(cfg: ProxyConfig) -> Result<ProxyHandle, String> {
    let base_port = cfg.port.unwrap_or_else(configured_port);
    let mut bound: Option<TcpListener> = None;
    let max_tries = if base_port == 0 { 1 } else { 21 };
    let mut last_err = String::new();
    for offset in 0..max_tries {
        let candidate = base_port.saturating_add(offset as u16);
        match TcpListener::bind((HOST, candidate)).await {
            Ok(l) => {
                bound = Some(l);
                break;
            }
            Err(err) => {
                last_err = err.to_string();
                if err.kind() == std::io::ErrorKind::AddrInUse && offset + 1 < max_tries {
                    bansos_log(
                        "info",
                        &format!("port {candidate} taken — trying {}", candidate + 1),
                        None,
                    );
                    continue;
                }
                return Err(format!("bind {HOST}:{candidate} failed: {last_err}"));
            }
        }
    }
    let listener = bound.ok_or_else(|| format!("unable to bind {HOST}: {last_err}"))?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let shared = Arc::new(RuntimeShared {
        cfg,
        rate_limiter: Mutex::new(LocalRateLimiter::new()),
        health: Mutex::new(UpstreamHealth::new()),
        opencode_fallback_until: Mutex::new(HashMap::new()),
    });

    let (tx, mut rx) = oneshot::channel::<()>();
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = &mut rx => break,
                accepted = listener.accept() => {
                    let Ok((stream, addr)) = accepted else { break };
                    let peer_ip = addr.ip().to_string();
                    let rt = Arc::clone(&shared);
                    tokio::spawn(async move {
                        let mut stream = stream;
                        let mut headers_sent = false;
                        if let Err(err) =
                            handle_connection(&mut stream, &peer_ip, rt, &mut headers_sent).await
                        {
                            bansos_log("warn", "proxy connection error", Some(&err));
                            if !headers_sent {
                                let body = json!({
                                    "error": {
                                        "message": err,
                                        "type": "proxy_error"
                                    }
                                })
                                .to_string();
                                let _ = write_json_response(
                                    &mut stream,
                                    502,
                                    "Bad Gateway",
                                    &[],
                                    &body,
                                )
                                .await;
                            }
                        }
                    });
                }
            }
        }
    });

    Ok(ProxyHandle {
        port,
        shutdown_tx: Some(tx),
    })
}

/// Ensures the process-wide shared loopback proxy is running and returns its bound port.
pub async fn shared_proxy() -> Result<u16, String> {
    if let ProxyState::Listening { port } = get_proxy_state() {
        return Ok(port);
    }
    let mut guard = shared_handle_lock().lock().await;
    if let Some(ref handle) = *guard {
        set_proxy_state(ProxyState::Listening { port: handle.port });
        return Ok(handle.port);
    }
    set_proxy_state(ProxyState::Starting);
    match start_proxy_with_config(ProxyConfig::default()).await {
        Ok(handle) => {
            let port = handle.port;
            *guard = Some(handle);
            set_proxy_state(ProxyState::Listening { port });
            tokio::spawn(async {
                let _ = ensure_alive_catalog().await;
                refresh_opencode_ua().await;
                auto_deploy_relay_if_env_available().await;
                let warp_enabled = get_relay_state().warp.as_ref().is_some_and(|w| w.enabled);
                if warp_enabled && is_warp_auto_recovery_env() {
                    let mut eng = warp_engine().lock().await;
                    let _ = eng.ensure_started().await;
                }
            });
            Ok(port)
        }
        Err(err) => {
            set_proxy_state(ProxyState::Failed(err.clone()));
            Err(err)
        }
    }
}

/// Stops the shared loopback proxy if running and resets state to [`ProxyState::Idle`].
pub async fn release_shared_proxy() {
    let mut guard = shared_handle_lock().lock().await;
    if let Some(mut handle) = guard.take() {
        handle.shutdown();
    }
    set_proxy_state(ProxyState::Idle);
}

#[derive(Debug)]
struct ParsedRequest {
    method: String,
    target: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

fn decode_chunked(raw: &[u8]) -> Option<Vec<u8>> {
    let mut pos = 0usize;
    let mut out = Vec::new();
    loop {
        let line_end = raw[pos..].windows(2).position(|w| w == b"\r\n")? + pos;
        let size_line = std::str::from_utf8(&raw[pos..line_end]).ok()?;
        let hex_part = size_line.split(';').next()?.trim();
        let size = usize::from_str_radix(hex_part, 16).ok()?;
        pos = line_end + 2;
        if size == 0 {
            return Some(out);
        }
        if pos + size + 2 > raw.len() {
            return None;
        }
        out.extend_from_slice(&raw[pos..pos + size]);
        pos += size + 2;
    }
}

async fn read_http_request(stream: &mut TcpStream) -> Result<ParsedRequest, String> {
    let mut buf = Vec::with_capacity(4096);
    let mut tmp = [0u8; 4096];
    let hdr_end = loop {
        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos;
        }
        if buf.len() > 64 * 1024 {
            return Err("request headers too large".to_string());
        }
        let n = tokio::time::timeout(Duration::from_secs(30), stream.read(&mut tmp))
            .await
            .map_err(|_| "request header read timeout".to_string())?
            .map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("EOF before request headers".to_string());
        }
        buf.extend_from_slice(&tmp[..n]);
    };

    let header_str = String::from_utf8_lossy(&buf[..hdr_end]);
    let mut lines = header_str.lines();
    let req_line = lines.next().unwrap_or("");
    let mut parts = req_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_ascii_uppercase();
    let target = parts.next().unwrap_or("/").to_string();

    let mut headers = HashMap::new();
    let mut content_length = 0usize;
    let mut is_chunked = false;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim().to_ascii_lowercase();
            let val = v.trim().to_string();
            if key == "content-length" {
                content_length = val.parse::<usize>().unwrap_or(0);
            } else if key == "transfer-encoding" && val.to_ascii_lowercase().contains("chunked") {
                is_chunked = true;
            }
            headers.insert(key, val);
        }
    }

    if content_length > MAX_BODY_BYTES {
        return Err("payload too large".to_string());
    }

    let body_start = hdr_end + 4;
    let body = if is_chunked {
        loop {
            if let Some(decoded) = decode_chunked(&buf[body_start..]) {
                break decoded;
            }
            if buf.len() > MAX_BODY_BYTES {
                return Err("chunked payload too large".to_string());
            }
            let n = tokio::time::timeout(Duration::from_secs(30), stream.read(&mut tmp))
                .await
                .map_err(|_| "chunked request body read timeout".to_string())?
                .map_err(|e| e.to_string())?;
            if n == 0 {
                return Err("truncated chunked body".to_string());
            }
            buf.extend_from_slice(&tmp[..n]);
        }
    } else {
        while buf.len() < body_start + content_length {
            let n = tokio::time::timeout(Duration::from_secs(30), stream.read(&mut tmp))
                .await
                .map_err(|_| "request body read timeout".to_string())?
                .map_err(|e| e.to_string())?;
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&tmp[..n]);
        }
        let end = (body_start + content_length).min(buf.len());
        buf[body_start..end].to_vec()
    };

    Ok(ParsedRequest {
        method,
        target,
        headers,
        body,
    })
}

async fn write_json_response(
    stream: &mut TcpStream,
    status: u16,
    reason: &str,
    extra_headers: &[(&str, &str)],
    body: &str,
) -> std::io::Result<()> {
    let mut head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nCache-Control: no-cache\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n",
        body.len()
    );
    for (k, v) in extra_headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(body.as_bytes()).await?;
    stream.flush().await
}

async fn forward_streaming_response(
    stream: &mut TcpStream,
    resp: reqwest::Response,
    aliases: Option<&HashMap<String, String>>,
    rewrite_model: Option<String>,
    extra_headers: &[(&str, String)],
    headers_sent: &mut bool,
) -> Result<(), String> {
    let status = resp.status().as_u16();
    let reason = resp.status().canonical_reason().unwrap_or("OK");
    let ct = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("text/event-stream");
    let req_id = resp
        .headers()
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);

    let mut head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {ct}\r\nCache-Control: no-cache\r\nX-Accel-Buffering: no\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n"
    );
    if let Some(id) = req_id {
        head.push_str(&format!("X-Request-Id: {id}\r\n"));
    }
    for (k, v) in extra_headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    *headers_sent = true;
    stream
        .write_all(head.as_bytes())
        .await
        .map_err(|e| e.to_string())?;

    let mut line_restorer = StreamLineRestorer::new(aliases, rewrite_model);
    let mut byte_stream = resp.bytes_stream();
    let mut utf8_tail: Vec<u8> = Vec::new();
    while let Some(item) = byte_stream.next().await {
        let bytes = item.map_err(|e| e.to_string())?;
        utf8_tail.extend_from_slice(&bytes);
        let valid_len = match std::str::from_utf8(&utf8_tail) {
            Ok(_) => utf8_tail.len(),
            Err(e) => e.valid_up_to(),
        };
        if valid_len > 0 {
            let chunk_str = String::from_utf8_lossy(&utf8_tail[..valid_len]).to_string();
            utf8_tail.drain(..valid_len);
            let transformed = line_restorer.push_chunk(&chunk_str);
            if !transformed.is_empty() {
                stream
                    .write_all(transformed.as_bytes())
                    .await
                    .map_err(|e| e.to_string())?;
                stream.flush().await.map_err(|e| e.to_string())?;
            }
        } else if utf8_tail.len() > 8 {
            let lossy = String::from_utf8_lossy(&utf8_tail).to_string();
            utf8_tail.clear();
            let transformed = line_restorer.push_chunk(&lossy);
            if !transformed.is_empty() {
                stream
                    .write_all(transformed.as_bytes())
                    .await
                    .map_err(|e| e.to_string())?;
                stream.flush().await.map_err(|e| e.to_string())?;
            }
        }
    }
    if !utf8_tail.is_empty() {
        let lossy = String::from_utf8_lossy(&utf8_tail).to_string();
        let transformed = line_restorer.push_chunk(&lossy);
        if !transformed.is_empty() {
            let _ = stream.write_all(transformed.as_bytes()).await;
        }
    }
    let flushed = line_restorer.flush();
    if !flushed.is_empty() {
        let _ = stream.write_all(flushed.as_bytes()).await;
    }
    let _ = stream.flush().await;
    Ok(())
}

async fn try_serve_kilo_fallback(
    stream: &mut TcpStream,
    raw_body: &[u8],
    requested_model: &str,
    client_ip: &str,
    rt: &Arc<RuntimeShared>,
    headers_sent: &mut bool,
) -> Result<bool, String> {
    if !rt.cfg.kilo_fallback_enabled {
        return Ok(false);
    }
    let relay_state = get_relay_state();
    let relay_eligible = relay_state.enabled && !relay_state.url.is_empty();
    let fb_model = &rt.cfg.kilo_fallback_model;

    if !relay_eligible {
        if let Some(cd) = rt.health.lock().await.cooldown(Upstream::Kilo, fb_model) {
            let wait = cd.until_ms.saturating_sub(now_ms()).div_ceil(1000);
            return Err(format!("kilo {} cooldown ({wait}s)", cd.kind.as_str()));
        }
    }

    let max_tok = kilo_max_tokens_for(fb_model);
    let Some(fb_body) = build_kilo_fallback_body(raw_body, fb_model, max_tok) else {
        return Err("request body is not a JSON object".to_string());
    };
    let limit = rt
        .rate_limiter
        .lock()
        .await
        .check(client_ip, Upstream::Kilo);
    if !limit.ok {
        return Err(format!("kilo rate limit ({}s)", limit.retry_after_sec));
    }

    let is_stream = fb_body.get("stream").and_then(Value::as_bool) == Some(true);
    let mut hdrs = HeaderMap::new();
    hdrs.insert(
        reqwest::header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    let body_bytes = serde_json::to_vec(&fb_body).map_err(|e| e.to_string())?;
    let (resp, via) = relay_fetch(
        &rt.cfg.kilo_chat_url,
        Method::POST,
        &hdrs,
        Some(body_bytes),
        None,
    )
    .await?;

    if !resp.status().is_success() {
        let status = resp.status().as_u16();
        let ra = resp
            .headers()
            .get("retry-after")
            .and_then(|v| v.to_str().ok())
            .map(str::to_string);
        let text = resp.text().await.unwrap_or_default();
        rt.health
            .lock()
            .await
            .record_failure(Upstream::Kilo, fb_model, status, &text, ra.as_deref(), now_ms());
        bansos_log(
            "warn",
            &format!("kilo fallback refused via {via}: HTTP {status}"),
            None,
        );
        return Ok(false);
    }

    rt.health
        .lock()
        .await
        .record_success(Upstream::Kilo, fb_model);

    let extra = [(
        "X-Bansos-Fallback",
        format!("kilo:{fb_model}"),
    )];
    if is_stream {
        forward_streaming_response(
            stream,
            resp,
            None,
            Some(requested_model.to_string()),
            &extra,
            headers_sent,
        )
        .await?;
    } else {
        let status = resp.status().as_u16();
        let reason = resp.status().canonical_reason().unwrap_or("OK");
        let text = resp.text().await.unwrap_or_default();
        let out = rewrite_model_in_json(&text, requested_model);
        let fb_val = format!("kilo:{fb_model}");
        *headers_sent = true;
        let _ = write_json_response(
            stream,
            status,
            reason,
            &[("X-Bansos-Fallback", &fb_val)],
            &out,
        )
        .await;
    }
    Ok(true)
}

async fn handle_connection(
    stream: &mut TcpStream,
    client_ip: &str,
    rt: Arc<RuntimeShared>,
    headers_sent: &mut bool,
) -> Result<(), String> {
    let req = read_http_request(stream).await?;
    let relay_state = get_relay_state();

    if !matches!(req.method.as_str(), "GET" | "POST" | "OPTIONS" | "HEAD") {
        *headers_sent = true;
        let _ = write_json_response(stream, 405, "Method Not Allowed", &[], r#"{"error":"method not allowed"}"#).await;
        return Ok(());
    }
    if req.method == "OPTIONS" {
        *headers_sent = true;
        let head = "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Max-Age: 86400\r\nConnection: close\r\n\r\n";
        let _ = stream.write_all(head.as_bytes()).await;
        return Ok(());
    }
    if req.method == "GET" && (req.target == "/health" || req.target == "/health/") {
        *headers_sent = true;
        let ws = warp_engine().lock().await.status();
        let body = json!({
            "ok": true,
            "proxy": describe_proxy(),
            "relayEnabled": relay_state.enabled,
            "relayUrl": relay_state.url,
            "warp": ws,
            "models": get_alive_catalog().len()
        })
        .to_string();
        let _ = write_json_response(stream, 200, "OK", &[], &body).await;
        return Ok(());
    }
    if req.method == "GET" && (req.target == "/v1/models" || req.target == "/v1/models/") {
        *headers_sent = true;
        let data: Vec<Value> = get_alive_catalog()
            .into_iter()
            .map(|m| {
                json!({
                    "id": m.def.id,
                    "object": "model",
                    "created": 0,
                    "owned_by": if m.source == Upstream::Kilo { "kilocode" } else { "opencode" }
                })
            })
            .collect();
        let body = json!({ "object": "list", "data": data }).to_string();
        let _ = write_json_response(stream, 200, "OK", &[], &body).await;
        return Ok(());
    }

    let Some(clean_path) = validate_proxy_path(&req.target) else {
        *headers_sent = true;
        let _ = write_json_response(stream, 403, "Forbidden", &[], r#"{"error":"forbidden"}"#).await;
        return Ok(());
    };

    let mut parsed_body = serde_json::from_slice::<Value>(&req.body)
        .ok()
        .and_then(|v| v.as_object().cloned());
    let model = parsed_body
        .as_ref()
        .and_then(|b| b.get("model"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let is_kilo = !model.is_empty() && is_kilo_model(&model);
    let upstream = if is_kilo {
        Upstream::Kilo
    } else {
        Upstream::Opencode
    };

    let client_key = client_session_key(&req.headers);
    let mut muse_responses = false;
    let mut tool_aliases: HashMap<String, String> = HashMap::new();
    if upstream == Upstream::Opencode {
        if let Some(ref mut obj) = parsed_body {
            let tr = transform_opencode_body(obj, &client_key);
            muse_responses = tr.responses_path;
            tool_aliases = tr.tool_aliases;
        }
    }

    let fallback_key = format!("{}:{model}", upstream.as_str());
    let mut kilo_fallback_tried = false;

    if upstream == Upstream::Opencode && rt.cfg.kilo_fallback_enabled && !muse_responses {
        let parked = rt
            .opencode_fallback_until
            .lock()
            .await
            .get(&fallback_key)
            .is_some_and(|&until| until > now_ms());
        let quota_cd = rt
            .health
            .lock()
            .await
            .cooldown(Upstream::Opencode, &model)
            .is_some_and(|c| c.kind == UpstreamErrorKind::Quota);
        if parked || quota_cd {
            kilo_fallback_tried = true;
            if let Ok(true) =
                try_serve_kilo_fallback(stream, &req.body, &model, client_ip, &rt, headers_sent)
                    .await
            {
                return Ok(());
            }
            rt.opencode_fallback_until.lock().await.remove(&fallback_key);
        }
    }

    let limit = rt.rate_limiter.lock().await.check(client_ip, upstream);
    if !limit.ok {
        let wait = clamp_retry_after_seconds(limit.retry_after_sec);
        let wait_str = wait.to_string();
        let err_body = json!({
            "error": format!("{upstream} rate limit exceeded"),
            "retry_after_secs": wait
        })
        .to_string();
        *headers_sent = true;
        let _ = write_json_response(
            stream,
            429,
            "Too Many Requests",
            &[("Retry-After", &wait_str)],
            &err_body,
        )
        .await;
        return Ok(());
    }

    let cooldown = rt.health.lock().await.cooldown(upstream, &model);
    let relay_active = relay_state.enabled && !relay_state.url.is_empty();
    let env_proxy = std::env::var("BANSOS_OPENCODE_PROXY")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let warp_active = upstream == Upstream::Opencode
        && (relay_state.warp.as_ref().is_some_and(|w| w.enabled)
            || is_warp_auto_activated()
            || env_proxy.is_some()
            || (rt.cfg.warp_auto_recovery
                && cooldown
                    .is_some_and(|c| matches!(c.kind, UpstreamErrorKind::Quota | UpstreamErrorKind::IpFlagged))
                && warp_recovery_available().await));

    if let Some(cd) = cooldown {
        if !warp_active && !(cd.kind == UpstreamErrorKind::IpFlagged && relay_active) {
            let real_wait = cd.until_ms.saturating_sub(now_ms()).div_ceil(1000).max(1);
            let wait = clamp_retry_after_seconds(real_wait);
            let wait_str = wait.to_string();
            let (status, reason, msg) = if cd.kind == UpstreamErrorKind::Quota {
                (
                    429,
                    "Too Many Requests",
                    format!(
                        "{}: upstream free-quota cooldown (429); retry in {real_wait}s (or enable /bansos warp on)",
                        if model.is_empty() { upstream.as_str() } else { &model }
                    ),
                )
            } else {
                (
                    503,
                    "Service Unavailable",
                    format!("{upstream}: this network's IP is flagged by upstream (403); retry in {real_wait}s"),
                )
            };
            let body = json!({ "error": msg, "retry_after_secs": wait }).to_string();
            *headers_sent = true;
            let _ = write_json_response(stream, status, reason, &[("Retry-After", &wait_str)], &body).await;
            return Ok(());
        }
    }

    if is_kilo {
        let is_stream = parsed_body
            .as_ref()
            .and_then(|b| b.get("stream"))
            .and_then(Value::as_bool)
            == Some(true);
        let mut hdrs = HeaderMap::new();
        hdrs.insert(
            reqwest::header::CONTENT_TYPE,
            HeaderValue::from_static("application/json"),
        );
        let (resp, _via) = relay_fetch(
            &rt.cfg.kilo_chat_url,
            Method::POST,
            &hdrs,
            Some(req.body.clone()),
            None,
        )
        .await?;
        let status = resp.status().as_u16();
        if status == 429 || status == 403 {
            let ra = resp
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .map(str::to_string);
            let text = resp.text().await.unwrap_or_default();
            rt.health
                .lock()
                .await
                .record_failure(Upstream::Kilo, &model, status, &text, ra.as_deref(), now_ms());
            if let Some(clamped) = client_retry_after_header(ra.as_deref(), now_ms()) {
                *headers_sent = true;
                let _ = write_json_response(
                    stream,
                    status,
                    if status == 429 { "Too Many Requests" } else { "Forbidden" },
                    &[("Retry-After", &clamped)],
                    &text,
                )
                .await;
            } else {
                *headers_sent = true;
                let _ = write_json_response(stream, status, "Upstream Error", &[], &text).await;
            }
            return Ok(());
        }
        if resp.status().is_success() {
            rt.health.lock().await.record_success(Upstream::Kilo, &model);
        }
        if is_stream {
            forward_streaming_response(stream, resp, None, None, &[], headers_sent).await?;
        } else {
            let reason = resp.status().canonical_reason().unwrap_or("OK");
            let data = resp.text().await.unwrap_or_default();
            *headers_sent = true;
            let _ = write_json_response(stream, status, reason, &[], &data).await;
        }
        return Ok(());
    }

    // OpenCode routing loop with overload retries, reactive WARP /64 hop, Kilo fallback & session rotation.
    let upstream_path = if muse_responses {
        "/inference/v1/responses".to_string()
    } else if let Some(rest) = clean_path.strip_prefix("/v1") {
        format!("/inference/v1{rest}")
    } else {
        clean_path
    };
    let full_url = format!("{}{}", rt.cfg.opencode_origin.trim_end_matches('/'), upstream_path);
    let parsed_upstream = reqwest::Url::parse(&full_url).ok();
    let is_loopback_upstream = parsed_upstream
        .as_ref()
        .and_then(|u| u.host_str())
        .is_some_and(|h| h.eq_ignore_ascii_case("localhost") || h == "127.0.0.1" || h == "::1" || h == "[::1]");
    let target_host = parsed_upstream
        .as_ref()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_else(|| "opencode.ai".to_string());

    if rt.cfg.warp_auto_recovery && !is_loopback_upstream {
        proactive_turn_opening(&client_key, &model).await;
    }

    let max_hops = relay_state
        .warp
        .as_ref()
        .and_then(|w| w.max_hops)
        .unwrap_or(DEFAULT_MAX_HOPS);
    let mut overload_retries = 0usize;
    let mut warp_hops_used = 0usize;
    let mut session_rotations_used = 0usize;

    loop {
        let cur_state = get_relay_state();
        let custom_proxy = env_proxy.clone().or_else(|| {
            cur_state
                .warp
                .as_ref()
                .and_then(|w| w.proxy_url.clone())
        });
        let want_warp = !is_loopback_upstream
            && (custom_proxy.is_some()
                || (is_warp_auto_recovery_env()
                    && (cur_state.warp.as_ref().is_some_and(|w| w.enabled)
                        || (rt.cfg.warp_auto_recovery && is_warp_auto_activated()))));

        let sent_session = current_opencode_session(&client_key);
        let serialize_body = |for_relay: bool| -> Vec<u8> {
            let Some(ref obj) = parsed_body else {
                return req.body.clone();
            };
            let mut copy = obj.clone();
            if !muse_responses {
                copy.insert("prompt_cache_key".to_string(), Value::String(sent_session.clone()));
            }
            if for_relay {
                let mt = copy
                    .get("max_tokens")
                    .or_else(|| copy.get("max_output_tokens"))
                    .and_then(Value::as_u64);
                if let Some(val) = mt {
                    if val > RELAY_MAX_TOKENS {
                        if copy.contains_key("max_output_tokens") {
                            copy.insert("max_output_tokens".into(), Value::Number(RELAY_MAX_TOKENS.into()));
                        } else {
                            copy.insert("max_tokens".into(), Value::Number(RELAY_MAX_TOKENS.into()));
                        }
                    }
                }
            }
            serde_json::to_vec(&copy).unwrap_or_else(|_| req.body.clone())
        };

        let mut response: Option<reqwest::Response> = None;
        let mut via = "direct".to_string();
        let mut warp_dispatch_ip: Option<String> = None;

        if want_warp {
            let active_proxy = if let Some(ref cp) = custom_proxy {
                Some(cp.clone())
            } else {
                let mut eng = warp_engine().lock().await;
                if eng.ensure_started().await {
                    warp_dispatch_ip = eng.last_ip().map(str::to_string);
                    Some(eng.proxy_url.clone())
                } else {
                    None
                }
            };
            if let Some(proxy_url) = active_proxy {
                let body_bytes = serialize_body(false);
                let hdrs = sanitize_opencode_headers(&req.headers, &target_host, &client_key);
                note_warp_hit();
                if let Ok((resp, _)) =
                    relay_fetch(&full_url, Method::POST, &hdrs, Some(body_bytes), Some(&proxy_url))
                        .await
                {
                    response = Some(resp);
                    via = "warp".to_string();
                }
            }
        }

        if response.is_none() {
            let body_bytes = serialize_body(cur_state.enabled && !cur_state.url.is_empty());
            let hdrs = sanitize_opencode_headers(&req.headers, &target_host, &client_key);
            let (resp, v) =
                relay_fetch(&full_url, Method::POST, &hdrs, Some(body_bytes), None).await?;
            response = Some(resp);
            via = v;
        }

        let Some(resp) = response else {
            return Err("no upstream response".to_string());
        };
        let status = resp.status().as_u16();
        if status == 429 || status == 403 {
            let ra = resp
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .map(str::to_string);
            let text = resp.text().await.unwrap_or_default();
            let kind = classify_upstream_error(status, &text);
            if kind == UpstreamErrorKind::Quota && via == "warp" {
                if let Some(ref ip) = warp_dispatch_ip {
                    warp_engine().lock().await.mark_burnt(Some(ip));
                }
            }
            if kind == UpstreamErrorKind::Overload
                && overload_retries < OPENCODE_OVERLOAD_MAX_RETRIES
            {
                overload_retries += 1;
                let delay_ms = (OPENCODE_OVERLOAD_BASE_MS * overload_retries as u64)
                    .min(OPENCODE_OVERLOAD_MAX_MS);
                tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                continue;
            }

            let cur_auto_hop = get_relay_state().warp.as_ref().and_then(|w| w.auto_hop) != Some(false);
            let can_managed_hop = rt.cfg.warp_auto_recovery
                && is_warp_auto_recovery_env()
                && cur_auto_hop
                && custom_proxy.is_none()
                && warp_hops_used < max_hops;

            if kind == UpstreamErrorKind::Quota && warp_hops_used >= 1 && !kilo_fallback_tried && !muse_responses {
                kilo_fallback_tried = true;
                if let Ok(true) =
                    try_serve_kilo_fallback(stream, &req.body, &model, client_ip, &rt, headers_sent)
                        .await
                {
                    let mut map = rt.opencode_fallback_until.lock().await;
                    map.entry(fallback_key.clone()).or_insert_with(|| now_ms() + OPENCODE_FALLBACK_TTL_MS);
                    return Ok(());
                }
            }

            if matches!(kind, UpstreamErrorKind::Quota | UpstreamErrorKind::IpFlagged)
                && can_managed_hop
            {
                warp_hops_used += 1;
                if ensure_warp_binaries_for_auto_hop().await {
                    let hop_res = hop_and_track(true).await;
                    if hop_res.ok && hop_res.same_prefix == Some(false) {
                        if get_relay_state().warp.as_ref().and_then(|w| w.auto_hop) != Some(false) {
                            set_warp_auto_activated(true);
                        }
                        burn_opencode_session(&client_key, Some(&sent_session));
                        continue;
                    }
                }
            }

            if kind == UpstreamErrorKind::Quota && !kilo_fallback_tried && !muse_responses {
                kilo_fallback_tried = true;
                if let Ok(true) =
                    try_serve_kilo_fallback(stream, &req.body, &model, client_ip, &rt, headers_sent)
                        .await
                {
                    let mut map = rt.opencode_fallback_until.lock().await;
                    map.entry(fallback_key.clone()).or_insert_with(|| now_ms() + OPENCODE_FALLBACK_TTL_MS);
                    return Ok(());
                }
            }

            if kind == UpstreamErrorKind::Quota && session_rotations_used < 1 {
                session_rotations_used += 1;
                let rotated = burn_opencode_session(&client_key, Some(&sent_session));
                if rotated != sent_session {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    continue;
                }
            }

            rt.health.lock().await.record_failure(
                Upstream::Opencode,
                &model,
                status,
                &text,
                ra.as_deref(),
                now_ms(),
            );
            if let Some(clamped) = client_retry_after_header(ra.as_deref(), now_ms()) {
                *headers_sent = true;
                let _ = write_json_response(
                    stream,
                    status,
                    if status == 429 { "Too Many Requests" } else { "Forbidden" },
                    &[("Retry-After", &clamped)],
                    &text,
                )
                .await;
            } else {
                *headers_sent = true;
                let _ = write_json_response(stream, status, "Upstream Error", &[], &text).await;
            }
            return Ok(());
        }

        if resp.status().is_success() {
            rt.health
                .lock()
                .await
                .record_success(Upstream::Opencode, &model);
        }
        let ct_is_json = resp
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|s| s.contains("application/json"));
        if ct_is_json {
            let reason = resp.status().canonical_reason().unwrap_or("OK");
            let mut data = resp.text().await.unwrap_or_default();
            if let Some(restorer) = ToolAliasRestorer::from_aliases(&tool_aliases) {
                data = restorer.restore(&data);
            }
            *headers_sent = true;
            let _ = write_json_response(stream, status, reason, &[], &data).await;
        } else {
            let aliases_opt = if tool_aliases.is_empty() {
                None
            } else {
                Some(&tool_aliases)
            };
            forward_streaming_response(stream, resp, aliases_opt, None, &[], headers_sent).await?;
        }
        return Ok(());
    }
}
