//! Upstream health triage (`Overload`, `Quota`, `IpFlagged`, `ShapeGate`, `Other`),
//! `Retry-After` parsing & clamping, and per-(upstream, model) cooldowns.

use crate::bansos::core::{bansos_log, now_ms, Upstream};
use chrono::DateTime;
use std::collections::HashMap;

/// Maximum `Retry-After` hint (seconds) surfaced to downstream clients so retry loops
/// (e.g. `retry.maxDelayMs = 300s`) do not abort on 22-hour midnight countdowns.
pub const MAX_CLIENT_RETRY_AFTER_SEC: u64 = 240;

const DEFAULT_QUOTA_COOLDOWN_MS: u64 = 90_000;
const IP_FLAGGED_COOLDOWN_MS: u64 = 300_000;
const MAX_COOLDOWN_MS: u64 = 86_400_000;

/// Categorized upstream error response used for retry / hop / fail-fast decisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpstreamErrorKind {
    /// Transient capacity overload (429): safe to retry in place with backoff.
    Overload,
    /// Daily/hourly free quota exhausted (429 FreeUsageLimitError): rotate /64 or fallback.
    Quota,
    /// Egress IP flagged or banned by upstream (403): rotate WARP /64 or failover relay.
    IpFlagged,
    /// Request rejected by free-tier client shape gate (403 FreeTierError): refresh/burn session.
    ShapeGate,
    /// Other upstream failure.
    Other,
}

impl UpstreamErrorKind {
    /// Lowercase label matching `pi-bansos`.
    pub fn as_str(&self) -> &'static str {
        match self {
            UpstreamErrorKind::Overload => "overload",
            UpstreamErrorKind::Quota => "quota",
            UpstreamErrorKind::IpFlagged => "ip-flagged",
            UpstreamErrorKind::ShapeGate => "shape-gate",
            UpstreamErrorKind::Other => "other",
        }
    }
}

/// Distinguishes upstream error semantics from `(HTTP status, response body)`.
pub fn classify_upstream_error(status: u16, body: &str) -> UpstreamErrorKind {
    let lower = body.to_ascii_lowercase();
    if status == 429 {
        if lower.contains("overload")
            || lower.contains("server is busy")
            || lower.contains("too busy")
        {
            return UpstreamErrorKind::Overload;
        }
        return UpstreamErrorKind::Quota;
    }
    if status == 403 {
        if lower.contains("abusive traffic") || lower.contains("banned") {
            return UpstreamErrorKind::IpFlagged;
        }
        if lower.contains("free tier") || lower.contains("freetiererror") {
            return UpstreamErrorKind::ShapeGate;
        }
    }
    UpstreamErrorKind::Other
}

/// Parses an HTTP `Retry-After` header (integer seconds or RFC 2822 HTTP-date).
pub fn retry_after_seconds(header: Option<&str>, fallback_sec: u64, now_millis: u64) -> u64 {
    let Some(raw) = header.map(str::trim).filter(|s| !s.is_empty()) else {
        return fallback_sec;
    };
    if let Ok(secs) = raw.parse::<u64>() {
        return secs.max(1);
    }
    if let Ok(fsecs) = raw.parse::<f64>() {
        if fsecs.is_finite() && fsecs > 0.0 {
            return (fsecs.ceil() as u64).max(1);
        }
    }
    if let Ok(dt) = DateTime::parse_from_rfc2822(raw) {
        let target_ms = dt.timestamp_millis().max(0) as u64;
        if target_ms > now_millis {
            return (target_ms - now_millis).div_ceil(1000).max(1);
        }
        return 1;
    }
    fallback_sec
}

/// Clamps any client-facing retry delay to `1..=MAX_CLIENT_RETRY_AFTER_SEC`.
pub fn clamp_retry_after_seconds(sec: u64) -> u64 {
    sec.clamp(1, MAX_CLIENT_RETRY_AFTER_SEC)
}

/// Returns a client-safe `Retry-After` header string (`<= 240s`) when present.
pub fn client_retry_after_header(raw: Option<&str>, now_millis: u64) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parsed = retry_after_seconds(Some(trimmed), MAX_CLIENT_RETRY_AFTER_SEC, now_millis);
    Some(clamp_retry_after_seconds(parsed).to_string())
}

/// Active fail-fast cooldown entry for `(Upstream, model)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cooldown {
    /// Reason for cooldown (`Quota` or `IpFlagged`).
    pub kind: UpstreamErrorKind,
    /// UNIX epoch millis when the cooldown expires.
    pub until_ms: u64,
}

/// Tracks upstream per-model quota and per-upstream IP-flag cooldowns.
#[derive(Debug, Default)]
pub struct UpstreamHealth {
    entries: HashMap<String, Cooldown>,
}

impl UpstreamHealth {
    /// Creates an empty health tracker.
    pub fn new() -> Self {
        Self::default()
    }

    fn key(upstream: Upstream, model: &str, kind: UpstreamErrorKind) -> String {
        if kind == UpstreamErrorKind::IpFlagged {
            format!("{}:*", upstream.as_str())
        } else {
            format!("{}:{model}", upstream.as_str())
        }
    }

    /// Returns the active cooldown for `(upstream, model)` at `now_millis`, if any.
    pub fn cooldown_at(&mut self, upstream: Upstream, model: &str, now_millis: u64) -> Option<Cooldown> {
        let model_key = format!("{}:{model}", upstream.as_str());
        if let Some(c) = self.entries.get(&model_key).copied() {
            if c.until_ms > now_millis {
                return Some(c);
            }
            self.entries.remove(&model_key);
        }
        let wild_key = format!("{}:*", upstream.as_str());
        if let Some(c) = self.entries.get(&wild_key).copied() {
            if c.until_ms > now_millis {
                return Some(c);
            }
            self.entries.remove(&wild_key);
        }
        None
    }

    /// Records a `429`/`403` failure into the appropriate cooldown bucket.
    pub fn record_failure(
        &mut self,
        upstream: Upstream,
        model: &str,
        status: u16,
        body: &str,
        retry_after_header: Option<&str>,
        now_millis: u64,
    ) -> UpstreamErrorKind {
        let kind = classify_upstream_error(status, body);
        let ttl_ms = match kind {
            UpstreamErrorKind::Quota => {
                let fallback_sec = DEFAULT_QUOTA_COOLDOWN_MS / 1000;
                let secs = retry_after_seconds(retry_after_header, fallback_sec, now_millis);
                (secs.saturating_mul(1000)).min(MAX_COOLDOWN_MS)
            }
            UpstreamErrorKind::IpFlagged => IP_FLAGGED_COOLDOWN_MS,
            _ => return kind,
        };
        let key = Self::key(upstream, model, kind);
        self.entries.insert(
            key,
            Cooldown {
                kind,
                until_ms: now_millis.saturating_add(ttl_ms),
            },
        );
        bansos_log(
            "warn",
            &format!("upstream {} cooldown ({}): {}s", upstream, kind.as_str(), ttl_ms / 1000),
            Some(model),
        );
        kind
    }

    /// Clears cooldowns after a successful response on `(upstream, model)`.
    pub fn record_success(&mut self, upstream: Upstream, model: &str) {
        self.entries.remove(&format!("{}:{model}", upstream.as_str()));
        self.entries.remove(&format!("{}:*", upstream.as_str()));
    }

    /// Convenience wrapper using wall-clock [`now_ms`].
    pub fn cooldown(&mut self, upstream: Upstream, model: &str) -> Option<Cooldown> {
        self.cooldown_at(upstream, model, now_ms())
    }
}
