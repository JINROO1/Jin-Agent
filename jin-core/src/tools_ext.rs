//! Extended built-in tools: SSRF-safe `web_fetch`, atomic `multi_edit`,
//! sandboxed `delete_file`/`move_file`, `git_*` operations, `symbol_outline`,
//! auto-detecting `run_tests`, and Termux native `termux_api`.

use crate::checkpoint::{atomic_write_file, FileTransaction};
use crate::error::CoreError;
use crate::project::{detect_project_verifier, git_diff_staged, git_diff_working};
use crate::resilience::{is_termux, termux_clipboard_set, termux_notify, termux_wake_lock};
use crate::tools::{parse_args, Tool, ToolContext, ToolResult};
use async_trait::async_trait;
use futures_util::StreamExt;
use regex::Regex;
use reqwest::header::LOCATION;
use reqwest::redirect::Policy;
use reqwest::Url;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

const MAX_FETCH_BYTES: usize = 512 * 1024;
const MAX_FETCH_REDIRECTS: usize = 5;
const DEFAULT_FETCH_MAX_CHARS: usize = 16_000;
const DEFAULT_GIT_MAX_CHARS: usize = 24_000;

/// Normalizes a path lexicographically without requiring the final component to exist.
fn normalize_lexical(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Prefix(p) => out.push(p.as_os_str()),
            Component::RootDir => out.push(comp.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(c) => out.push(c),
        }
    }
    out
}

/// Resolves `raw` relative to `workdir` and guarantees the resolved path stays inside `workdir`
/// (preventing `..` traversal and symlink escape on existing ancestors).
pub fn resolve_within_workdir(tool: &str, workdir: &Path, raw: &str) -> Result<PathBuf, CoreError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(CoreError::Tool {
            tool: tool.into(),
            message: "path must not be empty".into(),
        });
    }
    let root = std::fs::canonicalize(workdir).unwrap_or_else(|_| normalize_lexical(workdir));
    let candidate = {
        let p = Path::new(trimmed);
        if p.is_absolute() {
            normalize_lexical(p)
        } else {
            normalize_lexical(&root.join(p))
        }
    };
    if !candidate.starts_with(&root) {
        return Err(CoreError::Tool {
            tool: tool.into(),
            message: format!("path '{raw}' escapes working directory '{}'", root.display()),
        });
    }
    // Check nearest existing ancestor for symlink escape.
    let mut probe = candidate.as_path();
    while !probe.exists() {
        match probe.parent() {
            Some(parent) => probe = parent,
            None => break,
        }
    }
    if probe.exists() {
        if let Ok(real_probe) = std::fs::canonicalize(probe) {
            if !real_probe.starts_with(&root) {
                return Err(CoreError::Tool {
                    tool: tool.into(),
                    message: format!("path '{raw}' resolves outside working directory via symlink"),
                });
            }
        }
    }
    Ok(candidate)
}

/// Returns `true` only for globally routable unicast IP addresses (SSRF protection).
pub fn is_globally_routable_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_globally_routable_v4(v4),
        IpAddr::V6(v6) => is_globally_routable_v6(v6),
    }
}

fn is_globally_routable_v4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    // 0.0.0.0/8 (this network), 10.0.0.0/8 (private), 100.64.0.0/10 (CGNAT)
    if o[0] == 0 || o[0] == 10 || (o[0] == 100 && (o[1] & 0xC0) == 64) {
        return false;
    }
    // 127.0.0.0/8 (loopback), 169.254.0.0/16 (link-local & cloud metadata)
    if ip.is_loopback() || ip.is_link_local() || ip.is_broadcast() || ip.is_multicast() || ip.is_unspecified() {
        return false;
    }
    // 172.16.0.0/12 (private), 192.168.0.0/16 (private)
    if ip.is_private() {
        return false;
    }
    // 192.0.0.0/24, 192.0.2.0/24 (TEST-NET-1), 198.18.0.0/15 (benchmarking),
    // 198.51.100.0/24 (TEST-NET-2), 203.0.113.0/24 (TEST-NET-3), 240.0.0.0/4 (reserved)
    if (o[0] == 192 && o[1] == 0 && (o[2] == 0 || o[2] == 2))
        || (o[0] == 198 && (o[1] == 18 || o[1] == 19))
        || (o[0] == 198 && o[1] == 51 && o[2] == 100)
        || (o[0] == 203 && o[1] == 0 && o[2] == 113)
        || o[0] >= 240
    {
        return false;
    }
    true
}

fn is_globally_routable_v6(ip: Ipv6Addr) -> bool {
    if ip.is_loopback() || ip.is_unspecified() || ip.is_multicast() {
        return false;
    }
    if let Some(mapped) = ip.to_ipv4_mapped() {
        return is_globally_routable_v4(mapped);
    }
    let segs = ip.segments();
    // Unique local fc00::/7, link-local fe80::/10, documentation 2001:db8::/32
    if (segs[0] & 0xFE00) == 0xFC00
        || (segs[0] & 0xFFC0) == 0xFE80
        || (segs[0] == 0x2001 && segs[1] == 0x0DB8)
    {
        return false;
    }
    true
}

