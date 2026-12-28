//! Resilience, routing, repair, hooks, usage stats, session pruning, HTTP client
//! tuning, dynamic model discovery, and Termux/Android native helpers.

use crate::config::{ProviderPreset, ProviderProtocol};
use crate::session::Session;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, VecDeque};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Current configuration schema version for versioned migrations.
pub const CONFIG_SCHEMA_VERSION: u32 = 3;

/// Sliding-window RPM rate limiter per provider.
#[derive(Debug, Clone)]
pub struct ProviderRateLimiter {
    max_rpm: usize,
    hits: VecDeque<Instant>,
}

impl ProviderRateLimiter {
    /// Creates a rate limiter permitting up to `max_rpm` calls per 60s (`0` = unlimited).
    pub fn new(max_rpm: usize) -> Self {
        Self {
            max_rpm,
            hits: VecDeque::new(),
        }
    }

    /// Returns `Ok(())` and records a hit when allowed, or the wait duration before retry.
    pub fn check_and_record(&mut self) -> Result<(), Duration> {
        if self.max_rpm == 0 {
            return Ok(());
        }
        let now = Instant::now();
        let window = Duration::from_secs(60);
        while let Some(&front) = self.hits.front() {
            if now.saturating_duration_since(front) >= window {
                self.hits.pop_front();
            } else {
                break;
            }
        }
        if self.hits.len() < self.max_rpm {
            self.hits.push_back(now);
            Ok(())
        } else if let Some(&oldest) = self.hits.front() {
            Err(window.saturating_sub(now.saturating_duration_since(oldest)))
        } else {
            Ok(())
        }
    }
}

/// Exponential backoff retry policy for transient provider errors (`429`, timeouts, `5xx`).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct RetryPolicy {
    /// Maximum retry attempts after the initial call.
    pub max_retries: usize,
    /// Base delay in milliseconds.
    pub base_delay_ms: u64,
    /// Upper cap on delay in milliseconds.
    pub max_delay_ms: u64,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_retries: 3,
            base_delay_ms: 400,
            max_delay_ms: 8_000,
        }
    }
}

impl RetryPolicy {
    /// Computes the backoff delay for 0-based `attempt`.
    pub fn delay_for(&self, attempt: usize) -> Duration {
        let factor = 1u64.checked_shl(attempt.min(16) as u32).unwrap_or(u64::MAX);
        let ms = self.base_delay_ms.saturating_mul(factor).min(self.max_delay_ms);
        Duration::from_millis(ms)
    }

    /// Returns `true` when `error_msg` indicates a retryable transient failure.
    pub fn is_retryable(error_msg: &str) -> bool {
        let lower = error_msg.to_ascii_lowercase();
        lower.contains("429")
            || lower.contains("rate limit")
            || lower.contains("timeout")
            || lower.contains("timed out")
            || lower.contains("502")
            || lower.contains("503")
            || lower.contains("504")
            || lower.contains("connection reset")
    }
}

/// Routes a prompt to `fast_model` for quick read/search queries or `strong_model`
/// for complex refactoring/architecture tasks.
pub fn route_model<'a>(
    prompt: &str,
    default_model: &'a str,
    fast_model: Option<&'a str>,
    strong_model: Option<&'a str>,
) -> &'a str {
    let lower = prompt.to_ascii_lowercase();
    let word_count = prompt.split_whitespace().count();
    let complex_markers = [
        "refactor", "architect", "migrate", "redesign", "security", "audit",
        "deadlock", "race condition", "concurrency", "implement", "optimize",
    ];
    let simple_markers = [
        "list", "find", "grep", "search", "explain", "summarize", "resume",
        "what is", "where is", "show", "status", "diff",
    ];
    if let Some(strong) = strong_model.filter(|s| !s.trim().is_empty()) {
        if word_count >= 25 || complex_markers.iter().any(|m| lower.contains(m)) {
            return strong;
        }
    }
    if let Some(fast) = fast_model.filter(|s| !s.trim().is_empty()) {
        if word_count <= 14 && simple_markers.iter().any(|m| lower.contains(m)) {
            return fast;
        }
    }
    default_model
}

