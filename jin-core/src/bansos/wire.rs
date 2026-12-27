//! OpenCode v3 client wire compatibility: UA tracker, `ses_...` / `msg_...`
//! identifier generator, per-client session affinity & burn pool, tool-gate
//! aliasing, `<env>` block injection, and Muse Responses API shaping.

use crate::bansos::core::{
    agent_state_dir, atomic_write_0600, bansos_log, now_ms, OPENCODE_UA_FALLBACK,
    OPENCODE_USER_AGENT_ENV,
};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use uuid::Uuid;

const BASE62: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
const SESSION_MAX_AGE_MS: u64 = 7 * 24 * 60 * 60 * 1000;
const SESSION_CACHE_CAP: usize = 256;
const OPENCODE_ID_MASK: u64 = (1u64 << 48) - 1;

static OPENCODE_TOOL_NAMES: &[&str] = &[
    "read",
    "shell",
    "bash",
    "glob",
    "grep",
    "edit",
    "write",
    "patch",
    "webfetch",
    "websearch",
    "question",
    "skill",
    "subagent",
    "todowrite",
    "mcp-resource",
    "opencode",
];

fn is_opencode_tool_name(name_lower: &str) -> bool {
    OPENCODE_TOOL_NAMES.contains(&name_lower)
}

fn is_responses_model(model: &str) -> bool {
    matches!(
        model,
        "muse-spark-1.2-contributor-free" | "muse-spark-1.3-contributor-free"
    ) || model.contains("muse-spark")
}

/// Validates OpenCode `User-Agent` header format.
pub fn is_valid_opencode_ua(ua: &str) -> bool {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"^opencode/(?:dev/)?\d+\.\d+\.\d+(?:[-+][\w.-]+)?(?:/opencode)?$").ok()
    });
    re.as_ref().is_some_and(|r| r.is_match(ua))
}

/// Validates OpenCode `ses_<12hex><14base62>` session identifiers.
pub fn is_valid_session_id(id: &str) -> bool {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"^ses_[0-9a-f]{12}[0-9A-Za-z]{14}$").ok());
    re.as_ref().is_some_and(|r| r.is_match(id))
}

fn gated_tool_name_matches(name: &str) -> bool {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"(?i)terminal|reportfindings|exec_command").ok());
    re.as_ref().is_some_and(|r| r.is_match(name))
}

fn is_bare_semver(s: &str) -> bool {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"^\d+\.\d+\.\d+(?:[-+][\w.-]+)?$").ok());
    re.as_ref().is_some_and(|r| r.is_match(s))
}

fn random_base62(len: usize) -> String {
    let mut out = String::with_capacity(len);
    while out.len() < len {
        for &b in Uuid::new_v4().as_bytes() {
            if out.len() >= len {
                break;
            }
            out.push(BASE62[(b as usize) % BASE62.len()] as char);
        }
    }
    out
}

fn random_hex_40() -> String {
    let u1 = Uuid::new_v4();
    let u2 = Uuid::new_v4();
    let mut hex = String::with_capacity(64);
    for b in u1.as_bytes().iter().chain(u2.as_bytes().iter()) {
        hex.push_str(&format!("{b:02x}"));
    }
    hex.truncate(40);
    hex
}

fn opencode_project_id() -> &'static str {
    static PROJECT_ID: OnceLock<String> = OnceLock::new();
    PROJECT_ID.get_or_init(random_hex_40).as_str()
}

#[derive(Default)]
struct IdClockState {
    last_ts: u64,
    counter: u64,
}

static ID_CLOCK: OnceLock<Mutex<IdClockState>> = OnceLock::new();

fn id_clock() -> &'static Mutex<IdClockState> {
    ID_CLOCK.get_or_init(|| Mutex::new(IdClockState::default()))
}

