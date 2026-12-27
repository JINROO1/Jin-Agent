//! Embedded `jin-bansos` extension package assets bundled directly inside the
//! `jin` binary, enabling one-command installation (`jin bansos install`,
//! `jin extensions install jin-bansos`, or `/bansos install` in the TUI).

use crate::bansos::core::{DEFAULT_KILO_FALLBACK_MODEL, DEFAULT_PORT, HOST};
use crate::bansos::relay::{VERCEL_RELAY_WORKER, build_cloudflare_relay_worker};
use crate::config::{JinConfig, ModelCompatFlags, ProviderPreset, ProviderProtocol};
use jin_security::{compute_dir_sha256, ExtensionTrustState};
use std::path::{Path, PathBuf};

/// Extension identifier used in `~/.jin/agent/extensions/jin-bansos` and `extensions_trust.toml`.
pub const BANSOS_EXTENSION_NAME: &str = "jin-bansos";

/// Bundled `extension.toml` manifest written into `~/.jin/agent/extensions/jin-bansos/extension.toml`.
pub const BANSOS_EXTENSION_TOML: &str = r#"name = "jin-bansos"
version = "0.9.5"
description = "Keyless free OpenCode Zen & KiloCode proxy, Cloudflare/Vercel relays, and WARP /64 IPv6 hop (pure-Rust rewrite of pi-bansos)"
capabilities = ["net:http", "net:proxy", "fs:state", "process:warp"]

[[providers]]
id = "bansos"
base_url = "http://127.0.0.1:18080/v1"
default_model = "kilo-auto/free"
api_key_env = ""

[[tools]]
name = "bansos_status"
description = "Inspect jin-bansos proxy, relay pool, WARP /64 hop status, and active free models."

[[tools]]
name = "bansos_models"
description = "List or refresh live OpenCode Zen and KiloCode free models served by jin-bansos."

[[tools]]
name = "bansos_relay"
description = "Manage jin-bansos relay URLs (list, enable, disable, add, use, remove, deploy)."

[[tools]]
name = "bansos_warp"
description = "Manage jin-bansos WARP /64 IPv6 WireGuard egress (setup, on, off, hop, proactive, status)."

[[tools]]
name = "bansos_proxy"
description = "Start/inspect the jin-bansos local OpenAI-compatible loopback proxy and view recent debug logs."
"#;

/// Bundled `SKILL.md` installed alongside the extension and in `~/.jin/agent/skills/jin-bansos/SKILL.md`.
pub const BANSOS_EXTENSION_SKILL: &str = r#"---
name: jin-bansos
description: Use jin-bansos keyless free models (OpenCode Zen + KiloCode gateway), cloud relays, and WARP /64 IPv6 rotation.
tags: [bansos, free-models, opencode, kilocode, relay, warp]
---

# jin-bansos

`jin-bansos` is the built-in pure-Rust successor to `pi-bansos`, providing keyless
free inference across OpenCode Zen / Inference and KiloCode free models through a
loopback OpenAI-compatible proxy (`http://127.0.0.1:18080/v1`).

## Commands
- CLI: `jin bansos status | on | off | models | warp | deploy | use | remove | install | uninstall`
- TUI: `/bansos status | on | off | warp ... | deploy ... | refresh-models | install`
- Provider selection: `/provider bansos` or `jin --provider bansos --model kilo-auto/free`

## Tools (when extension `jin-bansos` is trusted)
- `bansos_status` — inspect relay/WARP/proxy/model health
- `bansos_models` — list/refresh curated & live free models
- `bansos_relay` — inspect/toggle/use/add/remove relays or check status
- `bansos_warp` — setup/on/off/hop/status for WARP `/64` IPv6 rotation
- `bansos_proxy` — start loopback proxy on demand & read recent logs
"#;

/// Bundled `README.md` written into the installed extension directory.
pub const BANSOS_EXTENSION_README: &str = r#"# jin-bansos

Pure-Rust port of `pi-bansos@0.9.5` bundled natively inside the `jin` binary.

## Highlights
- Zero API key required: serves OpenCode Zen (`big-pickle`, `gpt-5-nano`, `nemotron-3-super-free`, `minimax-m2.5-free`, `mimo-v2-*-free`, `muse-spark-*`) and KiloCode (`kilo-auto/free`, `qwen/qwen3.6-plus:free`, `deepseek/deepseek-r1:free`, etc.).
- Automatic KiloCode free fallback when OpenCode hits daily free limits.
- Built-in rolling relay failover + one-command hardened Cloudflare Workers (`x-relay-auth`) & Vercel Edge deployers.
- Built-in WARP `/64` IPv6 egress rotation (`wgcf` + `wireproxy` with SHA-256 verification and UTC-day spent-block tracking).
- Compatible with OpenCode v3 wire headers, session burn/rotation, tool-gate aliasing, and `<env>` prompt shaping.
"#;