/// Validates that `raw_url` uses `http`/`https`, contains no embedded credentials,
/// and does not target localhost/local hostnames.
pub fn validate_fetch_url(raw_url: &str) -> Result<Url, String> {
    let url = Url::parse(raw_url.trim()).map_err(|e| format!("invalid URL: {e}"))?;
    match url.scheme() {
        "http" | "https" => {}
        other => return Err(format!("disallowed URL scheme '{other}'; only http/https are allowed")),
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("URLs with embedded credentials are not allowed".into());
    }
    let host = url.host_str().ok_or_else(|| "URL is missing a host".to_string())?;
    let lower = host.trim_end_matches('.').to_ascii_lowercase();
    if lower == "localhost"
        || lower.ends_with(".localhost")
        || lower.ends_with(".local")
        || lower == "metadata.google.internal"
    {
        return Err(format!("blocked private/local host '{host}'"));
    }
    // Check literal IP immediately.
    let unbracketed = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = unbracketed.parse::<IpAddr>() {
        if !is_globally_routable_ip(ip) {
            return Err(format!("blocked non-public IP address '{ip}'"));
        }
    }
    Ok(url)
}

async fn resolve_and_validate_addrs(url: &Url) -> Result<(String, Vec<SocketAddr>), String> {
    let host = url.host_str().ok_or_else(|| "URL is missing a host".to_string())?;
    let port = url.port_or_known_default().unwrap_or(80);
    let unbracketed = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = unbracketed.parse::<IpAddr>() {
        if !is_globally_routable_ip(ip) {
            return Err(format!("blocked non-public IP address '{ip}'"));
        }
        return Ok((host.to_string(), vec![SocketAddr::new(ip, port)]));
    }

    let mut addrs: Vec<SocketAddr> = Vec::new();
    if let Ok(iter) = tokio::net::lookup_host((host, port)).await {
        addrs.extend(iter);
    }
    if addrs.is_empty() {
        if let Some((_h, fallback_addrs)) = crate::bansos::resolve_ipv4_addrs(url, true).await {
            addrs = fallback_addrs;
        }
    }
    if addrs.is_empty() {
        return Err(format!("failed to resolve host '{host}'"));
    }
    for addr in &addrs {
        if !is_globally_routable_ip(addr.ip()) {
            return Err(format!(
                "blocked host '{host}' resolving to non-public IP '{}'",
                addr.ip()
            ));
        }
    }
    Ok((host.to_string(), addrs))
}

/// Converts HTML into readable plain text by removing script/style/comment blocks,
/// stripping tags, collapsing whitespace, and decoding common HTML entities.
pub fn html_to_text(html: &str) -> String {
    static DROP_BLOCKS: OnceLock<Regex> = OnceLock::new();
    static COMMENTS: OnceLock<Regex> = OnceLock::new();
    static BLOCK_BREAKS: OnceLock<Regex> = OnceLock::new();
    static TAGS: OnceLock<Regex> = OnceLock::new();

    let drop_re = DROP_BLOCKS.get_or_init(|| {
        Regex::new(r"(?is)<(script|style|noscript|svg)\b[^>]*>.*?</(script|style|noscript|svg)>")
            .expect("valid regex")
    });
    let comment_re = COMMENTS.get_or_init(|| Regex::new(r"(?s)<!--.*?-->").expect("valid regex"));
    let block_re = BLOCK_BREAKS.get_or_init(|| {
        Regex::new(r"(?i)</?(br|p|div|li|tr|h[1-6]|section|article|header|footer|pre|blockquote)\b[^>]*>")
            .expect("valid regex")
    });
    let tag_re = TAGS.get_or_init(|| Regex::new(r"(?s)<[^>]+>").expect("valid regex"));

    let s = drop_re.replace_all(html, " ");
    let s = comment_re.replace_all(&s, " ");
    let s = block_re.replace_all(&s, "\n");
    let s = tag_re.replace_all(&s, " ");
    let decoded = s
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'");

    let mut lines = Vec::new();
    let mut prev_blank = false;
    for raw in decoded.lines() {
        let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
        if collapsed.is_empty() {
            if !prev_blank && !lines.is_empty() {
                lines.push(String::new());
                prev_blank = true;
            }
        } else {
            lines.push(collapsed);
            prev_blank = false;
        }
    }
    lines.join("\n").trim().to_string()
}

fn truncate_chars(text: &str, max_chars: usize) -> String {
    let total = text.chars().count();
    if total <= max_chars {
        return text.to_string();
    }
    let prefix: String = text.chars().take(max_chars).collect();
    format!("{prefix}\n\n... [truncated: showing {max_chars} of {total} chars]")
}