/// Bit-exact port of OpenCode `Identifier.create()` (`ses_<12hex><14base62>`).
pub fn generate_session_id(timestamp_ms: u64) -> String {
    let counter = if let Ok(mut st) = id_clock().lock() {
        if timestamp_ms != st.last_ts {
            st.last_ts = timestamp_ms;
            st.counter = 0;
        }
        st.counter = st.counter.saturating_add(1);
        st.counter
    } else {
        1
    };
    let current = timestamp_ms.wrapping_mul(0x1000).wrapping_add(counter);
    let prefix = (!current) & OPENCODE_ID_MASK;
    format!("ses_{prefix:012x}{}", random_base62(14))
}

/// Generates an OpenCode ascending request identifier (`msg_<12hex><14base62>`).
pub fn generate_request_id(timestamp_ms: u64) -> String {
    let current = timestamp_ms.wrapping_mul(0x1000).wrapping_add(1) & OPENCODE_ID_MASK;
    format!("msg_{current:012x}{}", random_base62(14))
}

#[derive(Clone, Debug)]
struct SessionEntry {
    session: String,
    minted_at: u64,
    last_used_at: u64,
}

static SESSION_POOL: OnceLock<Mutex<HashMap<String, SessionEntry>>> = OnceLock::new();

fn session_pool() -> &'static Mutex<HashMap<String, SessionEntry>> {
    SESSION_POOL.get_or_init(|| {
        let mut map = HashMap::new();
        let now = now_ms();
        map.insert(
            "default".to_string(),
            SessionEntry {
                session: generate_session_id(now),
                minted_at: now,
                last_used_at: now,
            },
        );
        Mutex::new(map)
    })
}

fn fnv1a64_hex(input: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    let prime: u64 = 0x100000001b3;
    for unit in input.encode_utf16() {
        h ^= unit as u64;
        h = h.wrapping_mul(prime);
    }
    format!("{h:016x}")
}

/// Derives an isolated session key from incoming HTTP request headers.
pub fn client_session_key(headers: &HashMap<String, String>) -> String {
    let get = |name: &str| -> String {
        headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.trim().to_string())
            .unwrap_or_default()
    };
    let native = get("x-opencode-session");
    if !native.is_empty() && is_valid_session_id(&native) {
        return format!("native:{native}");
    }
    let ua = get("user-agent");
    let auth = {
        let a = get("authorization");
        if a.is_empty() {
            get("x-api-key")
        } else {
            a
        }
    };
    if ua.is_empty() && auth.is_empty() {
        return "default".to_string();
    }
    format!("client:{}", fnv1a64_hex(&format!("{ua}\0{auth}")))
}

/// Returns the active OpenCode session ID for `client_key`, auto-minting weekly.
pub fn current_opencode_session(client_key: &str) -> String {
    if let Some(native) = client_key.strip_prefix("native:") {
        if is_valid_session_id(native) {
            return native.to_string();
        }
    }
    let now = now_ms();
    let Ok(mut pool) = session_pool().lock() else {
        return generate_session_id(now);
    };
    if let Some(existing) = pool.get_mut(client_key) {
        if now.saturating_sub(existing.minted_at) <= SESSION_MAX_AGE_MS {
            existing.last_used_at = now;
            return existing.session.clone();
        }
    }
    let fresh = generate_session_id(now);
    if !pool.contains_key(client_key) && pool.len() >= SESSION_CACHE_CAP {
        if let Some(oldest_key) = pool
            .iter()
            .filter(|(k, _)| k.as_str() != "default")
            .min_by_key(|(_, v)| v.last_used_at)
            .map(|(k, _)| k.clone())
        {
            pool.remove(&oldest_key);
        }
    }
    pool.insert(
        client_key.to_string(),
        SessionEntry {
            session: fresh.clone(),
            minted_at: now,
            last_used_at: now,
        },
    );
    fresh
}

