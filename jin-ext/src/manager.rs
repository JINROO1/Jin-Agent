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
    /// Optional relative path to a `.wasm` module inside the extension directory.
    #[serde(default)]
    pub wasm_module: Option<String>,
    /// Optional exported function name inside `wasm_module` (defaults to `"run"`).
    #[serde(default)]
    pub wasm_export: Option<String>,
    /// Optional fuel/step quota for WASM execution (defaults to `1_000_000`).
    #[serde(default)]
    pub wasm_fuel: Option<u64>,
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

/// Runtime UI target for an extension manifest.
///
/// Functional-only extensions (`[[tools]]`, `[[providers]]`) default to `Both`
/// when `target` is omitted. Extensions that declare terminal UI surfaces
/// (`[ui]`, `[[widgets]]`, `[[touch_buttons]]`, `[[panels]]`, `[[commands]]`,
/// `[[keybindings]]`, `[[themes]]`) default to `Tui` so they never leak into
/// Jin Desktop (Tauri v2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExtensionTarget {
    /// Terminal UI extension (`jin-tui`, `~/.jin/agent/extensions/`).
    Tui,
    /// Desktop UI extension (`jin-desktop`, `~/.jin/agent/desktop-extensions/`).
    Desktop,
    /// Host-agnostic functional extension (`[[tools]]`, `[[providers]]`).
    Both,
}

impl ExtensionTarget {
    /// Returns true if an extension targeting `self` should load on `host`.
    pub fn matches_host(self, host: ExtensionTarget) -> bool {
        match (self, host) {
            (ExtensionTarget::Both, _) | (_, ExtensionTarget::Both) => true,
            (a, b) => a == b,
        }
    }
}

/// Declarative desktop-only UI extension surface (`[desktop]` in `extension.toml`).
/// Kept intentionally separate from terminal `[ui]`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DesktopUiExtensionSpec {
    /// Optional accent color override (`#RRGGBB`) for Jin Desktop.
    #[serde(default)]
    pub accent_color: Option<String>,
    /// Optional CSS custom property overrides (`--jin-*` variables only).
    #[serde(default)]
    pub css_vars: HashMap<String, String>,
    /// Optional custom dockable panel entries exposed in the desktop sidebar/workbench.
    #[serde(default)]
    pub dock_panels: Vec<DesktopDockPanelSpec>,
    /// Optional toolbar action buttons added to the desktop workspace bar.
    #[serde(default)]
    pub toolbar_actions: Vec<DesktopToolbarActionSpec>,
    /// Optional preferred desktop preview layout: `"split"`, `"expanded"`, or `"hidden"`.
    #[serde(default)]
    pub preview_layout: Option<String>,
}

/// Dockable panel descriptor for desktop-only extensions (`[[desktop.dock_panels]]`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopDockPanelSpec {
    /// Unique panel identifier.
    pub id: String,
    /// Human-readable title displayed in the desktop UI.
    pub title: String,
    /// Target zone: `"inspector"`, `"drawer"`, or `"preview_tab"`.
    #[serde(default = "default_desktop_zone")]
    pub zone: String,
    /// Relative entry HTML/path inside the extension directory (confined on load).
    #[serde(default)]
    pub entry: Option<String>,
    /// Short description shown in Desktop Extensions manager.
    #[serde(default)]
    pub description: String,
}

fn default_desktop_zone() -> String { "inspector".into() }

