//! Lightweight HTTP/1.1 TCP RPC server (`jin server`) protected by `JIN_SERVER_AUTH_TOKEN`.

use crate::error::RpcError;
use crate::protocol::{verify_bearer_token, RpcRequest, RpcResponse, AUTH_TOKEN_ENV};
use crate::stdio::{handle_request, RpcRuntime};
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// Starts the HTTP/1.1 RPC server bound to `addr` (e.g. `127.0.0.1:8787`).
///
/// Endpoints:
/// - `GET /health` — unauthenticated liveness check.
/// - `POST /rpc` — executes an [`RpcRequest`] JSON payload (requires Bearer token).
pub async fn serve_rpc(
    addr: &str,
    auth_token: String,
    runtime: Arc<RpcRuntime>,
) -> Result<(), RpcError> {
    if auth_token.trim().is_empty() {
        return Err(RpcError::Unauthorized(format!(
            "server requires non-empty auth token (set {AUTH_TOKEN_ENV})"
        )));
    }
    let listener = TcpListener::bind(addr).await?;
    let token = Arc::new(auth_token);

    loop {
        let (stream, _peer) = listener.accept().await?;
        let rt = Arc::clone(&runtime);
        let tok = Arc::clone(&token);
        tokio::spawn(async move {
            let _ = handle_connection(stream, tok, rt).await;
        });
    }
}

async fn handle_connection(
    mut stream: TcpStream,
    expected_token: Arc<String>,
    runtime: Arc<RpcRuntime>,
) -> Result<(), RpcError> {
    let mut buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    let read_timeout = std::time::Duration::from_secs(30);
    let header_end = loop {
        let n = match tokio::time::timeout(read_timeout, stream.read(&mut chunk)).await {
            Ok(res) => res?,
            Err(_) => {
                write_http_response(&mut stream, "408 Request Timeout", &json!({ "error": "header read timeout" }).to_string()).await?;
                return Ok(());
            }
        };
        if n == 0 {
            return Ok(());
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(pos) = find_subsequence(&buf, b"\r\n\r\n") {
            break pos;
        }
        if buf.len() > 64 * 1024 {
            write_http_response(&mut stream, "431 Request Header Fields Too Large", &json!({ "error": "headers too large" }).to_string()).await?;
            return Ok(());
        }
    };

    let head = String::from_utf8_lossy(&buf[..header_end]);
    let mut lines = head.lines();
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let path = parts.next().unwrap_or("");

    let mut headers: HashMap<String, String> = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    if method == "GET" && path == "/health" {
        let body = json!({ "status": "ok", "service": "jin-server", "version": env!("CARGO_PKG_VERSION") }).to_string();
        write_http_response(&mut stream, "200 OK", &body).await?;
        return Ok(());
    }

    if method != "POST" || path != "/rpc" {
        let body = json!({ "error": "not found" }).to_string();
        write_http_response(&mut stream, "404 Not Found", &body).await?;
        return Ok(());
    }

    let auth_header = headers.get("authorization").map(String::as_str);
    if !verify_bearer_token(auth_header, &expected_token) {
        let body = json!({ "error": "unauthorized: invalid or missing Bearer token" }).to_string();
        write_http_response(&mut stream, "401 Unauthorized", &body).await?;
        return Ok(());
    }

    if headers
        .get("transfer-encoding")
        .is_some_and(|v| v.to_ascii_lowercase().contains("chunked"))
    {
        let body = json!({ "error": "chunked transfer-encoding not supported" }).to_string();
        write_http_response(&mut stream, "501 Not Implemented", &body).await?;
        return Ok(());
    }

    let content_length: usize = headers
        .get("content-length")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    if content_length > 10 * 1024 * 1024 {
        let body = json!({ "error": "payload too large" }).to_string();
        write_http_response(&mut stream, "413 Payload Too Large", &body).await?;
        return Ok(());
    }

    let body_start = header_end + 4;
    while buf.len().saturating_sub(body_start) < content_length {
        let n = match tokio::time::timeout(read_timeout, stream.read(&mut chunk)).await {
            Ok(res) => res?,
            Err(_) => {
                write_http_response(&mut stream, "408 Request Timeout", &json!({ "error": "body read timeout" }).to_string()).await?;
                return Ok(());
            }
        };
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }

    let body_slice = &buf[body_start..buf.len().min(body_start + content_length)];
    let req: RpcRequest = match serde_json::from_slice(body_slice) {
        Ok(r) => r,
        Err(err) => {
            let resp = RpcResponse::err(None, "parse", format!("invalid JSON body: {err}"));
            let encoded = serde_json::to_string(&resp)?;
            write_http_response(&mut stream, "400 Bad Request", &encoded).await?;
            return Ok(());
        }
    };

    let resp = handle_request(&runtime, req, None).await;
    let encoded = serde_json::to_string(&resp)?;
    write_http_response(&mut stream, "200 OK", &encoded).await?;
    Ok(())
}

async fn write_http_response(
    stream: &mut TcpStream,
    status: &str,
    json_body: &str,
) -> Result<(), RpcError> {
    let header = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        json_body.len()
    );
    stream.write_all(header.as_bytes()).await?;
    stream.write_all(json_body.as_bytes()).await?;
    stream.flush().await?;
    Ok(())
}

fn find_subsequence(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}
