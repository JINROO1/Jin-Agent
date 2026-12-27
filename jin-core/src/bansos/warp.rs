//! WARP WireGuard IPv6 `/64` hop engine, SHA-256-verified `wgcf` + `wireproxy`
//! installer (with pure-Rust gzip/tar extraction), proactive `/64` rotation
//! policy, and UTC-day spent-block ledger (`burnt-blocks.json`).

use crate::bansos::core::{
    agent_state_dir, atomic_write_0600, bansos_log, is_termux_or_android, now_ms, DAY_MS,
};
use crate::bansos::relay::get_relay_state;
use crate::bansos::wire::burn_opencode_session;
use reqwest::{Client, Proxy};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use tokio::process::{Child, Command};

/// Default HTTP CONNECT proxy port exposed by `wireproxy`.
pub const DEFAULT_WARP_PROXY_PORT: u16 = 42901;
/// Cooldown between automatic or unforced WARP `/64` hops (45s).
pub const HOP_COOLDOWN_MS: u64 = 45_000;
/// Maximum wait for `wireproxy` to pass Cloudflare trace check (25s).
pub const READY_TIMEOUT_MS: u64 = 25_000;
/// Default maximum reactive hops per turn.
pub const DEFAULT_MAX_HOPS: usize = 2;
/// Maximum spent `/64` blocks retained in `burnt-blocks.json`.
pub const BURNT_BLOCKS_MAX: usize = 200;
/// Proactive rotation minimum interval (45s).
pub const MIN_PROACTIVE_HOP_INTERVAL_MS: u64 = 45_000;
/// Backoff after a failed proactive rotation (60s).
pub const PROACTIVE_HOP_BACKOFF_MS: u64 = 60_000;
/// Maximum time a turn waits for an in-flight WARP hop (20s).
pub const PROACTIVE_HOP_WAIT_MS: u64 = 20_000;

const TRACE_URL: &str = "https://www.cloudflare.com/cdn-cgi/trace";
const BURNT_BLOCKS_FILE: &str = "burnt-blocks.json";

/// Resolves the HTTP proxy port from `WARP_PROXY_PORT` or [`DEFAULT_WARP_PROXY_PORT`].
pub fn configured_warp_port() -> u16 {
    std::env::var("WARP_PROXY_PORT")
        .ok()
        .and_then(|v| v.trim().parse::<u16>().ok())
        .filter(|&p| p > 0)
        .unwrap_or(DEFAULT_WARP_PROXY_PORT)
}

/// Configuration for proactive WARP `/64` rotation ahead of OpenCode's daily quota wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProactiveHopSettings {
    /// Master switch (`BANSOS_WARP_PROACTIVE=0` / `/bansos warp proactive off`).
    pub enabled: bool,
    /// Rotate after this many turns on one `/64`.
    pub rotate_after_requests: usize,
    /// Rotate after this duration on one `/64`.
    pub rotate_after_ms: u64,
    /// Minimum cooldown between rotations.
    pub min_hop_interval_ms: u64,
}

impl Default for ProactiveHopSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            rotate_after_requests: 20,
            rotate_after_ms: 20 * 60_000,
            min_hop_interval_ms: MIN_PROACTIVE_HOP_INTERVAL_MS,
        }
    }
}

/// Builds proactive settings from environment (`BANSOS_WARP_PROACTIVE`,
/// `BANSOS_WARP_ROTATE_EVERY`, `BANSOS_WARP_ROTATE_MINUTES`).
pub fn proactive_hop_settings_from_env() -> ProactiveHopSettings {
    let mut settings = ProactiveHopSettings::default();
    if std::env::var("BANSOS_WARP_PROACTIVE").ok().as_deref() == Some("0") {
        settings.enabled = false;
    }
    if let Ok(v) = std::env::var("BANSOS_WARP_ROTATE_EVERY") {
        if let Ok(n) = v.trim().parse::<usize>() {
            if n >= 1 {
                settings.rotate_after_requests = n;
            }
        }
    }
    if let Ok(v) = std::env::var("BANSOS_WARP_ROTATE_MINUTES") {
        if let Ok(m) = v.trim().parse::<u64>() {
            if m >= 1 {
                settings.rotate_after_ms = m.saturating_mul(60_000);
            }
        }
    }
    settings
}

/// Reason produced by [`ProactiveHopPolicy::decision`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProactiveHopReason {
    /// Turn budget reached.
    Budget,
    /// Elapsed wall-clock interval reached (or first hop of process).
    Interval,
    /// Proactive rotation disabled.
    Off,
    /// Minimum interval cooldown still active.
    Cooldown,
    /// Backing off after previous failed rotation.
    Backoff,
    /// Within budget and interval.
    Quiet,
}

/// Decision returned by [`ProactiveHopPolicy`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProactiveHopDecision {
    /// True if a rotation should happen now.
    pub hop: bool,
    /// Classification reason.
    pub reason: ProactiveHopReason,
    /// Human-readable status explanation.
    pub detail: String,
}

/// Pure deterministic state machine deciding when to rotate WARP `/64` proactively.
#[derive(Debug, Clone)]
pub struct ProactiveHopPolicy {
    settings: ProactiveHopSettings,
    requests: usize,
    last_hop_at: u64,
    backoff_until: u64,
    hops: usize,
}

impl ProactiveHopPolicy {
    /// Creates a policy with explicit settings.
    pub fn new(settings: ProactiveHopSettings) -> Self {
        Self {
            settings,
            requests: 0,
            last_hop_at: 0,
            backoff_until: 0,
            hops: 0,
        }
    }

    /// Current settings snapshot.
    pub fn settings(&self) -> ProactiveHopSettings {
        self.settings
    }

    /// Enables or disables proactive rotation live.
    pub fn set_enabled(&mut self, enabled: bool) {
        self.settings.enabled = enabled;
    }

    /// Total proactive rotations completed.
    pub fn hop_count(&self) -> usize {
        self.hops
    }

    /// Counts one OpenCode turn.
    pub fn note_request(&mut self) {
        self.requests = self.requests.saturating_add(1);
    }

    /// Resets per-block budget after a successful rotation at `at_ms`.
    pub fn note_hop(&mut self, at_ms: u64) {
        self.requests = 0;
        self.last_hop_at = at_ms;
        self.backoff_until = 0;
        self.hops = self.hops.saturating_add(1);
    }

    /// Records a rotation failure backoff at `at_ms`.
    pub fn note_hop_failure(&mut self, backoff_ms: u64, at_ms: u64) {
        self.backoff_until = at_ms.saturating_add(backoff_ms);
    }

    /// True if a failed rotation is still waiting out backoff at `at_ms`.
    pub fn is_backing_off(&self, at_ms: u64) -> bool {
        at_ms < self.backoff_until
    }

