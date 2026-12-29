//! Preview security, workspace project detection, confined static asset reading,
//! and supervised allowlisted local dev-server process management.

use crate::types::{PreviewDetectionReport, PreviewProjectCandidate, PreviewServerStatus};
use std::collections::VecDeque;
use std::net::{SocketAddr, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};

const MAX_FILE_PREVIEW_BYTES: u64 = 512 * 1024;
const MAX_STATIC_PREVIEW_BYTES: u64 = 5 * 1024 * 1024;
const ALLOWED_PREVIEW_HOSTS: &[&str] = &["localhost", "127.0.0.1", "[::1]"];
const PROBE_PORTS: &[u16] = &[5173, 4173, 3000, 3001, 8080, 8000, 1420];
const ALLOWED_DEV_SCRIPTS: &[&str] = &["dev", "preview", "start", "serve"];

/// Validates a URL before loading it into the sandboxed desktop preview iframe.
pub fn validate_preview_url(raw: &str, allow_remote_https: bool) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Preview URL cannot be empty.".into());
    }
    let lower = trimmed.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return Err("Only http:// and https:// URLs are allowed in Live Preview.".into());
    }
    if lower.contains("169.254.169.254") || lower.contains("metadata.google.internal") {
        return Err("Link-local metadata addresses are blocked in Live Preview.".into());
    }
    let without_scheme = trimmed
        .split_once("://")
        .map(|(_, rest)| rest)
        .unwrap_or("");
    let authority = without_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("");
    let host = if authority.starts_with('[') {
        authority
            .split(']')
            .next()
            .map(|s| format!("{s}]"))
            .unwrap_or_default()
    } else {
        authority.split(':').next().unwrap_or("").to_string()
    }
    .to_ascii_lowercase();

    let is_local = ALLOWED_PREVIEW_HOSTS.contains(&host.as_str());
    if !is_local && !(allow_remote_https && lower.starts_with("https://")) {
        return Err(
            "Live Preview defaults to localhost/127.0.0.1 servers (enable remote HTTPS explicitly to load external origins)."
                .into(),
        );
    }
    Ok(trimmed.to_string())
}

/// Resolves a relative text file path safely inside `root`, rejecting traversal, symlinks,
/// hidden/generated directories, and oversized files.
pub fn resolve_confined_file(root: &Path, rel_path: &str) -> Result<(PathBuf, u64), String> {
    if rel_path.trim().is_empty() || rel_path.contains('\0') {
        return Err("Invalid file path.".into());
    }
    let normalized = rel_path.replace('\\', "/");
    let candidate = Path::new(&normalized);
    for comp in candidate.components() {
        match comp {
            Component::Normal(seg) => {
                let s = seg.to_string_lossy();
                if s.starts_with('.') || matches!(s.as_ref(), "target" | "node_modules" | "dist") {
                    return Err("Path is restricted.".into());
                }
            }
            _ => return Err("Path traversal is not allowed.".into()),
        }
    }
    let full = root.join(candidate);
    let meta = std::fs::symlink_metadata(&full).map_err(|_| "File not found.".to_string())?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("Only regular files may be opened.".into());
    }
    if meta.len() > MAX_FILE_PREVIEW_BYTES {
        return Err("File exceeds 512 KiB preview limit.".into());
    }
    let canonical_root =
        std::fs::canonicalize(root).map_err(|_| "Invalid workspace root.".to_string())?;
    let canonical_file =
        std::fs::canonicalize(&full).map_err(|_| "File not found.".to_string())?;
    if !canonical_file.starts_with(&canonical_root) {
        return Err("Resolved path escapes workspace root.".into());
    }
    Ok((canonical_file, meta.len()))
}

