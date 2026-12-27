//! Cloud relay state persistence (`0600`), health-ordered rolling failover pool,
//! hardened Cloudflare Workers / Vercel Edge relay templates, and one-command
//! API deployers.

use crate::bansos::core::{
    agent_state_dir, atomic_write_0600, bansos_log, is_termux_or_android, now_ms,
};
use chrono::Utc;
use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use reqwest::{Client, Method, Proxy, Response, Url};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::error::Error as StdError;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant};
use uuid::Uuid;

/// Default built-in community Edge relay URL.
pub const DEFAULT_RELAY_URL: &str = "https://jin-bansos-relay.jinroo.workers.dev";
/// Fallback built-in community Edge relay URL.
pub const FALLBACK_RELAY_URL: &str = "https://bansos-edge.jin-agent.workers.dev";

/// Built-in edge relays deployed globally on Cloudflare edge network for out-of-the-box zero-touch egress.
pub fn builtin_default_relays() -> Vec<KnownRelay> {
    vec![
        KnownRelay {
            url: DEFAULT_RELAY_URL.to_string(),
            label: Some("jin-edge-global".to_string()),
            added_at: Some("2026-01-01T00:00:00Z".to_string()),
            auth: None,
        },
        KnownRelay {
            url: FALLBACK_RELAY_URL.to_string(),
            label: Some("jin-edge-backup".to_string()),
            added_at: Some("2026-01-01T00:00:00Z".to_string()),
            auth: None,
        },
    ]
}

/// Relay connect timeout for replay-safe GETs (ms).
pub const RELAY_CONNECT_TIMEOUT_MS: u64 = 20_000;

const VERCEL_API: &str = "https://api.vercel.com";
const CLOUDFLARE_API: &str = "https://api.cloudflare.com/client/v4";

/// Persisted entry for a user-deployed or manually added cloud relay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownRelay {
    /// Public relay base URL.
    pub url: String,
    /// Optional label (e.g. `"deployed relay-xyz"` or `"manual"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// ISO-8601 timestamp when added.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added_at: Option<String>,
    /// Per-deployment 32-byte `x-relay-auth` shared secret for hardened workers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth: Option<String>,
}

/// Status bar visibility preference.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StatusBar {
    /// Show live relay/WARP indicator in the status bar.
    #[default]
    Shown,
    /// Hide indicator from the status bar.
    Hidden,
}

/// Persisted WARP `/64` rotation settings inside the relay state file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WarpConfig {
    /// Primary WARP routing enabled.
    #[serde(default)]
    pub enabled: bool,
    /// Optional custom HTTP CONNECT / HTTPS proxy override (`BANSOS_OPENCODE_PROXY`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy_url: Option<String>,
    /// Whether reactive auto-hop on 429/403 is permitted (default: true).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_hop: Option<bool>,
    /// Maximum automatic hops per turn (default: 2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_hops: Option<usize>,
    /// Proactive `/64` rotation before quota exhaustion (default: true).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proactive: Option<bool>,
}

impl Default for WarpConfig {
    fn default() -> Self {
        let on_termux = is_termux_or_android();
        Self {
            enabled: !on_termux,
            proxy_url: None,
            auto_hop: Some(!on_termux),
            max_hops: None,
            proactive: Some(!on_termux),
        }
    }
}

/// Full persisted relay & WARP egress state (`jin-bansos-relay-state.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RelayState {
    /// Whether traffic uses the relay pool before direct egress.
    #[serde(default)]
    pub enabled: bool,
    /// Active relay URL (`★`).
    #[serde(default)]
    pub url: String,
    /// Saved relay pool.
    #[serde(default)]
    pub relays: Vec<KnownRelay>,
    /// TUI status-bar display toggle.
    #[serde(default)]
    pub status_bar: StatusBar,
    /// Optional WARP egress configuration.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warp: Option<WarpConfig>,
}

impl Default for RelayState {
    fn default() -> Self {
        let relays = builtin_default_relays();
        let url = relays.first().map(|r| r.url.clone()).unwrap_or_else(|| DEFAULT_RELAY_URL.to_string());
        Self {
            enabled: true,
            url,
            relays,
            status_bar: StatusBar::Shown,
            warp: Some(WarpConfig::default()),
        }
    }
}

/// Returns path to `~/.jin/agent/jin-bansos-relay-state.json`.
pub fn relay_state_file() -> PathBuf {
    agent_state_dir().join("jin-bansos-relay-state.json")
}

/// Legacy `pi-bansos` state path inspected for automatic read migration.
pub fn legacy_relay_state_file() -> PathBuf {
    agent_state_dir().join("pi-bansos-relay-state.json")
}

/// Loads relay state from a specific directory (migrating from `pi-bansos-relay-state.json` if present).
pub fn load_relay_state_from_dir(dir: &std::path::Path) -> RelayState {
    let primary = dir.join("jin-bansos-relay-state.json");
    let path = if primary.exists() {
        primary
    } else {
        let legacy = dir.join("pi-bansos-relay-state.json");
        if legacy.exists() {
            legacy
        } else {
            return RelayState::default();
        }
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return RelayState::default();
    };
    let mut state = serde_json::from_str::<RelayState>(&raw).unwrap_or_default();
    state.url = state.url.trim().to_string();
    if let Some(ref mut w) = state.warp {
        w.proxy_url = w
            .proxy_url
            .take()
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty());
        if w.max_hops == Some(0) {
            w.max_hops = None;
        }
    }
    state
}

/// Loads relay state from disk (migrating from `pi-bansos-relay-state.json` if present).
pub fn load_relay_state() -> RelayState {
    load_relay_state_from_dir(&agent_state_dir())
}

/// Saves relay state atomically (`0600`) to `jin-bansos-relay-state.json` in `dir`.
pub fn save_relay_state_to_dir(dir: &std::path::Path, state: &RelayState) -> Result<(), String> {
    let path = dir.join("jin-bansos-relay-state.json");
    let bytes = serde_json::to_vec_pretty(state).map_err(|e| e.to_string())?;
    atomic_write_0600(&path, &bytes).map_err(|e| {
        bansos_log("warn", "could not persist relay state", Some(&e.to_string()));
        e.to_string()
    })
}

/// Saves relay state atomically (`0600`) to `jin-bansos-relay-state.json`.
pub fn save_relay_state(state: &RelayState) -> Result<(), String> {
    save_relay_state_to_dir(&agent_state_dir(), state)
}

/// Loads relay state and ensures legacy active URLs appear in `relays`.
pub fn resolve_relay_state() -> RelayState {
    let mut s = load_relay_state();
    if s.relays.is_empty() {
        if !s.url.is_empty() {
            let prev_url = s.url.clone();
            ensure_relay(&mut s, &prev_url, Some("previous"), None);
        } else {
            s.relays = builtin_default_relays();
            s.url = DEFAULT_RELAY_URL.to_string();
            s.enabled = true;
        }
    }
    if s.warp.is_none() {
        s.warp = Some(WarpConfig::default());
    }
    s
}

