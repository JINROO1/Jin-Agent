//! Typed Tauri v2 IPC commands connecting the React desktop frontend to Jin Agent's Rust crates.

use crate::desktop_ext::{discover_separated_extensions, SeparatedExtensionsReport};
use crate::preview_server::{resolve_confined_file, validate_preview_url as check_preview_url};
use crate::DesktopState;
use jin_core::{builtin_provider_presets, get_embedded_doc, list_embedded_docs, walk_workspace_files};
use serde::Serialize;
use std::path::PathBuf;
use tauri::State;

#[derive(Debug, Clone, Serialize)]
pub struct WorkspaceFileEntry {
    pub path: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct CrateSummary {
    pub name: String,
    pub files: usize,
    pub rs_files: usize,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorkspaceSummary {
    pub name: String,
    pub version: String,
    pub root: String,
    pub crates: Vec<CrateSummary>,
    pub total_files: usize,
    pub rust_files: usize,
    pub files: Vec<WorkspaceFileEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileContentResponse {
    pub path: String,
    pub bytes: u64,
    pub content: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DocMeta {
    pub path: String,
    pub alias: String,
    pub title: String,
    pub bytes: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProviderSummary {
    pub id: String,
    pub display_name: String,
    pub protocol: String,
    pub default_model: String,
    pub base_url: String,
}

#[tauri::command]
pub fn get_workspace_summary(state: State<'_, DesktopState>) -> Result<WorkspaceSummary, String> {
    let root = state
        .workspace_root
        .read()
        .map_err(|_| "workspace lock poisoned".to_string())?
        .clone();
    let rel_files = walk_workspace_files(&root, 400);
    let mut files = Vec::new();
    let mut rust_files = 0usize;
    for rel in rel_files {
        let full = root.join(&rel);
        let bytes = std::fs::metadata(&full).map(|m| m.len()).unwrap_or(0);
        if rel.ends_with(".rs") {
            rust_files += 1;
        }
        files.push(WorkspaceFileEntry { path: rel, bytes });
    }
    let known_crates = [
        "jin-security",
        "jin-subagent",
        "jin-core",
        "jin-ext",
        "jin-rpc",
        "jin-sdk",
        "jin-tui",
        "jin-cli",
        "jin-desktop",
    ];
    let mut crates = Vec::new();
    for name in known_crates {
        let matched: Vec<_> = files
            .iter()
            .filter(|f| f.path.starts_with(&format!("{name}/")))
            .collect();
        if !matched.is_empty() {
            crates.push(CrateSummary {
                name: name.to_string(),
                files: matched.len(),
                rs_files: matched.iter().filter(|f| f.path.ends_with(".rs")).count(),
                bytes: matched.iter().map(|f| f.bytes).sum(),
            });
        }
    }
    Ok(WorkspaceSummary {
        name: "Jin Agent".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        root: root.display().to_string(),
        crates,
        total_files: files.len(),
        rust_files,
        files,
    })
}

#[tauri::command]
pub fn read_workspace_file(
    path: String,
    state: State<'_, DesktopState>,
) -> Result<FileContentResponse, String> {
    let root = state
        .workspace_root
        .read()
        .map_err(|_| "workspace lock poisoned".to_string())?
        .clone();
    let (resolved, bytes) = resolve_confined_file(&root, &path)?;
    let content = std::fs::read_to_string(&resolved)
        .map_err(|_| "File is not valid UTF-8 text.".to_string())?;
    Ok(FileContentResponse {
        path,
        bytes,
        content,
    })
}

#[tauri::command]
pub fn list_docs() -> Vec<DocMeta> {
    list_embedded_docs()
        .iter()
        .map(|d| DocMeta {
            path: d.path.into(),
            alias: d.alias.into(),
            title: d.title.into(),
            bytes: d.content.len(),
        })
        .collect()
}

#[tauri::command]
pub fn read_doc(key: String) -> Result<String, String> {
    get_embedded_doc(&key)
        .map(|d| d.content.to_string())
        .ok_or_else(|| format!("Unknown embedded doc '{key}'."))
}

#[tauri::command]
pub fn list_extensions_separated() -> SeparatedExtensionsReport {
    discover_separated_extensions()
}

#[tauri::command]
pub fn list_providers() -> Vec<ProviderSummary> {
    builtin_provider_presets()
        .into_iter()
        .map(|p| ProviderSummary {
            id: p.id,
            display_name: p.display_name,
            protocol: format!("{:?}", p.protocol),
            default_model: p.default_model,
            base_url: p.base_url,
        })
        .collect()
}

#[tauri::command]
pub fn validate_preview_url(url: String, allow_remote_https: bool) -> Result<String, String> {
    check_preview_url(&url, allow_remote_https)
}

#[tauri::command]
pub fn set_workspace_root(path: String, state: State<'_, DesktopState>) -> Result<String, String> {
    let canonical = std::fs::canonicalize(PathBuf::from(path.trim()))
        .map_err(|_| "Selected folder does not exist.".to_string())?;
    if !canonical.is_dir() {
        return Err("Selected path must be a directory.".into());
    }
    let mut guard = state
        .workspace_root
        .write()
        .map_err(|_| "workspace lock poisoned".to_string())?;
    *guard = canonical.clone();
    Ok(canonical.display().to_string())
}