/// Resolves a workspace attachment path safely inside `root` up to 10 MiB (supporting multimodal images).
pub fn resolve_confined_attachment(root: &Path, rel_path: &str) -> Result<(PathBuf, u64), String> {
    if rel_path.trim().is_empty() || rel_path.contains('\0') {
        return Err("Invalid file path.".into());
    }
    let normalized = rel_path.replace('\\', "/");
    let candidate = Path::new(&normalized);
    for comp in candidate.components() {
        match comp {
            Component::Normal(seg) => {
                let s = seg.to_string_lossy();
                if s.starts_with('.') || matches!(s.as_ref(), "target" | "node_modules") {
                    return Err("Path is restricted.".into());
                }
            }
            _ => return Err("Path traversal is not allowed.".into()),
        }
    }
    let full = root.join(candidate);
    let meta = std::fs::symlink_metadata(&full).map_err(|_| "File not found.".to_string())?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("Only regular files may be attached.".into());
    }
    if meta.len() > 10 * 1024 * 1024 {
        return Err("Attachment exceeds 10 MiB limit.".into());
    }
    let canonical_root =
        std::fs::canonicalize(root).map_err(|_| "Invalid workspace root.".to_string())?;
    let canonical_file =
        std::fs::canonicalize(&full).map_err(|_| "File not found.".to_string())?;
    if !canonical_file.starts_with(&canonical_root) {
        return Err("Resolved path escapes workspace root.".into());
    }
    Ok((canonical_file, meta.len()))
}

/// Resolves a static preview file inside `root` (allows `dist/` assets so built web projects
/// can be previewed cleanly while still blocking traversal, symlinks, dotfiles, and `node_modules`).
pub fn resolve_confined_preview_asset(root: &Path, rel_path: &str) -> Result<(PathBuf, &'static str), String> {
    if rel_path.trim().is_empty() || rel_path.contains('\0') {
        return Err("Invalid preview path.".into());
    }
    let normalized = rel_path.replace('\\', "/").trim_start_matches('/').to_string();
    let candidate = Path::new(&normalized);
    for comp in candidate.components() {
        match comp {
            Component::Normal(seg) => {
                let s = seg.to_string_lossy();
                if s.starts_with('.') || matches!(s.as_ref(), "target" | "node_modules") {
                    return Err("Preview path is restricted.".into());
                }
            }
            _ => return Err("Path traversal is not allowed.".into()),
        }
    }
    let full = root.join(candidate);
    let meta = std::fs::symlink_metadata(&full).map_err(|_| "Preview file not found.".to_string())?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("Only regular files may be previewed.".into());
    }
    if meta.len() > MAX_STATIC_PREVIEW_BYTES {
        return Err("Preview asset exceeds 5 MiB limit.".into());
    }
    let canonical_root =
        std::fs::canonicalize(root).map_err(|_| "Invalid workspace root.".to_string())?;
    let canonical_file =
        std::fs::canonicalize(&full).map_err(|_| "Preview file not found.".to_string())?;
    if !canonical_file.starts_with(&canonical_root) {
        return Err("Resolved preview path escapes workspace root.".into());
    }
    let mime = match canonical_file
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("html" | "htm") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js" | "mjs") => "text/javascript; charset=utf-8",
        Some("json") => "application/json; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("woff2") => "font/woff2",
        _ => return Err("Unsupported preview asset type.".into()),
    };
    Ok((canonical_file, mime))
}

/// Discovers HTML files and allowlisted `package.json` dev scripts in `workdir` (depth <= 2).
pub fn detect_preview_targets(workdir: &Path, server_status: PreviewServerStatus) -> PreviewDetectionReport {
    let mut static_files = Vec::new();
    let mut dev_scripts = Vec::new();
    scan_preview_dir(workdir, workdir, 0, &mut static_files, &mut dev_scripts);
    static_files.sort();
    static_files.dedup();
    let active_local_urls = probe_local_ports();
    PreviewDetectionReport {
        workdir: workdir.display().to_string(),
        static_files,
        dev_scripts,
        active_local_urls,
        server_status,
    }
}