/// Deduplicates and inserts or updates a relay entry inside `state.relays`.
pub fn ensure_relay(state: &mut RelayState, url: &str, label: Option<&str>, auth: Option<&str>) {
    let clean = url.trim();
    if clean.is_empty() {
        return;
    }
    if let Some(existing) = state.relays.iter_mut().find(|r| r.url == clean) {
        if let Some(a) = auth.filter(|s| !s.is_empty()) {
            existing.auth = Some(a.to_string());
        }
        if existing.label.is_none() {
            existing.label = label.map(str::to_string);
        }
        return;
    }
    state.relays.push(KnownRelay {
        url: clean.to_string(),
        label: label.map(str::to_string),
        added_at: Some(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)),
        auth: auth.filter(|s| !s.is_empty()).map(str::to_string),
    });
}

/// Removes `url` from `state.relays`.
pub fn remove_relay(state: &mut RelayState, url: &str) {
    state.relays.retain(|r| r.url != url);
}

/// Activates/deactivates relay state and updates `url` + saved pool entry.
pub fn set_relay(
    state: &mut RelayState,
    enabled: bool,
    url: &str,
    label: Option<&str>,
    auth: Option<&str>,
) {
    let trimmed = url.trim();
    state.enabled = enabled;
    if !trimmed.is_empty() {
        state.url = trimmed.to_string();
        ensure_relay(state, trimmed, label, auth);
    } else if state.url.is_empty() && !DEFAULT_RELAY_URL.is_empty() {
        state.url = DEFAULT_RELAY_URL.to_string();
    }
}

static RELAY_STATE: OnceLock<RwLock<RelayState>> = OnceLock::new();
static RELAY_HITS: AtomicU64 = AtomicU64::new(0);

fn relay_state_lock() -> &'static RwLock<RelayState> {
    RELAY_STATE.get_or_init(|| RwLock::new(resolve_relay_state()))
}

/// Returns a snapshot of the active in-memory relay state.
pub fn get_relay_state() -> RelayState {
    match relay_state_lock().read() {
        Ok(guard) => guard.clone(),
        Err(_) => RelayState::default(),
    }
}

/// Replaces the in-memory relay state.
pub fn set_relay_state(next: RelayState) {
    if let Ok(mut g) = relay_state_lock().write() {
        *g = next;
    }
}

/// Re-reads persisted relay state, applies `mutate`, persists atomically (`0600`),
/// and commits in-memory only when save succeeds.
pub fn commit_relay_state<F: FnOnce(&mut RelayState)>(mutate: F) -> Result<RelayState, String> {
    let mut next = resolve_relay_state();
    mutate(&mut next);
    save_relay_state(&next)?;
    set_relay_state(next.clone());
    Ok(next)
}

/// Total relayed requests served in this process.
pub fn get_relay_hits() -> u64 {
    RELAY_HITS.load(Ordering::Relaxed)
}

/// Increments relayed request counter.
pub fn note_relay_hit() {
    RELAY_HITS.fetch_add(1, Ordering::Relaxed);
}

#[derive(Debug, Clone, Copy)]
struct RelayHealthEntry {
    consecutive_failures: u32,
    cooldown_until_ms: u64,
}

/// Tracks per-relay health and exponential failure cooldowns (90s for 429/403, 30s for 5xx/net, cap 15m).
#[derive(Debug, Default)]
pub struct RelayPoolHealth {
    entries: HashMap<String, RelayHealthEntry>,
}

impl RelayPoolHealth {
    /// Creates an empty relay health tracker.
    pub fn new() -> Self {
        Self::default()
    }

    /// Marks `url` healthy after a successful relayed response.
    pub fn mark_success(&mut self, url: &str) {
        self.entries.remove(url);
    }

    /// Records a relay failure with exponential cooldown capped at 15 minutes.
    pub fn mark_failure_at(&mut self, url: &str, status: Option<u16>, now_millis: u64) {
        let prev = self.entries.get(url).copied().unwrap_or(RelayHealthEntry {
            consecutive_failures: 0,
            cooldown_until_ms: 0,
        });
        let consecutive = prev.consecutive_failures.saturating_add(1);
        let base_ms: u64 = match status {
            Some(429) | Some(403) => 90_000,
            _ => 30_000,
        };
        let shift = (consecutive - 1).min(10);
        let cooldown_ms = base_ms.saturating_mul(1u64 << shift).min(15 * 60_000);
        self.entries.insert(
            url.to_string(),
            RelayHealthEntry {
                consecutive_failures: consecutive,
                cooldown_until_ms: now_millis.saturating_add(cooldown_ms),
            },
        );
        bansos_log(
            "warn",
            "relay cooling down",
            Some(&format!("url={url} status={} cooldown_ms={cooldown_ms}", status.unwrap_or(0))),
        );
    }

    /// Returns `true` when `url` is not currently cooling down.
    pub fn is_healthy_at(&self, url: &str, now_millis: u64) -> bool {
        self.entries
            .get(url)
            .is_none_or(|e| e.cooldown_until_ms <= now_millis)
    }

    /// Orders healthy relays with `state.url` prioritized first.
    pub fn ordered_candidates(&self, state: &RelayState, now_millis: u64) -> Vec<KnownRelay> {
        let mut healthy: Vec<KnownRelay> = state
            .relays
            .iter()
            .filter(|r| !r.url.is_empty() && self.is_healthy_at(&r.url, now_millis))
            .cloned()
            .collect();
        if !state.url.is_empty() {
            if let Some(pos) = healthy.iter().position(|r| r.url == state.url) {
                if pos > 0 {
                    let active = healthy.remove(pos);
                    healthy.insert(0, active);
                }
            } else if self.is_healthy_at(&state.url, now_millis) {
                healthy.insert(
                    0,
                    KnownRelay {
                        url: state.url.clone(),
                        label: None,
                        added_at: None,
                        auth: None,
                    },
                );
            }
        }
        healthy
    }
}

static RELAY_HEALTH: OnceLock<Mutex<RelayPoolHealth>> = OnceLock::new();

fn relay_health() -> &'static Mutex<RelayPoolHealth> {
    RELAY_HEALTH.get_or_init(|| Mutex::new(RelayPoolHealth::new()))
}