/// Repairs common malformed tool-call JSON emitted by smaller local models
/// (markdown fences, trailing commas, unclosed braces/brackets, single quotes).
pub fn repair_tool_call_json(raw: &str) -> String {
    let mut s = raw.trim().to_string();
    if s.is_empty() {
        return "{}".to_string();
    }
    if s.starts_with("```") {
        s = s
            .lines()
            .filter(|l| !l.trim_start().starts_with("```"))
            .collect::<Vec<_>>()
            .join("\n")
            .trim()
            .to_string();
    }
    if serde_json::from_str::<Value>(&s).is_ok() {
        return s;
    }
    // Replace single-quoted strings when no double quotes are present.
    if !s.contains('"') && s.contains('\'') {
        s = s.replace('\'', "\"");
    }
    // Strip trailing commas before `}` or `]`.
    let mut cleaned = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    for (i, &ch) in chars.iter().enumerate() {
        if ch == ',' {
            let next_non_ws = chars[i + 1..].iter().find(|c| !c.is_whitespace()).copied();
            if matches!(next_non_ws, Some('}') | Some(']')) {
                continue;
            }
        }
        cleaned.push(ch);
    }
    s = cleaned;

    // Close unbalanced braces/brackets if truncated.
    let mut braces = 0i32;
    let mut brackets = 0i32;
    let mut in_str = false;
    let mut escaped = false;
    for ch in s.chars() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' && in_str {
            escaped = true;
            continue;
        }
        if ch == '"' {
            in_str = !in_str;
            continue;
        }
        if !in_str {
            match ch {
                '{' => braces += 1,
                '}' => braces -= 1,
                '[' => brackets += 1,
                ']' => brackets -= 1,
                _ => {}
            }
        }
    }
    if in_str {
        s.push('"');
    }
    for _ in 0..brackets.max(0) {
        s.push(']');
    }
    for _ in 0..braces.max(0) {
        s.push('}');
    }
    if serde_json::from_str::<Value>(&s).is_ok() {
        s
    } else {
        raw.to_string()
    }
}

/// Finds the closest valid tool name using case-insensitive normalization and Levenshtein distance <= 2.
pub fn fuzzy_tool_name<'a>(requested: &str, available: &'a [String]) -> Option<&'a str> {
    let norm = requested.trim().to_ascii_lowercase().replace('-', "_");
    if let Some(exact) = available.iter().find(|n| n.to_ascii_lowercase() == norm) {
        return Some(exact.as_str());
    }
    let mut best: Option<(usize, &str)> = None;
    for name in available {
        let d = levenshtein(&norm, &name.to_ascii_lowercase());
        if d <= 2 && best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, name.as_str()));
        }
    }
    best.map(|(_, n)| n)
}

fn levenshtein(a: &str, b: &str) -> usize {
    let ab: Vec<char> = a.chars().collect();
    let bb: Vec<char> = b.chars().collect();
    if ab.is_empty() {
        return bb.len();
    }
    if bb.is_empty() {
        return ab.len();
    }
    let mut prev: Vec<usize> = (0..=bb.len()).collect();
    let mut curr = vec![0usize; bb.len() + 1];
    for (i, &ac) in ab.iter().enumerate() {
        curr[0] = i + 1;
        for (j, &bc) in bb.iter().enumerate() {
            let cost = usize::from(ac != bc);
            curr[j + 1] = (prev[j + 1] + 1).min(curr[j] + 1).min(prev[j] + cost);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[bb.len()]
}

/// Detects repetitive identical `(tool, args)` calls to break infinite loops.
#[derive(Debug, Clone)]
pub struct LoopDetector {
    threshold: usize,
    last_sig: Option<String>,
    streak: usize,
}

impl Default for LoopDetector {
    fn default() -> Self {
        Self::new(3)
    }
}

impl LoopDetector {
    /// Creates a detector tripping after `threshold` consecutive identical calls.
    pub fn new(threshold: usize) -> Self {
        Self {
            threshold: threshold.max(2),
            last_sig: None,
            streak: 0,
        }
    }

    /// Records a tool call and returns `true` if a loop is detected.
    pub fn observe(&mut self, tool: &str, args: &str) -> bool {
        let sig = format!("{tool}::{}", args.trim());
        if self.last_sig.as_deref() == Some(sig.as_str()) {
            self.streak += 1;
        } else {
            self.last_sig = Some(sig);
            self.streak = 1;
        }
        self.streak >= self.threshold
    }

    /// Resets the loop streak.
    pub fn reset(&mut self) {
        self.last_sig = None;
        self.streak = 0;
    }
}

/// Returns `true` when `tool_name` is purely read-only and safe to execute in parallel.
pub fn is_read_only_tool(tool_name: &str) -> bool {
    matches!(
        tool_name,
        "read"
            | "grep"
            | "ast_grep"
            | "find"
            | "ls"
            | "current_time"
            | "web_search"
            | "web_fetch"
            | "git_status"
            | "git_diff"
            | "git_log"
            | "symbol_outline"
            | "self_docs"
            | "recall"
            | "reflect"
    )
}

/// Validates a JSON value against a lightweight JSON Schema subset (`type`, `required`, `properties`).
pub fn validate_json_schema_subset(value: &Value, schema: &Value) -> Result<(), String> {
    if let Some(expected_type) = schema.get("type").and_then(Value::as_str) {
        let ok = match expected_type {
            "object" => value.is_object(),
            "array" => value.is_array(),
            "string" => value.is_string(),
            "number" => value.is_number(),
            "integer" => value.is_i64() || value.is_u64(),
            "boolean" => value.is_boolean(),
            "null" => value.is_null(),
            _ => true,
        };
        if !ok {
            return Err(format!("expected JSON type '{expected_type}'"));
        }
    }
    if let (Some(req), Some(obj)) = (schema.get("required").and_then(Value::as_array), value.as_object()) {
        for key_v in req {
            if let Some(key) = key_v.as_str() {
                if !obj.contains_key(key) {
                    return Err(format!("missing required property '{key}'"));
                }
            }
        }
    }
    if let (Some(props), Some(obj)) = (schema.get("properties").and_then(Value::as_object), value.as_object()) {
        for (k, sub_schema) in props {
            if let Some(field_val) = obj.get(k) {
                validate_json_schema_subset(field_val, sub_schema)
                    .map_err(|e| format!("field '{k}': {e}"))?;
            }
        }
    }
    Ok(())
}

/// Lifecycle hook event name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HookEvent {
    /// Before editing a file.
    PreEdit,
    /// After editing a file.
    PostEdit,
    /// After a prompt turn finishes.
    PostTurn,
    /// Before running a shell command.
    PreCommand,
}

/// Shell hook configured in `config.toml`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HookConfig {
    /// Lifecycle trigger.
    pub event: HookEvent,
    /// Command executed via `sh -c` (or `cmd /C` on Windows).
    pub command: String,
}