/// Desktop toolbar button descriptor (`[[desktop.toolbar_actions]]`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesktopToolbarActionSpec {
    /// Short button label.
    pub label: String,
    /// Action command or panel ID triggered when clicked.
    pub action: String,
    /// Optional tooltip description.
    #[serde(default)]
    pub tooltip: String,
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
    /// Optional explicit runtime target (`"tui"`, `"desktop"`, or `"both"`).
    /// Defaults to `"tui"` when any terminal UI section is declared, `"desktop"`
    /// when `[desktop]` is declared, or `"both"` for functional-only manifests.
    #[serde(default)]
    pub target: Option<ExtensionTarget>,
    /// Declared capability identifiers (e.g. `fs:read`, `net:http`).
    #[serde(default)]
    pub capabilities: Vec<String>,
    /// Optional tools contributed by this extension.
    #[serde(default)]
    pub tools: Vec<ExtensionToolSpec>,
    /// Optional LLM providers contributed by this extension.
    #[serde(default)]
    pub providers: Vec<ExtensionProviderSpec>,
    /// Optional UI theme name or relative TOML theme file provided by this extension (TUI).
    #[serde(default)]
    pub theme: Option<String>,
    /// Optional custom UI theme palettes contributed by this extension (TUI).
    #[serde(default)]
    pub themes: Vec<ExtensionThemeSpec>,
    /// Optional interactive UI panels/modals contributed by this extension (TUI).
    #[serde(default)]
    pub panels: Vec<ExtensionPanelSpec>,
    /// Optional custom slash commands contributed by this extension (`[[commands]]`, TUI).
    #[serde(default)]
    pub commands: Vec<ExtensionCommandSpec>,
    /// Optional custom UI widgets injected into header, sidebar, welcome, footer, or status_bar (`[[widgets]]`, TUI).
    #[serde(default)]
    pub widgets: Vec<ExtensionWidgetSpec>,
    /// Optional quick-action touch bar buttons (`[[touch_buttons]]`, TUI).
    #[serde(default)]
    pub touch_buttons: Vec<ExtensionTouchButtonSpec>,
    /// Optional global TUI keybindings bound to slash commands (`[[keybindings]]`, TUI).
    #[serde(default)]
    pub keybindings: Vec<ExtensionKeybindingSpec>,
    /// Optional TUI chrome, layout, and modal overrides (`[ui]`, TUI only).
    #[serde(default)]
    pub ui: Option<ExtensionUiConfigSpec>,
    /// Optional Desktop UI extension settings (`[desktop]`, Jin Desktop / Tauri v2 only).
    #[serde(default)]
    pub desktop: Option<DesktopUiExtensionSpec>,
}

impl ExtensionManifest {
    /// Returns true if the manifest declares any terminal UI (`jin-tui`) surface.
    pub fn has_tui_surface(&self) -> bool {
        self.ui.is_some()
            || self.theme.is_some()
            || !self.themes.is_empty()
            || !self.panels.is_empty()
            || !self.commands.is_empty()
            || !self.widgets.is_empty()
            || !self.touch_buttons.is_empty()
            || !self.keybindings.is_empty()
    }

    /// Returns true if the manifest declares any desktop UI (`jin-desktop`) surface.
    pub fn has_desktop_surface(&self) -> bool {
        self.desktop.is_some()
    }

    /// Resolves the effective runtime target without mixing TUI and Desktop UI extensions.
    pub fn effective_target(&self) -> ExtensionTarget {
        if let Some(explicit) = self.target {
            return explicit;
        }
        match (self.has_tui_surface(), self.has_desktop_surface()) {
            (true, false) => ExtensionTarget::Tui,
            (false, true) => ExtensionTarget::Desktop,
            (true, true) => ExtensionTarget::Both,
            (false, false) => ExtensionTarget::Both,
        }
    }
}

/// Custom UI theme palette declared in `extension.toml` (`[[themes]]`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtensionThemeSpec {
    /// Theme identifier (selectable via `/theme` and `/theme <name>`).
    pub name: String,
    /// Optional human-readable description shown inside `/theme`.
    #[serde(default)]
    pub description: String,
    /// Main background hex color (e.g. `#0b0f14`).
    #[serde(default = "default_hex_bg")]
    pub bg: String,
    /// Panel/modal background hex color.
    #[serde(default = "default_hex_panel")]
    pub panel_bg: String,
    /// Inactive border hex color.
    #[serde(default = "default_hex_border")]
    pub border: String,
    /// Focused border hex color.
    #[serde(default = "default_hex_accent")]
    pub border_focused: String,
    /// Primary accent hex color.
    #[serde(default = "default_hex_accent")]
    pub accent: String,
    /// Secondary accent hex color.
    #[serde(default = "default_hex_accent_alt")]
    pub accent_alt: String,
    /// Primary foreground text hex color.
    #[serde(default = "default_hex_fg")]
    pub fg: String,
    /// Muted/secondary text hex color.
    #[serde(default = "default_hex_muted")]
    pub muted: String,
    /// Success/ok hex color.
    #[serde(default = "default_hex_ok")]
    pub tool_ok: String,
    /// Error hex color.
    #[serde(default = "default_hex_err")]
    pub tool_err: String,
    /// Thinking/reasoning accent hex color.
    #[serde(default = "default_hex_thinking")]
    pub thinking: String,
    /// User message card background hex color.
    #[serde(default = "default_hex_user_bg")]
    pub user_bg: String,
}