/// Formats a `reqwest::Error` including its full `source()` cause chain so
/// DNS, IPv6/ENETUNREACH, TLS, proxy, and socket errors are never hidden.
pub fn format_reqwest_error(err: &reqwest::Error) -> String {
    let mut parts = vec![err.to_string()];
    let mut cur: Option<&(dyn StdError + 'static)> = err.source();
    while let Some(src) = cur {
        let s = src.to_string();
        if !s.is_empty() && parts.last().is_none_or(|prev| prev != &s) {
            parts.push(s);
        }
        cur = src.source();
    }
    parts.join(": ")
}

static DEFAULT_HTTP_CLIENT: OnceLock<Client> = OnceLock::new();
static NO_PROXY_HTTP_CLIENT: OnceLock<Client> = OnceLock::new();

/// Builds a configured `reqwest::Client` with optional proxy, env-proxy bypass, and DNS pinning.
pub fn build_client(
    proxy_url: Option<&str>,
    connect_timeout_ms: u64,
    disable_env_proxy: bool,
    resolve_override: Option<(&str, &[SocketAddr])>,
) -> Result<Client, String> {
    let mut builder = Client::builder()
        .connect_timeout(Duration::from_millis(connect_timeout_ms))
        .timeout(Duration::from_secs(300));
    if disable_env_proxy {
        builder = builder.no_proxy();
    } else if let Some(p) = proxy_url.map(str::trim).filter(|s| !s.is_empty()) {
        let proxy = Proxy::all(p).map_err(|e| format!("invalid proxy URL '{p}': {e}"))?;
        builder = builder.proxy(proxy);
    }
    if let Some((host, addrs)) = resolve_override {
        builder = builder.resolve_to_addrs(host, addrs);
    }
    builder.build().map_err(|e| e.to_string())
}

fn direct_client(proxy_url: Option<&str>, connect_timeout_ms: Option<u64>) -> Result<Client, String> {
    let ct = connect_timeout_ms.unwrap_or(15_000);
    let has_proxy = proxy_url.is_some_and(|s| !s.trim().is_empty());
    if !has_proxy && ct == 15_000 {
        if let Some(c) = DEFAULT_HTTP_CLIENT.get() {
            return Ok(c.clone());
        }
        let c = build_client(None, ct, false, None)?;
        let _ = DEFAULT_HTTP_CLIENT.set(c.clone());
        return Ok(c);
    }
    build_client(proxy_url, ct, false, None)
}

fn no_proxy_client() -> Result<Client, String> {
    if let Some(c) = NO_PROXY_HTTP_CLIENT.get() {
        return Ok(c.clone());
    }
    let c = build_client(None, 15_000, true, None)?;
    let _ = NO_PROXY_HTTP_CLIENT.set(c.clone());
    Ok(c)
}

const DNS_CACHE_TTL: Duration = Duration::from_secs(300);

static DNS_CACHE: OnceLock<Mutex<HashMap<(String, u16), (Vec<SocketAddr>, Instant)>>> =
    OnceLock::new();
static DNS_BYPASS_SYSTEM: AtomicBool = AtomicBool::new(false);

fn dns_cache() -> &'static Mutex<HashMap<(String, u16), (Vec<SocketAddr>, Instant)>> {
    DNS_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn get_cached_dns(host: &str, port: u16) -> Option<Vec<SocketAddr>> {
    let guard = dns_cache().lock().ok()?;
    let (addrs, fetched_at) = guard.get(&(host.to_ascii_lowercase(), port))?;
    if fetched_at.elapsed() < DNS_CACHE_TTL && !addrs.is_empty() {
        Some(addrs.clone())
    } else {
        None
    }
}

fn put_cached_dns(host: &str, port: u16, addrs: &[SocketAddr]) {
    if addrs.is_empty() {
        return;
    }
    if let Ok(mut guard) = dns_cache().lock() {
        guard.insert(
            (host.to_ascii_lowercase(), port),
            (addrs.to_vec(), Instant::now()),
        );
    }
}

fn parse_nameservers_from_resolv_conf(contents: &str) -> Vec<IpAddr> {
    let mut out = Vec::new();
    for line in contents.lines() {
        let stripped = line.split('#').next().unwrap_or("").split(';').next().unwrap_or("").trim();
        let mut parts = stripped.split_whitespace();
        if parts.next() == Some("nameserver") {
            if let Some(ip_str) = parts.next() {
                if let Ok(ip) = ip_str.parse::<IpAddr>() {
                    if !out.contains(&ip) {
                        out.push(ip);
                    }
                }
            }
        }
    }
    out
}

fn dns_nameservers() -> Vec<SocketAddr> {
    let mut ips: Vec<IpAddr> = Vec::new();
    let mut paths: Vec<PathBuf> = Vec::new();
    if let Ok(prefix) = std::env::var("PREFIX") {
        let p = prefix.trim();
        if !p.is_empty() {
            paths.push(PathBuf::from(p).join("etc").join("resolv.conf"));
        }
    }
    paths.push(PathBuf::from("/data/data/com.termux/files/usr/etc/resolv.conf"));
    paths.push(PathBuf::from("/etc/resolv.conf"));

    let on_termux = is_termux_or_android();
    for path in paths {
        if let Ok(contents) = std::fs::read_to_string(&path) {
            for ip in parse_nameservers_from_resolv_conf(&contents) {
                if on_termux && ip.is_loopback() {
                    continue;
                }
                if !ips.contains(&ip) {
                    ips.push(ip);
                }
            }
        }
    }
    // Always include well-known public resolvers as fallback when Android has no resolv.conf.
    for fallback in [
        IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)),
        IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8)),
        IpAddr::V4(Ipv4Addr::new(9, 9, 9, 9)),
    ] {
        if !ips.contains(&fallback) {
            ips.push(fallback);
        }
    }
    ips.into_iter().map(|ip| SocketAddr::new(ip, 53)).collect()
}

fn build_dns_a_query(host: &str, tx_id: u16) -> Option<Vec<u8>> {
    let clean = host.trim().trim_end_matches('.');
    if clean.is_empty() || clean.len() > 253 {
        return None;
    }
    let mut pkt = Vec::with_capacity(32 + clean.len());
    pkt.extend_from_slice(&tx_id.to_be_bytes());
    pkt.extend_from_slice(&[0x01, 0x00]); // Flags: standard query, RD=1
    pkt.extend_from_slice(&[0x00, 0x01]); // QDCOUNT = 1
    pkt.extend_from_slice(&[0x00, 0x00]); // ANCOUNT = 0
    pkt.extend_from_slice(&[0x00, 0x00]); // NSCOUNT = 0
    pkt.extend_from_slice(&[0x00, 0x00]); // ARCOUNT = 0
    for label in clean.split('.') {
        if label.is_empty() || label.len() > 63 || !label.is_ascii() {
            return None;
        }
        pkt.push(label.len() as u8);
        pkt.extend_from_slice(label.as_bytes());
    }
    pkt.push(0x00); // root label
    pkt.extend_from_slice(&[0x00, 0x01]); // QTYPE = A
    pkt.extend_from_slice(&[0x00, 0x01]); // QCLASS = IN
    Some(pkt)
}

fn skip_dns_name(packet: &[u8], mut pos: usize) -> Option<usize> {
    let mut steps = 0usize;
    loop {
        if pos >= packet.len() || steps > packet.len() {
            return None;
        }
        steps += 1;
        let len = packet[pos];
        if len == 0 {
            return Some(pos + 1);
        }
        if (len & 0xC0) == 0xC0 {
            return if pos + 1 < packet.len() {
                Some(pos + 2)
            } else {
                None
            };
        }
        if (len & 0xC0) != 0 {
            return None;
        }
        pos = pos.checked_add(1 + len as usize)?;
        if pos > packet.len() {
            return None;
        }
    }
}

