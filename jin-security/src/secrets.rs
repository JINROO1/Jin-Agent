//! Secret redaction, granular path/command permissions, SHA-256 extension
//! integrity pinning, daily/monthly budget enforcement, and OS keyring storage
//! with an encrypted-at-rest fallback for Termux and headless Linux.

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use chrono::{Datelike, Utc};
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Automatic secret redactor masking API keys, JWTs, bearer tokens, and `.env` values.
#[derive(Debug, Clone)]
pub struct SecretRedactor {
    patterns: Vec<(Regex, &'static str)>,
}

impl Default for SecretRedactor {
    fn default() -> Self {
        Self::new()
    }
}

impl SecretRedactor {
    /// Builds the default compiled redactor ruleset.
    pub fn new() -> Self {
        let defs = [
            (r"sk-[A-Za-z0-9_-]{16,}", "[REDACTED:API_KEY]"),
            (r"AIza[0-9A-Za-z_-]{20,}", "[REDACTED:GOOGLE_KEY]"),
            (r"gh[pousr]_[A-Za-z0-9_]{20,}", "[REDACTED:GITHUB_TOKEN]"),
            (r"github_pat_[A-Za-z0-9_]{20,}", "[REDACTED:GITHUB_PAT]"),
            (r"AKIA[0-9A-Z]{16}", "[REDACTED:AWS_KEY]"),
            (r"xox[baprs]-[0-9A-Za-z-]{16,}", "[REDACTED:SLACK_TOKEN]"),
            (
                r"eyJ[A-Za-z0-9_-]{10,}\.eyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}",
                "[REDACTED:JWT]",
            ),
            (
                r"(?i)(bearer\s+)[A-Za-z0-9._~+/=-]{16,}",
                "${1}[REDACTED:BEARER]",
            ),
            (
                r"(?im)^([A-Z0-9_]*(?:API_KEY|SECRET|TOKEN|PASSWORD|PASSWD|PRIVATE_KEY)[A-Z0-9_]*\s*=\s*)([^\s#]+)",
                "${1}[REDACTED:ENV]",
            ),
        ];
        let patterns = defs
            .into_iter()
            .filter_map(|(re, label)| Regex::new(re).ok().map(|r| (r, label)))
            .collect();
        Self { patterns }
    }

    /// Replaces sensitive tokens inside `input`, returning the sanitized string.
    pub fn redact(&self, input: &str) -> String {
        let mut out = input.to_string();
        for (re, label) in &self.patterns {
            out = re.replace_all(&out, *label).into_owned();
        }
        out
    }

    /// Returns `true` if `input` appears to contain any secret material.
    pub fn contains_secret(&self, input: &str) -> bool {
        self.patterns.iter().any(|(re, _)| re.is_match(input))
    }
}

/// Decision produced by [`PermissionRules`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PermissionDecision {
    /// Permit immediately without prompting.
    Allow,
    /// Require explicit user confirmation.
    Ask,
    /// Block unconditionally.
    Deny,
}

/// Granular allowlist/denylist rules for shell commands and filesystem paths.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PermissionRules {
    /// Command prefixes/substrings permitted without prompting.
    #[serde(default)]
    pub allow_commands: Vec<String>,
    /// Command substrings always blocked.
    #[serde(default)]
    pub deny_commands: Vec<String>,
    /// Path substrings always blocked from read/write.
    #[serde(default)]
    pub deny_paths: Vec<String>,
    /// Sensitive tool names explicitly allowed without prompting (e.g. `delete_file`, `git_commit`).
    #[serde(default)]
    pub allow_tools: Vec<String>,
    /// Optional workspace root boundary; writes outside are denied when set.
    #[serde(default)]
    pub workspace_root: Option<PathBuf>,
}

impl Default for PermissionRules {
    fn default() -> Self {
        Self {
            allow_commands: vec![
                "cargo test".into(),
                "cargo check".into(),
                "git status".into(),
                "git diff".into(),
            ],
            deny_commands: vec![
                "rm -rf /".into(),
                "mkfs".into(),
                "dd if=".into(),
                ":(){ :|:& };:".into(),
            ],
            deny_paths: vec![
                ".ssh/id_".into(),
                ".aws/credentials".into(),
                ".gnupg/".into(),
                "/etc/shadow".into(),
            ],
            allow_tools: Vec::new(),
            workspace_root: None,
        }
    }
}

