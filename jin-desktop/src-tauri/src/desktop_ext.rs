//! Target-separated extension discovery for Jin Desktop (Tauri v2).
//!
//! - Desktop UI extensions live under `~/.jin/agent/desktop-extensions/`
//!   and are filtered with `ExtensionTarget::Desktop`.
//! - Terminal UI extensions live under `~/.jin/agent/extensions/`
//!   and are inspected read-only with `ExtensionTarget::Tui` so they never
//!   inject terminal widgets/chrome into the desktop workbench.
//! - Host-agnostic functional extensions (`[[tools]]`, `[[providers]]`)
//!   with `target = "both"` (or no UI section) are usable by both hosts.

use jin_core::JinConfig;
use jin_ext::{ExtensionManager, ExtensionTarget, ExtensionTrustStore};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct ExtensionSummary {
    pub name: String,
    pub version: String,
    pub description: String,
    pub target: String,
    pub trust_state: String,
    pub capabilities: Vec<String>,
    pub tools_count: usize,
    pub providers_count: usize,
    pub has_desktop_ui: bool,
    pub has_tui_ui: bool,
    pub source_dir: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SeparatedExtensionsReport {
    pub desktop_dir: String,
    pub terminal_dir: String,
    pub desktop_extensions: Vec<ExtensionSummary>,
    pub terminal_extensions: Vec<ExtensionSummary>,
    pub shared_functional: Vec<ExtensionSummary>,
}

fn load_trust_store() -> Option<ExtensionTrustStore> {
    let trust_path = JinConfig::default_home_dir().join("extensions_trust.toml");
    ExtensionTrustStore::load_from(&trust_path).ok()
}

fn collect_summaries(
    mgr: &ExtensionManager,
    source_dir: &str,
) -> Vec<ExtensionSummary> {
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

/// Discovers Desktop, Terminal, and shared functional extensions strictly separated by target.
pub fn discover_separated_extensions() -> SeparatedExtensionsReport {
    let desktop_dir = JinConfig::default_desktop_extensions_dir();
    let terminal_dir = JinConfig::default_extensions_dir();
    let trust = load_trust_store();

    let mut desk_mgr = ExtensionManager::new();
    let _ = desk_mgr.discover_dir_for_target(&desktop_dir, ExtensionTarget::Desktop);
    if let Some(ref store) = trust {
        store.apply_to(&mut desk_mgr);
    }

    let mut tui_mgr = ExtensionManager::new();
    let _ = tui_mgr.discover_dir_for_target(&terminal_dir, ExtensionTarget::Tui);
    if let Some(ref store) = trust {
        store.apply_to(&mut tui_mgr);
    }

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

    SeparatedExtensionsReport {
        desktop_dir: desktop_dir.display().to_string(),
        terminal_dir: terminal_dir.display().to_string(),
        desktop_extensions,
        terminal_extensions,
        shared_functional,
    }
}