/// Result returned when installing the embedded `jin-bansos` extension onto disk.
#[derive(Debug, Clone)]
pub struct BansosInstallReport {
    /// Target directory (`~/.jin/agent/extensions/jin-bansos`).
    pub dest_dir: PathBuf,
    /// SHA-256 digest of the installed extension directory.
    pub sha256: String,
    /// Whether the extension was marked `Trusted` in `extensions_trust.toml`.
    pub trusted: bool,
    /// Whether the `bansos` custom provider was registered in `config.toml`.
    pub provider_registered: bool,
}

/// Default provider preset representing `jin-bansos`.
pub fn default_bansos_provider_preset() -> ProviderPreset {
    ProviderPreset {
        id: "bansos".to_string(),
        display_name: "Bansos Free (OpenCode + KiloCode)".to_string(),
        protocol: ProviderProtocol::OpenAiCompat,
        base_url: format!("http://{HOST}:{DEFAULT_PORT}/v1"),
        default_model: DEFAULT_KILO_FALLBACK_MODEL.to_string(),
        api_key_env: String::new(),
        compat: ModelCompatFlags {
            supports_mid_convo_effort: false,
            vllm_priority: None,
            supports_thinking: true,
            supports_vision: true,
            supports_tool_calls: true,
            max_context_tokens: 256_000,
        },
    }
}

/// Installs the bundled `jin-bansos` extension files into `~/.jin/agent`, trusts it
/// (when `trust == true`), and registers the `bansos` provider in `config.toml`.
pub fn install_embedded_extension(trust: bool) -> Result<BansosInstallReport, String> {
    let home = JinConfig::default_home_dir();
    let cfg_path = JinConfig::default_config_path();
    install_embedded_extension_at(&home, Some(&cfg_path), trust)
}

/// Installs the bundled `jin-bansos` extension files under an explicit `home_dir`.
pub fn install_embedded_extension_at(
    home_dir: &Path,
    config_path: Option<&Path>,
    trust: bool,
) -> Result<BansosInstallReport, String> {
    let ext_dir = home_dir.join("extensions").join(BANSOS_EXTENSION_NAME);
    let templates_dir = ext_dir.join("templates");
    std::fs::create_dir_all(&templates_dir).map_err(|e| e.to_string())?;

    std::fs::write(ext_dir.join("extension.toml"), BANSOS_EXTENSION_TOML)
        .map_err(|e| e.to_string())?;
    std::fs::write(ext_dir.join("README.md"), BANSOS_EXTENSION_README)
        .map_err(|e| e.to_string())?;
    std::fs::write(ext_dir.join("SKILL.md"), BANSOS_EXTENSION_SKILL)
        .map_err(|e| e.to_string())?;
    std::fs::write(templates_dir.join("vercel-relay.js"), VERCEL_RELAY_WORKER)
        .map_err(|e| e.to_string())?;
    std::fs::write(
        templates_dir.join("cloudflare-worker.js"),
        build_cloudflare_relay_worker("REPLACE_WITH_RELAY_AUTH"),
    )
    .map_err(|e| e.to_string())?;

    // Also install SKILL.md under ~/.jin/agent/skills/jin-bansos for SkillLoader discovery.
    let skill_dir = home_dir.join("skills").join(BANSOS_EXTENSION_NAME);
    if std::fs::create_dir_all(&skill_dir).is_ok() {
        let _ = std::fs::write(skill_dir.join("SKILL.md"), BANSOS_EXTENSION_SKILL);
    }

    let sha256 = compute_dir_sha256(&ext_dir).map_err(|e| e.to_string())?;

    let mut trusted = false;
    if trust {
        set_extension_trust_in_file(
            &home_dir.join("extensions_trust.toml"),
            BANSOS_EXTENSION_NAME,
            ExtensionTrustState::Trusted,
        )?;
        trusted = true;
    }

    let mut provider_registered = false;
    if let Some(cfg_p) = config_path {
        let mut cfg = JinConfig::load_from(cfg_p).map_err(|e| e.to_string())?;
        if !cfg.custom_providers.iter().any(|p| p.id == "bansos") {
            cfg.custom_providers.push(default_bansos_provider_preset());
            cfg.save_to(cfg_p).map_err(|e| e.to_string())?;
            provider_registered = true;
        }
    }

    Ok(BansosInstallReport {
        dest_dir: ext_dir,
        sha256,
        trusted,
        provider_registered,
    })
}