fn parse_dns_a_response(packet: &[u8], expected_id: u16) -> Vec<Ipv4Addr> {
    let mut out = Vec::new();
    if packet.len() < 12 {
        return out;
    }
    let id = u16::from_be_bytes([packet[0], packet[1]]);
    let flags = u16::from_be_bytes([packet[2], packet[3]]);
    if id != expected_id || (flags & 0x8000) == 0 || (flags & 0x000F) != 0 {
        return out;
    }
    let qdcount = u16::from_be_bytes([packet[4], packet[5]]) as usize;
    let ancount = u16::from_be_bytes([packet[6], packet[7]]) as usize;
    let mut pos = 12usize;
    for _ in 0..qdcount {
        let Some(next) = skip_dns_name(packet, pos) else {
            return out;
        };
        if next + 4 > packet.len() {
            return out;
        }
        pos = next + 4;
    }
    for _ in 0..ancount {
        let Some(name_end) = skip_dns_name(packet, pos) else {
            return out;
        };
        if name_end + 10 > packet.len() {
            return out;
        }
        let rtype = u16::from_be_bytes([packet[name_end], packet[name_end + 1]]);
        let rclass = u16::from_be_bytes([packet[name_end + 2], packet[name_end + 3]]);
        let rdlen = u16::from_be_bytes([packet[name_end + 8], packet[name_end + 9]]) as usize;
        let data_start = name_end + 10;
        let Some(data_end) = data_start.checked_add(rdlen) else {
            return out;
        };
        if data_end > packet.len() {
            return out;
        }
        if rtype == 1 && rclass == 1 && rdlen == 4 {
            let ip = Ipv4Addr::new(
                packet[data_start],
                packet[data_start + 1],
                packet[data_start + 2],
                packet[data_start + 3],
            );
            if !out.contains(&ip) {
                out.push(ip);
            }
        }
        pos = data_end;
    }
    out
}

async fn resolve_via_dns_udp(host: &str, port: u16) -> Vec<SocketAddr> {
    let tx_id = (now_ms() & 0xFFFF) as u16 ^ 0x5A3C;
    let Some(query) = build_dns_a_query(host, tx_id) else {
        return Vec::new();
    };
    let servers = dns_nameservers();
    let mut recv_buf = [0u8; 1500];
    for server in servers {
        let bind_addr = if server.is_ipv4() {
            "0.0.0.0:0"
        } else {
            "[::]:0"
        };
        let Ok(sock) = tokio::net::UdpSocket::bind(bind_addr).await else {
            continue;
        };
        if sock.send_to(&query, server).await.is_err() {
            continue;
        }
        let recv_res = tokio::time::timeout(Duration::from_millis(2_500), sock.recv(&mut recv_buf)).await;
        if let Ok(Ok(n)) = recv_res {
            let ips = parse_dns_a_response(&recv_buf[..n], tx_id);
            if !ips.is_empty() {
                bansos_log(
                    "info",
                    "DNS resolved via UDP fallback",
                    Some(&format!("host={host} server={server} count={}", ips.len())),
                );
                return ips
                    .into_iter()
                    .map(|ip| SocketAddr::new(IpAddr::V4(ip), port))
                    .collect();
            }
        }
    }
    Vec::new()
}

async fn resolve_via_doh(host: &str, port: u16) -> Vec<SocketAddr> {
    let Ok(client) = build_client(None, 4_000, true, None) else {
        return Vec::new();
    };
    // Literal IP endpoints require zero DNS lookup (TLS IP-SAN verified by webpki-roots).
    for doh_url in [
        "https://1.1.1.1/dns-query",
        "https://8.8.8.8/dns-query",
    ] {
        let req = client
            .get(doh_url)
            .query(&[("name", host), ("type", "A")])
            .header("Accept", "application/dns-json")
            .timeout(Duration::from_secs(4));
        let Ok(resp) = req.send().await else {
            continue;
        };
        if !resp.status().is_success() {
            continue;
        }
        let Ok(val) = resp.json::<Value>().await else {
            continue;
        };
        let mut addrs = Vec::new();
        if let Some(answers) = val.get("Answer").and_then(Value::as_array) {
            for ans in answers {
                if ans.get("type").and_then(Value::as_u64) == Some(1) {
                    if let Some(ip_str) = ans.get("data").and_then(Value::as_str) {
                        if let Ok(ip) = ip_str.parse::<Ipv4Addr>() {
                            let sa = SocketAddr::new(IpAddr::V4(ip), port);
                            if !addrs.contains(&sa) {
                                addrs.push(sa);
                            }
                        }
                    }
                }
            }
        }
        if !addrs.is_empty() {
            bansos_log(
                "info",
                "DNS resolved via DoH fallback",
                Some(&format!("host={host} doh={doh_url} count={}", addrs.len())),
            );
            return addrs;
        }
    }
    Vec::new()
}

/// Resolves IPv4 addresses for `url` using cache, system DNS (unless skipped),
/// pure-Rust DNS-over-UDP, and DNS-over-HTTPS fallbacks.
pub async fn resolve_ipv4_addrs(url: &Url, skip_system_dns: bool) -> Option<(String, Vec<SocketAddr>)> {
    let host = url.host_str()?;
    // Skip if already a literal IP address.
    if host.parse::<IpAddr>().is_ok() || host.starts_with('[') {
        return None;
    }
    let port = url.port_or_known_default()?;
    if let Some(cached) = get_cached_dns(host, port) {
        return Some((host.to_string(), cached));
    }
    if !skip_system_dns {
        if let Ok(iter) = tokio::net::lookup_host((host, port)).await {
            let addrs: Vec<SocketAddr> = iter.filter(|a| a.is_ipv4()).collect();
            if !addrs.is_empty() {
                put_cached_dns(host, port, &addrs);
                return Some((host.to_string(), addrs));
            }
        }
    }
    // Pure-Rust DNS-over-UDP (works even for static musl binaries on Termux/Android with no /etc/resolv.conf).
    let udp_addrs = resolve_via_dns_udp(host, port).await;
    if !udp_addrs.is_empty() {
        put_cached_dns(host, port, &udp_addrs);
        return Some((host.to_string(), udp_addrs));
    }
    // Final DNS fallback: DNS-over-HTTPS by literal IP (works even if UDP port 53 is blocked).
    let doh_addrs = resolve_via_doh(host, port).await;
    if !doh_addrs.is_empty() {
        put_cached_dns(host, port, &doh_addrs);
        return Some((host.to_string(), doh_addrs));
    }
    None
}