/// Runs all hooks matching `event`, returning `(command, exit_ok, output_preview)`.
pub fn run_hooks(hooks: &[HookConfig], event: HookEvent, workdir: &Path) -> Vec<(String, bool, String)> {
    let mut results = Vec::new();
    for h in hooks.iter().filter(|h| h.event == event) {
        let out = if cfg!(windows) {
            Command::new("cmd")
                .args(["/C", &h.command])
                .current_dir(workdir)
                .output()
        } else {
            Command::new("sh")
                .args(["-c", &h.command])
                .current_dir(workdir)
                .output()
        };
        match out {
            Ok(o) => {
                let text = format!(
                    "{}{}",
                    String::from_utf8_lossy(&o.stdout),
                    String::from_utf8_lossy(&o.stderr)
                );
                let snippet: String = text.trim().chars().take(240).collect();
                results.push((h.command.clone(), o.status.success(), snippet));
            }
            Err(e) => results.push((h.command.clone(), false, e.to_string())),
        }
    }
    results
}

/// Aggregated local usage statistics computed from saved sessions.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UsageStats {
    /// Total saved sessions inspected.
    pub sessions: usize,
    /// Total messages across sessions.
    pub messages: usize,
    /// Total estimated tokens across sessions.
    pub estimated_tokens: usize,
    /// Total tool calls recorded.
    pub tool_calls: usize,
    /// Tool call failures recorded.
    pub tool_errors: usize,
    /// Per-tool invocation counts.
    pub tool_breakdown: BTreeMap<String, usize>,
}

impl UsageStats {
    /// Aggregates statistics from a slice of [`Session`]s.
    pub fn from_sessions(sessions: &[Session]) -> Self {
        let mut stats = Self {
            sessions: sessions.len(),
            ..Default::default()
        };
        for s in sessions {
            stats.estimated_tokens += s.token_count();
            for m in s.messages() {
                stats.messages += 1;
                if let Some(ref tool) = m.tool_name {
                    stats.tool_calls += 1;
                    *stats.tool_breakdown.entry(tool.clone()).or_insert(0) += 1;
                    if m.tool_success == Some(false) {
                        stats.tool_errors += 1;
                    }
                }
            }
        }
        stats
    }

    /// Rough estimated USD cost assuming a blended $3/1M token rate.
    pub fn estimated_usd(&self) -> f64 {
        (self.estimated_tokens as f64 / 1_000_000.0) * 3.0
    }
}