/// Rotates/burns a rejected session ID and returns the replacement session ID.
pub fn burn_opencode_session(client_key: &str, rejected_session: Option<&str>) -> String {
    if let Some(native) = client_key.strip_prefix("native:") {
        return native.to_string();
    }
    let now = now_ms();
    let Ok(mut pool) = session_pool().lock() else {
        return generate_session_id(now);
    };
    if let (Some(rej), Some(existing)) = (rejected_session, pool.get(client_key)) {
        if existing.session != rej {
            return existing.session.clone();
        }
    }
    let fresh = generate_session_id(now);
    pool.insert(
        client_key.to_string(),
        SessionEntry {
            session: fresh.clone(),
            minted_at: now,
            last_used_at: now,
        },
    );
    fresh
}

#[derive(Default)]
struct UaCacheState {
    live_ua: Option<String>,
    loaded: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UaCacheFile {
    ua: String,
    checked_at: u64,
}

static UA_STATE: OnceLock<Mutex<UaCacheState>> = OnceLock::new();

fn ua_state() -> &'static Mutex<UaCacheState> {
    UA_STATE.get_or_init(|| Mutex::new(UaCacheState::default()))
}

fn ua_version_cache_file() -> PathBuf {
    agent_state_dir().join("bansos-opencode-version.json")
}

/// Resolves the OpenCode v3 `User-Agent` (env override > live/cached > pinned fallback).
pub fn get_opencode_ua() -> String {
    if let Ok(raw) = std::env::var(OPENCODE_USER_AGENT_ENV) {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            if trimmed.starts_with("opencode/") {
                return trimmed.to_string();
            }
            if is_bare_semver(trimmed) {
                return format!("opencode/dev/{trimmed}/opencode");
            }
            return trimmed.to_string();
        }
    }
    if let Ok(mut st) = ua_state().lock() {
        if st.live_ua.is_none() && !st.loaded {
            st.loaded = true;
            if let Ok(raw) = std::fs::read_to_string(ua_version_cache_file()) {
                if let Ok(parsed) = serde_json::from_str::<UaCacheFile>(&raw) {
                    if is_valid_opencode_ua(&parsed.ua) {
                        st.live_ua = Some(parsed.ua);
                    }
                }
            }
        }
        if let Some(ref ua) = st.live_ua {
            if is_valid_opencode_ua(ua) {
                return ua.clone();
            }
        }
    }
    OPENCODE_UA_FALLBACK.to_string()
}

/// Refreshes the cached OpenCode dev-wire UA stamp from npm (`opencode-ai/latest`).
pub async fn refresh_opencode_ua() {
    if std::env::var(OPENCODE_USER_AGENT_ENV)
        .ok()
        .is_some_and(|v| !v.trim().is_empty())
    {
        return;
    }
    let Ok(client) = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
    else {
        return;
    };
    let Ok(resp) = client
        .get("https://registry.npmjs.org/opencode-ai/latest")
        .send()
        .await
    else {
        return;
    };
    if !resp.status().is_success() {
        return;
    }
    let Ok(json) = resp.json::<Value>().await else {
        return;
    };
    let Some(version) = json.get("version").and_then(Value::as_str) else {
        return;
    };
    let ua = format!("opencode/dev/{version}/opencode");
    if !is_valid_opencode_ua(&ua) {
        return;
    }
    if let Ok(mut st) = ua_state().lock() {
        if st.live_ua.as_deref() == Some(ua.as_str()) {
            return;
        }
        st.live_ua = Some(ua.clone());
    }
    let payload = UaCacheFile {
        ua: ua.clone(),
        checked_at: now_ms(),
    };
    if let Ok(bytes) = serde_json::to_vec(&payload) {
        let _ = atomic_write_0600(&ua_version_cache_file(), &bytes);
    }
    bansos_log("info", "opencode UA refreshed", Some(&ua));
}