/// Fetches a public HTTP(S) URL with SSRF protection, DNS pinning, and HTML-to-text conversion.
pub struct WebFetchTool;
#[async_trait]
impl Tool for WebFetchTool {
    fn name(&self) -> &str { "web_fetch" }
    fn description(&self) -> &str {
        "Fetch a public HTTP/HTTPS URL (SSRF-protected) and extract clean readable text or raw content."
    }
    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "url": { "type": "string", "description": "Public http:// or https:// URL" },
                "max_chars": { "type": "integer", "default": 16000 },
                "raw": { "type": "boolean", "default": false }
            },
            "required": ["url"]
        })
    }
    async fn execute(&self, args_json: &str, _ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let v = parse_args(self.name(), args_json)?;
        let raw_url = v.get("url").and_then(Value::as_str).ok_or_else(|| CoreError::Tool {
            tool: "web_fetch".into(),
            message: "missing 'url'".into(),
        })?;
        let max_chars = v
            .get("max_chars")
            .and_then(Value::as_u64)
            .unwrap_or(DEFAULT_FETCH_MAX_CHARS as u64)
            .clamp(100, 64_000) as usize;
        let raw_mode = v.get("raw").and_then(Value::as_bool).unwrap_or(false);

        let mut current = validate_fetch_url(raw_url).map_err(|m| CoreError::Tool {
            tool: "web_fetch".into(),
            message: m,
        })?;

        let mut redirects = 0usize;
        let resp = loop {
            let (host, safe_addrs) = resolve_and_validate_addrs(&current).await.map_err(|m| {
                CoreError::Tool {
                    tool: "web_fetch".into(),
                    message: m,
                }
            })?;
            let client = reqwest::Client::builder()
                .no_proxy()
                .redirect(Policy::none())
                .connect_timeout(Duration::from_secs(12))
                .timeout(Duration::from_secs(25))
                .resolve_to_addrs(&host, &safe_addrs)
                .user_agent("Jin-Agent/1.0.2 (+https://github.com/JINROO1/Jin-Agent)")
                .build()
                .map_err(|e| CoreError::Tool {
                    tool: "web_fetch".into(),
                    message: e.to_string(),
                })?;

            let resp = client.get(current.clone()).send().await.map_err(|e| CoreError::Tool {
                tool: "web_fetch".into(),
                message: crate::bansos::format_reqwest_error(&e),
            })?;

            if resp.status().is_redirection() {
                redirects += 1;
                if redirects > MAX_FETCH_REDIRECTS {
                    return Err(CoreError::Tool {
                        tool: "web_fetch".into(),
                        message: format!("too many redirects (>{MAX_FETCH_REDIRECTS})"),
                    });
                }
                let loc = resp
                    .headers()
                    .get(LOCATION)
                    .and_then(|v| v.to_str().ok())
                    .ok_or_else(|| CoreError::Tool {
                        tool: "web_fetch".into(),
                        message: "redirect response missing Location header".into(),
                    })?;
                let next = current.join(loc).map_err(|e| CoreError::Tool {
                    tool: "web_fetch".into(),
                    message: format!("invalid redirect URL '{loc}': {e}"),
                })?;
                current = validate_fetch_url(next.as_str()).map_err(|m| CoreError::Tool {
                    tool: "web_fetch".into(),
                    message: m,
                })?;
                continue;
            }
            break resp;
        };

        let status = resp.status();
        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();

        let mut bytes = Vec::new();
        let mut truncated_bytes = false;
        let mut stream = resp.bytes_stream();
        while let Some(chunk) = stream.next().await {
            let data = chunk.map_err(|e| CoreError::Tool {
                tool: "web_fetch".into(),
                message: crate::bansos::format_reqwest_error(&e),
            })?;
            let remaining = MAX_FETCH_BYTES.saturating_sub(bytes.len());
            if data.len() > remaining {
                bytes.extend_from_slice(&data[..remaining]);
                truncated_bytes = true;
                break;
            }
            bytes.extend_from_slice(&data);
        }

        let body = String::from_utf8_lossy(&bytes);
        let is_html = content_type.to_ascii_lowercase().contains("html")
            || body.trim_start().starts_with("<!DOCTYPE html")
            || body.trim_start().starts_with("<html");
        let extracted = if !raw_mode && is_html {
            html_to_text(&body)
        } else {
            body.into_owned()
        };
        let suffix = if truncated_bytes {
            "\n[response body capped at 512 KB]"
        } else {
            ""
        };
        let out = format!(
            "URL: {current}\nHTTP: {status}\nContent-Type: {content_type}\n\n{}{suffix}",
            truncate_chars(&extracted, max_chars)
        );
        Ok(ToolResult {
            output: out,
            metadata: Some(json!({ "url": current.as_str(), "status": status.as_u16() })),
        })
    }
}

