//! Extension discovery (`extension.toml`), trust lifecycle enforcement,
//! tool/provider declarations, and kill-switch management.

use crate::error::ExtError;
use jin_security::{AuditEntry, ExtensionLifecycleManager, ExtensionRecord, ExtensionTrustState};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Tool declaration advertised inside an `extension.toml` manifest.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtensionToolSpec {
    /// Tool name exposed when the extension is trusted.
    pub name: String,
    /// Human-readable description.
    pub description: String,
    /// Optional executable command for external tool execution.
    #[serde(default)]
    pub command: Option<String>,
    /// JSON schema string or object encoded as TOML table.
    #[serde(default)]
    pub schema: Option<toml::Value>,
}

/// Provider declaration advertised inside an `extension.toml` manifest.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtensionProviderSpec {
    /// Provider identifier.
    pub id: String,
    /// Provider base URL.
    pub base_url: String,
    /// Default model identifier.
    pub default_model: String,
    /// Environment variable for authentication.
    #[serde(default)]
    pub api_key_env: String,
}

/// Parsed `extension.toml` manifest file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtensionManifest {
    /// Unique extension name.
    pub name: String,
    /// Semantic version string.
    pub version: String,
    /// Short description.
    #[serde(default)]
    pub description: String,
    /// Declared capability identifiers (e.g. `fs:read`, `net:http`).
    #[serde(default)]
    pub capabilities: Vec<String>,
    /// Optional tools contributed by this extension.
    #[serde(default)]
    pub tools: Vec<ExtensionToolSpec>,
    /// Optional LLM providers contributed by this extension.
    #[serde(default)]
    pub providers: Vec<ExtensionProviderSpec>,
    /// Optional UI theme name provided by this extension.
    #[serde(default)]
    pub theme: Option<String>,
}

/// Loaded extension record paired with its manifest and filesystem root.
#[derive(Debug, Clone)]
pub struct LoadedExtension {
    /// Parsed manifest.
    pub manifest: ExtensionManifest,
    /// Directory containing `extension.toml`.
    pub root_dir: PathBuf,
}

/// Manages extension discovery, trust transitions, kill-switch, and execution checks.
#[derive(Debug, Default)]
pub struct ExtensionManager {
    lifecycle: ExtensionLifecycleManager,
    extensions: HashMap<String, LoadedExtension>,
}

impl ExtensionManager {
    /// Creates an empty extension manager.
    pub fn new() -> Self {
        Self::default()
    }

    /// Discovers all subdirectories under `dir` containing an `extension.toml` manifest.
    pub fn discover_dir(&mut self, dir: &Path) -> Result<Vec<String>, ExtError> {
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut discovered = Vec::new();
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let manifest_path = path.join("extension.toml");
            if !manifest_path.is_file() {
                continue;
            }
            let name = self.register_manifest_file(&manifest_path)?;
            discovered.push(name);
        }
        discovered.sort();
        Ok(discovered)
    }

    /// Reads, validates, and registers a single `extension.toml` in the `Pending` state.
    pub fn register_manifest_file(&mut self, manifest_path: &Path) -> Result<String, ExtError> {
        let raw = std::fs::read_to_string(manifest_path)?;
        let manifest: ExtensionManifest = toml::from_str(&raw)?;
        if manifest.name.trim().is_empty() {
            return Err(ExtError::Extension(format!(
                "manifest {} has empty name",
                manifest_path.display()
            )));
        }
        let root_dir = manifest_path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        let name = manifest.name.clone();
        self.lifecycle.register(
            name.clone(),
            manifest.version.clone(),
            manifest.capabilities.clone(),
        );
        self.extensions.insert(
            name.clone(),
            LoadedExtension {
                manifest,
                root_dir,
            },
        );
        Ok(name)
    }

    /// Acknowledges a discovered (`Pending`) extension.
    pub fn acknowledge(&mut self, name: &str, reason: &str) -> Result<(), ExtError> {
        self.lifecycle.acknowledge(name, reason)?;
        Ok(())
    }

    /// Marks an `Acknowledged` extension as `Trusted`.
    pub fn trust(&mut self, name: &str, reason: &str) -> Result<(), ExtError> {
        self.lifecycle.trust(name, reason)?;
        Ok(())
    }

    /// Permanently disables an extension via kill-switch.
    pub fn kill(&mut self, name: &str, reason: &str) -> Result<(), ExtError> {
        self.lifecycle.kill(name, reason)?;
        Ok(())
    }

    /// Checks whether an extension is trusted before invoking its tools or providers.
    pub fn ensure_trusted(&self, name: &str) -> Result<(), ExtError> {
        self.lifecycle.ensure_trusted(name)?;
        Ok(())
    }

    /// Returns the lifecycle trust record for `name`.
    pub fn record(&self, name: &str) -> Option<&ExtensionRecord> {
        self.lifecycle.get(name)
    }

    /// Returns the manifest for `name`.
    pub fn manifest(&self, name: &str) -> Option<&ExtensionManifest> {
        self.extensions.get(name).map(|e| &e.manifest)
    }

    /// Returns all currently loaded extensions paired with their trust state.
    pub fn list(&self) -> Vec<(&LoadedExtension, ExtensionTrustState)> {
        let mut items: Vec<_> = self
            .extensions
            .values()
            .filter_map(|ext| {
                self.lifecycle
                    .get(&ext.manifest.name)
                    .map(|rec| (ext, rec.state))
            })
            .collect();
        items.sort_by(|a, b| a.0.manifest.name.cmp(&b.0.manifest.name));
        items
    }

    /// Returns all tool specifications from extensions in the `Trusted` state.
    pub fn trusted_tools(&self) -> Vec<(String, ExtensionToolSpec)> {
        let mut tools = Vec::new();
        for (ext, state) in self.list() {
            if state == ExtensionTrustState::Trusted {
                for spec in &ext.manifest.tools {
                    tools.push((ext.manifest.name.clone(), spec.clone()));
                }
            }
        }
        tools
    }

    /// Returns all provider specifications from extensions in the `Trusted` state.
    pub fn trusted_providers(&self) -> Vec<(String, ExtensionProviderSpec)> {
        let mut providers = Vec::new();
        for (ext, state) in self.list() {
            if state == ExtensionTrustState::Trusted {
                for spec in &ext.manifest.providers {
                    providers.push((ext.manifest.name.clone(), spec.clone()));
                }
            }
        }
        providers
    }

    /// Returns the immutable trust lifecycle audit log.
    pub fn audit_log(&self) -> &[AuditEntry] {
        self.lifecycle.audit_log()
    }
}