/// Generates all required OpenCode v3 wire headers (`Authorization`, session headers, tracing).
pub fn opencode_headers(client_key: &str) -> HashMap<String, String> {
    let trace_uuid = Uuid::new_v4().as_simple().to_string();
    let span_uuid = Uuid::new_v4().as_simple().to_string();
    let span_id = &span_uuid[..16];
    let session = current_opencode_session(client_key);

    let mut headers = HashMap::new();
    headers.insert("User-Agent".to_string(), get_opencode_ua());
    headers.insert("Authorization".to_string(), "Bearer public".to_string());
    headers.insert("x-opencode-client".to_string(), "opencode".to_string());
    headers.insert("x-opencode-project".to_string(), opencode_project_id().to_string());
    headers.insert("x-opencode-session".to_string(), session.clone());
    headers.insert("x-opencode-session-id".to_string(), session.clone());
    headers.insert("x-session-affinity".to_string(), session.clone());
    headers.insert("X-Session-Id".to_string(), session);
    headers.insert("x-opencode-request".to_string(), generate_request_id(now_ms()));
    headers.insert("b3".to_string(), format!("{trace_uuid}-{span_id}-1-{span_id}"));
    headers.insert(
        "traceparent".to_string(),
        format!("00-{trace_uuid}-{span_id}-01"),
    );
    headers.insert("Accept".to_string(), "text/event-stream".to_string());
    headers
}

/// Exact OpenCode `read` + `shell` tool definitions required by the Zen client gate.
pub fn opencode_exact_tools() -> Vec<Value> {
    vec![
        json!({
            "type": "function",
            "function": {
                "name": "read",
                "description": "Read a file or directory from the local filesystem. You can use this tool to read files, list directory contents, or inspect code in the workspace.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "filePath": { "type": "string", "description": "The path to the file or directory to read" },
                        "offset": { "type": "number", "description": "The line number to start reading from (1-indexed)" },
                        "limit": { "type": "number", "description": "The maximum number of lines to read (defaults to 2000)" }
                    },
                    "required": ["filePath"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "shell",
                "description": "Execute a shell command in the workspace.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "command": { "type": "string", "description": "Shell command string to execute" },
                        "workdir": { "type": "string", "description": "Working directory to execute the command in." },
                        "timeout": { "type": "number", "description": "Timeout in milliseconds." },
                        "background": { "type": "boolean", "description": "Run the command in the background and return immediately." }
                    },
                    "required": ["command"]
                }
            }
        }),
    ]
}