/// Prunes old session JSON files under `sessions_dir` by age (`max_days`) and/or total count (`max_keep`).
/// Returns the number of deleted files.
pub fn prune_sessions(sessions_dir: &Path, max_days: Option<u64>, max_keep: Option<usize>) -> std::io::Result<usize> {
    if !sessions_dir.exists() {
        return Ok(0);
    }
    let mut files: Vec<(std::path::PathBuf, std::time::SystemTime)> = Vec::new();
    collect_json_files(sessions_dir, &mut files)?;
    files.sort_by(|a, b| b.1.cmp(&a.1)); // newest first

    let now = std::time::SystemTime::now();
    let max_age = max_days.map(|d| Duration::from_secs(d.saturating_mul(86_400)));
    let mut removed = 0usize;

    for (idx, (path, mtime)) in files.into_iter().enumerate() {
        let over_count = max_keep.is_some_and(|k| idx >= k);
        let too_old = max_age.is_some_and(|age| now.duration_since(mtime).unwrap_or_default() > age);
        if over_count || too_old {
            if std::fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
    }
    Ok(removed)
}

fn collect_json_files(
    dir: &Path,
    out: &mut Vec<(std::path::PathBuf, std::time::SystemTime)>,
) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let p = entry.path();
        if p.is_dir() {
            collect_json_files(&p, out)?;
        } else if p.extension().and_then(|e| e.to_str()) == Some("json") {
            let mtime = entry
                .metadata()
                .and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH);
            out.push((p, mtime));
        }
    }
    Ok(())
}

/// Builds a `reqwest::Client` honoring an optional HTTP/SOCKS proxy URL and timeout.
pub fn build_http_client(proxy_url: Option<&str>, timeout_secs: u64) -> Result<reqwest::Client, String> {
    let mut builder = reqwest::Client::builder().timeout(Duration::from_secs(timeout_secs.max(5)));
    if let Some(url) = proxy_url.filter(|u| !u.trim().is_empty()) {
        let proxy = reqwest::Proxy::all(url).map_err(|e| format!("invalid proxy URL: {e}"))?;
        builder = builder.proxy(proxy);
    }
    builder.build().map_err(|e| e.to_string())
}

/// Extracts an optional context window token count from a `/models` JSON entry.
pub fn extract_model_context_window(item: &Value) -> Option<usize> {
    for key in ["context_length", "context_window", "max_context_tokens", "input_token_limit", "max_input_tokens"] {
        if let Some(n) = item.get(key).and_then(Value::as_u64) {
            if n > 0 {
                return Some(n as usize);
            }
        }
    }
    if let Some(n) = item
        .get("top_provider")
        .and_then(|tp| tp.get("context_length"))
        .and_then(Value::as_u64)
    {
        if n > 0 {
            return Some(n as usize);
        }
    }
    None
}

/// Builds candidate model-listing URLs for an OpenAI-compatible base URL.
///
/// Handles trailing slashes, URLs that already end in `/models`, missing `/v1`,
/// and Ollama's `/api/tags` fallback endpoint.
pub fn build_openai_models_candidates(base_url: &str) -> Vec<String> {
    let base = base_url.trim().trim_end_matches('/');
    if base.is_empty() {
        return Vec::new();
    }
    let lower = base.to_ascii_lowercase();
    if lower.ends_with("/models") || lower.ends_with("/api/tags") {
        return vec![base.to_string()];
    }
    let mut urls = vec![format!("{base}/models")];
    let has_version_suffix = [
        "/v1", "/v1beta", "/v1alpha", "/v2", "/v3", "/v4", "/openai", "/compatible-mode/v1",
    ]
    .iter()
    .any(|suf| lower.ends_with(suf));
    if !has_version_suffix {
        urls.push(format!("{base}/v1/models"));
    }
    // Ollama exposes `/api/tags` at the host root even when configured with `/v1`.
    if lower.contains(":11434") || lower.contains("ollama") {
        let root = if let Some(stripped) = base.strip_suffix("/v1") {
            stripped
        } else {
            base
        };
        let tags_url = format!("{}/api/tags", root.trim_end_matches('/'));
        if !urls.contains(&tags_url) {
            urls.push(tags_url);
        }
    }
    urls
}