/// Applies multiple exact string replacements atomically across one or more files.
pub struct MultiEditTool;
#[async_trait]
impl Tool for MultiEditTool {
    fn name(&self) -> &str { "multi_edit" }
    fn description(&self) -> &str {
        "Atomically apply multiple exact text edits across one or more files (all-or-nothing rollback on failure)."
    }
    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "edits": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "path": { "type": "string" },
                            "old_text": { "type": "string" },
                            "new_text": { "type": "string" },
                            "replace_all": { "type": "boolean" }
                        },
                        "required": ["path", "old_text", "new_text"]
                    }
                }
            },
            "required": ["edits"]
        })
    }
    async fn execute(&self, args_json: &str, ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let v = parse_args(self.name(), args_json)?;
        let edits = v
            .get("edits")
            .and_then(Value::as_array)
            .ok_or_else(|| CoreError::Tool {
                tool: "multi_edit".into(),
                message: "missing 'edits' array".into(),
            })?;
        if edits.is_empty() {
            return Err(CoreError::Tool {
                tool: "multi_edit".into(),
                message: "'edits' array must not be empty".into(),
            });
        }

        let mut buffers: HashMap<PathBuf, String> = HashMap::new();
        let mut order: Vec<PathBuf> = Vec::new();
        let mut counts: Vec<(String, usize)> = Vec::new();

        for (idx, item) in edits.iter().enumerate() {
            let path_str = item.get("path").and_then(Value::as_str).ok_or_else(|| CoreError::Tool {
                tool: "multi_edit".into(),
                message: format!("edit #{idx}: missing 'path'"),
            })?;
            let old = item
                .get("old_text")
                .or_else(|| item.get("old"))
                .and_then(Value::as_str)
                .ok_or_else(|| CoreError::Tool {
                    tool: "multi_edit".into(),
                    message: format!("edit #{idx}: missing 'old_text'"),
                })?;
            let new = item
                .get("new_text")
                .or_else(|| item.get("new"))
                .and_then(Value::as_str)
                .ok_or_else(|| CoreError::Tool {
                    tool: "multi_edit".into(),
                    message: format!("edit #{idx}: missing 'new_text'"),
                })?;
            if old.is_empty() {
                return Err(CoreError::Tool {
                    tool: "multi_edit".into(),
                    message: format!("edit #{idx}: 'old_text' must not be empty"),
                });
            }
            let replace_all = item.get("replace_all").and_then(Value::as_bool).unwrap_or(false);
            let full = resolve_within_workdir("multi_edit", &ctx.workdir, path_str)?;
            if !buffers.contains_key(&full) {
                let text = std::fs::read_to_string(&full).map_err(|e| CoreError::Tool {
                    tool: "multi_edit".into(),
                    message: format!("edit #{idx}: failed to read '{path_str}': {e}"),
                })?;
                buffers.insert(full.clone(), text);
                order.push(full.clone());
            }
            let buf = buffers.get_mut(&full).expect("inserted above");
            let matches = buf.matches(old).count();
            if matches == 0 {
                return Err(CoreError::Tool {
                    tool: "multi_edit".into(),
                    message: format!("edit #{idx} ({path_str}): target text not found"),
                });
            }
            if !replace_all && matches > 1 {
                return Err(CoreError::Tool {
                    tool: "multi_edit".into(),
                    message: format!(
                        "edit #{idx} ({path_str}): target matched {matches} times; pass replace_all=true"
                    ),
                });
            }
            *buf = if replace_all {
                buf.replace(old, new)
            } else {
                buf.replacen(old, new, 1)
            };
            counts.push((path_str.to_string(), matches));
        }

        let mut tx = FileTransaction::new();
        for path in &order {
            if let Some(content) = buffers.get(path) {
                tx.stage_write(path.clone(), content.as_bytes().to_vec());
            }
        }
        let file_count = tokio::task::spawn_blocking(move || tx.commit())
            .await
            .map_err(|e| CoreError::Tool {
                tool: "multi_edit".into(),
                message: e.to_string(),
            })??;
        let summary = counts
            .iter()
            .map(|(p, n)| format!("{p} ({n} replacement(s))"))
            .collect::<Vec<_>>()
            .join(", ");
        Ok(ToolResult::text(format!(
            "Applied {} edit(s) atomically across {file_count} file(s): {summary}",
            counts.len()
        )))
    }
}

/// Safely deletes a file inside the active working directory.
pub struct DeleteFileTool;
#[async_trait]
impl Tool for DeleteFileTool {
    fn name(&self) -> &str { "delete_file" }
    fn description(&self) -> &str { "Safely delete a file within the working directory." }
    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": { "path": { "type": "string" } },
            "required": ["path"]
        })
    }
    async fn execute(&self, args_json: &str, ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let v = parse_args(self.name(), args_json)?;
        let path_str = v.get("path").and_then(Value::as_str).ok_or_else(|| CoreError::Tool {
            tool: "delete_file".into(),
            message: "missing 'path'".into(),
        })?;
        let root = std::fs::canonicalize(&ctx.workdir).unwrap_or_else(|_| normalize_lexical(&ctx.workdir));
        let full = resolve_within_workdir("delete_file", &ctx.workdir, path_str)?;
        if full == root {
            return Err(CoreError::Tool {
                tool: "delete_file".into(),
                message: "refusing to delete the working directory root".into(),
            });
        }
        let meta = tokio::fs::symlink_metadata(&full).await.map_err(|e| CoreError::Tool {
            tool: "delete_file".into(),
            message: format!("cannot stat '{path_str}': {e}"),
        })?;
        if meta.is_dir() {
            return Err(CoreError::Tool {
                tool: "delete_file".into(),
                message: format!("'{path_str}' is a directory; delete_file only removes files"),
            });
        }
        tokio::fs::remove_file(&full).await?;
        Ok(ToolResult::text(format!("Deleted {path_str}")))
    }
}