/// Sends an HTTP request with automatic Termux/musl DNS-over-UDP, DoH, IPv4,
/// and no-proxy fallback, returning the full error cause chain on failure.
pub async fn send_request_with_fallback(
    url: &str,
    method: Method,
    headers: &HeaderMap,
    body: Option<&[u8]>,
    proxy_url: Option<&str>,
    connect_timeout_ms: Option<u64>,
) -> Result<Response, String> {
    let ct = connect_timeout_ms.unwrap_or(15_000);
    let has_explicit_proxy = proxy_url.is_some_and(|s| !s.trim().is_empty());

    // Fast path when a previous request already detected broken system/musl DNS (e.g., Termux).
    if !has_explicit_proxy && DNS_BYPASS_SYSTEM.load(Ordering::Relaxed) {
        if let Ok(parsed) = Url::parse(url) {
            if let Some((host, ipv4_addrs)) = resolve_ipv4_addrs(&parsed, true).await {
                if let Ok(v4_client) = build_client(None, ct, true, Some((&host, &ipv4_addrs))) {
                    let mut b = v4_client.request(method.clone(), url).headers(headers.clone());
                    if let Some(payload) = body {
                        b = b.body(payload.to_vec());
                    }
                    if let Ok(resp) = b.send().await {
                        return Ok(resp);
                    }
                }
            }
        }
    }

    let primary_client = direct_client(proxy_url, connect_timeout_ms)?;
    let mut builder = primary_client.request(method.clone(), url).headers(headers.clone());
    if let Some(b) = body {
        builder = builder.body(b.to_vec());
    }
    let first_err = match builder.send().await {
        Ok(resp) => return Ok(resp),
        Err(err) => err,
    };

    let should_retry_network = !has_explicit_proxy
        && (first_err.is_connect() || first_err.is_timeout());
    let first_detail = format_reqwest_error(&first_err);
    if !should_retry_network {
        return Err(first_detail);
    }

    let looks_like_dns = {
        let lower = first_detail.to_ascii_lowercase();
        lower.contains("dns error") || lower.contains("failed to lookup address")
    };

    bansos_log(
        "warn",
        "primary fetch failed, trying IPv4/DNS/no-proxy fallback",
        Some(&format!("url={url} err={first_detail}")),
    );

    // Retry 1: resolve via system IPv4, pure-Rust DNS-over-UDP (Termux resolv.conf + 1.1.1.1/8.8.8.8),
    // or DNS-over-HTTPS (bypasses both broken IPv6 and missing /etc/resolv.conf in static musl binaries).
    let mut last_err = first_detail.clone();
    if let Ok(parsed) = Url::parse(url) {
        if let Some((host, ipv4_addrs)) = resolve_ipv4_addrs(&parsed, looks_like_dns).await {
            if let Ok(v4_client) = build_client(None, ct, true, Some((&host, &ipv4_addrs))) {
                let mut b = v4_client.request(method.clone(), url).headers(headers.clone());
                if let Some(payload) = body {
                    b = b.body(payload.to_vec());
                }
                match b.send().await {
                    Ok(resp) => {
                        if looks_like_dns {
                            DNS_BYPASS_SYSTEM.store(true, Ordering::Relaxed);
                        }
                        bansos_log("info", "upstream recovered via IPv4/DNS fallback", Some(url));
                        return Ok(resp);
                    }
                    Err(e) => {
                        last_err = format_reqwest_error(&e);
                    }
                }
            }
        }
    }

    // Retry 2: if env HTTP_PROXY/HTTPS_PROXY was stale/unreachable.
    if !looks_like_dns {
        if let Ok(np_client) = no_proxy_client() {
            let mut b = np_client.request(method, url).headers(headers.clone());
            if let Some(payload) = body {
                b = b.body(payload.to_vec());
            }
            match b.send().await {
                Ok(resp) => {
                    bansos_log("info", "upstream recovered via no-proxy fallback", Some(url));
                    return Ok(resp);
                }
                Err(e) => {
                    last_err = format_reqwest_error(&e);
                }
            }
        }
    }

    Err(last_err)
}