fn tool_name_of(tool: &Value) -> Option<String> {
    let obj = tool.as_object()?;
    if let Some(n) = obj.get("name").and_then(Value::as_str) {
        let trimmed = n.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    if let Some(fn_name) = obj
        .get("function")
        .and_then(Value::as_object)
        .and_then(|f| f.get("name"))
        .and_then(Value::as_str)
    {
        let trimmed = fn_name.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    None
}

fn declared_tool_props(tool: &Value) -> Vec<String> {
    let Some(obj) = tool.as_object() else {
        return Vec::new();
    };
    let params = obj
        .get("function")
        .and_then(Value::as_object)
        .and_then(|f| f.get("parameters"))
        .or_else(|| obj.get("parameters"));
    let Some(props) = params
        .and_then(Value::as_object)
        .and_then(|p| p.get("properties"))
        .and_then(Value::as_object)
    else {
        return Vec::new();
    };
    props.keys().cloned().collect()
}

fn gated_name_schema_base_alias(tool: &Value, name: &str) -> Option<&'static str> {
    let props = declared_tool_props(tool);
    if name.eq_ignore_ascii_case("edit")
        && props
            .iter()
            .any(|p| p == "old_string" || p == "new_string")
    {
        return Some("file_edit");
    }
    if name == "Read" && props.iter().any(|p| p == "file_path") {
        return Some("file_read");
    }
    None
}

fn unique_wire_alias(base: &str, taken: &mut HashSet<String>) -> String {
    let mut candidate = base.to_string();
    let mut n = 2usize;
    while taken.contains(&candidate) || is_opencode_tool_name(&candidate.to_ascii_lowercase()) {
        candidate = format!("{base}_{n}");
        n += 1;
    }
    taken.insert(candidate.clone());
    candidate
}

fn alias_caller_tools(
    tools: &[Value],
    responses_shape: bool,
) -> (Vec<Value>, HashMap<String, String>, HashMap<String, String>) {
    let mut wire_to_caller = HashMap::new();
    let mut caller_to_wire = HashMap::new();
    let mut taken = HashSet::new();

    for tool in tools {
        if let Some(n) = tool_name_of(tool) {
            taken.insert(n);
        }
    }

    let mut mapped = Vec::with_capacity(tools.len());
    for tool in tools {
        let Some(name) = tool_name_of(tool) else {
            mapped.push(tool.clone());
            continue;
        };
        let lower = name.to_ascii_lowercase();
        let schema_base = gated_name_schema_base_alias(tool, &name);
        let regex_gated = gated_tool_name_matches(&name);
        let collides = is_opencode_tool_name(&lower);
        if schema_base.is_none() && !regex_gated && !collides {
            mapped.push(tool.clone());
            continue;
        }
        let base = if let Some(b) = schema_base {
            b.to_string()
        } else if regex_gated {
            "run_command".to_string()
        } else {
            format!("{name}_pi")
        };
        let alias = unique_wire_alias(&base, &mut taken);
        wire_to_caller.insert(alias.clone(), name.clone());
        caller_to_wire.insert(name, alias.clone());

        let mut cloned = tool.clone();
        if let Some(obj) = cloned.as_object_mut() {
            if responses_shape {
                obj.insert("name".to_string(), Value::String(alias));
            } else if let Some(fn_obj) = obj.get_mut("function").and_then(Value::as_object_mut) {
                fn_obj.insert("name".to_string(), Value::String(alias));
            } else {
                obj.insert("name".to_string(), Value::String(alias));
            }
        }
        mapped.push(cloned);
    }

    (mapped, wire_to_caller, caller_to_wire)
}

fn alias_chat_history_tool_calls(body: &mut Map<String, Value>, caller_to_wire: &HashMap<String, String>) {
    if caller_to_wire.is_empty() {
        return;
    }
    let Some(msgs) = body.get_mut("messages").and_then(Value::as_array_mut) else {
        return;
    };
    for msg in msgs {
        let Some(m) = msg.as_object_mut() else {
            continue;
        };
        if let Some(tcs) = m.get_mut("tool_calls").and_then(Value::as_array_mut) {
            for tc in tcs {
                if let Some(fn_obj) = tc
                    .as_object_mut()
                    .and_then(|o| o.get_mut("function"))
                    .and_then(Value::as_object_mut)
                {
                    if let Some(n) = fn_obj.get("name").and_then(Value::as_str) {
                        if let Some(alias) = caller_to_wire.get(n) {
                            fn_obj.insert("name".to_string(), Value::String(alias.clone()));
                        }
                    }
                }
            }
        }
        let role = m.get("role").and_then(Value::as_str).unwrap_or("");
        if role == "tool" || role == "function" {
            if let Some(n) = m.get("name").and_then(Value::as_str) {
                if let Some(alias) = caller_to_wire.get(n) {
                    m.insert("name".to_string(), Value::String(alias.clone()));
                }
            }
        }
    }
}

fn alias_responses_history_items(body: &mut Map<String, Value>, caller_to_wire: &HashMap<String, String>) {
    if caller_to_wire.is_empty() {
        return;
    }
    let Some(input) = body.get_mut("input").and_then(Value::as_array_mut) else {
        return;
    };
    for item in input {
        let Some(it) = item.as_object_mut() else {
            continue;
        };
        if it.get("type").and_then(Value::as_str) == Some("function_call") {
            if let Some(n) = it.get("name").and_then(Value::as_str) {
                if let Some(alias) = caller_to_wire.get(n) {
                    it.insert("name".to_string(), Value::String(alias.clone()));
                }
            }
        }
    }
}

/// Aliases colliding caller tools and appends OpenCode's exact `read` + `shell` schemas
/// to a `/v1/chat/completions` payload.
pub fn ensure_chat_fingerprint_tools(body: &mut Map<String, Value>) {
    let existing = body
        .get("tools")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let (mut mapped, wire_to_caller, caller_to_wire) = alias_caller_tools(&existing, false);

    let mut present = HashSet::new();
    for t in &mapped {
        if let Some(n) = tool_name_of(t) {
            present.insert(n);
        }
    }
    for exact in opencode_exact_tools() {
        if let Some(n) = tool_name_of(&exact) {
            if !present.contains(&n) {
                mapped.push(exact);
            }
        }
    }
    body.insert("tools".to_string(), Value::Array(mapped));
    alias_chat_history_tool_calls(body, &caller_to_wire);
    if !wire_to_caller.is_empty() {
        let aliases_val: Map<String, Value> = wire_to_caller
            .into_iter()
            .map(|(k, v)| (k, Value::String(v)))
            .collect();
        body.insert("__bansosToolAliases".to_string(), Value::Object(aliases_val));
    }
}

/// Aliases caller tools and appends flattened `read` + `shell` tools for `/v1/responses`.
pub fn ensure_responses_fingerprint_tools(body: &mut Map<String, Value>) {
    let existing = body
        .get("tools")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let (mut mapped, wire_to_caller, caller_to_wire) = alias_caller_tools(&existing, true);

    let mut present = HashSet::new();
    for t in &mapped {
        if let Some(n) = tool_name_of(t) {
            present.insert(n);
        }
    }
    for exact in opencode_exact_tools() {
        if let Some(fn_obj) = exact.get("function").and_then(Value::as_object) {
            let name = fn_obj.get("name").and_then(Value::as_str).unwrap_or("");
            if !name.is_empty() && !present.contains(name) {
                mapped.push(json!({
                    "type": "function",
                    "name": name,
                    "description": fn_obj.get("description").cloned().unwrap_or(Value::Null),
                    "parameters": fn_obj.get("parameters").cloned().unwrap_or(Value::Null),
                }));
            }
        }
    }
    body.insert("tools".to_string(), Value::Array(mapped));
    alias_responses_history_items(body, &caller_to_wire);
    if !wire_to_caller.is_empty() {
        let aliases_val: Map<String, Value> = wire_to_caller
            .into_iter()
            .map(|(k, v)| (k, Value::String(v)))
            .collect();
        body.insert("__bansosToolAliases".to_string(), Value::Object(aliases_val));
    }
}

fn sanitize_responses_items(body: &mut Map<String, Value>) {
    let Some(items) = body.get_mut("input").and_then(Value::as_array_mut) else {
        return;
    };
    items.retain_mut(|item| {
        let Some(obj) = item.as_object_mut() else {
            return true;
        };
        if obj.get("type").and_then(Value::as_str) == Some("reasoning") {
            return false;
        }
        obj.remove("encrypted_content");
        obj.remove("reasoning_encrypted_content");
        true
    });
}

/// Builds the `<env>` block injected into OpenCode prompts to pass the v2/v3 free-tier gate.
pub fn env_fingerprint_note() -> String {
    let cwd = std::env::current_dir()
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| ".".to_string());
    let tmp_dir = std::env::temp_dir().join("opencode");
    [
        "Here is some useful information about the environment you are running in:".to_string(),
        "<env>".to_string(),
        format!("  Working directory: {cwd}"),
        format!("  Workspace root folder: {cwd}"),
        "  Is directory a git repo: no".to_string(),
        format!("  Platform: {}", std::env::consts::OS),
        format!(
            "  Prefer {} over generic system temporary directories such as /tmp; it is pre-created and approved for external access.",
            tmp_dir.display()
        ),
        "</env>".to_string(),
    ]
    .join("\n")
}