/// Parses model IDs and optional context windows from a JSON response body across
/// OpenAI-compatible (`{"data": [...]}`), Ollama/proxy (`{"models": [...]}`),
/// bare array (`[...]`), Anthropic, and Gemini schemas.
pub fn parse_models_payload(
    protocol: ProviderProtocol,
    body: &Value,
) -> Vec<(String, Option<usize>)> {
    let mut entries = Vec::new();
    match protocol {
        ProviderProtocol::LocalEcho => {}
        ProviderProtocol::Gemini => {
            if let Some(arr) = body.get("models").and_then(Value::as_array) {
                let mut filtered = Vec::new();
                let mut all = Vec::new();
                for item in arr {
                    let Some(raw_name) = item
                        .get("name")
                        .or_else(|| item.get("id"))
                        .and_then(Value::as_str)
                    else {
                        continue;
                    };
                    let id = raw_name
                        .strip_prefix("models/")
                        .unwrap_or(raw_name)
                        .trim();
                    if id.is_empty() {
                        continue;
                    }
                    let ctx = item
                        .get("inputTokenLimit")
                        .and_then(Value::as_u64)
                        .filter(|&n| n > 0)
                        .map(|n| n as usize)
                        .or_else(|| extract_model_context_window(item));
                    let pair = (id.to_string(), ctx);
                    all.push(pair.clone());
                    let supports_gen = item
                        .get("supportedGenerationMethods")
                        .and_then(Value::as_array)
                        .is_none_or(|methods| {
                            methods.iter().any(|m| {
                                m.as_str()
                                    .is_some_and(|s| s.eq_ignore_ascii_case("generateContent"))
                            })
                        });
                    if supports_gen {
                        filtered.push(pair);
                    }
                }
                entries = if filtered.is_empty() { all } else { filtered };
            }
        }
        ProviderProtocol::Anthropic | ProviderProtocol::OpenAiCompat => {
            let items: Option<&[Value]> = body
                .get("data")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .or_else(|| body.get("models").and_then(Value::as_array).map(Vec::as_slice))
                .or_else(|| body.as_array().map(Vec::as_slice));
            if let Some(arr) = items {
                for item in arr {
                    let raw_id = if let Some(s) = item.as_str() {
                        Some(s)
                    } else {
                        item.get("id")
                            .or_else(|| item.get("name"))
                            .or_else(|| item.get("model"))
                            .and_then(Value::as_str)
                    };
                    let Some(id) = raw_id
                        .map(str::trim)
                        .map(|s| s.strip_prefix("models/").unwrap_or(s))
                        .filter(|s| !s.is_empty())
                    else {
                        continue;
                    };
                    let ctx = if item.is_object() {
                        extract_model_context_window(item).or_else(|| {
                            item.get("max_input_tokens")
                                .or_else(|| item.get("inputTokenLimit"))
                                .and_then(Value::as_u64)
                                .filter(|&n| n > 0)
                                .map(|n| n as usize)
                        })
                    } else {
                        None
                    };
                    entries.push((id.to_string(), ctx));
                }
            }
        }
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    entries.dedup_by(|a, b| a.0 == b.0);
    entries
}

fn sanitize_api_key(raw: Option<&str>) -> Option<String> {
    let cleaned = raw?
        .trim()
        .trim_matches(|c: char| matches!(c, '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{feff}'))
        .trim_matches('"')
        .trim_matches('\'')
        .trim();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned.to_string())
    }
}

fn redact_key_in_err(msg: &str, api_key: Option<&str>) -> String {
    let mut out = msg.to_string();
    if let Some(k) = api_key {
        if !k.is_empty() {
            out = out.replace(k, "[REDACTED]");
        }
    }
    out
}

fn extract_api_error_detail(body_text: &str) -> Option<String> {
    let trimmed = body_text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
        if let Some(msg) = v
            .get("error")
            .and_then(|e| e.get("message").or(Some(e)))
            .and_then(Value::as_str)
            .or_else(|| v.get("message").and_then(Value::as_str))
        {
            let s: String = msg.trim().chars().take(180).collect();
            if !s.is_empty() {
                return Some(s);
            }
        }
    }
    let line: String = trimmed.lines().next().unwrap_or("").trim().chars().take(180).collect();
    if line.is_empty() { None } else { Some(line) }
}

/// Builds ordered candidate model-listing URLs for Gemini-protocol endpoints.
pub fn build_gemini_models_candidates(base_url: &str) -> Vec<String> {
    let mut base = base_url.trim().trim_end_matches('/').to_string();
    if base.is_empty() {
        return Vec::new();
    }
    let lower = base.to_ascii_lowercase();
    if lower.ends_with("/openai") {
        base = base[..base.len() - 7].trim_end_matches('/').to_string();
    }
    let lower = base.to_ascii_lowercase();
    let mut urls = Vec::new();
    if lower.ends_with("/models") {
        urls.push(base);
    } else if lower.ends_with("/v1beta") {
        let root = base[..base.len() - 7].trim_end_matches('/');
        urls.push(format!("{base}/models"));
        urls.push(format!("{root}/v1/models"));
    } else if lower.ends_with("/v1") {
        let root = base[..base.len() - 3].trim_end_matches('/');
        urls.push(format!("{base}/models"));
        urls.push(format!("{root}/v1beta/models"));
    } else {
        urls.push(format!("{base}/v1beta/models"));
        urls.push(format!("{base}/v1/models"));
    }
    urls
}