fn default_hex_bg() -> String { "#0b0f14".into() }
fn default_hex_panel() -> String { "#10161e".into() }
fn default_hex_border() -> String { "#2a3848".into() }
fn default_hex_accent() -> String { "#38d39f".into() }
fn default_hex_accent_alt() -> String { "#56b6f5".into() }
fn default_hex_fg() -> String { "#dce6f0".into() }
fn default_hex_muted() -> String { "#6e8094".into() }
fn default_hex_ok() -> String { "#5cd68a".into() }
fn default_hex_err() -> String { "#f06666".into() }
fn default_hex_thinking() -> String { "#af91eb".into() }
fn default_hex_user_bg() -> String { "#111a26".into() }

/// Custom UI panel/modal declaration in `extension.toml` (`[[panels]]`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtensionPanelSpec {
    /// Unique panel identifier (opened via `/ext panel <id>`).
    pub id: String,
    /// Modal header title.
    pub title: String,
    /// Optional description shown in listings.
    #[serde(default)]
    pub description: String,
    /// Shell command executed to generate Markdown/text content for the panel.
    #[serde(default)]
    pub command: Option<String>,
    /// Optional WASM module executed to generate panel content.
    #[serde(default)]
    pub wasm_module: Option<String>,
    /// Optional WASM exported function (defaults to `"run"`).
    #[serde(default)]
    pub wasm_export: Option<String>,
}

/// Custom TUI slash command declared in `extension.toml` (`[[commands]]`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtensionCommandSpec {
    /// Slash command name (with or without leading `/`, e.g. `/deploy`).
    pub name: String,
    /// Short description shown in autocomplete and Command Palette.
    #[serde(default)]
    pub description: String,
    /// Shell command to execute when invoked.
    #[serde(default)]
    pub command: Option<String>,
    /// Optional WASM module to execute when invoked.
    #[serde(default)]
    pub wasm_module: Option<String>,
    /// Optional WASM exported function (defaults to `"run"`).
    #[serde(default)]
    pub wasm_export: Option<String>,
    /// Optional extension panel ID to open when invoked.
    #[serde(default)]
    pub open_panel: Option<String>,
    /// How command output is displayed: `"note"` (default), `"toast"`, `"panel"`, or `"prompt"`.
    #[serde(default = "default_output_mode")]
    pub output_mode: String,
}

fn default_output_mode() -> String { "note".into() }

/// Custom UI widget placed into a TUI layout slot (`[[widgets]]`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtensionWidgetSpec {
    /// Unique widget identifier.
    pub id: String,
    /// Target UI slot: `"header"`, `"sidebar"`, `"welcome"`, `"footer"`, or `"status_bar"`.
    pub slot: String,
    /// Optional heading label.
    #[serde(default)]
    pub title: Option<String>,
    /// Static template text supporting `{provider}`, `{model}`, `{branch}`, `{tokens}`, `{workdir}`, `{theme}`, `{lang}`.
    #[serde(default)]
    pub text: String,
    /// Optional shell command producing dynamic widget text.
    #[serde(default)]
    pub command: Option<String>,
    /// Optional WASM module producing dynamic widget text.
    #[serde(default)]
    pub wasm_module: Option<String>,
    /// Optional WASM exported function (defaults to `"run"`).
    #[serde(default)]
    pub wasm_export: Option<String>,
    /// Optional hex accent color (`#RRGGBB`).
    #[serde(default)]
    pub color: Option<String>,
    /// Relative sort order within the slot.
    #[serde(default)]
    pub order: i32,
}

/// Custom touch-bar button declared in `extension.toml` (`[[touch_buttons]]`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtensionTouchButtonSpec {
    /// Short button label (e.g. `[Build]`).
    pub label: String,
    /// Slash command executed on click/tap (e.g. `/ext panel dash`).
    pub command: String,
    /// Optional hex accent color (`#RRGGBB`).
    #[serde(default)]
    pub color: Option<String>,
}