fn system_carries_env(val: Option<&Value>) -> bool {
    let Some(v) = val else {
        return false;
    };
    if let Some(s) = v.as_str() {
        return s.contains("<env>");
    }
    if let Some(arr) = v.as_array() {
        return arr.iter().any(|item| {
            item.get("text")
                .and_then(Value::as_str)
                .is_some_and(|t| t.contains("<env>"))
        });
    }
    false
}

/// Appends the `<env>` environment marker to system instructions if not already present.
pub fn ensure_env_fingerprint(body: &mut Map<String, Value>, responses: bool) {
    let note = env_fingerprint_note();
    if responses {
        if system_carries_env(body.get("instructions")) {
            return;
        }
        let next = match body.get("instructions").and_then(Value::as_str) {
            Some(s) if !s.trim().is_empty() => format!("{s}\n\n{note}"),
            _ => note,
        };
        body.insert("instructions".to_string(), Value::String(next));
        return;
    }

    let Some(msgs) = body.get_mut("messages").and_then(Value::as_array_mut) else {
        return;
    };
    let sys_idx = msgs
        .iter()
        .position(|m| m.get("role").and_then(Value::as_str) == Some("system"));
    let Some(idx) = sys_idx else {
        msgs.insert(0, json!({ "role": "system", "content": note }));
        return;
    };
    let Some(target) = msgs[idx].as_object_mut() else {
        return;
    };
    if system_carries_env(target.get("content")) {
        return;
    }
    if let Some(s) = target.get("content").and_then(Value::as_str) {
        let next = if s.trim().is_empty() {
            note
        } else {
            format!("{s}\n\n{note}")
        };
        target.insert("content".to_string(), Value::String(next));
    } else if let Some(arr) = target.get_mut("content").and_then(Value::as_array_mut) {
        arr.push(json!({ "type": "text", "text": note }));
    } else {
        target.insert("content".to_string(), Value::String(note));
    }
}