impl PermissionRules {
    /// Evaluates whether a shell command should be allowed, asked, or denied.
    pub fn check_command(&self, command: &str) -> PermissionDecision {
        let lower = command.trim().to_ascii_lowercase();
        if self
            .deny_commands
            .iter()
            .any(|p| !p.is_empty() && lower.contains(&p.to_ascii_lowercase()))
        {
            return PermissionDecision::Deny;
        }
        let has_shell_meta = lower.contains(';')
            || lower.contains("&&")
            || lower.contains("||")
            || lower.contains('|')
            || lower.contains('`')
            || lower.contains("$(")
            || lower.contains('\n')
            || lower.contains('\r')
            || lower.contains('>')
            || lower.contains('<');
        if !has_shell_meta
            && self.allow_commands.iter().any(|p| {
                let prefix = p.trim().to_ascii_lowercase();
                !prefix.is_empty()
                    && (lower == prefix
                        || lower
                            .strip_prefix(&prefix)
                            .is_some_and(|rest| rest.starts_with(' ')))
            })
        {
            return PermissionDecision::Allow;
        }
        PermissionDecision::Ask
    }

    /// Evaluates whether accessing `path` (read or write) is permitted.
    pub fn check_path(&self, path: &Path, is_write: bool) -> PermissionDecision {
        let normalized_input = normalize_path(path);
        let text = normalized_input
            .to_string_lossy()
            .replace('\\', "/")
            .to_ascii_lowercase();
        if self.deny_paths.iter().any(|p| {
            let norm_p = p.replace('\\', "/").to_ascii_lowercase();
            !norm_p.is_empty() && text.contains(&norm_p)
        }) {
            return PermissionDecision::Deny;
        }
        if is_write {
            if let Some(ref root) = self.workspace_root {
                let norm_root = resolve_target_for_boundary(root, root);
                let norm_target = resolve_target_for_boundary(path, &norm_root);
                if !path_starts_with(&norm_target, &norm_root) {
                    return PermissionDecision::Deny;
                }
            }
        }
        PermissionDecision::Allow
    }

    /// Returns `true` when `tool_name` is explicitly permitted via `allow_tools`.
    pub fn is_tool_allowed(&self, tool_name: &str) -> bool {
        self.allow_tools
            .iter()
            .any(|t| t.eq_ignore_ascii_case(tool_name))
    }
}