fn format_http_error(status: reqwest::StatusCode, url: &str, body_text: &str, api_key: Option<&str>) -> String {
    let base = match extract_api_error_detail(body_text) {
        Some(detail) => format!("HTTP {status} from {url}: {detail}"),
        None => format!("HTTP {status} from {url}"),
    };
    redact_key_in_err(&base, api_key)
}

fn build_url_with_query(base: &str, params: &[(&str, &str)]) -> Result<String, String> {
    if params.is_empty() {
        return Ok(base.to_string());
    }
    let parsed = reqwest::Url::parse_with_params(base, params).map_err(|e| e.to_string())?;
    Ok(parsed.to_string())
}

/// Queries an OpenAI-compatible `/models` endpoint returning `(model_id, context_window)` pairs.
pub async fn fetch_provider_models_with_meta(
    base_url: &str,
    api_key: Option<&str>,
    proxy_url: Option<&str>,
) -> Result<Vec<(String, Option<usize>)>, String> {
    let candidates = build_openai_models_candidates(base_url);
    if candidates.is_empty() {
        return Err("empty provider base URL".to_string());
    }
    let key_clean = sanitize_api_key(api_key);
    let key_opt = key_clean.as_deref();
    let mut headers = reqwest::header::HeaderMap::new();
    if let Some(key) = key_opt {
        if let Ok(val) = reqwest::header::HeaderValue::from_str(&format!("Bearer {key}")) {
            headers.insert(reqwest::header::AUTHORIZATION, val);
        }
    }
    let mut last_err = String::new();
    for url in &candidates {
        let resp = match crate::bansos::send_request_with_fallback(
            url,
            reqwest::Method::GET,
            &headers,
            None,
            proxy_url,
            Some(12_000),
        )
        .await
        {
            Ok(r) => r,
            Err(e) => {
                last_err = redact_key_in_err(&e, key_opt);
                continue;
            }
        };
        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            last_err = format_http_error(status, url, &text, key_opt);
            // Only fall through to alternate endpoints on route/method mismatches.
            if status.as_u16() == 404 || status.as_u16() == 405 {
                continue;
            }
            return Err(last_err);
        }
        let body: Value = resp
            .json()
            .await
            .map_err(|e| redact_key_in_err(&e.to_string(), key_opt))?;
        let entries = parse_models_payload(ProviderProtocol::OpenAiCompat, &body);
        if !entries.is_empty() || url == candidates.last().unwrap() {
            return Ok(entries);
        }
        last_err = format!("empty model list from {url}");
    }
    Err(last_err)
}