/// Custom global keybinding declared in `extension.toml` (`[[keybindings]]`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtensionKeybindingSpec {
    /// Key chord string (e.g. `Ctrl+B`, `Alt+D`, `F5`).
    pub key: String,
    /// Slash command executed when pressed.
    pub command: String,
    /// Description shown in `/help`.
    #[serde(default)]
    pub description: String,
}

/// Global TUI chrome, layout, and native modal customization (`[ui]`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ExtensionUiConfigSpec {
    /// Override brand title in header & welcome screen.
    #[serde(default)]
    pub brand_title: Option<String>,
    /// Override hint line on the welcome screen.
    #[serde(default)]
    pub welcome_subtitle: Option<String>,
    /// Override prompt input placeholder text.
    #[serde(default)]
    pub input_placeholder: Option<String>,
    /// Override idle `"READY"` status label in header.
    #[serde(default)]
    pub status_ready: Option<String>,
    /// Header position: `"top"`, `"bottom"`, or `"hidden"`.
    #[serde(default)]
    pub header_position: Option<String>,
    /// Inspector sidebar position: `"right"` or `"left"`.
    #[serde(default)]
    pub sidebar_position: Option<String>,
    /// Prompt input bar position: `"bottom"` or `"top"`.
    #[serde(default)]
    pub input_position: Option<String>,
    /// Hide the default welcome block so extension `welcome` widgets own the screen.
    #[serde(default)]
    pub hide_default_welcome: bool,
    /// Override titles of native modals keyed by modal name (`help`, `palette`, `provider`, `model`, `theme`, `agent`, `agents`, `diff`, `tree`, `tools_ext`, `login`, `doctor`, `pins`, `templates`, `copy`, `ask`, `plan`, `approval`, `confirm`, `ext_panel`).
    #[serde(default)]
    pub modal_title_overrides: HashMap<String, String>,
    /// Optional status/footer banner injected into native modals.
    #[serde(default)]
    pub modal_footer_banner: Option<String>,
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

    /// Discovers only extensions whose `effective_target()` matches `host_target`
    /// (keeping terminal UI extensions out of desktop and desktop UI extensions out of TUI).
    pub fn discover_dir_for_target(
        &mut self,
        dir: &Path,
        host_target: ExtensionTarget,
    ) -> Result<Vec<String>, ExtError> {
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
            let raw = std::fs::read_to_string(&manifest_path)?;
            let manifest: ExtensionManifest = toml::from_str(&raw)?;
            if !manifest.effective_target().matches_host(host_target) {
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

    /// Returns the filesystem root directory of a loaded extension.
    pub fn root_dir(&self, name: &str) -> Option<PathBuf> {
        self.extensions.get(name).map(|e| e.root_dir.clone())
    }

    /// Returns all theme specifications from extensions in the `Trusted` state.
    /// Supports both inline `[[themes]]` entries and legacy `theme = "file.toml"` paths.
    pub fn trusted_themes(&self) -> Vec<(String, ExtensionThemeSpec)> {
        let mut themes = Vec::new();
        for (ext, state) in self.list() {
            if state != ExtensionTrustState::Trusted {
                continue;
            }
            for spec in &ext.manifest.themes {
                themes.push((ext.manifest.name.clone(), spec.clone()));
            }
            if let Some(ref rel) = ext.manifest.theme {
                if rel.ends_with(".toml") && !rel.contains("..") {
                    let path = ext.root_dir.join(rel);
                    if let Ok(raw) = std::fs::read_to_string(&path) {
                        if let Ok(spec) = toml::from_str::<ExtensionThemeSpec>(&raw) {
                            themes.push((ext.manifest.name.clone(), spec));
                        }
                    }
                }
            }
        }
        themes
    }

    /// Returns all panel specifications from extensions in the `Trusted` state.
    pub fn trusted_panels(&self) -> Vec<(String, ExtensionPanelSpec)> {
        let mut panels = Vec::new();
        for (ext, state) in self.list() {
            if state == ExtensionTrustState::Trusted {
                for spec in &ext.manifest.panels {
                    panels.push((ext.manifest.name.clone(), spec.clone()));
                }
            }
        }
        panels
    }

    /// Returns all custom slash commands from extensions in the `Trusted` state.
    pub fn trusted_commands(&self) -> Vec<(String, ExtensionCommandSpec)> {
        let mut cmds = Vec::new();
        for (ext, state) in self.list() {
            if state == ExtensionTrustState::Trusted {
                for spec in &ext.manifest.commands {
                    cmds.push((ext.manifest.name.clone(), spec.clone()));
                }
            }
        }
        cmds
    }

    /// Returns all UI widgets from extensions in the `Trusted` state sorted by `order`.
    pub fn trusted_widgets(&self) -> Vec<(String, ExtensionWidgetSpec)> {
        let mut widgets = Vec::new();
        for (ext, state) in self.list() {
            if state == ExtensionTrustState::Trusted {
                for spec in &ext.manifest.widgets {
                    widgets.push((ext.manifest.name.clone(), spec.clone()));
                }
            }
        }
        widgets.sort_by_key(|(_, w)| w.order);
        widgets
    }

    /// Returns all touch-bar buttons from extensions in the `Trusted` state.
    pub fn trusted_touch_buttons(&self) -> Vec<(String, ExtensionTouchButtonSpec)> {
        let mut btns = Vec::new();
        for (ext, state) in self.list() {
            if state == ExtensionTrustState::Trusted {
                for spec in &ext.manifest.touch_buttons {
                    btns.push((ext.manifest.name.clone(), spec.clone()));
                }
            }
        }
        btns
    }

    /// Returns all global keybindings from extensions in the `Trusted` state.
    pub fn trusted_keybindings(&self) -> Vec<(String, ExtensionKeybindingSpec)> {
        let mut keys = Vec::new();
        for (ext, state) in self.list() {
            if state == ExtensionTrustState::Trusted {
                for spec in &ext.manifest.keybindings {
                    keys.push((ext.manifest.name.clone(), spec.clone()));
                }
            }
        }
        keys
    }

    /// Merges `[ui]` chrome/layout/modal overrides across all `Trusted` extensions.
    pub fn merged_ui_config(&self) -> ExtensionUiConfigSpec {
        let mut out = ExtensionUiConfigSpec::default();
        for (ext, state) in self.list() {
            if state != ExtensionTrustState::Trusted {
                continue;
            }
            let Some(ref ui) = ext.manifest.ui else {
                continue;
            };
            if ui.brand_title.is_some() { out.brand_title = ui.brand_title.clone(); }
            if ui.welcome_subtitle.is_some() { out.welcome_subtitle = ui.welcome_subtitle.clone(); }
            if ui.input_placeholder.is_some() { out.input_placeholder = ui.input_placeholder.clone(); }
            if ui.status_ready.is_some() { out.status_ready = ui.status_ready.clone(); }
            if ui.header_position.is_some() { out.header_position = ui.header_position.clone(); }
            if ui.sidebar_position.is_some() { out.sidebar_position = ui.sidebar_position.clone(); }
            if ui.input_position.is_some() { out.input_position = ui.input_position.clone(); }
            if ui.hide_default_welcome { out.hide_default_welcome = true; }
            for (k, v) in &ui.modal_title_overrides {
                out.modal_title_overrides.insert(k.to_ascii_lowercase(), v.clone());
            }
            if ui.modal_footer_banner.is_some() {
                out.modal_footer_banner = ui.modal_footer_banner.clone();
            }
        }
        out
    }

    /// Returns all trusted extensions compatible with `host_target` (never mixing
    /// TUI-only and Desktop-only UI extensions).
    pub fn trusted_for_target(&self, host_target: ExtensionTarget) -> Vec<(&LoadedExtension, ExtensionTrustState)> {
        self.list()
            .into_iter()
            .filter(|(ext, state)| {
                *state == ExtensionTrustState::Trusted
                    && ext.manifest.effective_target().matches_host(host_target)
            })
            .collect()
    }

    /// Returns all trusted Desktop UI specs (`[desktop]`) from extensions targeting `Desktop` or `Both`.
    pub fn trusted_desktop_specs(&self) -> Vec<(String, DesktopUiExtensionSpec)> {
        self.trusted_for_target(ExtensionTarget::Desktop)
            .into_iter()
            .filter_map(|(ext, _)| {
                ext.manifest
                    .desktop
                    .as_ref()
                    .map(|spec| (ext.manifest.name.clone(), spec.clone()))
            })
            .collect()
    }

    /// Returns the immutable trust lifecycle audit log.
    pub fn audit_log(&self) -> &[AuditEntry] {
        self.lifecycle.audit_log()
    }
}