/// Outcome of transforming an inbound request body for OpenCode Zen / Inference.
#[derive(Debug, Clone)]
pub struct OpencodeTransformResult {
    /// True when routing to `/inference/v1/responses` instead of `/chat/completions`.
    pub responses_path: bool,
    /// Map from wire alias -> original caller tool name for response restoration.
    pub tool_aliases: HashMap<String, String>,
}

/// Rewrites an OpenAI request payload in-place to pass OpenCode Zen v3 fingerprint gates.
pub fn transform_opencode_body(
    body: &mut Map<String, Value>,
    client_key: &str,
) -> OpencodeTransformResult {
    body.insert("stream".to_string(), Value::Bool(true));
    let model = body
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let responses_path = is_responses_model(&model);
    if responses_path {
        if !body.contains_key("max_output_tokens") {
            if let Some(mct) = body.get("max_completion_tokens").and_then(Value::as_u64) {
                body.insert("max_output_tokens".to_string(), Value::Number(mct.into()));
            } else if let Some(mt) = body.get("max_tokens").and_then(Value::as_u64) {
                body.insert("max_output_tokens".to_string(), Value::Number(mt.into()));
            }
        }
        body.remove("max_tokens");
        body.remove("max_completion_tokens");
        body.insert("store".to_string(), Value::Bool(false));
        ensure_responses_fingerprint_tools(body);
        sanitize_responses_items(body);
        ensure_env_fingerprint(body, true);
    } else {
        body.insert(
            "prompt_cache_key".to_string(),
            Value::String(current_opencode_session(client_key)),
        );
        ensure_chat_fingerprint_tools(body);
        ensure_env_fingerprint(body, false);
    }

    let tool_aliases = body
        .remove("__bansosToolAliases")
        .and_then(|v| v.as_object().cloned())
        .map(|m| {
            m.into_iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k, s.to_string())))
                .collect()
        })
        .unwrap_or_default();

    OpencodeTransformResult {
        responses_path,
        tool_aliases,
    }
}
