//! Target-separated extension discovery, trust lifecycle mutations, and safe
//! `[desktop]` runtime configuration loading for Jin Desktop.

use crate::types::{
    DesktopPanelRuntime, DesktopToolbarActionRuntime, DesktopUiRuntimeConfig, ExtensionSummary,
    ExtensionTrustAction, SeparatedExtensionsReport,
};
use jin_ext::{ExtensionManager, ExtensionTarget, ExtensionTrustStore};
use jin_security::ExtensionTrustState;
use std::path::{Component, Path, PathBuf};

const MAX_PANEL_HTML_BYTES: u64 = 256 * 1024;

pub fn desktop_extensions_dir(jin_home: &Path) -> PathBuf {
    jin_home.join("desktop-extensions")
}

pub fn terminal_extensions_dir(jin_home: &Path) -> PathBuf {
    jin_home.join("extensions")
}

pub fn trust_store_path(jin_home: &Path) -> PathBuf {
    jin_home.join("extensions_trust.toml")
}

fn load_trust_store(jin_home: &Path) -> ExtensionTrustStore {
    ExtensionTrustStore::load_from(&trust_store_path(jin_home)).unwrap_or_default()
}

fn is_valid_hex_color(val: &str) -> bool {
    let trimmed = val.trim();
    if !trimmed.starts_with('#') {
        return false;
    }
    let hex = &trimmed[1..];
    matches!(hex.len(), 3 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit())
}

fn is_safe_css_var(key: &str, val: &str) -> bool {
    if !key.starts_with("--jin-") || key.len() > 64 {
        return false;
    }
    if !key
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return false;
    }
    let v = val.trim();
    if v.is_empty() || v.len() > 120 {
        return false;
    }
    let lower = v.to_ascii_lowercase();
    !lower.contains("url(")
        && !lower.contains("expression(")
        && !v.contains([';', '{', '}', '<', '>', '\n', '\r'])
}

fn read_confined_panel_html(ext_root: &Path, entry_rel: &str) -> Option<String> {
    if entry_rel.trim().is_empty() || entry_rel.contains('\0') {
        return None;
    }
    let normalized = entry_rel.replace('\\', "/");
    let rel = Path::new(&normalized);
    if !matches!(
        rel.extension().and_then(|e| e.to_str()).map(|s| s.to_ascii_lowercase()).as_deref(),
        Some("html" | "htm")
    ) {
        return None;
    }
    for comp in rel.components() {
        match comp {
            Component::Normal(seg) if !seg.to_string_lossy().starts_with('.') => {}
            _ => return None,
        }
    }
    let full = ext_root.join(rel);
    let meta = std::fs::symlink_metadata(&full).ok()?;
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > MAX_PANEL_HTML_BYTES {
        return None;
    }
    let canon_root = std::fs::canonicalize(ext_root).ok()?;
    let canon_file = std::fs::canonicalize(&full).ok()?;
    if !canon_file.starts_with(&canon_root) {
        return None;
    }
    std::fs::read_to_string(&canon_file).ok()
}

fn collect_summaries(mgr: &ExtensionManager, source_dir: &str) -> Vec<ExtensionSummary> {
    mgr.list()
        .into_iter()
        .map(|(ext, state)| {
            let m = &ext.manifest;
            let eff = m.effective_target();
            ExtensionSummary {
                name: m.name.clone(),
                version: m.version.clone(),
                description: m.description.clone(),
                target: match eff {
                    ExtensionTarget::Tui => "tui".into(),
                    ExtensionTarget::Desktop => "desktop".into(),
                    ExtensionTarget::Both => "both".into(),
                },
                trust_state: format!("{state:?}").to_ascii_lowercase(),
                capabilities: m.capabilities.clone(),
                tools_count: m.tools.len(),
                providers_count: m.providers.len(),
                has_desktop_ui: m.has_desktop_surface(),
                has_tui_ui: m.has_tui_surface(),
                source_dir: source_dir.to_string(),
            }
        })
        .collect()
}

fn build_desktop_ui_runtime(desk_mgr: &ExtensionManager) -> DesktopUiRuntimeConfig {
    let mut cfg = DesktopUiRuntimeConfig::default();
    for (ext_name, spec) in desk_mgr.trusted_desktop_specs() {
        if let Some(ref color) = spec.accent_color {
            if is_valid_hex_color(color) {
                cfg.accent_color = Some(color.trim().to_string());
            }
        }
        if let Some(ref layout) = spec.preview_layout {
            if matches!(layout.as_str(), "split" | "expanded" | "hidden") {
                cfg.preview_layout = Some(layout.clone());
            }
        }
        for (k, v) in &spec.css_vars {
            if is_safe_css_var(k, v) {
                cfg.css_vars.insert(k.clone(), v.trim().to_string());
            }
        }
        let ext_root = desk_mgr.root_dir(&ext_name);
        for panel in &spec.dock_panels {
            let html_content = panel
                .entry
                .as_deref()
                .and_then(|entry| ext_root.as_deref().and_then(|r| read_confined_panel_html(r, entry)));
            cfg.dock_panels.push(DesktopPanelRuntime {
                extension_name: ext_name.clone(),
                id: panel.id.clone(),
                title: panel.title.clone(),
                zone: panel.zone.clone(),
                description: panel.description.clone(),
                entry_path: panel.entry.clone(),
                html_content,
            });
        }
        for action in &spec.toolbar_actions {
            cfg.toolbar_actions.push(DesktopToolbarActionRuntime {
                extension_name: ext_name.clone(),
                label: action.label.clone(),
                action: action.action.clone(),
                tooltip: action.tooltip.clone(),
            });
        }
    }
    cfg
}