/// Sends an upstream HTTP request directly or via healthy relays with automatic rolling failover.
/// Returns `(reqwest::Response, via_label)`.
pub async fn relay_fetch(
    target_url: &str,
    method: Method,
    headers: &HeaderMap,
    body: Option<Vec<u8>>,
    proxy_url: Option<&str>,
) -> Result<(Response, String), String> {
    let state = get_relay_state();
    let parsed_url = Url::parse(target_url).map_err(|e| format!("invalid target URL: {e}"))?;
    let host_port = match parsed_url.port() {
        Some(p) => format!("{}:{}", parsed_url.host_str().unwrap_or(""), p),
        None => parsed_url.host_str().unwrap_or("").to_string(),
    };
    let target_origin = format!("{}://{host_port}", parsed_url.scheme());
    let target_path = match parsed_url.query() {
        Some(q) => format!("{}?{q}", parsed_url.path()),
        None => parsed_url.path().to_string(),
    };

    let is_loopback = parsed_url
        .host_str()
        .is_some_and(|h| h.eq_ignore_ascii_case("localhost") || h == "127.0.0.1" || h == "::1" || h == "[::1]");
    let candidates = if state.enabled && !is_loopback {
        relay_health()
            .lock()
            .map(|h| h.ordered_candidates(&state, now_ms()))
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    let replay_safe = method != Method::POST;
    let connect_timeout = if replay_safe {
        Some(RELAY_CONNECT_TIMEOUT_MS)
    } else {
        None
    };

    let mut relay_errors: Vec<String> = Vec::new();
    for relay in candidates {
        note_relay_hit();
        let mut req_headers = HeaderMap::new();
        for (k, v) in headers {
            if k.as_str().eq_ignore_ascii_case("host") {
                continue;
            }
            req_headers.insert(k.clone(), v.clone());
        }
        if let Ok(v) = HeaderValue::from_str(&target_origin) {
            req_headers.insert(HeaderName::from_static("x-relay-target"), v);
        }
        if let Ok(v) = HeaderValue::from_str(&target_path) {
            req_headers.insert(HeaderName::from_static("x-relay-path"), v);
        }
        if let Some(ref auth) = relay.auth {
            if !auth.is_empty() {
                if let Ok(v) = HeaderValue::from_str(auth) {
                    req_headers.insert(HeaderName::from_static("x-relay-auth"), v);
                }
            }
        }

        match send_request_with_fallback(
            &relay.url,
            method.clone(),
            &req_headers,
            body.as_deref(),
            None,
            connect_timeout,
        )
        .await
        {
            Ok(resp) => {
                let status = resp.status().as_u16();
                if (status == 401 && relay.auth.is_some())
                    || status == 429
                    || status == 403
                    || status == 404
                    || status == 405
                    || status == 408
                    || status >= 500
                {
                    relay_errors.push(format!("{} -> HTTP {status}", relay.url));
                    if let Ok(mut h) = relay_health().lock() {
                        h.mark_failure_at(&relay.url, Some(status), now_ms());
                    }
                    continue;
                }
                if let Ok(mut h) = relay_health().lock() {
                    h.mark_success(&relay.url);
                }
                return Ok((resp, relay.url));
            }
            Err(err_detail) => {
                bansos_log(
                    "warn",
                    "relay fetch failed",
                    Some(&format!("relay={} err={err_detail}", relay.url)),
                );
                relay_errors.push(format!("{} -> {err_detail}", relay.url));
                if let Ok(mut h) = relay_health().lock() {
                    h.mark_failure_at(&relay.url, None, now_ms());
                }
            }
        }
    }

    // Direct or explicit proxy (WARP / custom proxy) fallback.
    // Strip any relay-specific Host header so reqwest computes Host from target_url.
    let mut direct_headers = HeaderMap::new();
    for (k, v) in headers {
        if k.as_str().eq_ignore_ascii_case("host") {
            continue;
        }
        direct_headers.insert(k.clone(), v.clone());
    }
    let resp = send_request_with_fallback(
        target_url,
        method,
        &direct_headers,
        body.as_deref(),
        proxy_url,
        Some(15_000),
    )
    .await
    .map_err(|err_detail| {
        if let Some(p) = proxy_url.filter(|s| !s.trim().is_empty()) {
            bansos_log(
                "warn",
                "proxied upstream fetch failed",
                Some(&format!("proxy={p} target={target_url} err={err_detail}")),
            );
        }
        if relay_errors.is_empty() {
            err_detail
        } else {
            format!("{err_detail} (relays failed: {})", relay_errors.join("; "))
        }
    })?;
    let via = proxy_url
        .filter(|p| !p.trim().is_empty())
        .map(|_| "warp".to_string())
        .unwrap_or_else(|| "direct".to_string());
    Ok((resp, via))
}

/// Hardened Vercel Edge pass-through relay script (`api/relay.js`).
pub const VERCEL_RELAY_WORKER: &str = r#"// Only the 2 upstreams jin-bansos talks to. Anything else = open proxy abuse.
const ALLOWED_TARGETS = ["https://opencode.ai", "https://api.kilo.ai"];
export const config = { runtime: "edge" };
export default async function handler(req) {
  const target = req.headers.get("x-relay-target");
  const relayPath = req.headers.get("x-relay-path") || "/";
  if (!target) return new Response(JSON.stringify({ error: "Missing x-relay-target header" }), { status: 400, headers: { "content-type": "application/json" } });
  const cleanTarget = target.replace(/\/$/, "");
  if (!ALLOWED_TARGETS.includes(cleanTarget)) return new Response(JSON.stringify({ error: "Forbidden target" }), { status: 403, headers: { "content-type": "application/json" } });
  if (!relayPath.startsWith("/")) return new Response(JSON.stringify({ error: "Bad path" }), { status: 400, headers: { "content-type": "application/json" } });
  const targetUrl = cleanTarget + relayPath;
  const headers = new Headers(req.headers);
  headers.delete("x-relay-target"); headers.delete("x-relay-path"); headers.delete("host");
  const response = await fetch(targetUrl, { method: req.method, headers, body: req.method !== "GET" && req.method !== "HEAD" ? req.body : undefined, duplex: "half" });
  return new Response(response.body, { status: response.status, headers: response.headers });
}"#;

/// Generates a hardened Cloudflare Workers relay script with an embedded 32-byte `x-relay-auth` secret.
pub fn build_cloudflare_relay_worker(relay_auth: &str) -> String {
    let quoted_auth = serde_json::to_string(relay_auth).unwrap_or_else(|_| "\"\"".to_string());
    format!(
        r#"// jin-bansos relay (cloudflare). Allowlist only — anything else is abuse.
const ALLOWED_TARGETS = ["https://opencode.ai", "https://api.kilo.ai"];
const RELAY_AUTH = {quoted_auth};
const DENY_HEADERS = ["host", "connection", "content-length", "keep-alive", "proxy-connection", "proxy-authenticate", "proxy-authorization", "transfer-encoding", "te", "trailer", "upgrade", "x-relay-target", "x-relay-path", "x-relay-auth"];
function timingSafeEqualStr(a, b) {{
  let diff = a.length ^ b.length;
  const len = Math.max(a.length, b.length);
  for (let i = 0; i < len; i++) diff |= (a.charCodeAt(i) || 0) ^ (b.charCodeAt(i) || 0);
  return diff === 0;
}}
const json = (error, status) => new Response(JSON.stringify({{ error }}), {{ status, headers: {{ "content-type": "application/json" }} }});
export default {{
  async fetch(request) {{
    if (!["GET", "POST", "HEAD", "OPTIONS"].includes(request.method)) return json("Method Not Allowed", 405);
    if (Number(request.headers.get("content-length") || 0) > 32 * 1024 * 1024) return json("Payload Too Large", 413);
    if (!RELAY_AUTH || !timingSafeEqualStr(request.headers.get("x-relay-auth") || "", RELAY_AUTH)) return json("unauthorized", 401);
    const target = request.headers.get("x-relay-target");
    if (!target) return json("Missing x-relay-target header", 400);
    let targetUrl;
    try {{ targetUrl = new URL(target); }} catch {{ return json("invalid x-relay-target", 400); }}
    if (targetUrl.protocol !== "https:") return json("forbidden x-relay-target protocol", 403);
    if (targetUrl.username || targetUrl.password) return json("forbidden x-relay-target (embedded credentials)", 403);
    const host = targetUrl.hostname.toLowerCase();
    if (host === "localhost" || host.endsWith(".localhost") || host.endsWith(".local") || host.endsWith(".internal") || host.endsWith(".internal."))
      return json("forbidden x-relay-target (private/loopback host)", 403);
    if (host.includes(":") && (host.startsWith("fc") || host.startsWith("fd") || host.startsWith("fe8") || host.startsWith("fe9") || host.startsWith("fea") || host.startsWith("feb")))
      return json("forbidden x-relay-target (private/loopback host)", 403);
    const v4 = host.match(/^(\d{{1,3}})\.(\d{{1,3}})\.(\d{{1,3}})\.(\d{{1,3}})$/);
    if (v4) {{
      const [a, b] = [Number(v4[1]), Number(v4[2])];
      if (a === 0 || a === 10 || a === 127) return json("forbidden x-relay-target (private/loopback host)", 403);
      if (a === 169 && b === 254) return json("forbidden x-relay-target (private/loopback host)", 403);
      if (a === 192 && b === 168) return json("forbidden x-relay-target (private/loopback host)", 403);
      if (a === 172 && b >= 16 && b <= 31) return json("forbidden x-relay-target (private/loopback host)", 403);
      if (a === 100 && b >= 64 && b <= 127) return json("forbidden x-relay-target (private/loopback host)", 403);
    }}
    const cleanTarget = target.replace(/\/$/, "");
    if (!ALLOWED_TARGETS.includes(cleanTarget)) return json("Forbidden target", 403);
    const relayPath = request.headers.get("x-relay-path") || "/";
    if (!relayPath.startsWith("/")) return json("Bad path", 400);
    const headers = new Headers(request.headers);
    for (const h of DENY_HEADERS) headers.delete(h);
    const upstream = await fetch(cleanTarget + relayPath, {{
      method: request.method,
      headers,
      body: request.method !== "GET" && request.method !== "HEAD" ? request.body : undefined,
    }});
    return new Response(upstream.body, {{ status: upstream.status, headers: upstream.headers }});
  }}
}};"#
    )
}

/// Sanitizes a Cloudflare Worker script name (`[a-z0-9-]`, max 58 chars).
pub fn cloudflare_script_name(name: &str) -> String {
    let mut slug: String = name
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' })
        .collect();
    while slug.contains("--") {
        slug = slug.replace("--", "-");
    }
    let trimmed = slug.trim_matches('-');
    let capped: String = trimmed.chars().take(58).collect();
    if capped.is_empty() {
        format!("bansos-relay-{}", Utc::now().timestamp())
    } else {
        capped
    }
}

/// Deploys a public Vercel Edge relay using a user-supplied Vercel API token (not persisted).
pub async fn deploy_vercel_relay<F: FnMut(&str)>(
    token: &str,
    name: &str,
    mut on_progress: F,
) -> Result<String, String> {
    let client = Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())?;
    on_progress("Uploading relay to Vercel…");
    let pkg_json = json!({ "name": name, "version": "1.0.0" }).to_string();
    let vercel_json =
        json!({ "rewrites": [{ "source": "/(.*)", "destination": "/api/relay" }] }).to_string();
    let dep_resp = client
        .post(format!("{VERCEL_API}/v13/deployments"))
        .bearer_auth(token)
        .json(&json!({
            "name": name,
            "files": [
                { "file": "api/relay.js", "data": VERCEL_RELAY_WORKER },
                { "file": "package.json", "data": pkg_json },
                { "file": "vercel.json", "data": vercel_json }
            ],
            "projectSettings": { "framework": Value::Null },
            "target": "production"
        }))
        .send()
        .await
        .map_err(|e| format!("Vercel deploy request failed: {e}"))?;

    if !dep_resp.status().is_success() {
        let status = dep_resp.status().as_u16();
        let err_json: Value = dep_resp.json().await.unwrap_or_default();
        let msg = err_json
            .pointer("/error/message")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| format!("Vercel deploy failed (HTTP {status})"));
        return Err(msg);
    }

    let dep_json: Value = dep_resp.json().await.map_err(|e| e.to_string())?;
    let dep_id = dep_json
        .get("id")
        .or_else(|| dep_json.get("uid"))
        .and_then(Value::as_str)
        .ok_or_else(|| "Vercel response missing deployment id".to_string())?;
    let project_id = dep_json
        .get("projectId")
        .and_then(Value::as_str)
        .unwrap_or(name);

    let _ = client
        .patch(format!("{VERCEL_API}/v9/projects/{project_id}"))
        .bearer_auth(token)
        .json(&json!({ "ssoProtection": Value::Null }))
        .send()
        .await;

    on_progress("Waiting for deployment to go live…");
    let start = now_ms();
    while now_ms().saturating_sub(start) < 120_000 {
        let poll = client
            .get(format!("{VERCEL_API}/v13/deployments/{dep_id}"))
            .bearer_auth(token)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let j: Value = poll.json().await.map_err(|e| e.to_string())?;
        match j.get("readyState").and_then(Value::as_str) {
            Some("READY") => {
                let url = j
                    .get("url")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "deployment ready but URL missing".to_string())?;
                return Ok(format!("https://{url}"));
            }
            Some(st @ ("ERROR" | "CANCELED")) => {
                return Err(format!("Deployment failed: {st}"));
            }
            _ => {}
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    }
    Err("Deployment timed out (120s)".to_string())
}