/// Safely moves or renames a file within the active working directory.
pub struct MoveFileTool;
#[async_trait]
impl Tool for MoveFileTool {
    fn name(&self) -> &str { "move_file" }
    fn description(&self) -> &str {
        "Safely move or rename a file within the working directory (creates parent dirs, handles cross-device)."
    }
    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "source": { "type": "string" },
                "dest": { "type": "string" }
            },
            "required": ["source", "dest"]
        })
    }
    async fn execute(&self, args_json: &str, ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let v = parse_args(self.name(), args_json)?;
        let src_str = v.get("source").and_then(Value::as_str).ok_or_else(|| CoreError::Tool {
            tool: "move_file".into(),
            message: "missing 'source'".into(),
        })?;
        let dst_str = v.get("dest").and_then(Value::as_str).ok_or_else(|| CoreError::Tool {
            tool: "move_file".into(),
            message: "missing 'dest'".into(),
        })?;
        let root = std::fs::canonicalize(&ctx.workdir).unwrap_or_else(|_| normalize_lexical(&ctx.workdir));
        let src = resolve_within_workdir("move_file", &ctx.workdir, src_str)?;
        let dst = resolve_within_workdir("move_file", &ctx.workdir, dst_str)?;
        if src == root || dst == root {
            return Err(CoreError::Tool {
                tool: "move_file".into(),
                message: "refusing to move the working directory root".into(),
            });
        }
        if !src.exists() {
            return Err(CoreError::Tool {
                tool: "move_file".into(),
                message: format!("source '{src_str}' does not exist"),
            });
        }
        if let Some(parent) = dst.parent() {
            tokio::fs::create_dir_all(parent).await?;
        }
        if tokio::fs::rename(&src, &dst).await.is_err() {
            // Cross-device fallback: atomic copy then remove source.
            let bytes = tokio::fs::read(&src).await?;
            let dst_clone = dst.clone();
            tokio::task::spawn_blocking(move || atomic_write_file(&dst_clone, &bytes))
                .await
                .map_err(|e| CoreError::Tool {
                    tool: "move_file".into(),
                    message: e.to_string(),
                })??;
            tokio::fs::remove_file(&src).await?;
        }
        Ok(ToolResult::text(format!("Moved {src_str} -> {dst_str}")))
    }
}

async fn run_git_async(workdir: &Path, args: Vec<String>) -> Result<(i32, String, String), CoreError> {
    let out = tokio::process::Command::new("git")
        .arg("-C")
        .arg(workdir)
        .args(&args)
        .output()
        .await
        .map_err(|e| CoreError::Tool {
            tool: "git".into(),
            message: format!("failed to execute git: {e}"),
        })?;
    Ok((
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    ))
}

/// Runs `git status --short --branch` in the working directory.
pub struct GitStatusTool;
#[async_trait]
impl Tool for GitStatusTool {
    fn name(&self) -> &str { "git_status" }
    fn description(&self) -> &str { "Inspect repository branch and changed files via git status." }
    fn schema(&self) -> Value { json!({ "type": "object", "properties": {} }) }
    async fn execute(&self, _args_json: &str, ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let (code, stdout, stderr) =
            run_git_async(&ctx.workdir, vec!["status".into(), "--short".into(), "--branch".into()]).await?;
        if code != 0 {
            return Err(CoreError::Tool {
                tool: "git_status".into(),
                message: stderr.trim().to_string(),
            });
        }
        Ok(ToolResult::text(if stdout.trim().is_empty() {
            "Clean working tree.".into()
        } else {
            stdout.trim_end().to_string()
        }))
    }
}

