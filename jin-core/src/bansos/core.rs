//! Core constants, endpoints, state paths, atomic file writes, structured
//! debug ring-buffer logging, and local per-upstream flood-guard rate limiting
//! for `jin-bansos` (pure-Rust port of `pi-bansos`).

use crate::config::JinConfig;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// Loopback bind host for the local OpenAI-compatible proxy.
pub const HOST: &str = "127.0.0.1";
/// Default proxy port (overridable via `BANSOS_PORT`, auto-bumps +20 on conflict).
pub const DEFAULT_PORT: u16 = 18080;

/// OpenCode Zen public free models catalog endpoint.
pub const API_MODELS_URL: &str = "https://opencode.ai/zen/v1/models";
/// OpenCode upstream origin.
pub const UPSTREAM_OPENCODE: &str = "https://opencode.ai";
/// KiloCode keyless free gateway chat completions endpoint.
pub const KILO_CHAT_URL: &str = "https://api.kilo.ai/api/gateway/chat/completions";
/// KiloCode keyless free gateway models catalog endpoint.
pub const KILO_MODELS_URL: &str = "https://api.kilo.ai/api/gateway/models";
/// Default KiloCode fallback model when OpenCode daily free quota is exhausted.
pub const DEFAULT_KILO_FALLBACK_MODEL: &str = "kilo-auto/free";

/// Env var overriding the OpenCode client User-Agent stamp.
pub const OPENCODE_USER_AGENT_ENV: &str = "BANSOS_OPENCODE_UA";
/// Fallback OpenCode CLI v3 wire User-Agent stamp.
pub const OPENCODE_UA_FALLBACK: &str = "opencode/dev/1.19.0/opencode";
/// Output token cap applied when forwarding through cloud relays (Cloudflare/Vercel).
pub const RELAY_MAX_TOKENS: u64 = 16_384;

/// BoringSSL/TLS cipher suite reference from pi-bansos (used for documentation/diagnostics).
pub const OPENCODE_CIPHER_LIST: &str = "TLS_AES_128_GCM_SHA256:TLS_AES_256_GCM_SHA384:TLS_CHACHA20_POLY1305_SHA256:ECDHE-ECDSA-AES128-GCM-SHA256:ECDHE-RSA-AES128-GCM-SHA256:ECDHE-ECDSA-AES256-GCM-SHA384:ECDHE-RSA-AES256-GCM-SHA384:ECDHE-ECDSA-CHACHA20-POLY1305:ECDHE-RSA-CHACHA20-POLY1305:ECDHE-RSA-AES128-SHA:ECDHE-RSA-AES256-SHA:AES128-GCM-SHA256:AES256-GCM-SHA384:AES128-SHA:AES256-SHA";

/// Local OpenCode daily free flood-guard limit per IP (resets at 00:00 UTC).
pub const DAILY_LIMIT: usize = 200;
/// Milliseconds in one UTC day.
pub const DAY_MS: u64 = 86_400_000;
/// Local KiloCode hourly flood-guard limit per IP.
pub const KILO_HOURLY_LIMIT: usize = 200;
/// Milliseconds in one hour.
pub const HOUR_MS: u64 = 3_600_000;
const MAX_RL_KEYS: usize = 2048;
const LOG_RING_CAP: usize = 200;

/// Supported upstream free providers routed by `jin-bansos`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Upstream {
    /// OpenCode Zen / Inference free tier.
    Opencode,
    /// KiloCode keyless free gateway.
    Kilo,
}

impl Upstream {
    /// Returns lowercase upstream name.
    pub fn as_str(&self) -> &'static str {
        match self {
            Upstream::Opencode => "opencode",
            Upstream::Kilo => "kilo",
        }
    }
}

impl fmt::Display for Upstream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Returns current UNIX epoch time in milliseconds.
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Resolves the agent state directory (`JIN_BANSOS_STATE_DIR` / `JIN_AGENT_DIR` / `~/.jin/agent`).
pub fn agent_state_dir() -> PathBuf {
    for var in ["JIN_BANSOS_STATE_DIR", "JIN_AGENT_DIR", "PI_CODING_AGENT_DIR"] {
        if let Ok(val) = std::env::var(var) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed);
            }
        }
    }
    JinConfig::default_home_dir()
}

/// Resolves `~/.jin/agent/extensions/jin-bansos`.
pub fn bansos_extension_dir() -> PathBuf {
    agent_state_dir().join("extensions").join("jin-bansos")
}

/// Returns `true` when the embedded `jin-bansos` extension manifest is installed on disk.
pub fn is_extension_installed() -> bool {
    bansos_extension_dir().join("extension.toml").is_file()
}

/// Resolves the proxy port from `BANSOS_PORT` or [`DEFAULT_PORT`].
pub fn configured_port() -> u16 {
    std::env::var("BANSOS_PORT")
        .ok()
        .and_then(|v| v.trim().parse::<u16>().ok())
        .filter(|&p| p > 0)
        .unwrap_or(DEFAULT_PORT)
}