fn build_cf_multipart(boundary: &str, script: &str, metadata_json: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(script.len() + metadata_json.len() + 512);
    let parts = [
        (
            "index.js",
            "index.js",
            "application/javascript+module",
            script.as_bytes(),
        ),
        (
            "metadata",
            "metadata.json",
            "application/json",
            metadata_json.as_bytes(),
        ),
    ];
    for (name, filename, ct, bytes) in parts {
        out.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        out.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{name}\"; filename=\"{filename}\"\r\n")
                .as_bytes(),
        );
        out.extend_from_slice(format!("Content-Type: {ct}\r\n\r\n").as_bytes());
        out.extend_from_slice(bytes);
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    out
}

/// Deploys a hardened Cloudflare Workers relay with a fresh 32-byte `x-relay-auth` secret.
/// Returns `(relay_url, auth_secret)`. Token is never persisted to disk.
pub async fn deploy_cloudflare_relay<F: FnMut(&str)>(
    token: &str,
    name: &str,
    mut on_progress: F,
) -> Result<(String, String), String> {
    let client = Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| e.to_string())?;

    on_progress("Inspecting Cloudflare accounts…");
    let acc_resp = client
        .get(format!("{CLOUDFLARE_API}/accounts?per_page=10"))
        .bearer_auth(token)
        .send()
        .await
        .map_err(|e| format!("Cloudflare accounts lookup failed: {e}"))?;
    if !acc_resp.status().is_success() {
        let status = acc_resp.status().as_u16();
        let err_txt = acc_resp.text().await.unwrap_or_default();
        return Err(format!("Cloudflare accounts failed (HTTP {status}): {err_txt}"));
    }
    let acc_json: Value = acc_resp.json().await.map_err(|e| e.to_string())?;
    let account_id = acc_json
        .get("result")
        .and_then(Value::as_array)
        .and_then(|arr| arr.first())
        .and_then(|a| a.get("id"))
        .and_then(Value::as_str)
        .ok_or_else(|| "No Cloudflare account found for API token".to_string())?
        .to_string();

    let script_name = cloudflare_script_name(name);
    let relay_auth = format!(
        "{}{}",
        Uuid::new_v4().as_simple(),
        Uuid::new_v4().as_simple()
    );
    let worker_src = build_cloudflare_relay_worker(&relay_auth);
    let metadata_json = json!({
        "main_module": "index.js",
        "compatibility_date": "2024-03-20",
        "observability": { "enabled": true }
    })
    .to_string();
    let boundary = format!("----jinBansos{}", Uuid::new_v4().as_simple());
    let multipart_body = build_cf_multipart(&boundary, &worker_src, &metadata_json);

    on_progress("Uploading hardened relay Worker to Cloudflare…");
    let upload_resp = client
        .put(format!(
            "{CLOUDFLARE_API}/accounts/{account_id}/workers/scripts/{script_name}"
        ))
        .bearer_auth(token)
        .header(
            "content-type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(multipart_body)
        .send()
        .await
        .map_err(|e| format!("Cloudflare Worker upload failed: {e}"))?;

    if !upload_resp.status().is_success() {
        let status = upload_resp.status().as_u16();
        let err_txt = upload_resp.text().await.unwrap_or_default();
        return Err(format!("Cloudflare Worker upload failed (HTTP {status}): {err_txt}"));
    }

    let _ = client
        .post(format!(
            "{CLOUDFLARE_API}/accounts/{account_id}/workers/scripts/{script_name}/subdomain"
        ))
        .bearer_auth(token)
        .json(&json!({ "enabled": true }))
        .send()
        .await;

    on_progress("Reading workers.dev routing…");
    let sub_resp = client
        .get(format!(
            "{CLOUDFLARE_API}/accounts/{account_id}/workers/subdomain"
        ))
        .bearer_auth(token)
        .send()
        .await;

    let sub_resp = match sub_resp {
        Ok(r) => r,
        Err(e) => {
            delete_cf_script(&client, &account_id, &script_name, token).await;
            return Err(format!("Failed to read workers.dev subdomain: {e}"));
        }
    };
    if !sub_resp.status().is_success() {
        let status = sub_resp.status().as_u16();
        delete_cf_script(&client, &account_id, &script_name, token).await;
        return Err(format!("Failed to read workers.dev subdomain (HTTP {status})"));
    }
    let sub_json: Value = match sub_resp.json().await {
        Ok(j) => j,
        Err(e) => {
            delete_cf_script(&client, &account_id, &script_name, token).await;
            return Err(e.to_string());
        }
    };
    let Some(subdomain) = sub_json
        .pointer("/result/subdomain")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    else {
        delete_cf_script(&client, &account_id, &script_name, token).await;
        return Err("Worker deployed but workers.dev subdomain is unavailable".to_string());
    };

    on_progress("Relay live — you're behind Cloudflare's egress now");
    Ok((
        format!("https://{script_name}.{subdomain}.workers.dev"),
        relay_auth,
    ))
}