/// Discovers Desktop, Terminal, and shared functional extensions strictly separated by target,
/// and returns safe runtime `[desktop]` UI specs from trusted desktop extensions.
pub fn discover_separated_extensions(jin_home: &Path) -> SeparatedExtensionsReport {
    let desktop_dir = desktop_extensions_dir(jin_home);
    let terminal_dir = terminal_extensions_dir(jin_home);
    let trust = load_trust_store(jin_home);

    let mut desk_mgr = ExtensionManager::new();
    let _ = desk_mgr.discover_dir_for_target(&desktop_dir, ExtensionTarget::Desktop);
    trust.apply_to(&mut desk_mgr);

    let mut tui_mgr = ExtensionManager::new();
    let _ = tui_mgr.discover_dir_for_target(&terminal_dir, ExtensionTarget::Tui);
    trust.apply_to(&mut tui_mgr);

    let mut desktop_extensions = Vec::new();
    let mut shared_functional = Vec::new();
    for item in collect_summaries(&desk_mgr, &desktop_dir.display().to_string()) {
        if item.target == "both" && !item.has_desktop_ui {
            shared_functional.push(item);
        } else {
            desktop_extensions.push(item);
        }
    }

    let mut terminal_extensions = Vec::new();
    for item in collect_summaries(&tui_mgr, &terminal_dir.display().to_string()) {
        if item.target == "both" && !item.has_tui_ui {
            if !shared_functional.iter().any(|s| s.name == item.name) {
                shared_functional.push(item);
            }
        } else {
            terminal_extensions.push(item);
        }
    }

    shared_functional.sort_by(|a, b| a.name.cmp(&b.name));
    let desktop_ui = build_desktop_ui_runtime(&desk_mgr);

    SeparatedExtensionsReport {
        desktop_dir: desktop_dir.display().to_string(),
        terminal_dir: terminal_dir.display().to_string(),
        desktop_extensions,
        terminal_extensions,
        shared_functional,
        desktop_ui,
    }
}

/// Applies a trust transition (`acknowledge`, `trust`, `kill`) to a discovered extension
/// and persists the updated `extensions_trust.toml` atomically with owner-only permissions.
pub fn apply_extension_trust(
    jin_home: &Path,
    name: &str,
    action: ExtensionTrustAction,
) -> Result<SeparatedExtensionsReport, String> {
    let clean_name = name.trim();
    if clean_name.is_empty() {
        return Err("Extension name cannot be empty.".into());
    }
    let desktop_dir = desktop_extensions_dir(jin_home);
    let terminal_dir = terminal_extensions_dir(jin_home);
    let mut store = load_trust_store(jin_home);

    let mut mgr = ExtensionManager::new();
    let _ = mgr.discover_dir_for_target(&desktop_dir, ExtensionTarget::Desktop);
    let _ = mgr.discover_dir_for_target(&terminal_dir, ExtensionTarget::Tui);
    store.apply_to(&mut mgr);

    if mgr.record(clean_name).is_none() {
        return Err(format!("Extension '{clean_name}' was not found."));
    }

    let transition_res = match action {
        ExtensionTrustAction::Acknowledge => mgr.acknowledge(clean_name, "acknowledged in Jin Desktop"),
        ExtensionTrustAction::Trust => {
            if mgr.record(clean_name).map(|r| r.state) == Some(ExtensionTrustState::Pending) {
                let _ = mgr.acknowledge(clean_name, "acknowledged prior to trust in Jin Desktop");
            }
            mgr.trust(clean_name, "trusted in Jin Desktop")
        }
        ExtensionTrustAction::Kill => mgr.kill(clean_name, "disabled in Jin Desktop"),
    };
    transition_res.map_err(|e| e.to_string())?;
    store.sync_from(&mgr, clean_name);
    store
        .save_to(&trust_store_path(jin_home))
        .map_err(|e| format!("Failed to save trust store: {e}"))?;

    Ok(discover_separated_extensions(jin_home))
}

/// Loads a target-filtered `ExtensionManager` containing trusted Desktop + shared functional extensions.
pub fn load_trusted_desktop_ext_manager(jin_home: &Path) -> ExtensionManager {
    let mut mgr = ExtensionManager::new();
    let _ = mgr.discover_dir_for_target(&desktop_extensions_dir(jin_home), ExtensionTarget::Desktop);
    let _ = mgr.discover_dir_for_target(&terminal_extensions_dir(jin_home), ExtensionTarget::Desktop);
    let trust = load_trust_store(jin_home);
    trust.apply_to(&mut mgr);
    mgr
}