/// Returns staged or unstaged git diff output.
pub struct GitDiffTool;
#[async_trait]
impl Tool for GitDiffTool {
    fn name(&self) -> &str { "git_diff" }
    fn description(&self) -> &str { "Inspect working tree or staged git diff, optionally scoped to a path." }
    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "staged": { "type": "boolean", "default": false },
                "path": { "type": "string" },
                "max_chars": { "type": "integer", "default": 24000 }
            }
        })
    }
    async fn execute(&self, args_json: &str, ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let v = parse_args(self.name(), args_json)?;
        let staged = v.get("staged").and_then(Value::as_bool).unwrap_or(false);
        let max_chars = v
            .get("max_chars")
            .and_then(Value::as_u64)
            .unwrap_or(DEFAULT_GIT_MAX_CHARS as u64)
            .clamp(200, 100_000) as usize;
        let path_opt = v.get("path").and_then(Value::as_str).filter(|s| !s.trim().is_empty());

        let diff = if let Some(path) = path_opt {
            let mut args = vec!["diff".to_string()];
            if staged {
                args.push("--cached".into());
            }
            args.push("--".into());
            args.push(path.to_string());
            let (code, stdout, stderr) = run_git_async(&ctx.workdir, args).await?;
            if code != 0 {
                return Err(CoreError::Tool {
                    tool: "git_diff".into(),
                    message: stderr.trim().to_string(),
                });
            }
            stdout
        } else {
            let wd = ctx.workdir.clone();
            tokio::task::spawn_blocking(move || {
                if staged {
                    git_diff_staged(&wd)
                } else {
                    git_diff_working(&wd)
                }
            })
            .await
            .map_err(|e| CoreError::Tool {
                tool: "git_diff".into(),
                message: e.to_string(),
            })?
            .map_err(|e| CoreError::Tool {
                tool: "git_diff".into(),
                message: e,
            })?
        };
        Ok(ToolResult::text(if diff.trim().is_empty() {
            "No diff changes.".into()
        } else {
            truncate_chars(&diff, max_chars)
        }))
    }
}

/// Returns compact git commit history (`git log --oneline --decorate`).
pub struct GitLogTool;
#[async_trait]
impl Tool for GitLogTool {
    fn name(&self) -> &str { "git_log" }
    fn description(&self) -> &str { "List recent git commits in compact oneline format." }
    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "limit": { "type": "integer", "default": 15 },
                "path": { "type": "string" }
            }
        })
    }
    async fn execute(&self, args_json: &str, ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let v = parse_args(self.name(), args_json)?;
        let limit = v.get("limit").and_then(Value::as_u64).unwrap_or(15).clamp(1, 100);
        let mut args = vec![
            "log".into(),
            "-n".into(),
            limit.to_string(),
            "--oneline".into(),
            "--decorate".into(),
        ];
        if let Some(p) = v.get("path").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
            args.push("--".into());
            args.push(p.to_string());
        }
        let (code, stdout, stderr) = run_git_async(&ctx.workdir, args).await?;
        if code != 0 {
            return Err(CoreError::Tool {
                tool: "git_log".into(),
                message: stderr.trim().to_string(),
            });
        }
        Ok(ToolResult::text(if stdout.trim().is_empty() {
            "No commits found.".into()
        } else {
            stdout.trim_end().to_string()
        }))
    }
}

/// Stages optional paths and creates a git commit with a validated message.
pub struct GitCommitTool;
#[async_trait]
impl Tool for GitCommitTool {
    fn name(&self) -> &str { "git_commit" }
    fn description(&self) -> &str { "Stage optional paths (or stage_all) and create a git commit." }
    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "message": { "type": "string" },
                "paths": { "type": "array", "items": { "type": "string" } },
                "stage_all": { "type": "boolean", "default": false }
            },
            "required": ["message"]
        })
    }
    async fn execute(&self, args_json: &str, ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let v = parse_args(self.name(), args_json)?;
        let msg = v
            .get("message")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| CoreError::Tool {
                tool: "git_commit".into(),
                message: "commit 'message' must not be empty".into(),
            })?;
        let stage_all = v.get("stage_all").and_then(Value::as_bool).unwrap_or(false);
        if stage_all {
            let (code, _, stderr) = run_git_async(&ctx.workdir, vec!["add".into(), "-A".into()]).await?;
            if code != 0 {
                return Err(CoreError::Tool {
                    tool: "git_commit".into(),
                    message: format!("git add -A failed: {}", stderr.trim()),
                });
            }
        } else if let Some(paths) = v.get("paths").and_then(Value::as_array) {
            let list: Vec<String> = paths
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect();
            if !list.is_empty() {
                let mut add_args = vec!["add".into(), "--".into()];
                add_args.extend(list);
                let (code, _, stderr) = run_git_async(&ctx.workdir, add_args).await?;
                if code != 0 {
                    return Err(CoreError::Tool {
                        tool: "git_commit".into(),
                        message: format!("git add failed: {}", stderr.trim()),
                    });
                }
            }
        }
        let (code, stdout, stderr) =
            run_git_async(&ctx.workdir, vec!["commit".into(), "-m".into(), msg.to_string()]).await?;
        if code != 0 {
            return Err(CoreError::Tool {
                tool: "git_commit".into(),
                message: format!("{}{}", stderr.trim(), if stdout.trim().is_empty() { String::new() } else { format!("\n{}", stdout.trim()) }),
            });
        }
        Ok(ToolResult::text(stdout.trim().to_string()))
    }
}

