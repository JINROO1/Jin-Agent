//! Security helpers for Jin Desktop's embedded live project preview and workspace file reader.

use std::path::{Component, Path, PathBuf};

const MAX_FILE_PREVIEW_BYTES: u64 = 512 * 1024;
const ALLOWED_PREVIEW_HOSTS: &[&str] = &["localhost", "127.0.0.1", "[::1]"];

/// Validates a URL before loading it into the sandboxed desktop preview iframe.
/// Allows only `http://` and `https://` URLs pointing to local dev servers by default,
/// rejecting `javascript:`, `data:`, `file:`, and cloud link-local metadata endpoints.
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

/// Resolves a relative file path safely inside `root`, rejecting traversal, symlinks,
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