/// Queries a provider's model listing endpoint according to its wire protocol,
/// returning sorted, deduplicated `(model_id, context_window)` pairs.
pub async fn fetch_models_for_provider(
    preset: &ProviderPreset,
    api_key: Option<&str>,
    proxy_url: Option<&str>,
) -> Result<Vec<(String, Option<usize>)>, String> {
    let key_clean = sanitize_api_key(api_key);
    let key_opt = key_clean.as_deref();
    match preset.protocol {
        ProviderProtocol::LocalEcho => Ok(vec![(
            preset.default_model.clone(),
            Some(preset.compat.max_context_tokens),
        )]),
        ProviderProtocol::OpenAiCompat => {
            fetch_provider_models_with_meta(&preset.base_url, key_opt, proxy_url).await
        }
        ProviderProtocol::Anthropic => {
            let base = preset.base_url.trim().trim_end_matches('/');
            let lower = base.to_ascii_lowercase();
            let url = if lower.ends_with("/models") {
                base.to_string()
            } else if lower.ends_with("/v1") {
                format!("{base}/models")
            } else {
                format!("{base}/v1/models")
            };
            let mut headers = reqwest::header::HeaderMap::new();
            headers.insert(
                "anthropic-version",
                reqwest::header::HeaderValue::from_static("2023-06-01"),
            );
            if let Some(key) = key_opt {
                if let Ok(val) = reqwest::header::HeaderValue::from_str(key) {
                    headers.insert("x-api-key", val);
                }
            }
            let mut entries = Vec::new();
            let mut after_id: Option<String> = None;
            for _ in 0..5 {
                let mut params = vec![("limit", "1000")];
                if let Some(ref cursor) = after_id {
                    params.push(("after_id", cursor.as_str()));
                }
                let req_url = build_url_with_query(&url, &params)?;
                let resp = crate::bansos::send_request_with_fallback(
                    &req_url,
                    reqwest::Method::GET,
                    &headers,
                    None,
                    proxy_url,
                    Some(12_000),
                )
                .await
                .map_err(|e| redact_key_in_err(&e, key_opt))?;
                if !resp.status().is_success() {
                    let status = resp.status();
                    let text = resp.text().await.unwrap_or_default();
                    return Err(format_http_error(status, &url, &text, key_opt));
                }
                let body: Value = resp
                    .json()
                    .await
                    .map_err(|e| redact_key_in_err(&e.to_string(), key_opt))?;
                entries.extend(parse_models_payload(ProviderProtocol::Anthropic, &body));
                let has_more = body
                    .get("has_more")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let next = body
                    .get("last_id")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                if has_more && next.is_some() && next != after_id {
                    after_id = next;
                } else {
                    break;
                }
            }
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            entries.dedup_by(|a, b| a.0 == b.0);
            Ok(entries)
        }
        ProviderProtocol::Gemini => {
            let candidates = build_gemini_models_candidates(&preset.base_url);
            if candidates.is_empty() {
                return Err("empty provider base URL".to_string());
            }
            let mut last_err = String::new();
            for url in &candidates {
                let mut use_query_key = false;
                let mut use_page_size = true;
                let mut entries = Vec::new();
                let mut page_token: Option<String> = None;
                let mut route_failed_try_next = false;

                for _ in 0..5 {
                    let mut params: Vec<(&str, &str)> = Vec::new();
                    if use_page_size {
                        params.push(("pageSize", "1000"));
                    }
                    if let Some(ref tok) = page_token {
                        params.push(("pageToken", tok.as_str()));
                    }
                    let mut headers = reqwest::header::HeaderMap::new();
                    if let Some(key) = key_opt {
                        if use_query_key {
                            params.push(("key", key));
                        } else if let Ok(val) = reqwest::header::HeaderValue::from_str(key) {
                            headers.insert("x-goog-api-key", val);
                        } else {
                            params.push(("key", key));
                        }
                    }
                    let req_url = build_url_with_query(url, &params)?;
                    let resp = match crate::bansos::send_request_with_fallback(
                        &req_url,
                        reqwest::Method::GET,
                        &headers,
                        None,
                        proxy_url,
                        Some(12_000),
                    )
                    .await
                    {
                        Ok(r) => r,
                        Err(e) => {
                            last_err = redact_key_in_err(&e, key_opt);
                            route_failed_try_next = true;
                            break;
                        }
                    };
                    if !resp.status().is_success() {
                        let status = resp.status();
                        let code = status.as_u16();
                        let text = resp.text().await.unwrap_or_default();
                        last_err = format_http_error(status, url, &text, key_opt);

                        // Some Gemini proxies reject pageSize=1000 with HTTP 400 -> retry without it.
                        if code == 400 && use_page_size && entries.is_empty() {
                            use_page_size = false;
                            let mut retry_params: Vec<(&str, &str)> = Vec::new();
                            let mut retry_headers = reqwest::header::HeaderMap::new();
                            if let Some(key) = key_opt {
                                if use_query_key {
                                    retry_params.push(("key", key));
                                } else if let Ok(val) = reqwest::header::HeaderValue::from_str(key) {
                                    retry_headers.insert("x-goog-api-key", val);
                                } else {
                                    retry_params.push(("key", key));
                                }
                            }
                            let retry_url = build_url_with_query(url, &retry_params)?;
                            if let Ok(r2) = crate::bansos::send_request_with_fallback(
                                &retry_url,
                                reqwest::Method::GET,
                                &retry_headers,
                                None,
                                proxy_url,
                                Some(12_000),
                            )
                            .await
                            {
                                if r2.status().is_success() {
                                    let body: Value = r2
                                        .json()
                                        .await
                                        .map_err(|e| redact_key_in_err(&e.to_string(), key_opt))?;
                                    entries.extend(parse_models_payload(ProviderProtocol::Gemini, &body));
                                    let next = body
                                        .get("nextPageToken")
                                        .and_then(Value::as_str)
                                        .map(str::trim)
                                        .filter(|s| !s.is_empty())
                                        .map(str::to_string);
                                    if next.is_some() && next != page_token {
                                        page_token = next;
                                        continue;
                                    }
                                    break;
                                } else {
                                    let s2 = r2.status();
                                    let t2 = r2.text().await.unwrap_or_default();
                                    last_err = format_http_error(s2, url, &t2, key_opt);
                                }
                            }
                        }

                        // Some proxies strip `x-goog-api-key` headers -> retry once with `?key=`.
                        if matches!(code, 400 | 401 | 403)
                            && key_opt.is_some()
                            && !use_query_key
                            && entries.is_empty()
                        {
                            use_query_key = true;
                            let mut retry_params: Vec<(&str, &str)> = Vec::new();
                            if use_page_size {
                                retry_params.push(("pageSize", "1000"));
                            }
                            if let Some(key) = key_opt {
                                retry_params.push(("key", key));
                            }
                            let retry_url = build_url_with_query(url, &retry_params)?;
                            let empty_headers = reqwest::header::HeaderMap::new();
                            if let Ok(r2) = crate::bansos::send_request_with_fallback(
                                &retry_url,
                                reqwest::Method::GET,
                                &empty_headers,
                                None,
                                proxy_url,
                                Some(12_000),
                            )
                            .await
                            {
                                if r2.status().is_success() {
                                    let body: Value = r2
                                        .json()
                                        .await
                                        .map_err(|e| redact_key_in_err(&e.to_string(), key_opt))?;
                                    entries.extend(parse_models_payload(ProviderProtocol::Gemini, &body));
                                    let next = body
                                        .get("nextPageToken")
                                        .and_then(Value::as_str)
                                        .map(str::trim)
                                        .filter(|s| !s.is_empty())
                                        .map(str::to_string);
                                    if next.is_some() && next != page_token {
                                        page_token = next;
                                        continue;
                                    }
                                    break;
                                } else {
                                    let s2 = r2.status();
                                    let t2 = r2.text().await.unwrap_or_default();
                                    last_err = format_http_error(s2, url, &t2, key_opt);
                                }
                            }
                        }

                        if code == 404 || code == 405 {
                            route_failed_try_next = true;
                            break;
                        }
                        return Err(last_err);
                    }
                    let body: Value = resp
                        .json()
                        .await
                        .map_err(|e| redact_key_in_err(&e.to_string(), key_opt))?;
                    entries.extend(parse_models_payload(ProviderProtocol::Gemini, &body));
                    let next = body
                        .get("nextPageToken")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string);
                    if next.is_some() && next != page_token {
                        page_token = next;
                    } else {
                        break;
                    }
                }
                if route_failed_try_next {
                    continue;
                }
                if !entries.is_empty() || url == candidates.last().unwrap() {
                    entries.sort_by(|a, b| a.0.cmp(&b.0));
                    entries.dedup_by(|a, b| a.0 == b.0);
                    return Ok(entries);
                }
                last_err = format!("empty model list from {url}");
            }
            Err(last_err)
        }
    }
}