    /// Evaluates whether a proactive `/64` rotation should run at `at_ms`.
    pub fn decision(&self, at_ms: u64) -> ProactiveHopDecision {
        if !self.settings.enabled {
            return ProactiveHopDecision {
                hop: false,
                reason: ProactiveHopReason::Off,
                detail: "proactive rotation off".to_string(),
            };
        }
        if at_ms < self.backoff_until {
            let secs = (self.backoff_until - at_ms).div_ceil(1000);
            return ProactiveHopDecision {
                hop: false,
                reason: ProactiveHopReason::Backoff,
                detail: format!("last rotation failed, retry in {secs}s"),
            };
        }
        if self.last_hop_at > 0
            && at_ms.saturating_sub(self.last_hop_at) < self.settings.min_hop_interval_ms
        {
            let secs = (self.settings.min_hop_interval_ms - (at_ms - self.last_hop_at)).div_ceil(1000);
            return ProactiveHopDecision {
                hop: false,
                reason: ProactiveHopReason::Cooldown,
                detail: format!("rotation cooldown {secs}s"),
            };
        }
        if self.requests >= self.settings.rotate_after_requests {
            return ProactiveHopDecision {
                hop: true,
                reason: ProactiveHopReason::Budget,
                detail: format!("{} turns on this /64", self.requests),
            };
        }
        if self.last_hop_at == 0 {
            return ProactiveHopDecision {
                hop: true,
                reason: ProactiveHopReason::Interval,
                detail: "no fresh /64 yet this run".to_string(),
            };
        }
        if at_ms.saturating_sub(self.last_hop_at) >= self.settings.rotate_after_ms {
            let mins = (at_ms - self.last_hop_at + 30_000) / 60_000;
            return ProactiveHopDecision {
                hop: true,
                reason: ProactiveHopReason::Interval,
                detail: format!("{mins}m on this /64"),
            };
        }
        ProactiveHopDecision {
            hop: false,
            reason: ProactiveHopReason::Quiet,
            detail: format!("{}/{} turns on this /64", self.requests, self.settings.rotate_after_requests),
        }
    }

    /// One-line summary for `/bansos warp status`.
    pub fn summary(&self, at_ms: u64) -> String {
        if !self.settings.enabled {
            return "OFF (BANSOS_WARP_PROACTIVE=0 or /bansos warp proactive off)".to_string();
        }
        let d = self.decision(at_ms);
        let rotations = if self.hops > 0 {
            format!(", {} rotation(s)", self.hops)
        } else {
            String::new()
        };
        format!("ON — {}{rotations}", d.detail)
    }
}

/// Normalizes a `wgcf-profile.conf` for `wireproxy`: splits comma-separated
/// `Address`, `DNS`, and `AllowedIPs` onto individual lines and pins to IPv6 when present.
pub fn normalize_wireguard_profile(raw: &str) -> String {
    let has_v6_address = raw.lines().any(|line| {
        let trimmed = line.trim();
        !trimmed.starts_with('#')
            && trimmed
                .split_once('=')
                .is_some_and(|(k, v)| k.trim() == "Address" && v.contains(':'))
    });

    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed_start = line.trim_start();
        if !trimmed_start.starts_with('#') {
            if let Some((k, rest)) = line.split_once('=') {
                let key = k.trim();
                if matches!(key, "Address" | "DNS" | "AllowedIPs") {
                    let parts: Vec<&str> = rest
                        .split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .collect();
                    let filtered: Vec<&str> = if has_v6_address {
                        let v6: Vec<&str> = parts.iter().copied().filter(|p| p.contains(':')).collect();
                        if v6.is_empty() {
                            parts.clone()
                        } else {
                            v6
                        }
                    } else {
                        parts.clone()
                    };
                    for item in filtered {
                        out.push(format!("{key} = {item}"));
                    }
                    continue;
                }
            }
        }
        out.push(line.to_string());
    }
    let mut joined = out.join("\n");
    while joined.ends_with('\n') {
        joined.pop();
    }
    joined.push('\n');
    joined
}

/// Expands an IPv6 address literal into 8 normalized 4-hex-digit groups.
pub fn expand_ipv6(ip: &str) -> Option<[String; 8]> {
    let clean = ip
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split('%')
        .next()
        .unwrap_or("");
    if !clean.contains(':') {
        return None;
    }
    let mut halves = clean.split("::");
    let left_raw = halves.next()?;
    let right_raw = halves.next();
    if halves.next().is_some() {
        return None;
    }

    let parse_part = |part: &str| -> Option<Vec<String>> {
        if part.is_empty() {
            return Some(Vec::new());
        }
        let segs: Vec<&str> = part.split(':').collect();
        let mut out = Vec::with_capacity(segs.len());
        for (idx, s) in segs.iter().enumerate() {
            if idx + 1 == segs.len() && s.contains('.') {
                let octets: Vec<u16> = s
                    .split('.')
                    .map(|n| n.parse::<u16>().ok().filter(|&v| v <= 255))
                    .collect::<Option<Vec<_>>>()?;
                if octets.len() != 4 {
                    return None;
                }
                out.push(format!("{:04x}", (octets[0] << 8) | octets[1]));
                out.push(format!("{:04x}", (octets[2] << 8) | octets[3]));
                continue;
            }
            if s.is_empty() || s.len() > 4 || !s.chars().all(|c| c.is_ascii_hexdigit()) {
                return None;
            }
            let val = u16::from_str_radix(s, 16).ok()?;
            out.push(format!("{val:04x}"));
        }
        Some(out)
    };

    let left = parse_part(left_raw)?;
    let groups = if let Some(rr) = right_raw {
        let right = parse_part(rr)?;
        if left.len() + right.len() >= 8 {
            return None;
        }
        let missing = 8 - left.len() - right.len();
        let mut all = Vec::with_capacity(8);
        all.extend(left);
        all.resize(all.len() + missing, "0000".to_string());
        all.extend(right);
        all
    } else {
        if left.len() != 8 {
            return None;
        }
        left
    };

    groups.try_into().ok()
}

/// Returns the IPv6 `/64` prefix (first 4 hextets) of `addr`, or `None` if not IPv6.
pub fn prefix64(addr: &str) -> Option<String> {
    let groups = expand_ipv6(addr)?;
    Some(groups[..4].join(":"))
}

/// Compares whether two egress IPs share the same IPv6 `/64` prefix or IPv4 `/24` prefix.
pub fn same_block(a: Option<&str>, b: Option<&str>) -> bool {
    let (Some(a_raw), Some(b_raw)) = (a, b) else {
        return false;
    };
    let ta = a_raw.trim();
    let tb = b_raw.trim();
    if ta.is_empty() || tb.is_empty() {
        return false;
    }
    if ta == tb {
        return true;
    }
    if ta.contains(':') && tb.contains(':') {
        if let (Some(pa), Some(pb)) = (prefix64(ta), prefix64(tb)) {
            return pa == pb;
        }
        let sa: Vec<&str> = ta.split(':').take(4).collect();
        let sb: Vec<&str> = tb.split(':').take(4).collect();
        return sa == sb;
    }
    if !ta.contains(':') && !tb.contains(':') {
        let pa: Vec<&str> = ta.split('.').collect();
        let pb: Vec<&str> = tb.split('.').collect();
        if pa.len() == 4 && pb.len() == 4 {
            return pa[..3] == pb[..3];
        }
    }
    false
}