/// Removes the installed `jin-bansos` extension files, skill, and provider registration.
pub fn uninstall_embedded_extension() -> Result<bool, String> {
    let home = JinConfig::default_home_dir();
    let cfg_path = JinConfig::default_config_path();
    uninstall_embedded_extension_at(&home, Some(&cfg_path))
}

/// Removes the installed `jin-bansos` extension under an explicit `home_dir`.
pub fn uninstall_embedded_extension_at(
    home_dir: &Path,
    config_path: Option<&Path>,
) -> Result<bool, String> {
    let ext_dir = home_dir.join("extensions").join(BANSOS_EXTENSION_NAME);
    let mut removed = false;
    if ext_dir.exists() {
        std::fs::remove_dir_all(&ext_dir).map_err(|e| e.to_string())?;
        removed = true;
    }
    let skill_dir = home_dir.join("skills").join(BANSOS_EXTENSION_NAME);
    if skill_dir.exists() {
        let _ = std::fs::remove_dir_all(&skill_dir);
    }

    let trust_path = home_dir.join("extensions_trust.toml");
    if trust_path.exists() {
        let _ = remove_extension_trust_from_file(&trust_path, BANSOS_EXTENSION_NAME);
    }

    if let Some(cfg_p) = config_path {
        if cfg_p.exists() {
            let mut cfg = JinConfig::load_from(cfg_p).map_err(|e| e.to_string())?;
            let before = cfg.custom_providers.len();
            cfg.custom_providers.retain(|p| p.id != "bansos");
            let mut changed = cfg.custom_providers.len() != before;
            if cfg.default_provider == "bansos" {
                cfg.default_provider = "anthropic".to_string();
                cfg.default_model = "claude-sonnet-4-20250514".to_string();
                changed = true;
            }
            if changed {
                cfg.save_to(cfg_p).map_err(|e| e.to_string())?;
            }
        }
    }

    Ok(removed)
}

fn set_extension_trust_in_file(
    trust_path: &Path,
    name: &str,
    state: ExtensionTrustState,
) -> Result<(), String> {
    let state_str = match state {
        ExtensionTrustState::Pending => "pending",
        ExtensionTrustState::Acknowledged => "acknowledged",
        ExtensionTrustState::Trusted => "trusted",
        ExtensionTrustState::Killed => "killed",
    };
    let mut table: toml::map::Map<String, toml::Value> = std::fs::read_to_string(trust_path)
        .ok()
        .and_then(|s| toml::from_str::<toml::Value>(&s).ok())
        .and_then(|v| v.as_table().cloned())
        .unwrap_or_default();
    let states_val = table
        .entry("states")
        .or_insert_with(|| toml::Value::Table(toml::map::Map::new()));
    if let Some(states_tbl) = states_val.as_table_mut() {
        states_tbl.insert(name.to_string(), toml::Value::String(state_str.to_string()));
    }
    if let Some(parent) = trust_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let body = toml::to_string_pretty(&toml::Value::Table(table)).map_err(|e| e.to_string())?;
    let tmp = trust_path.with_extension("toml.tmp");
    std::fs::write(&tmp, body).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, trust_path).map_err(|e| e.to_string())?;
    Ok(())
}

fn remove_extension_trust_from_file(trust_path: &Path, name: &str) -> Result<(), String> {
    let Ok(raw) = std::fs::read_to_string(trust_path) else {
        return Ok(());
    };
    let Ok(mut table) = toml::from_str::<toml::map::Map<String, toml::Value>>(&raw) else {
        return Ok(());
    };
    let mut changed = false;
    for key in ["states", "entries"] {
        if let Some(tbl) = table.get_mut(key).and_then(|v| v.as_table_mut()) {
            if tbl.remove(name).is_some() {
                changed = true;
            }
        }
    }
    if table.remove(name).is_some() {
        changed = true;
    }
    if changed {
        let body = toml::to_string_pretty(&toml::Value::Table(table)).map_err(|e| e.to_string())?;
        let tmp = trust_path.with_extension("toml.tmp");
        std::fs::write(&tmp, body).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, trust_path).map_err(|e| e.to_string())?;
    }
    Ok(())
}