/// Returns `true` when running inside Termux or on Android where bundled Linux
/// `wgcf`/`wireproxy` binaries cannot run reliably by default.
pub fn is_termux_or_android() -> bool {
    crate::resilience::is_termux() || cfg!(target_os = "android")
}

/// Writes `bytes` atomically with `0600` permissions on Unix.
pub fn atomic_write_0600(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let stamp = format!("{}.{}.tmp", std::process::id(), now_ms());
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("bansos-state");
    let tmp = path.with_file_name(format!(".{file_name}.{stamp}"));

    let write_res = (|| -> std::io::Result<()> {
        let mut opts = OpenOptions::new();
        opts.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts.open(&tmp)?;
        f.write_all(bytes)?;
        f.flush()?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(err);
    }
    if let Err(err) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(err);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

static LOG_RING: OnceLock<Mutex<VecDeque<String>>> = OnceLock::new();

fn log_ring() -> &'static Mutex<VecDeque<String>> {
    LOG_RING.get_or_init(|| Mutex::new(VecDeque::with_capacity(LOG_RING_CAP)))
}

/// Records a structured log entry in the in-memory ring buffer, and mirrors to stderr
/// only when `BANSOS_DEBUG=1` so the TUI alternate screen stays clean.
pub fn bansos_log(level: &str, msg: &str, detail: Option<&str>) {
    let ts = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let line = match detail {
        Some(d) if !d.is_empty() => format!("[{ts}] [{level}] {msg} ({d})"),
        _ => format!("[{ts}] [{level}] {msg}"),
    };
    if let Ok(mut guard) = log_ring().lock() {
        if guard.len() >= LOG_RING_CAP {
            guard.pop_front();
        }
        guard.push_back(line.clone());
    }
    if std::env::var("BANSOS_DEBUG").ok().as_deref() == Some("1") {
        eprintln!("bansos: {line}");
    }
}

/// Returns recent `jin-bansos` log lines (up to `limit`).
pub fn recent_logs(limit: usize) -> Vec<String> {
    let Ok(guard) = log_ring().lock() else {
        return Vec::new();
    };
    let skip = guard.len().saturating_sub(limit);
    guard.iter().skip(skip).cloned().collect()
}

/// Outcome of a local flood-guard rate limit check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateLimitResult {
    /// Whether the request is allowed.
    pub ok: bool,
    /// Suggested wait time in seconds when `ok == false`.
    pub retry_after_sec: u64,
}

#[derive(Debug, Clone)]
struct RateBucket {
    count: usize,
    window_start_ms: u64,
}

/// Local per-IP flood guard preventing excessive upstream hammering.
#[derive(Debug, Default)]
pub struct LocalRateLimiter {
    buckets: HashMap<(String, Upstream), RateBucket>,
}

impl LocalRateLimiter {
    /// Creates a new empty flood guard.
    pub fn new() -> Self {
        Self::default()
    }

    /// Checks and consumes one slot for `(ip, upstream)` using explicit `now_ms`.
    pub fn check_at(&mut self, ip: &str, upstream: Upstream, now: u64) -> RateLimitResult {
        let (window_ms, limit, window_start) = match upstream {
            Upstream::Kilo => (HOUR_MS, KILO_HOURLY_LIMIT, now),
            Upstream::Opencode => (DAY_MS, DAILY_LIMIT, (now / DAY_MS) * DAY_MS),
        };
        let key = (ip.to_string(), upstream);
        let expired = self
            .buckets
            .get(&key)
            .is_some_and(|b| now.saturating_sub(b.window_start_ms) >= window_ms);
        if expired || !self.buckets.contains_key(&key) {
            if self.buckets.len() >= MAX_RL_KEYS {
                self.buckets
                    .retain(|(_, up), b| {
                        let w = match up {
                            Upstream::Kilo => HOUR_MS,
                            Upstream::Opencode => DAY_MS,
                        };
                        now.saturating_sub(b.window_start_ms) < w
                    });
                if self.buckets.len() >= MAX_RL_KEYS {
                    if let Some(first_key) = self.buckets.keys().next().cloned() {
                        self.buckets.remove(&first_key);
                    }
                }
            }
            self.buckets.insert(
                key,
                RateBucket {
                    count: 1,
                    window_start_ms: window_start,
                },
            );
            return RateLimitResult {
                ok: true,
                retry_after_sec: 0,
            };
        }

        if let Some(bucket) = self.buckets.get_mut(&key) {
            if bucket.count >= limit {
                let elapsed = now.saturating_sub(bucket.window_start_ms);
                let remaining_ms = window_ms.saturating_sub(elapsed).max(1_000);
                return RateLimitResult {
                    ok: false,
                    retry_after_sec: remaining_ms.div_ceil(1000),
                };
            }
            bucket.count += 1;
        }
        RateLimitResult {
            ok: true,
            retry_after_sec: 0,
        }
    }

    /// Checks and consumes one slot using the current wall clock.
    pub fn check(&mut self, ip: &str, upstream: Upstream) -> RateLimitResult {
        self.check_at(ip, upstream, now_ms())
    }
}