// ── Pure-Rust RFC 1952 GZIP + RFC 1951 DEFLATE + USTAR `.tar.gz` extractor ────

struct BitReader<'a> {
    data: &'a [u8],
    byte_pos: usize,
    bit_buf: u32,
    bit_count: u8,
}

impl<'a> BitReader<'a> {
    fn new(data: &'a [u8], offset: usize) -> Self {
        Self {
            data,
            byte_pos: offset,
            bit_buf: 0,
            bit_count: 0,
        }
    }

    fn ensure_bits(&mut self, n: u8) -> Result<(), String> {
        while self.bit_count < n {
            if self.byte_pos >= self.data.len() {
                return Err("unexpected end of deflate stream".to_string());
            }
            self.bit_buf |= (self.data[self.byte_pos] as u32) << self.bit_count;
            self.byte_pos += 1;
            self.bit_count += 8;
        }
        Ok(())
    }

    fn read_bits(&mut self, n: u8) -> Result<u32, String> {
        if n == 0 {
            return Ok(0);
        }
        self.ensure_bits(n)?;
        let val = self.bit_buf & ((1u32 << n) - 1);
        self.bit_buf >>= n;
        self.bit_count -= n;
        Ok(val)
    }

    fn align_byte(&mut self) {
        let drop = self.bit_count % 8;
        self.bit_buf >>= drop;
        self.bit_count -= drop;
    }

    fn read_aligned_u16_le(&mut self) -> Result<u16, String> {
        self.align_byte();
        let lo = self.read_bits(8)? as u16;
        let hi = self.read_bits(8)? as u16;
        Ok(lo | (hi << 8))
    }

    fn read_aligned_bytes(&mut self, len: usize, out: &mut Vec<u8>) -> Result<(), String> {
        self.align_byte();
        // Drain any whole bytes sitting in bit_buf first.
        let mut remaining = len;
        while remaining > 0 && self.bit_count >= 8 {
            out.push((self.bit_buf & 0xff) as u8);
            self.bit_buf >>= 8;
            self.bit_count -= 8;
            remaining -= 1;
        }
        if self.byte_pos + remaining > self.data.len() {
            return Err("unexpected EOF in stored deflate block".to_string());
        }
        out.extend_from_slice(&self.data[self.byte_pos..self.byte_pos + remaining]);
        self.byte_pos += remaining;
        Ok(())
    }
}

struct HuffTree {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl HuffTree {
    fn from_lengths(lengths: &[u8]) -> Result<Self, String> {
        let mut counts = [0u16; 16];
        for &l in lengths {
            if l as usize >= counts.len() {
                return Err("invalid huffman code length".to_string());
            }
            if l > 0 {
                counts[l as usize] += 1;
            }
        }
        let mut offsets = [0u16; 16];
        let mut total = 0u16;
        for bits in 1..=15 {
            offsets[bits] = total;
            total = total.saturating_add(counts[bits]);
        }
        let mut symbols = vec![0u16; total as usize];
        for (sym, &l) in lengths.iter().enumerate() {
            if l > 0 {
                let idx = offsets[l as usize] as usize;
                offsets[l as usize] += 1;
                if idx < symbols.len() {
                    symbols[idx] = sym as u16;
                }
            }
        }
        Ok(Self { counts, symbols })
    }