fn scan_preview_dir(
    root: &Path,
    dir: &Path,
    depth: usize,
    static_files: &mut Vec<String>,
    dev_scripts: &mut Vec<PreviewProjectCandidate>,
) {
    if depth > 2 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.')
            || matches!(name.as_str(), "node_modules" | "target" | ".git" | "jin-desktop")
        {
            continue;
        }
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        if ft.is_dir() {
            scan_preview_dir(root, &path, depth + 1, static_files, dev_scripts);
        } else if ft.is_file() {
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            if name.ends_with(".html") || name.ends_with(".htm") {
                static_files.push(rel.clone());
            } else if name == "package.json" {
                if let Ok(raw) = std::fs::read_to_string(&path) {
                    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                        if let Some(scripts) = val.get("scripts").and_then(|s| s.as_object()) {
                            let pkg_dir = path
                                .parent()
                                .unwrap_or(root)
                                .strip_prefix(root)
                                .unwrap_or(Path::new(""))
                                .to_string_lossy()
                                .replace('\\', "/");
                            for allowed in ALLOWED_DEV_SCRIPTS {
                                if let Some(cmd) = scripts.get(*allowed).and_then(|v| v.as_str()) {
                                    let label = if pkg_dir.is_empty() {
                                        format!("npm run {allowed}")
                                    } else {
                                        format!("{pkg_dir}: npm run {allowed}")
                                    };
                                    let guessed_port = if cmd.contains("5173") || cmd.contains("vite") {
                                        Some("http://localhost:5173".into())
                                    } else if cmd.contains("4173") {
                                        Some("http://localhost:4173".into())
                                    } else if cmd.contains("3000") || cmd.contains("next") {
                                        Some("http://localhost:3000".into())
                                    } else {
                                        None
                                    };
                                    dev_scripts.push(PreviewProjectCandidate {
                                        label,
                                        kind: "script".into(),
                                        path: if pkg_dir.is_empty() { ".".into() } else { pkg_dir.clone() },
                                        url: guessed_port,
                                        script: Some((*allowed).to_string()),
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

fn probe_local_ports() -> Vec<String> {
    let mut found = Vec::new();
    for port in PROBE_PORTS {
        let addr: SocketAddr = ([127, 0, 0, 1], *port).into();
        if TcpStream::connect_timeout(&addr, Duration::from_millis(60)).is_ok() {
            found.push(format!("http://localhost:{port}"));
        }
    }
    found
}

/// Supervises a single allowlisted local dev server process (`npm run <script>`) spawned
/// without a shell, confining its working directory inside the active workspace.
pub struct PreviewProcessSupervisor {
    child: Arc<Mutex<Option<Child>>>,
    status: Arc<Mutex<PreviewServerStatus>>,
    logs: Arc<Mutex<VecDeque<String>>>,
}

impl Default for PreviewProcessSupervisor {
    fn default() -> Self {
        Self::new(".")
    }
}

impl PreviewProcessSupervisor {
    pub fn new(initial_dir: impl Into<String>) -> Self {
        Self {
            child: Arc::new(Mutex::new(None)),
            status: Arc::new(Mutex::new(PreviewServerStatus {
                running: false,
                url: None,
                script: None,
                project_dir: initial_dir.into(),
                pid: None,
                last_output: Vec::new(),
            })),
            logs: Arc::new(Mutex::new(VecDeque::with_capacity(40))),
        }
    }

    pub fn status(&self) -> PreviewServerStatus {
        let mut alive = false;
        if let Ok(mut guard) = self.child.lock() {
            if let Some(child) = guard.as_mut() {
                match child.try_wait() {
                    Ok(None) => alive = true,
                    _ => {
                        *guard = None;
                    }
                }
            }
        }
        let mut st = self.status.lock().map(|s| s.clone()).unwrap_or(PreviewServerStatus {
            running: false,
            url: None,
            script: None,
            project_dir: ".".into(),
            pid: None,
            last_output: Vec::new(),
        });
        st.running = alive;
        if !alive {
            st.pid = None;
        }
        if let Ok(logs) = self.logs.lock() {
            st.last_output = logs.iter().cloned().collect();
        }
        st
    }

    /// Starts an allowlisted `npm run <script>` inside `root/<rel_dir>` (no shell invocation).
    pub fn start(&self, root: &Path, rel_dir: &str, script: &str) -> Result<PreviewServerStatus, String> {
        let clean_script = script.trim();
        if !ALLOWED_DEV_SCRIPTS.contains(&clean_script) {
            return Err(format!(
                "Script '{clean_script}' is not allowed. Permitted scripts: dev, preview, start, serve."
            ));
        }
        let target_dir = if rel_dir.trim().is_empty() || rel_dir.trim() == "." {
            std::fs::canonicalize(root).map_err(|_| "Invalid workspace root.".to_string())?
        } else {
            let norm = rel_dir.replace('\\', "/");
            let candidate = Path::new(&norm);
            for comp in candidate.components() {
                if !matches!(comp, Component::Normal(_)) {
                    return Err("Invalid project subdirectory.".into());
                }
            }
            let canon_root = std::fs::canonicalize(root).map_err(|_| "Invalid workspace root.".to_string())?;
            let canon_target = std::fs::canonicalize(root.join(candidate))
                .map_err(|_| "Project subdirectory does not exist.".to_string())?;
            if !canon_target.starts_with(&canon_root) || !canon_target.is_dir() {
                return Err("Project subdirectory escapes workspace root.".into());
            }
            canon_target
        };

        let pkg_path = target_dir.join("package.json");
        let pkg_raw = std::fs::read_to_string(&pkg_path)
            .map_err(|_| "Selected directory does not contain package.json.".to_string())?;
        let pkg_val: serde_json::Value = serde_json::from_str(&pkg_raw)
            .map_err(|_| "Invalid package.json.".to_string())?;
        if pkg_val
            .get("scripts")
            .and_then(|s| s.get(clean_script))
            .and_then(|v| v.as_str())
            .is_none()
        {
            return Err(format!("package.json does not define script '{clean_script}'."));
        }

        self.stop();
        if let Ok(mut logs) = self.logs.lock() {
            logs.clear();
        }

        let npm_bin = if cfg!(windows) { "npm.cmd" } else { "npm" };
        let mut child = Command::new(npm_bin)
            .args(["run", clean_script])
            .current_dir(&target_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("Failed to start '{npm_bin} run {clean_script}': {e}"))?;

        let pid = child.id();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let logs_out = Arc::clone(&self.logs);
        let status_out = Arc::clone(&self.status);
        if let Some(stream) = stdout {
            tokio::spawn(async move {
                let mut lines = BufReader::new(stream).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    record_preview_line(&logs_out, &status_out, &line);
                }
            });
        }
        let logs_err = Arc::clone(&self.logs);
        let status_err = Arc::clone(&self.status);
        if let Some(stream) = stderr {
            tokio::spawn(async move {
                let mut lines = BufReader::new(stream).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    record_preview_line(&logs_err, &status_err, &line);
                }
            });
        }

        if let Ok(mut c) = self.child.lock() {
            *c = Some(child);
        }
        if let Ok(mut st) = self.status.lock() {
            st.running = true;
            st.url = None;
            st.script = Some(clean_script.to_string());
            st.project_dir = target_dir.display().to_string();
            st.pid = pid;
        }
        Ok(self.status())
    }

    pub fn stop(&self) -> PreviewServerStatus {
        if let Ok(mut guard) = self.child.lock() {
            if let Some(mut child) = guard.take() {
                let _ = child.start_kill();
            }
        }
        if let Ok(mut st) = self.status.lock() {
            st.running = false;
            st.pid = None;
        }
        self.status()
    }
}

fn record_preview_line(
    logs: &Arc<Mutex<VecDeque<String>>>,
    status: &Arc<Mutex<PreviewServerStatus>>,
    line: &str,
) {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return;
    }
    // Strip basic ANSI escapes for readable UI logs.
    let clean = strip_ansi(trimmed);
    if let Ok(mut q) = logs.lock() {
        if q.len() >= 30 {
            q.pop_front();
        }
        q.push_back(clean.clone());
    }
    if let Some(url) = extract_local_url(&clean) {
        if let Ok(mut st) = status.lock() {
            if st.url.is_none() {
                st.url = Some(url);
            }
        }
    }
}

fn extract_local_url(text: &str) -> Option<String> {
    for token in text.split_whitespace() {
        let cleaned = token.trim_matches(|c: char| matches!(c, ',' | ';' | ')' | '(' | '"' | '\''));
        if (cleaned.starts_with("http://localhost:") || cleaned.starts_with("http://127.0.0.1:"))
            && validate_preview_url(cleaned, false).is_ok()
        {
            return Some(cleaned.to_string());
        }
    }
    None
}

fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.peek() == Some(&'[') {
            let _ = chars.next();
            while let Some(n) = chars.next() {
                if ('@'..='~').contains(&n) {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}