/// Extracts a compact outline of functions, structs, classes, traits, and types.
pub fn extract_symbol_outline(source: &str, ext: &str) -> Vec<(usize, String)> {
    let patterns: &[&str] = match ext {
        "rs" => &[
            r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?(?:unsafe\s+)?fn\s+\w+",
            r"^\s*(?:pub(?:\([^)]*\))?\s+)?struct\s+\w+",
            r"^\s*(?:pub(?:\([^)]*\))?\s+)?enum\s+\w+",
            r"^\s*(?:pub(?:\([^)]*\))?\s+)?trait\s+\w+",
            r"^\s*impl(?:<[^>]*>)?\s+[^{]+",
            r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:mod|type|const)\s+\w+",
        ],
        "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" => &[
            r"^\s*(?:export\s+)?(?:default\s+)?(?:async\s+)?function\s*\*?\s*\w+",
            r"^\s*(?:export\s+)?(?:default\s+)?class\s+\w+",
            r"^\s*(?:export\s+)?(?:interface|type|enum)\s+\w+",
            r"^\s*(?:export\s+)?(?:const|let)\s+\w+\s*=\s*(?:async\s*)?\([^)]*\)\s*=>",
        ],
        "py" => &[
            r"^\s*(?:async\s+)?def\s+\w+\s*\(",
            r"^\s*class\s+\w+",
        ],
        "go" => &[
            r"^\s*func\s+(?:\([^)]*\)\s*)?\w+\s*\(",
            r"^\s*type\s+\w+\s+(?:struct|interface)\b",
        ],
        _ => &[
            r"^\s*(?:pub\s+)?(?:async\s+)?(?:fn|func|def|function|class|struct|enum|trait|interface)\s+\w+",
        ],
    };
    let compiled: Vec<Regex> = patterns.iter().filter_map(|p| Regex::new(p).ok()).collect();
    let mut out = Vec::new();
    for (idx, line) in source.lines().enumerate() {
        if compiled.iter().any(|re| re.is_match(line)) {
            let trimmed = line.trim().trim_end_matches('{').trim();
            let sig: String = trimmed.chars().take(120).collect();
            out.push((idx + 1, sig));
        }
    }
    out
}

/// Returns a structured symbol outline for a source file without loading its entire body.
pub struct SymbolOutlineTool;
#[async_trait]
impl Tool for SymbolOutlineTool {
    fn name(&self) -> &str { "symbol_outline" }
    fn description(&self) -> &str {
        "Extract a compact line-numbered outline of functions, structs, enums, traits, classes, and types."
    }
    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": { "path": { "type": "string" } },
            "required": ["path"]
        })
    }
    async fn execute(&self, args_json: &str, ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let v = parse_args(self.name(), args_json)?;
        let path_str = v.get("path").and_then(Value::as_str).ok_or_else(|| CoreError::Tool {
            tool: "symbol_outline".into(),
            message: "missing 'path'".into(),
        })?;
        let full = if Path::new(path_str).is_absolute() {
            PathBuf::from(path_str)
        } else {
            ctx.workdir.join(path_str)
        };
        let content = tokio::fs::read_to_string(&full).await?;
        let ext = full
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let symbols = extract_symbol_outline(&content, &ext);
        if symbols.is_empty() {
            return Ok(ToolResult::text(format!("No symbols found in {path_str}.")));
        }
        let body = symbols
            .into_iter()
            .map(|(ln, sig)| format!("{ln:>4}: {sig}"))
            .collect::<Vec<_>>()
            .join("\n");
        Ok(ToolResult::text(format!("Outline of {path_str}:\n{body}")))
    }
}

/// Auto-detects the project test runner via `detect_project_verifier` and executes tests.
pub struct RunTestsTool;
#[async_trait]
impl Tool for RunTestsTool {
    fn name(&self) -> &str { "run_tests" }
    fn description(&self) -> &str {
        "Auto-detect the project test suite (Rust/Node/Python/Go) and run tests with optional filter."
    }
    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "filter": { "type": "string" },
                "timeout_secs": { "type": "integer", "default": 120 }
            }
        })
    }
    async fn execute(&self, args_json: &str, ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let v = parse_args(self.name(), args_json)?;
        let filter = v.get("filter").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
        let timeout_secs = v.get("timeout_secs").and_then(Value::as_u64).unwrap_or(120).clamp(5, 300);
        let verifier = detect_project_verifier(&ctx.workdir).ok_or_else(|| CoreError::Tool {
            tool: "run_tests".into(),
            message: format!("could not detect test runner in {}", ctx.workdir.display()),
        })?;
        let mut cmd_parts = verifier.test_cmd.clone();
        if let Some(f) = filter {
            match verifier.ecosystem.as_str() {
                "rust" => cmd_parts.push(f.to_string()),
                "python" => {
                    cmd_parts.push("-k".into());
                    cmd_parts.push(f.to_string());
                }
                "go" => {
                    cmd_parts.push("-run".into());
                    cmd_parts.push(f.to_string());
                }
                _ => {
                    cmd_parts.push("--".into());
                    cmd_parts.push(f.to_string());
                }
            }
        }
        let prog = cmd_parts.first().cloned().unwrap_or_default();
        let args = cmd_parts[1..].to_vec();
        let display_cmd = cmd_parts.join(" ");
        let fut = tokio::process::Command::new(&prog)
            .args(&args)
            .current_dir(&ctx.workdir)
            .output();
        let output = tokio::time::timeout(Duration::from_secs(timeout_secs), fut)
            .await
            .map_err(|_| CoreError::Tool {
                tool: "run_tests".into(),
                message: format!("'{display_cmd}' timed out after {timeout_secs}s"),
            })??;
        let code = output.status.code().unwrap_or(-1);
        let combined = format!(
            "{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        let trimmed = combined.trim();
        let summary = if trimmed.chars().count() > 12_000 {
            let tail: String = trimmed
                .chars()
                .rev()
                .take(12_000)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            format!("... [showing last 12000 chars] ...\n{tail}")
        } else {
            trimmed.to_string()
        };
        Ok(ToolResult {
            output: format!(
                "ecosystem={} | cmd=`{display_cmd}` | exit={code}\n\n{summary}",
                verifier.ecosystem
            ),
            metadata: Some(json!({ "ecosystem": verifier.ecosystem, "exit_code": code, "passed": code == 0 })),
        })
    }
}