    fn decode(&self, reader: &mut BitReader<'_>) -> Result<u16, String> {
        let mut code = 0i32;
        let mut first = 0i32;
        let mut index = 0i32;
        for len in 1..=15 {
            code |= reader.read_bits(1)? as i32;
            let count = self.counts[len] as i32;
            if code - count < first {
                let idx = (index + (code - first)) as usize;
                return self
                    .symbols
                    .get(idx)
                    .copied()
                    .ok_or_else(|| "huffman symbol out of range".to_string());
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        Err("invalid huffman sequence".to_string())
    }
}

fn fixed_trees() -> Result<(HuffTree, HuffTree), String> {
    let mut lit = vec![0u8; 288];
    for item in &mut lit[0..=143] {
        *item = 8;
    }
    for item in &mut lit[144..=255] {
        *item = 9;
    }
    for item in &mut lit[256..=279] {
        *item = 7;
    }
    for item in &mut lit[280..=287] {
        *item = 8;
    }
    let dist = vec![5u8; 32];
    Ok((HuffTree::from_lengths(&lit)?, HuffTree::from_lengths(&dist)?))
}

fn dynamic_trees(reader: &mut BitReader<'_>) -> Result<(HuffTree, HuffTree), String> {
    const CL_ORDER: [usize; 19] = [
        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
    ];
    let hlit = reader.read_bits(5)? as usize + 257;
    let hdist = reader.read_bits(5)? as usize + 1;
    let hclen = reader.read_bits(4)? as usize + 4;
    if hlit > 286 || hdist > 30 {
        return Err("invalid dynamic huffman header counts".to_string());
    }
    let mut cl_lengths = [0u8; 19];
    for i in 0..hclen {
        cl_lengths[CL_ORDER[i]] = reader.read_bits(3)? as u8;
    }
    let cl_tree = HuffTree::from_lengths(&cl_lengths)?;
    let total = hlit + hdist;
    let mut lengths = Vec::with_capacity(total);
    while lengths.len() < total {
        let sym = cl_tree.decode(reader)?;
        match sym {
            0..=15 => lengths.push(sym as u8),
            16 => {
                let prev = *lengths
                    .last()
                    .ok_or_else(|| "invalid repeat code at start".to_string())?;
                let repeat = reader.read_bits(2)? as usize + 3;
                lengths.resize(lengths.len() + repeat, prev);
            }
            17 => {
                let repeat = reader.read_bits(3)? as usize + 3;
                lengths.resize(lengths.len() + repeat, 0);
            }
            18 => {
                let repeat = reader.read_bits(7)? as usize + 11;
                lengths.resize(lengths.len() + repeat, 0);
            }
            _ => return Err("invalid code-length symbol".to_string()),
        }
    }
    if lengths.len() != total {
        return Err("dynamic huffman table length mismatch".to_string());
    }
    Ok((
        HuffTree::from_lengths(&lengths[..hlit])?,
        HuffTree::from_lengths(&lengths[hlit..])?,
    ))
}

fn inflate_deflate(data: &[u8], offset: usize) -> Result<Vec<u8>, String> {
    const LEN_BASE: [u16; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99,
        115, 131, 163, 195, 227, 258,
    ];
    const LEN_EXTRA: [u8; 29] = [
        0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
    ];
    const DIST_BASE: [u16; 30] = [
        1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025,
        1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
    ];
    const DIST_EXTRA: [u8; 30] = [
        0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12,
        12, 13, 13,
    ];

    let mut reader = BitReader::new(data, offset);
    let mut out = Vec::new();
    loop {
        let bfinal = reader.read_bits(1)?;
        let btype = reader.read_bits(2)?;
        match btype {
            0 => {
                let len = reader.read_aligned_u16_le()?;
                let nlen = reader.read_aligned_u16_le()?;
                if len != !nlen {
                    return Err("stored block checksum mismatch".to_string());
                }
                reader.read_aligned_bytes(len as usize, &mut out)?;
            }
            1 | 2 => {
                let (lit_tree, dist_tree) = if btype == 1 {
                    fixed_trees()?
                } else {
                    dynamic_trees(&mut reader)?
                };
                loop {
                    let sym = lit_tree.decode(&mut reader)?;
                    if sym < 256 {
                        out.push(sym as u8);
                    } else if sym == 256 {
                        break;
                    } else {
                        let l_idx = (sym as usize).saturating_sub(257);
                        if l_idx >= LEN_BASE.len() {
                            return Err("invalid deflate length code".to_string());
                        }
                        let match_len = LEN_BASE[l_idx] as usize
                            + reader.read_bits(LEN_EXTRA[l_idx])? as usize;
                        let d_sym = dist_tree.decode(&mut reader)? as usize;
                        if d_sym >= DIST_BASE.len() {
                            return Err("invalid deflate distance code".to_string());
                        }
                        let distance = DIST_BASE[d_sym] as usize
                            + reader.read_bits(DIST_EXTRA[d_sym])? as usize;
                        if distance == 0 || distance > out.len() {
                            return Err("deflate back-reference out of range".to_string());
                        }
                        for _ in 0..match_len {
                            let b = out[out.len() - distance];
                            out.push(b);
                        }
                    }
                }
            }
            _ => return Err("unsupported deflate block type".to_string()),
        }
        if bfinal == 1 {
            break;
        }
    }
    Ok(out)
}

/// Decompresses a `.gz` byte slice (RFC 1952) and extracts `file_name` from the inner USTAR `.tar`.
pub fn extract_file_from_tar_gz(tar_gz: &[u8], file_name: &str) -> Result<Vec<u8>, String> {
    if tar_gz.len() < 10 || tar_gz[0] != 0x1f || tar_gz[1] != 0x8b || tar_gz[2] != 8 {
        return Err("invalid gzip header".to_string());
    }
    let flg = tar_gz[3];
    let mut pos = 10usize;
    if flg & 0x04 != 0 {
        if pos + 2 > tar_gz.len() {
            return Err("truncated gzip FEXTRA".to_string());
        }
        let xlen = u16::from_le_bytes([tar_gz[pos], tar_gz[pos + 1]]) as usize;
        pos = pos + 2 + xlen;
    }
    if flg & 0x08 != 0 {
        while pos < tar_gz.len() && tar_gz[pos] != 0 {
            pos += 1;
        }
        pos += 1;
    }
    if flg & 0x10 != 0 {
        while pos < tar_gz.len() && tar_gz[pos] != 0 {
            pos += 1;
        }
        pos += 1;
    }
    if flg & 0x02 != 0 {
        pos += 2;
    }
    if pos >= tar_gz.len() {
        return Err("truncated gzip stream".to_string());
    }
    let tar = inflate_deflate(tar_gz, pos)?;

    let mut offset = 0usize;
    while offset + 512 <= tar.len() {
        let header = &tar[offset..offset + 512];
        if header.iter().all(|&b| b == 0) {
            break;
        }
        let raw_name = std::str::from_utf8(&header[..100])
            .unwrap_or("")
            .trim_end_matches('\0');
        let prefix = std::str::from_utf8(&header[345..500])
            .unwrap_or("")
            .trim_end_matches('\0');
        let full_name = if prefix.is_empty() {
            raw_name.to_string()
        } else {
            format!("{prefix}/{raw_name}")
        };
        let size_octal = std::str::from_utf8(&header[124..136])
            .unwrap_or("")
            .trim_end_matches('\0')
            .trim();
        let size = if size_octal.is_empty() {
            0usize
        } else {
            usize::from_str_radix(size_octal, 8).unwrap_or(0)
        };
        let type_flag = header[156];
        let data_start = offset + 512;
        let data_end = data_start + size;
        let base_name = full_name.rsplit('/').next().unwrap_or(&full_name);
        if (type_flag == b'0' || type_flag == 0) && base_name == file_name && data_end <= tar.len()
        {
            return Ok(tar[data_start..data_end].to_vec());
        }
        let padded = size.div_ceil(512) * 512;
        offset = data_start + padded;
    }
    Err(format!("Archive did not contain {file_name}"))
}

fn resolve_target_platform() -> Result<(&'static str, &'static str, &'static str), String> {
    let os = match std::env::consts::OS {
        "linux" | "android" => "linux",
        "macos" => "darwin",
        "windows" => "windows",
        other => return Err(format!("Unsupported OS for WARP binaries: {other}")),
    };
    let arch = match std::env::consts::ARCH {
        "x86_64" => "amd64",
        "aarch64" => "arm64",
        other => return Err(format!("Unsupported arch for WARP binaries: {other}")),
    };
    let ext = if os == "windows" { ".exe" } else { "" };
    Ok((os, arch, ext))
}

fn parse_checksums(text: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let Some(hash) = parts.next() else { continue };
        let Some(file) = parts.next() else { continue };
        if hash.len() == 64 && hash.chars().all(|c| c.is_ascii_hexdigit()) {
            let clean = file.trim_start_matches('*');
            let base = clean.rsplit('/').next().unwrap_or(clean);
            map.insert(base.to_string(), hash.to_ascii_lowercase());
        }
    }
    map
}

fn verify_sha256(bytes: &[u8], expected_hex: Option<&str>, label: &str) -> Result<(), String> {
    let Some(expected) = expected_hex else {
        return Err(format!("missing SHA-256 checksum for {label} (refusing unverified binary)"));
    };
    let digest = Sha256::digest(bytes);
    let actual: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    if actual != expected.to_ascii_lowercase() {
        return Err(format!(
            "SHA-256 mismatch for {label}: expected {expected}, got {actual}"
        ));
    }
    Ok(())
}

/// Downloads and SHA-256-verifies `wgcf` + `wireproxy` into `bin_dir`.
pub async fn install_warp_binaries<F: FnMut(&str)>(
    bin_dir: &Path,
    mut on_progress: F,
) -> Result<(PathBuf, PathBuf), String> {
    let (os, arch, ext) = resolve_target_platform()?;
    std::fs::create_dir_all(bin_dir).map_err(|e| e.to_string())?;
    let client = Client::builder()
        .timeout(Duration::from_secs(120))
        .user_agent("jin-bansos-warp-setup")
        .build()
        .map_err(|e| e.to_string())?;

    on_progress("Downloading wgcf release metadata…");
    let wgcf_rel: Value = client
        .get("https://api.github.com/repos/ViRb3/wgcf/releases/latest")
        .header("accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("wgcf release lookup failed: {e}"))?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let assets = wgcf_rel
        .get("assets")
        .and_then(Value::as_array)
        .ok_or_else(|| "wgcf release has no assets".to_string())?;
    let suffix = format!("_{os}_{arch}{ext}");
    let wgcf_asset = assets
        .iter()
        .find(|a| {
            a.get("name")
                .and_then(Value::as_str)
                .is_some_and(|n| n.starts_with("wgcf_") && n.ends_with(&suffix))
        })
        .ok_or_else(|| format!("No wgcf binary found for {os}/{arch}"))?;
    let wgcf_name = wgcf_asset["name"].as_str().unwrap_or("wgcf").to_string();
    let wgcf_url = wgcf_asset["browser_download_url"]
        .as_str()
        .ok_or_else(|| "wgcf download URL missing".to_string())?;

    let mut wgcf_sums = HashMap::new();
    if let Some(sums_url) = assets
        .iter()
        .find(|a| a.get("name").and_then(Value::as_str) == Some("checksums.txt"))
        .and_then(|a| a.get("browser_download_url"))
        .and_then(Value::as_str)
    {
        if let Ok(resp) = client.get(sums_url).send().await {
            if let Ok(txt) = resp.text().await {
                wgcf_sums = parse_checksums(&txt);
            }
        }
    }

    on_progress(&format!("Downloading {wgcf_name}…"));
    let wgcf_bytes = client
        .get(wgcf_url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .bytes()
        .await
        .map_err(|e| e.to_string())?;
    verify_sha256(&wgcf_bytes, wgcf_sums.get(&wgcf_name).map(String::as_str), &wgcf_name)?;
    let wgcf_path = bin_dir.join(format!("wgcf{ext}"));
    atomic_write_0600(&wgcf_path, &wgcf_bytes).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&wgcf_path, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
    }

    on_progress("Downloading wireproxy release metadata…");
    let wp_rel: Value = client
        .get("https://api.github.com/repos/windtf/wireproxy/releases/latest")
        .header("accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("wireproxy release lookup failed: {e}"))?
        .json()
        .await
        .map_err(|e| e.to_string())?;
    let wp_assets = wp_rel
        .get("assets")
        .and_then(Value::as_array)
        .ok_or_else(|| "wireproxy release has no assets".to_string())?;
    let wp_archive = format!("wireproxy_{os}_{arch}.tar.gz");
    let wp_asset = wp_assets
        .iter()
        .find(|a| a.get("name").and_then(Value::as_str) == Some(wp_archive.as_str()))
        .ok_or_else(|| format!("No wireproxy archive ({wp_archive}) found"))?;
    let wp_url = wp_asset["browser_download_url"]
        .as_str()
        .ok_or_else(|| "wireproxy download URL missing".to_string())?;

    let mut wp_sums = HashMap::new();
    if let Some(sums_url) = wp_assets
        .iter()
        .find(|a| a.get("name").and_then(Value::as_str) == Some("checksums.txt"))
        .and_then(|a| a.get("browser_download_url"))
        .and_then(Value::as_str)
    {
        if let Ok(resp) = client.get(sums_url).send().await {
            if let Ok(txt) = resp.text().await {
                wp_sums = parse_checksums(&txt);
            }
        }
    }

    on_progress(&format!("Downloading {wp_archive}…"));
    let wp_targz = client
        .get(wp_url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .bytes()
        .await
        .map_err(|e| e.to_string())?;
    verify_sha256(&wp_targz, wp_sums.get(&wp_archive).map(String::as_str), &wp_archive)?;
    let wp_bin_name = format!("wireproxy{ext}");
    let wp_bin = extract_file_from_tar_gz(&wp_targz, &wp_bin_name)?;
    let wireproxy_path = bin_dir.join(&wp_bin_name);
    atomic_write_0600(&wireproxy_path, &wp_bin).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&wireproxy_path, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
    }

    Ok((wgcf_path, wireproxy_path))
}

/// Runtime status snapshot of the managed WARP `/64` tunnel.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WarpStatus {
    /// True if both `wgcf` and `wireproxy` binaries exist.
    pub installed: bool,
    /// True if `wireproxy` tunnel is running or adopted cleanly.
    pub running: bool,
    /// Child process ID when owned by this process.
    pub pid: Option<u32>,
    /// Start timestamp (RFC3339).
    pub started_at: Option<String>,
    /// Local HTTP CONNECT proxy URL (`http://127.0.0.1:<port>`).
    pub proxy_url: String,
    /// Total `/64` hops performed in this process.
    pub hops: usize,
    /// Last hop timestamp (RFC3339).
    pub last_hop_at: Option<String>,
    /// Most recently observed Cloudflare egress IP.
    pub last_ip: Option<String>,
    /// Most recent error, if any.
    pub last_error: Option<String>,
    /// Number of IPv6 `/64` blocks marked exhausted for the current UTC day.
    pub burnt_blocks_today: usize,
    /// Data directory (`~/.jin/agent/bansos-warp`).
    pub data_dir: PathBuf,
}

/// Result of a WARP `/64` rotation attempt.
#[derive(Debug, Clone)]
pub struct HopResult {
    /// True when the tunnel came back ready.
    pub ok: bool,
    /// New egress IP reported by Cloudflare trace.
    pub ip: Option<String>,
    /// True when Cloudflare returned the same `/64` prefix or an already-burnt block.
    pub same_prefix: Option<bool>,
    /// True when the landed block is already burnt today.
    pub burnt: Option<bool>,
    /// Error explanation when `ok == false`.
    pub error: Option<String>,
}

fn find_bin_in_path(bin_base: &str) -> Option<PathBuf> {
    let ext = if cfg!(windows) { ".exe" } else { "" };
    let target = format!("{bin_base}{ext}");
    let path_env = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_env) {
        let candidate = dir.join(&target);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

async fn trace_warp_egress(proxy_url: &str) -> Option<String> {
    let proxy = Proxy::all(proxy_url).ok()?;
    let client = Client::builder()
        .proxy(proxy)
        .timeout(Duration::from_millis(3_500))
        .connect_timeout(Duration::from_millis(3_500))
        .build()
        .ok()?;
    let resp = client.get(TRACE_URL).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let txt = resp.text().await.ok()?;
    let mut warp_on = false;
    let mut ip = None;
    for line in txt.lines() {
        if let Some((k, v)) = line.split_once('=') {
            if k == "warp" && (v == "on" || v == "plus") {
                warp_on = true;
            } else if k == "ip" && !v.trim().is_empty() {
                ip = Some(v.trim().to_string());
            }
        }
    }
    if warp_on {
        Some(ip.unwrap_or_default())
    } else {
        None
    }
}

/// Manages `wgcf` account registration, `wireproxy` lifecycle, and `/64` block rotation.
pub struct WarpHopEngine {
    /// Directory containing WARP state, profiles, and `bin/`.
    pub data_dir: PathBuf,
    /// Directory containing `wgcf` and `wireproxy`.
    pub bin_dir: PathBuf,
    /// Port bound by `wireproxy`'s `[http]` listener.
    pub proxy_port: u16,
    /// Proxy URL (`http://127.0.0.1:<port>`).
    pub proxy_url: String,
    account_toml: PathBuf,
    profile_conf: PathBuf,
    wireproxy_conf: PathBuf,
    burnt_file: PathBuf,
    child: Option<Child>,
    started_at: Option<String>,
    hops: usize,
    last_hop_at: u64,
    last_ip: Option<String>,
    last_error: Option<String>,
    burnt: HashMap<String, u64>,
}

impl WarpHopEngine {
    /// Creates a WARP engine storing state under `data_dir`.
    pub fn new(data_dir: PathBuf, proxy_port: u16) -> Self {
        let mut engine = Self {
            bin_dir: data_dir.join("bin"),
            account_toml: data_dir.join("wgcf-account.toml"),
            profile_conf: data_dir.join("wgcf-profile.conf"),
            wireproxy_conf: data_dir.join("wireproxy.conf"),
            burnt_file: data_dir.join(BURNT_BLOCKS_FILE),
            proxy_url: format!("http://127.0.0.1:{proxy_port}"),
            data_dir,
            proxy_port,
            child: None,
            started_at: None,
            hops: 0,
            last_hop_at: 0,
            last_ip: None,
            last_error: None,
            burnt: HashMap::new(),
        };
        engine.load_burnt();
        engine
    }

    /// Resolves `wgcf` or `wireproxy` binary via `WARP_<NAME>_PATH`, `bin_dir`, or `PATH`.
    pub fn find_bin(&self, name: &str) -> Option<PathBuf> {
        let env_key = format!("WARP_{}_PATH", name.to_ascii_uppercase());
        if let Ok(override_path) = std::env::var(env_key) {
            let p = PathBuf::from(override_path.trim());
            if p.is_file() {
                return Some(p);
            }
        }
        let ext = if cfg!(windows) { ".exe" } else { "" };
        let local = self.bin_dir.join(format!("{name}{ext}"));
        if local.is_file() {
            return Some(local);
        }
        find_bin_in_path(name)
    }

    /// Returns `true` when both `wgcf` and `wireproxy` are available.
    pub fn has_binaries(&self) -> bool {
        self.find_bin("wgcf").is_some() && self.find_bin("wireproxy").is_some()
    }

    fn load_burnt(&mut self) {
        let Ok(raw) = std::fs::read_to_string(&self.burnt_file) else {
            return;
        };
        if let Ok(map) = serde_json::from_str::<HashMap<String, u64>>(&raw) {
            self.burnt = map;
        }
    }

    fn persist_burnt(&mut self) {
        if let Ok(raw) = std::fs::read_to_string(&self.burnt_file) {
            if let Ok(disk) = serde_json::from_str::<HashMap<String, u64>>(&raw) {
                for (k, d) in disk {
                    let cur = self.burnt.get(&k).copied().unwrap_or(0);
                    if d > cur {
                        self.burnt.insert(k, d);
                    }
                }
            }
        }
        if let Ok(bytes) = serde_json::to_vec(&self.burnt) {
            if let Err(err) = atomic_write_0600(&self.burnt_file, &bytes) {
                bansos_log(
                    "warn",
                    "could not persist spent WARP blocks",
                    Some(&err.to_string()),
                );
            }
        }
    }

    /// Marks `addr`'s `/64` prefix as exhausted for today (UTC).
    pub fn mark_burnt_at(&mut self, addr: Option<&str>, now_millis: u64) -> bool {
        let Some(key) = addr.and_then(prefix64) else {
            return false;
        };
        let day = now_millis / DAY_MS;
        self.burnt.retain(|_, d| *d >= day);
        self.burnt.insert(key.clone(), day);
        while self.burnt.len() > BURNT_BLOCKS_MAX {
            let Some(oldest) = self.burnt.keys().next().cloned() else {
                break;
            };
            self.burnt.remove(&oldest);
        }
        self.persist_burnt();
        bansos_log("info", "WARP /64 marked spent for today", Some(&key));
        true
    }

    /// Marks `addr`'s `/64` spent using wall-clock time.
    pub fn mark_burnt(&mut self, addr: Option<&str>) -> bool {
        self.mark_burnt_at(addr, now_ms())
    }

    /// Returns `true` when `addr`'s `/64` prefix was already burnt today (UTC).
    pub fn is_burnt_at(&self, addr: Option<&str>, now_millis: u64) -> bool {
        let Some(key) = addr.and_then(prefix64) else {
            return false;
        };
        let day = now_millis / DAY_MS;
        self.burnt.get(&key).is_some_and(|&d| d >= day)
    }

    /// Returns `true` when the active tunnel IP belongs to a block spent today.
    pub fn current_burnt(&self) -> bool {
        self.is_burnt_at(self.last_ip.as_deref(), now_ms())
    }

    /// Returns the most recently observed egress IP.
    pub fn last_ip(&self) -> Option<&str> {
        self.last_ip.as_deref()
    }

    fn write_wireproxy_conf(&self) -> Result<(), String> {
        let body = format!(
            "WGConfig = {}\n\n[http]\nBindAddress = 127.0.0.1:{}\n",
            self.profile_conf.display(),
            self.proxy_port
        );
        atomic_write_0600(&self.wireproxy_conf, body.as_bytes()).map_err(|e| e.to_string())
    }

    async fn kill_stale(&self) {
        #[cfg(not(windows))]
        {
            let conf = self.wireproxy_conf.to_string_lossy().to_string();
            if conf.contains('\'') || conf.contains('"') || conf.contains(';') {
                return;
            }
            let _ = Command::new("pkill")
                .args(["-f", &conf])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .await;
        }
    }

    async fn run_wgcf(&self, args: &[&str]) -> Result<(), String> {
        let wgcf = self.find_bin("wgcf").ok_or_else(|| {
            format!(
                "wgcf/wireproxy binaries not found in {} — run \"/bansos warp setup\" first",
                self.bin_dir.display()
            )
        })?;
        std::fs::create_dir_all(&self.data_dir).map_err(|e| e.to_string())?;
        let out = Command::new(wgcf)
            .args(args)
            .current_dir(&self.data_dir)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .await
            .map_err(|e| format!("failed to run wgcf: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            let std = String::from_utf8_lossy(&out.stdout);
            let msg = if err.trim().is_empty() {
                std.trim()
            } else {
                err.trim()
            };
            return Err(msg.chars().take(300).collect());
        }
        Ok(())
    }

    async fn register_new_account(&self) -> Result<(), String> {
        std::fs::create_dir_all(&self.data_dir).map_err(|e| e.to_string())?;
        let backup = self.data_dir.join("wgcf-account.toml.bak");
        let had = self.account_toml.exists();
        if had {
            let _ = std::fs::copy(&self.account_toml, &backup);
            let _ = std::fs::remove_file(&self.account_toml);
        }
        if let Err(err) = self.run_wgcf(&["register", "--accept-tos"]).await {
            if had && backup.exists() {
                let _ = std::fs::copy(&backup, &self.account_toml);
            }
            return Err(err);
        }
        Ok(())
    }

    async fn generate_profile(&self) -> Result<(), String> {
        self.run_wgcf(&["generate"]).await?;
        let raw = std::fs::read_to_string(&self.profile_conf).map_err(|e| e.to_string())?;
        let norm = normalize_wireguard_profile(&raw);
        atomic_write_0600(&self.profile_conf, norm.as_bytes()).map_err(|e| e.to_string())?;
        Ok(())
    }

    async fn stop_child(&mut self) {
        self.started_at = None;
        if let Some(mut child) = self.child.take() {
            let _ = child.kill().await;
        }
    }

    async fn spawn_and_wait_ready(&mut self, wireproxy: &Path) -> Result<String, String> {
        self.write_wireproxy_conf()?;
        self.kill_stale().await;
        let child = Command::new(wireproxy)
            .args(["-c", &self.wireproxy_conf.to_string_lossy(), "-s"])
            .current_dir(&self.data_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("failed to spawn wireproxy: {e}"))?;
        self.child = Some(child);
        self.started_at = Some(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true));

        let deadline = now_ms().saturating_add(READY_TIMEOUT_MS);
        while now_ms() < deadline {
            if let Some(ip) = trace_warp_egress(&self.proxy_url).await {
                return Ok(ip);
            }
            tokio::time::sleep(Duration::from_millis(750)).await;
        }
        Err("wireproxy tunnel did not pass trace check".to_string())
    }

    /// Starts the `wireproxy` tunnel (or adopts an already-healthy daemon on the same port).
    pub async fn ensure_started(&mut self) -> bool {
        if let Some(ref mut c) = self.child {
            if let Ok(None) = c.try_wait() {
                return true;
            }
            self.child = None;
        }
        if let Some(ip) = trace_warp_egress(&self.proxy_url).await {
            self.last_ip = if ip.is_empty() { None } else { Some(ip) };
            self.last_error = None;
            return true;
        }
        if !self.has_binaries() && is_warp_auto_setup_env() {
            bansos_log("info", "auto-installing wgcf + wireproxy binaries on demand", None);
            let _ = install_warp_binaries(&self.bin_dir, |msg| bansos_log("info", msg, None)).await;
        }
        let Some(wireproxy) = self.find_bin("wireproxy") else {
            self.last_error = Some(format!(
                "wgcf/wireproxy binaries not found in {}",
                self.bin_dir.display()
            ));
            return false;
        };
        if !self.account_toml.exists() {
            if let Err(e) = self.register_new_account().await {
                self.last_error = Some(format!("WARP registration failed: {e}"));
                return false;
            }
        }
        if !self.profile_conf.exists() {
            if let Err(e) = self.generate_profile().await {
                self.last_error = Some(format!("WARP profile generation failed: {e}"));
                return false;
            }
        } else if let Ok(raw) = std::fs::read_to_string(&self.profile_conf) {
            let norm = normalize_wireguard_profile(&raw);
            if norm != raw {
                let _ = atomic_write_0600(&self.profile_conf, norm.as_bytes());
            }
        }
        match self.spawn_and_wait_ready(&wireproxy).await {
            Ok(ip) => {
                self.last_ip = if ip.is_empty() { None } else { Some(ip) };
                self.last_error = None;
                true
            }
            Err(e) => {
                self.stop_child().await;
                self.last_error = Some(e);
                false
            }
        }
    }

    /// Re-registers a WARP account, regenerates profile, and rotates to a fresh `/64` block.
    pub async fn hop(&mut self, force: bool, cooldown_ms: Option<u64>) -> HopResult {
        let cd = cooldown_ms.unwrap_or(HOP_COOLDOWN_MS);
        let elapsed = now_ms().saturating_sub(self.last_hop_at);
        if !force && self.last_hop_at > 0 && elapsed < cd {
            let rem = (cd - elapsed).div_ceil(1000);
            return HopResult {
                ok: false,
                ip: None,
                same_prefix: None,
                burnt: None,
                error: Some(format!("cooldown ({rem}s remaining)")),
            };
        }
        self.last_hop_at = now_ms();
        self.stop_child().await;
        let old_ip = self.last_ip.clone();

        if !self.has_binaries() && is_warp_auto_setup_env() {
            bansos_log("info", "auto-installing wgcf + wireproxy binaries for hop", None);
            let _ = install_warp_binaries(&self.bin_dir, |msg| bansos_log("info", msg, None)).await;
        }
        let Some(wireproxy) = self.find_bin("wireproxy") else {
            let err = format!(
                "wgcf/wireproxy binaries not found in {}",
                self.bin_dir.display()
            );
            self.last_error = Some(err.clone());
            return HopResult {
                ok: false,
                ip: None,
                same_prefix: None,
                burnt: None,
                error: Some(err),
            };
        };

        let mut last = HopResult {
            ok: false,
            ip: None,
            same_prefix: None,
            burnt: None,
            error: Some("no attempt".to_string()),
        };

        for attempt in 1..=3 {
            if let Err(e) = self.register_new_account().await {
                last.error = Some(e);
                break;
            }
            if let Err(e) = self.generate_profile().await {
                last.error = Some(e);
                break;
            }
            let mut trace_ip = self.spawn_and_wait_ready(&wireproxy).await;
            if trace_ip.is_err() {
                self.stop_child().await;
                trace_ip = self.spawn_and_wait_ready(&wireproxy).await;
            }
            let Ok(ip) = trace_ip else {
                self.stop_child().await;
                last.error = Some("tunnel not ready after hop".to_string());
                break;
            };
            self.hops += 1;
            let ip_opt = if ip.is_empty() { None } else { Some(ip.clone()) };
            self.last_ip = ip_opt.clone();
            self.last_error = None;
            let burnt_hit = self.is_burnt_at(ip_opt.as_deref(), now_ms());
            let fresh = !same_block(old_ip.as_deref(), ip_opt.as_deref()) && !burnt_hit;
            last = HopResult {
                ok: true,
                ip: ip_opt,
                same_prefix: Some(!fresh),
                burnt: Some(burnt_hit),
                error: None,
            };
            if fresh {
                break;
            }
            if attempt < 3 {
                self.stop_child().await;
            }
        }

        if !last.ok {
            self.last_error = last.error.clone();
            let _ = self.ensure_started().await;
        }
        last
    }

    /// Stops the managed `wireproxy` child process.
    pub async fn stop(&mut self) {
        self.stop_child().await;
        bansos_log("info", "WARP wireproxy stopped", None);
    }

    /// Returns a diagnostic snapshot of the WARP engine.
    pub fn status(&self) -> WarpStatus {
        let today = now_ms() / DAY_MS;
        let burnt_blocks_today = self.burnt.values().filter(|&&d| d >= today).count();
        WarpStatus {
            installed: self.has_binaries(),
            running: self.child.is_some(),
            pid: self.child.as_ref().and_then(Child::id),
            started_at: self.started_at.clone(),
            proxy_url: self.proxy_url.clone(),
            hops: self.hops,
            last_hop_at: if self.last_hop_at > 0 {
                chrono::DateTime::from_timestamp_millis(self.last_hop_at as i64)
                    .map(|dt| dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
            } else {
                None
            },
            last_ip: self.last_ip.clone(),
            last_error: self.last_error.clone(),
            burnt_blocks_today,
            data_dir: self.data_dir.clone(),
        }
    }
}

static WARP_ENGINE: OnceLock<tokio::sync::Mutex<WarpHopEngine>> = OnceLock::new();
static PROACTIVE_POLICY: OnceLock<Mutex<ProactiveHopPolicy>> = OnceLock::new();
static WARP_AUTO_ACTIVATED: AtomicBool = AtomicBool::new(false);
static WARP_HITS: AtomicU64 = AtomicU64::new(0);

/// Returns the process-wide WARP hop engine (`~/.jin/agent/bansos-warp`).
pub fn warp_engine() -> &'static tokio::sync::Mutex<WarpHopEngine> {
    WARP_ENGINE.get_or_init(|| {
        tokio::sync::Mutex::new(WarpHopEngine::new(
            agent_state_dir().join("bansos-warp"),
            configured_warp_port(),
        ))
    })
}

/// Returns the process-wide proactive rotation policy.
pub fn proactive_policy() -> &'static Mutex<ProactiveHopPolicy> {
    PROACTIVE_POLICY.get_or_init(|| Mutex::new(ProactiveHopPolicy::new(proactive_hop_settings_from_env())))
}

/// Returns true if WARP auto-recovery is permitted.
/// Defaults to `true` on desktop Linux/macOS/Windows and `false` on Termux/Android
/// (unless explicitly overridden via `BANSOS_WARP_AUTO=1` or `BANSOS_WARP_AUTO=0`).
pub fn is_warp_auto_recovery_env() -> bool {
    match std::env::var("BANSOS_WARP_AUTO").ok().as_deref() {
        Some("1") | Some("true") => true,
        Some("0") | Some("false") => false,
        _ => !is_termux_or_android(),
    }
}

/// Returns true if WARP auto-setup is permitted.
/// Defaults to `true` on desktop Linux/macOS/Windows and `false` on Termux/Android
/// (unless explicitly overridden via `BANSOS_WARP_AUTO_SETUP=1` or `BANSOS_WARP_AUTO_SETUP=0`).
pub fn is_warp_auto_setup_env() -> bool {
    match std::env::var("BANSOS_WARP_AUTO_SETUP").ok().as_deref() {
        Some("1") | Some("true") => true,
        Some("0") | Some("false") => false,
        _ => !is_termux_or_android(),
    }
}

/// Returns true when reactive WARP auto-activated in this process.
pub fn is_warp_auto_activated() -> bool {
    WARP_AUTO_ACTIVATED.load(Ordering::Relaxed)
}

/// Updates reactive WARP activation flag.
pub fn set_warp_auto_activated(active: bool) {
    WARP_AUTO_ACTIVATED.store(active, Ordering::Relaxed);
}

/// Total OpenCode requests routed through WARP / custom proxy.
pub fn get_warp_hits() -> u64 {
    WARP_HITS.load(Ordering::Relaxed)
}

/// Increments WARP request hit counter.
pub fn note_warp_hit() {
    WARP_HITS.fetch_add(1, Ordering::Relaxed);
}

/// True when a 429/403 on OpenCode can be recovered via a managed WARP `/64` hop.
pub async fn warp_recovery_available() -> bool {
    let state = get_relay_state();
    let env_proxy = std::env::var("BANSOS_OPENCODE_PROXY")
        .ok()
        .is_some_and(|v| !v.trim().is_empty());
    let custom_proxy = state
        .warp
        .as_ref()
        .and_then(|w| w.proxy_url.as_ref())
        .is_some();
    if !is_warp_auto_recovery_env()
        || state.warp.as_ref().and_then(|w| w.auto_hop) == Some(false)
        || env_proxy
        || custom_proxy
    {
        return false;
    }
    let has_bins = warp_engine().lock().await.has_binaries();
    has_bins || is_warp_auto_setup_env()
}

/// Installs WARP binaries on demand when missing and permitted.
pub async fn ensure_warp_binaries_for_auto_hop() -> bool {
    let (has_bins, bin_dir) = {
        let eng = warp_engine().lock().await;
        (eng.has_binaries(), eng.bin_dir.clone())
    };
    if has_bins {
        return true;
    }
    if !is_warp_auto_setup_env() {
        return false;
    }
    match install_warp_binaries(&bin_dir, |msg| bansos_log("info", msg, None)).await {
        Ok(_) => warp_engine().lock().await.has_binaries(),
        Err(err) => {
            bansos_log("warn", "automatic WARP binary install failed", Some(&err));
            false
        }
    }
}

/// True when proactive `/64` rotation is enabled and allowed.
pub fn proactive_hop_allowed() -> bool {
    let state = get_relay_state();
    let policy_enabled = proactive_policy()
        .lock()
        .map(|p| p.settings().enabled)
        .unwrap_or(false);
    let env_proxy = std::env::var("BANSOS_OPENCODE_PROXY")
        .ok()
        .is_some_and(|v| !v.trim().is_empty());
    let custom_proxy = state
        .warp
        .as_ref()
        .and_then(|w| w.proxy_url.as_ref())
        .is_some();
    is_warp_auto_recovery_env()
        && policy_enabled
        && state.warp.as_ref().and_then(|w| w.auto_hop) != Some(false)
        && state.warp.as_ref().and_then(|w| w.proactive) != Some(false)
        && !env_proxy
        && !custom_proxy
}

/// Executes a WARP hop and updates proactive budget when a fresh `/64` is obtained.
pub async fn hop_and_track(force: bool) -> HopResult {
    let res = warp_engine().lock().await.hop(force, None).await;
    if res.ok && res.same_prefix == Some(false) {
        if let Ok(mut p) = proactive_policy().lock() {
            p.note_hop(now_ms());
        }
    }
    res
}

/// Called before dispatching an OpenCode turn: checks proactive `/64` policy and rotates if due.
pub async fn proactive_turn_opening(client_key: &str, model: &str) {
    if !proactive_hop_allowed() {
        return;
    }
    let (burnt, running) = {
        let eng = warp_engine().lock().await;
        (eng.current_burnt(), eng.status().running)
    };
    let should_hop = if let Ok(mut p) = proactive_policy().lock() {
        p.note_request();
        let now = now_ms();
        let backing_off = p.is_backing_off(now);
        let d = p.decision(now);
        d.hop || (burnt && !backing_off)
    } else {
        false
    };
    if !should_hop || !running {
        return;
    }
    bansos_log("info", "proactive WARP /64 rotation before turn", Some(model));
    let res = hop_and_track(burnt).await;
    if res.ok && res.same_prefix == Some(false) {
        set_warp_auto_activated(true);
        burn_opencode_session(client_key, None);
    } else if let Ok(mut p) = proactive_policy().lock() {
        p.note_hop_failure(PROACTIVE_HOP_BACKOFF_MS, now_ms());
    }
}