async fn delete_cf_script(client: &Client, account_id: &str, script_name: &str, token: &str) {
    let _ = client
        .delete(format!(
            "{CLOUDFLARE_API}/accounts/{account_id}/workers/scripts/{script_name}"
        ))
        .bearer_auth(token)
        .send()
        .await;
}

/// Automatically detects Cloudflare / Vercel credentials from the environment
/// and provisions a dedicated relay Worker if none has been deployed yet.
pub async fn auto_deploy_relay_if_env_available() {
    let s = resolve_relay_state();
    let has_deployed = s.relays.iter().any(|r| {
        r.label.as_deref().unwrap_or("").contains("cloudflare")
            || r.label.as_deref().unwrap_or("").contains("vercel")
            || r.auth.is_some()
    });
    if has_deployed {
        return;
    }

    if let Ok(token) = std::env::var("CLOUDFLARE_API_TOKEN").or_else(|_| std::env::var("CF_TOKEN")) {
        let token = token.trim();
        if !token.is_empty() {
            bansos_log("info", "auto-deploying Cloudflare Workers relay from environment token", None);
            let name = format!("jin-relay-{}", &Uuid::new_v4().to_string()[..8]);
            match deploy_cloudflare_relay(token, &name, |msg| bansos_log("info", msg, None)).await {
                Ok((url, auth)) => {
                    bansos_log("info", &format!("auto-deployed Cloudflare relay: {url}"), None);
                    let _ = commit_relay_state(|st| {
                        set_relay(st, true, &url, Some("cloudflare auto-deployed"), Some(&auth));
                    });
                    return;
                }
                Err(err) => {
                    bansos_log("warn", "auto-deploy of Cloudflare relay failed", Some(&err));
                }
            }
        }
    }

    if let Ok(token) = std::env::var("VERCEL_TOKEN") {
        let token = token.trim();
        if !token.is_empty() {
            bansos_log("info", "auto-deploying Vercel Edge relay from environment token", None);
            let name = format!("jin-relay-{}", &Uuid::new_v4().to_string()[..8]);
            match deploy_vercel_relay(token, &name, |msg| bansos_log("info", msg, None)).await {
                Ok(url) => {
                    bansos_log("info", &format!("auto-deployed Vercel relay: {url}"), None);
                    let _ = commit_relay_state(|st| {
                        set_relay(st, true, &url, Some("vercel auto-deployed"), None);
                    });
                }
                Err(err) => {
                    bansos_log("warn", "auto-deploy of Vercel relay failed", Some(&err));
                }
            }
        }
    }
}

#[cfg(test)]
mod dns_tests {
    use super::*;

    #[test]
    fn parse_nameservers_handles_comments_v4_v6_and_dedup() {
        let raw = "\
# Termux generated
nameserver 1.1.1.1 ; primary
nameserver 8.8.8.8
nameserver 1.1.1.1
nameserver 2606:4700:4700::1111
nameserver not-an-ip
search local
";
        let ns = parse_nameservers_from_resolv_conf(raw);
        assert_eq!(
            ns,
            vec![
                "1.1.1.1".parse::<IpAddr>().unwrap(),
                "8.8.8.8".parse::<IpAddr>().unwrap(),
                "2606:4700:4700::1111".parse::<IpAddr>().unwrap(),
            ]
        );
    }

    #[test]
    fn dns_a_query_and_response_parser_handle_cname_and_pointers() {
        let q = build_dns_a_query("opencode.ai", 0x1234).expect("valid query");
        assert_eq!(&q[0..2], &[0x12, 0x34]);
        assert_eq!(&q[4..6], &[0x00, 0x01]);
        assert!(build_dns_a_query("", 1).is_none());
        assert!(build_dns_a_query("a..b", 1).is_none());

        // Build synthetic DNS response echoing question, one CNAME, and two A records.
        let mut resp = Vec::new();
        resp.extend_from_slice(&0x1234u16.to_be_bytes()); // id
        resp.extend_from_slice(&0x8180u16.to_be_bytes()); // QR=1, RD=1, RA=1, NOERROR
        resp.extend_from_slice(&1u16.to_be_bytes()); // QDCOUNT=1
        resp.extend_from_slice(&3u16.to_be_bytes()); // ANCOUNT=3
        resp.extend_from_slice(&0u16.to_be_bytes()); // NSCOUNT=0
        resp.extend_from_slice(&0u16.to_be_bytes()); // ARCOUNT=0
        // Question: opencode.ai A IN
        resp.extend_from_slice(&q[12..]);
        // Answer 1: CNAME (type 5) with compression pointer to offset 12
        resp.extend_from_slice(&[0xC0, 0x0C]);
        resp.extend_from_slice(&5u16.to_be_bytes()); // CNAME
        resp.extend_from_slice(&1u16.to_be_bytes()); // IN
        resp.extend_from_slice(&60u32.to_be_bytes()); // TTL
        resp.extend_from_slice(&4u16.to_be_bytes()); // RDLENGTH
        resp.extend_from_slice(&[0x01, b'x', 0x00, 0x00]);
        // Answer 2: A record 104.18.1.2
        resp.extend_from_slice(&[0xC0, 0x0C]);
        resp.extend_from_slice(&1u16.to_be_bytes()); // A
        resp.extend_from_slice(&1u16.to_be_bytes()); // IN
        resp.extend_from_slice(&60u32.to_be_bytes());
        resp.extend_from_slice(&4u16.to_be_bytes());
        resp.extend_from_slice(&[104, 18, 1, 2]);
        // Answer 3: A record 104.18.1.3
        resp.extend_from_slice(&[0xC0, 0x0C]);
        resp.extend_from_slice(&1u16.to_be_bytes()); // A
        resp.extend_from_slice(&1u16.to_be_bytes()); // IN
        resp.extend_from_slice(&60u32.to_be_bytes());
        resp.extend_from_slice(&4u16.to_be_bytes());
        resp.extend_from_slice(&[104, 18, 1, 3]);

        assert_eq!(
            parse_dns_a_response(&resp, 0x1234),
            vec![Ipv4Addr::new(104, 18, 1, 2), Ipv4Addr::new(104, 18, 1, 3)]
        );
        assert!(parse_dns_a_response(&resp, 0x9999).is_empty());
        assert!(parse_dns_a_response(&resp[..10], 0x1234).is_empty());
    }
}