/// Queries an OpenAI-compatible `/models` endpoint to discover available model IDs dynamically.
pub async fn fetch_provider_models(
    base_url: &str,
    api_key: Option<&str>,
    proxy_url: Option<&str>,
) -> Result<Vec<String>, String> {
    fetch_provider_models_with_meta(base_url, api_key, proxy_url)
        .await
        .map(|entries| entries.into_iter().map(|(id, _)| id).collect())
}

/// Returns `true` when running inside Termux on Android.
pub fn is_termux() -> bool {
    std::env::var("TERMUX_VERSION").is_ok()
        || std::env::var("PREFIX").is_ok_and(|p| p.contains("com.termux"))
}

/// Copies `text` to the Android clipboard via `termux-clipboard-set` if available.
pub fn termux_clipboard_set(text: &str) -> Result<(), String> {
    let mut child = Command::new("termux-clipboard-set")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("termux-clipboard-set unavailable: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        use std::io::Write;
        let _ = stdin.write_all(text.as_bytes());
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("termux-clipboard-set exited with error".into())
    }
}

/// Reads plain text from the Termux or system clipboard (`termux-clipboard-get`, `wl-paste`, `xclip`, `xsel`, `pbpaste`).
pub fn termux_clipboard_get() -> Result<String, String> {
    let candidates: &[(&str, &[&str])] = if is_termux() {
        &[("termux-clipboard-get", &[])]
    } else {
        &[
            ("termux-clipboard-get", &[]),
            ("wl-paste", &["--no-newline"]),
            ("xclip", &["-selection", "clipboard", "-o"]),
            ("xsel", &["--clipboard", "--output"]),
            ("pbpaste", &[]),
        ]
    };
    for (bin, args) in candidates {
        if let Ok(out) = Command::new(bin)
            .args(*args)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
        {
            if out.status.success() {
                return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
            }
        }
    }
    Err("no clipboard reader available (install termux-api, wl-clipboard, or xclip)".into())
}

/// Displays a native Android notification via `termux-notification`.
pub fn termux_notify(title: &str, body: &str) -> Result<(), String> {
    let status = Command::new("termux-notification")
        .args(["--title", title, "--content", body])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("termux-notification unavailable: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("termux-notification exited with error".into())
    }
}

/// Acquires or releases `termux-wake-lock` / `termux-wake-unlock`.
pub fn termux_wake_lock(enable: bool) -> Result<(), String> {
    let bin = if enable { "termux-wake-lock" } else { "termux-wake-unlock" };
    let status = Command::new(bin)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map_err(|e| format!("{bin} unavailable: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{bin} exited with error"))
    }
}