/// Lexically resolves `.` and `..` components without requiring the path to exist.
fn normalize_path(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(comp.as_os_str());
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Strips Windows verbatim prefix (`\\?\` or `\\?\UNC\`) so lexical path comparisons match cleanly.
fn strip_verbatim_prefix(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}

/// Compares path prefixes component-by-component (case-insensitively on Windows).
fn path_starts_with(target: &Path, prefix: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::path::Component;
        let mut t_iter = target.components();
        let mut p_iter = prefix.components();
        loop {
            match (t_iter.next(), p_iter.next()) {
                (Some(t), Some(p)) => {
                    let t_str = t.as_os_str().to_string_lossy();
                    let p_str = p.as_os_str().to_string_lossy();
                    if !t_str.eq_ignore_ascii_case(&p_str) {
                        return false;
                    }
                }
                (None, Some(_)) => return false,
                (_, None) => return true,
            }
        }
    }
    #[cfg(not(windows))]
    {
        target.starts_with(prefix)
    }
}

/// Resolves symlinks on the deepest existing ancestor and normalizes remaining segments.
fn resolve_target_for_boundary(path: &Path, norm_root: &Path) -> PathBuf {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        norm_root.join(path)
    };
    let lexical = normalize_path(&joined);
    if let Ok(canon) = std::fs::canonicalize(&lexical) {
        return strip_verbatim_prefix(&canon);
    }
    let mut cursor = lexical.as_path();
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    while !cursor.exists() {
        match cursor.file_name() {
            Some(name) => {
                tail.push(name.to_os_string());
                match cursor.parent() {
                    Some(parent) if parent != cursor => cursor = parent,
                    _ => break,
                }
            }
            None => break,
        }
    }
    let mut resolved = std::fs::canonicalize(cursor).unwrap_or_else(|_| cursor.to_path_buf());
    resolved = strip_verbatim_prefix(&resolved);
    for seg in tail.into_iter().rev() {
        resolved.push(seg);
    }
    normalize_path(&strip_verbatim_prefix(&resolved))
}

/// Computes lowercase hex SHA-256 digest of `bytes`.
pub fn compute_sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Computes a deterministic SHA-256 hash across all regular files inside `dir`.
pub fn compute_dir_sha256(dir: &Path) -> std::io::Result<String> {
    let mut files = Vec::new();
    collect_files_sorted(dir, &mut files)?;
    files.sort();
    let mut hasher = Sha256::new();
    for f in files {
        let rel = f.strip_prefix(dir).unwrap_or(&f);
        hasher.update(rel.to_string_lossy().as_bytes());
        hasher.update(b"\0");
        let data = std::fs::read(&f)?;
        hasher.update(&data);
        hasher.update(b"\0");
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

fn collect_files_sorted(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let p = entry.path();
        if p.is_dir() {
            collect_files_sorted(&p, out)?;
        } else if p.is_file() {
            out.push(p);
        }
    }
    Ok(())
}

/// Stored cryptographic pin tying an extension name to its trusted SHA-256 digest.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExtensionHashPin {
    /// Extension name.
    pub name: String,
    /// Hex SHA-256 digest recorded at trust time.
    pub sha256: String,
    /// RFC-3339 timestamp when pinned.
    pub pinned_at: String,
}

/// Verifies whether `actual_dir` still matches a pinned SHA-256 digest.
pub fn verify_extension_hash(actual_dir: &Path, pin: &ExtensionHashPin) -> Result<bool, String> {
    let current = compute_dir_sha256(actual_dir).map_err(|e| e.to_string())?;
    Ok(current.eq_ignore_ascii_case(&pin.sha256))
}

/// Global daily and monthly USD spending limits.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct BudgetPolicy {
    /// Maximum daily USD spend (`0.0` = unlimited).
    pub daily_limit_usd: f64,
    /// Maximum monthly USD spend (`0.0` = unlimited).
    pub monthly_limit_usd: f64,
}

/// Outcome of checking estimated spend against [`BudgetPolicy`].
#[derive(Debug, Clone, PartialEq)]
pub enum BudgetCheck {
    /// Within configured budget.
    Ok,
    /// Daily limit would be exceeded.
    DailyExceeded { spent: f64, limit: f64 },
    /// Monthly limit would be exceeded.
    MonthlyExceeded { spent: f64, limit: f64 },
}

/// Persistent spending ledger keyed by `YYYY-MM-DD`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BudgetLedger {
    /// Map of ISO date (`YYYY-MM-DD`) to accumulated USD spend.
    #[serde(default)]
    pub daily_spend: BTreeMap<String, f64>,
}

impl BudgetLedger {
    /// Loads a ledger from `path`, returning an empty ledger when missing.
    pub fn load_from(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    /// Saves the ledger atomically to `path`.
    pub fn save_to(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let body = serde_json::to_string_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, body)?;
        std::fs::rename(&tmp, path)
    }

    /// Records `usd` spent on today's UTC date.
    pub fn record(&mut self, usd: f64) {
        if usd <= 0.0 {
            return;
        }
        let key = Utc::now().format("%Y-%m-%d").to_string();
        *self.daily_spend.entry(key).or_insert(0.0) += usd;
    }

    /// Returns total USD spent today (UTC).
    pub fn spent_today(&self) -> f64 {
        let key = Utc::now().format("%Y-%m-%d").to_string();
        self.daily_spend.get(&key).copied().unwrap_or(0.0)
    }

    /// Returns total USD spent in the current UTC month.
    pub fn spent_this_month(&self) -> f64 {
        let now = Utc::now();
        let prefix = format!("{:04}-{:02}-", now.year(), now.month());
        self.daily_spend
            .iter()
            .filter(|(k, _)| k.starts_with(&prefix))
            .map(|(_, v)| *v)
            .sum()
    }

    /// Checks whether adding `extra_usd` respects `policy`.
    pub fn check(&self, policy: BudgetPolicy, extra_usd: f64) -> BudgetCheck {
        let today = self.spent_today() + extra_usd;
        if policy.daily_limit_usd > 0.0 && today > policy.daily_limit_usd {
            return BudgetCheck::DailyExceeded {
                spent: today,
                limit: policy.daily_limit_usd,
            };
        }
        let month = self.spent_this_month() + extra_usd;
        if policy.monthly_limit_usd > 0.0 && month > policy.monthly_limit_usd {
            return BudgetCheck::MonthlyExceeded {
                spent: month,
                limit: policy.monthly_limit_usd,
            };
        }
        BudgetCheck::Ok
    }
}

/// Credential store backed by OS keyring tools when available, with an
/// obfuscated local vault fallback (0600 permissions) for Termux/headless Linux.
#[derive(Debug, Clone)]
pub struct KeyringStore {
    service: String,
    fallback_path: PathBuf,
}

impl KeyringStore {
    /// Creates a new keyring store using `service` label and `fallback_path`.
    pub fn new(service: impl Into<String>, fallback_path: impl Into<PathBuf>) -> Self {
        Self {
            service: service.into(),
            fallback_path: fallback_path.into(),
        }
    }

    /// Returns the name of the detected keyring backend (`macos-keychain`, `secret-tool`, or `local-vault`).
    pub fn detected_backend() -> &'static str {
        if cfg!(target_os = "macos") && command_exists("security") {
            "macos-keychain"
        } else if cfg!(target_os = "linux") && command_exists("secret-tool") {
            "secret-tool"
        } else {
            "local-vault"
        }
    }

    /// Stores `secret` for `account`.
    pub fn set(&self, account: &str, secret: &str) -> Result<&'static str, String> {
        if cfg!(target_os = "macos") && command_exists("security") {
            let safe_for_interactive = !self.service.contains(['\n', '\r', '"', '\\'])
                && !account.contains(['\n', '\r', '"', '\\'])
                && !secret.contains(['\n', '\r', '"', '\\']);
            if safe_for_interactive {
                let mut child = Command::new("security")
                    .arg("-i")
                    .stdin(Stdio::piped())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .ok();
                if let Some(ref mut proc) = child {
                    use std::io::Write;
                    if let Some(ref mut stdin) = proc.stdin {
                        let cmd_line = format!(
                            "add-generic-password -U -s \"{}\" -a \"{}\" -w \"{}\"\n",
                            self.service, account, secret
                        );
                        let _ = stdin.write_all(cmd_line.as_bytes());
                    }
                    if proc.wait().is_ok_and(|s| s.success()) {
                        return Ok("macos-keychain");
                    }
                }
            }
        }
        if cfg!(target_os = "linux") && command_exists("secret-tool") {
            let mut child = Command::new("secret-tool")
                .args([
                    "store",
                    &format!("--label=jin:{account}"),
                    "service",
                    &self.service,
                    "account",
                    account,
                ])
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .ok();
            if let Some(ref mut proc) = child {
                use std::io::Write;
                if let Some(ref mut stdin) = proc.stdin {
                    let _ = stdin.write_all(secret.as_bytes());
                }
                if proc.wait().is_ok_and(|s| s.success()) {
                    return Ok("secret-tool");
                }
            }
        }
        self.save_fallback(account, secret)?;
        Ok("local-vault")
    }

    /// Retrieves the stored secret for `account`, if present.
    pub fn get(&self, account: &str) -> Option<String> {
        if cfg!(target_os = "macos") && command_exists("security") {
            if let Ok(out) = Command::new("security")
                .args([
                    "find-generic-password",
                    "-s",
                    &self.service,
                    "-a",
                    account,
                    "-w",
                ])
                .output()
            {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if !s.is_empty() {
                        return Some(s);
                    }
                }
            }
        }
        if cfg!(target_os = "linux") && command_exists("secret-tool") {
            if let Ok(out) = Command::new("secret-tool")
                .args(["lookup", "service", &self.service, "account", account])
                .output()
            {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    if !s.is_empty() {
                        return Some(s);
                    }
                }
            }
        }
        self.load_fallback_map().get(account).cloned()
    }

    /// Removes any stored secret for `account` from the OS keyring and local vault fallback.
    pub fn remove(&self, account: &str) -> Result<(), String> {
        if cfg!(target_os = "macos") && command_exists("security") {
            let _ = Command::new("security")
                .args([
                    "delete-generic-password",
                    "-s",
                    &self.service,
                    "-a",
                    account,
                ])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        if cfg!(target_os = "linux") && command_exists("secret-tool") {
            let _ = Command::new("secret-tool")
                .args(["clear", "service", &self.service, "account", account])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        let mut map = self.load_fallback_map();
        if map.remove(account).is_some() {
            self.write_fallback_map(&map)?;
        }
        Ok(())
    }

    fn key_file_path(&self) -> PathBuf {
        self.fallback_path.with_extension("key")
    }

    fn load_or_create_master_key(&self) -> Result<[u8; 32], String> {
        let key_path = self.key_file_path();
        if let Ok(bytes) = std::fs::read(&key_path) {
            if bytes.len() == 32 {
                let mut key = [0u8; 32];
                key.copy_from_slice(&bytes);
                return Ok(key);
            }
        }
        let mut key = [0u8; 32];
        let mut filled = false;
        #[cfg(unix)]
        {
            use std::io::Read;
            if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
                if f.read_exact(&mut key).is_ok() {
                    filled = true;
                }
            }
        }
        if !filled {
            use std::hash::{BuildHasher, Hasher};
            let mut pos = 0usize;
            while pos < 32 {
                let mut h = std::collections::hash_map::RandomState::new().build_hasher();
                h.write_u64(pos as u64);
                h.write_u64(Utc::now().timestamp_nanos_opt().unwrap_or_default() as u64);
                let chunk = h.finish().to_le_bytes();
                let take = chunk.len().min(32 - pos);
                key[pos..pos + take].copy_from_slice(&chunk[..take]);
                pos += take;
            }
        }
        if let Some(parent) = key_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        write_file_0600(&key_path, &key)?;
        Ok(key)
    }

    fn read_master_key(&self) -> Option<[u8; 32]> {
        let bytes = std::fs::read(self.key_file_path()).ok()?;
        if bytes.len() != 32 {
            return None;
        }
        let mut key = [0u8; 32];
        key.copy_from_slice(&bytes);
        Some(key)
    }

    fn keystream_with_key(&self, key: &[u8; 32], nonce: &[u8; 16], len: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(len);
        let mut counter = 0u64;
        while out.len() < len {
            let mut h = Sha256::new();
            h.update(key);
            h.update(b":");
            h.update(self.service.as_bytes());
            h.update(b":");
            h.update(nonce);
            h.update(counter.to_le_bytes());
            out.extend_from_slice(&h.finalize());
            counter += 1;
        }
        out.truncate(len);
        out
    }

    fn mac_tag(&self, key: &[u8; 32], nonce: &[u8; 16], ciphertext: &[u8]) -> [u8; 32] {
        let mut h = Sha256::new();
        h.update(b"jin-vault-mac-v2:");
        h.update(key);
        h.update(nonce);
        h.update(ciphertext);
        let digest = h.finalize();
        let mut tag = [0u8; 32];
        tag.copy_from_slice(&digest);
        tag
    }

    fn save_fallback(&self, account: &str, secret: &str) -> Result<(), String> {
        let mut map = self.load_fallback_map();
        map.insert(account.to_string(), secret.to_string());
        self.write_fallback_map(&map)
    }

    fn write_fallback_map(&self, map: &BTreeMap<String, String>) -> Result<(), String> {
        let raw = serde_json::to_vec(map).map_err(|e| e.to_string())?;
        let key = self.load_or_create_master_key()?;
        let nonce = random_nonce_16();
        let mask = self.keystream_with_key(&key, &nonce, raw.len());
        let xored: Vec<u8> = raw.iter().zip(mask.iter()).map(|(a, b)| a ^ b).collect();
        let tag = self.mac_tag(&key, &nonce, &xored);
        let mut blob = Vec::with_capacity(4 + 16 + 32 + xored.len());
        blob.extend_from_slice(b"JV2\0");
        blob.extend_from_slice(&nonce);
        blob.extend_from_slice(&tag);
        blob.extend_from_slice(&xored);
        if let Some(parent) = self.fallback_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        write_file_0600(&self.fallback_path, B64.encode(&blob).as_bytes())
    }

    fn load_fallback_map(&self) -> BTreeMap<String, String> {
        let Ok(raw_b64) = std::fs::read_to_string(&self.fallback_path) else {
            return BTreeMap::new();
        };
        let Ok(blob) = B64.decode(raw_b64.trim()) else {
            return BTreeMap::new();
        };
        if blob.len() < 4 + 16 + 32 || &blob[..4] != b"JV2\0" {
            return BTreeMap::new();
        }
        let Some(key) = self.read_master_key() else {
            return BTreeMap::new();
        };
        let mut nonce = [0u8; 16];
        nonce.copy_from_slice(&blob[4..20]);
        let stored_tag = &blob[20..52];
        let ciphertext = &blob[52..];
        let expected_tag = self.mac_tag(&key, &nonce, ciphertext);
        let mut diff = 0u8;
        for (&a, &b) in stored_tag.iter().zip(expected_tag.iter()) {
            diff |= a ^ b;
        }
        if diff != 0 {
            return BTreeMap::new();
        }
        let mask = self.keystream_with_key(&key, &nonce, ciphertext.len());
        let plain: Vec<u8> = ciphertext.iter().zip(mask.iter()).map(|(a, b)| a ^ b).collect();
        serde_json::from_slice(&plain).unwrap_or_default()
    }
}

fn random_nonce_16() -> [u8; 16] {
    let mut nonce = [0u8; 16];
    #[cfg(unix)]
    {
        use std::io::Read;
        if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
            if f.read_exact(&mut nonce).is_ok() {
                return nonce;
            }
        }
    }
    use std::hash::{BuildHasher, Hasher};
    let mut h1 = std::collections::hash_map::RandomState::new().build_hasher();
    h1.write_u64(Utc::now().timestamp_nanos_opt().unwrap_or_default() as u64);
    let mut h2 = std::collections::hash_map::RandomState::new().build_hasher();
    h2.write_u64(std::process::id() as u64);
    nonce[..8].copy_from_slice(&h1.finish().to_le_bytes());
    nonce[8..].copy_from_slice(&h2.finish().to_le_bytes());
    nonce
}

fn write_file_0600(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    let write_res = (|| -> std::io::Result<()> {
        use std::io::Write;
        let mut opts = std::fs::OpenOptions::new();
        opts.create(true).truncate(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts.open(&tmp)?;
        f.write_all(bytes)?;
        f.flush()
    })();
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

fn command_exists(name: &str) -> bool {
    Command::new(name)
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_redactor_masks_common_tokens_and_env_values() {
        let r = SecretRedactor::new();
        let raw = "key=sk-1234567890abcdefghijklmnop\nOPENAI_API_KEY=mysecretvalue123\nAuthorization: Bearer abcdefghijklmnopqrstuv\n";
        assert!(r.contains_secret(raw));
        let clean = r.redact(raw);
        assert!(!clean.contains("1234567890abcdefghijklmnop"));
        assert!(!clean.contains("mysecretvalue123"));
        assert!(clean.contains("[REDACTED:API_KEY]"));
        assert!(clean.contains("[REDACTED:ENV]"));
    }

    #[test]
    fn permission_rules_enforce_allow_ask_and_deny() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let ws = tmp.path().join("jin-ws");
        std::fs::create_dir_all(&ws).expect("create ws");
        let rules = PermissionRules {
            workspace_root: Some(ws.clone()),
            ..Default::default()
        };
        assert_eq!(rules.check_command("cargo test -p jin-core"), PermissionDecision::Allow);
        assert_eq!(rules.check_command("rm -rf /"), PermissionDecision::Deny);
        assert_eq!(rules.check_command("curl https://example.com"), PermissionDecision::Ask);
        assert_eq!(rules.check_path(Path::new("/home/u/.ssh/id_rsa"), false), PermissionDecision::Deny);
        assert_eq!(rules.check_path(Path::new("/etc/passwd"), true), PermissionDecision::Deny);
        assert_eq!(rules.check_path(&ws.join("src").join("main.rs"), true), PermissionDecision::Allow);
    }

    #[test]
    fn extension_sha256_pin_detects_tampering() {
        let tmp = tempfile::tempdir().expect("tempdir");
        std::fs::write(tmp.path().join("extension.toml"), "name = 'x'").expect("write");
        let digest = compute_dir_sha256(tmp.path()).expect("hash");
        let pin = ExtensionHashPin {
            name: "x".into(),
            sha256: digest,
            pinned_at: Utc::now().to_rfc3339(),
        };
        assert!(verify_extension_hash(tmp.path(), &pin).expect("verify"));
        std::fs::write(tmp.path().join("extension.toml"), "name = 'tampered'").expect("tamper");
        assert!(!verify_extension_hash(tmp.path(), &pin).expect("verify tampered"));
    }

    #[test]
    fn budget_ledger_and_fallback_keyring_work() {
        let mut ledger = BudgetLedger::default();
        ledger.record(2.5);
        let policy = BudgetPolicy {
            daily_limit_usd: 3.0,
            monthly_limit_usd: 20.0,
        };
        assert_eq!(ledger.check(policy, 0.2), BudgetCheck::Ok);
        assert!(matches!(
            ledger.check(policy, 1.0),
            BudgetCheck::DailyExceeded { .. }
        ));

        let tmp = tempfile::tempdir().expect("tempdir");
        let vault = KeyringStore::new("jin-test", tmp.path().join("keys.vault"));
        vault.save_fallback("anthropic", "sk-test-secret-0000").expect("save");
        assert_eq!(
            vault.load_fallback_map().get("anthropic").map(String::as_str),
            Some("sk-test-secret-0000")
        );
    }
}