/// Optional native Android/Termux integration wrapping `termux-*` CLI commands.
pub struct TermuxApiTool;
#[async_trait]
impl Tool for TermuxApiTool {
    fn name(&self) -> &str { "termux_api" }
    fn description(&self) -> &str {
        "Invoke Termux:API actions on Android (clipboard_set, notify, wake_lock, battery_status, open_url)."
    }
    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "action": {
                    "type": "string",
                    "enum": ["clipboard_set", "notify", "wake_lock", "battery_status", "open_url"]
                },
                "title": { "type": "string" },
                "text": { "type": "string" },
                "enable": { "type": "boolean" },
                "url": { "type": "string" }
            },
            "required": ["action"]
        })
    }
    async fn execute(&self, args_json: &str, _ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let v = parse_args(self.name(), args_json)?;
        let action = v.get("action").and_then(Value::as_str).ok_or_else(|| CoreError::Tool {
            tool: "termux_api".into(),
            message: "missing 'action'".into(),
        })?;
        if !is_termux() {
            return Ok(ToolResult::text(
                "termux_api is only available inside Termux on Android.",
            ));
        }
        match action {
            "clipboard_set" => {
                let text = v.get("text").and_then(Value::as_str).unwrap_or("");
                termux_clipboard_set(text).map_err(|e| CoreError::Tool {
                    tool: "termux_api".into(),
                    message: e,
                })?;
                Ok(ToolResult::text("Copied text to Android clipboard."))
            }
            "notify" => {
                let title = v.get("title").and_then(Value::as_str).unwrap_or("Jin Agent");
                let text = v.get("text").and_then(Value::as_str).unwrap_or("");
                termux_notify(title, text).map_err(|e| CoreError::Tool {
                    tool: "termux_api".into(),
                    message: e,
                })?;
                Ok(ToolResult::text("Notification sent."))
            }
            "wake_lock" => {
                let enable = v.get("enable").and_then(Value::as_bool).unwrap_or(true);
                termux_wake_lock(enable).map_err(|e| CoreError::Tool {
                    tool: "termux_api".into(),
                    message: e,
                })?;
                Ok(ToolResult::text(if enable {
                    "Wake lock acquired."
                } else {
                    "Wake lock released."
                }))
            }
            "battery_status" => {
                let out = tokio::process::Command::new("termux-battery-status")
                    .output()
                    .await
                    .map_err(|e| CoreError::Tool {
                        tool: "termux_api".into(),
                        message: format!("termux-battery-status unavailable: {e}"),
                    })?;
                if !out.status.success() {
                    return Err(CoreError::Tool {
                        tool: "termux_api".into(),
                        message: String::from_utf8_lossy(&out.stderr).trim().to_string(),
                    });
                }
                Ok(ToolResult::text(String::from_utf8_lossy(&out.stdout).trim().to_string()))
            }
            "open_url" => {
                let raw = v.get("url").and_then(Value::as_str).ok_or_else(|| CoreError::Tool {
                    tool: "termux_api".into(),
                    message: "missing 'url'".into(),
                })?;
                let parsed = Url::parse(raw).map_err(|e| CoreError::Tool {
                    tool: "termux_api".into(),
                    message: format!("invalid URL: {e}"),
                })?;
                if !matches!(parsed.scheme(), "http" | "https") {
                    return Err(CoreError::Tool {
                        tool: "termux_api".into(),
                        message: "open_url only allows http/https URLs".into(),
                    });
                }
                let status = tokio::process::Command::new("termux-open-url")
                    .arg(parsed.as_str())
                    .status()
                    .await
                    .map_err(|e| CoreError::Tool {
                        tool: "termux_api".into(),
                        message: format!("termux-open-url unavailable: {e}"),
                    })?;
                if !status.success() {
                    return Err(CoreError::Tool {
                        tool: "termux_api".into(),
                        message: "termux-open-url exited with error".into(),
                    });
                }
                Ok(ToolResult::text(format!("Opened {parsed}")))
            }
            other => Err(CoreError::Tool {
                tool: "termux_api".into(),
                message: format!("unknown action '{other}'"),
            }),
        }
    }
}
