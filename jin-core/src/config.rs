//! Configuration loading, provider catalog (44+ providers), model compatibility
//! flags, and API key storage under `~/.jin/agent/`.

use crate::error::CoreError;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Thinking/reasoning effort level requested from supporting models.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThinkingLevel {
    /// Disable reasoning blocks.
    Off,
    /// Short reasoning budget.
    Low,
    /// Balanced reasoning budget.
    #[default]
    Medium,
    /// Deep reasoning budget.
    High,
}

impl std::fmt::Display for ThinkingLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            ThinkingLevel::Off => "off",
            ThinkingLevel::Low => "low",
            ThinkingLevel::Medium => "medium",
            ThinkingLevel::High => "high",
        })
    }
}

/// Wire protocol family used to communicate with a provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderProtocol {
    /// Anthropic `/v1/messages` streaming SSE API.
    Anthropic,
    /// OpenAI `/v1/chat/completions` streaming SSE API (used by 40+ compatible providers).
    OpenAiCompat,
    /// Google Gemini `streamGenerateContent` SSE API.
    Gemini,
    /// Built-in offline local responder (requires no API key).
    LocalEcho,
}

/// Per-model compatibility flags preserved from Jin Agent v1.0.2.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelCompatFlags {
    /// Model accepts mid-conversation reasoning-effort changes.
    #[serde(default)]
    pub supports_mid_convo_effort: bool,
    /// Optional vLLM scheduling priority field.
    #[serde(default)]
    pub vllm_priority: Option<i32>,
    /// Model emits explicit thinking/reasoning blocks.
    #[serde(default = "default_true")]
    pub supports_thinking: bool,
    /// Model accepts base64 image content parts.
    #[serde(default)]
    pub supports_vision: bool,
    /// Model supports structured tool/function calling.
    #[serde(default = "default_true")]
    pub supports_tool_calls: bool,
    /// Effective context window in tokens.
    #[serde(default = "default_context_tokens")]
    pub max_context_tokens: usize,
}

fn default_true() -> bool { true }
fn default_context_tokens() -> usize { 128_000 }

impl Default for ModelCompatFlags {
    fn default() -> Self {
        Self {
            supports_mid_convo_effort: false,
            vllm_priority: None,
            supports_thinking: true,
            supports_vision: false,
            supports_tool_calls: true,
            max_context_tokens: 128_000,
        }
    }
}

/// Configuration for a single LLM provider endpoint.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProviderPreset {
    /// Short provider identifier.
    pub id: String,
    /// Human-readable display name.
    pub display_name: String,
    /// API wire protocol.
    pub protocol: ProviderProtocol,
    /// Base URL without trailing slash.
    pub base_url: String,
    /// Default model identifier.
    pub default_model: String,
    /// Environment variable holding the API key.
    pub api_key_env: String,
    /// Default compatibility flags.
    #[serde(default)]
    pub compat: ModelCompatFlags,
}

/// Custom user-defined model override stored in `config.toml`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomModelConfig {
    /// Model identifier.
    pub id: String,
    /// Parent provider ID.
    pub provider: String,
    /// Optional base URL override.
    pub base_url: Option<String>,
    /// Compatibility flags.
    #[serde(default)]
    pub compat: ModelCompatFlags,
}

/// Named configuration profile activated via `jin --profile <name>`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct JinProfile {
    /// Optional provider override.
    #[serde(default)]
    pub provider: Option<String>,
    /// Optional model override.
    #[serde(default)]
    pub model: Option<String>,
    /// Optional thinking level override.
    #[serde(default)]
    pub thinking_level: Option<ThinkingLevel>,
    /// Optional temperature override.
    #[serde(default)]
    pub temperature: Option<f32>,
    /// Optional system prompt suffix for this profile.
    #[serde(default)]
    pub system_prompt_suffix: Option<String>,
}

/// Top-level Jin Agent configuration persisted in `~/.jin/agent/config.toml`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JinConfig {
    /// Configuration schema version for safe migrations.
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    /// Active provider ID.
    pub default_provider: String,
    /// Active model ID.
    pub default_model: String,
    /// Maximum tool-execution iterations per prompt (`0` = unlimited until completion).
    #[serde(default)]
    pub max_tool_iterations: usize,
    /// Token count threshold triggering context compaction.
    pub compaction_threshold: usize,
    /// Number of recent turns preserved verbatim during compaction.
    pub compaction_keep_recent: usize,
    /// Sampling temperature.
    pub temperature: f32,
    /// Default reasoning effort level.
    pub thinking_level: ThinkingLevel,
    /// Active theme name.
    pub theme: String,
    /// Base system prompt.
    pub system_prompt: String,
    /// Memory bank backend (`local` or `cass`).
    pub memory_backend: String,
    /// Optional CASS endpoint URL when `memory_backend == "cass"`.
    pub cass_endpoint: Option<String>,
    /// Stored API keys written via `/login`.
    #[serde(default)]
    pub api_keys: HashMap<String, String>,
    /// User-defined model definitions.
    #[serde(default)]
    pub custom_models: Vec<CustomModelConfig>,
    /// User-defined extra provider presets.
    #[serde(default)]
    pub custom_providers: Vec<ProviderPreset>,
    /// UI language (`"en"` or `"es"`).
    #[serde(default = "default_lang")]
    pub language: String,
    /// Emit terminal bell when long turns or background subagents finish.
    #[serde(default)]
    pub bell_enabled: bool,
    /// Compact reading density for small screens (e.g. Termux).
    #[serde(default)]
    pub compact_mode: bool,
    /// Show touch/quick-action button bar on the bottom edge.
    #[serde(default = "default_true")]
    pub show_touch_bar: bool,
    /// Preferred sidebar width in columns (0 = default 28).
    #[serde(default)]
    pub sidebar_width: u16,
    /// Use transparent terminal background (`Color::Reset`).
    #[serde(default)]
    pub transparent_bg: bool,
    /// Force clean ASCII borders and icons.
    #[serde(default)]
    pub ascii_mode: bool,
    /// Ordered fallback provider IDs tried when the primary provider hits `429`/timeout.
    #[serde(default)]
    pub fallback_providers: Vec<String>,
    /// Optional fast/cheap model for quick read-only prompts (`route_model`).
    #[serde(default)]
    pub fast_model: Option<String>,
    /// Optional strong model for complex refactors/architecture (`route_model`).
    #[serde(default)]
    pub strong_model: Option<String>,
    /// Run detected project verifier (`cargo check`, `npm run build`, etc.) after edits.
    #[serde(default)]
    pub auto_verify: bool,
    /// Daily USD budget cap (`0.0` = unlimited).
    #[serde(default)]
    pub daily_budget_usd: f64,
    /// Monthly USD budget cap (`0.0` = unlimited).
    #[serde(default)]
    pub monthly_budget_usd: f64,
    /// Optional HTTP/SOCKS proxy URL for outbound LLM calls.
    #[serde(default)]
    pub proxy_url: Option<String>,
    /// Shell hooks executed on lifecycle events.
    #[serde(default)]
    pub hooks: Vec<crate::resilience::HookConfig>,
    /// Named profiles selectable via `--profile <name>`.
    #[serde(default)]
    pub profiles: HashMap<String, JinProfile>,
    /// Extra allowed shell command prefixes.
    #[serde(default)]
    pub permission_allow: Vec<String>,
    /// Extra denied shell command substrings or path patterns.
    #[serde(default)]
    pub permission_deny: Vec<String>,
    /// Session auto-pruning age in days (`0` = keep indefinitely).
    #[serde(default)]
    pub session_retention_days: u64,
    /// Optional per-provider requests-per-minute throttle (`0` = unlimited).
    #[serde(default)]
    pub max_rpm: usize,
    /// Cached real context window sizes discovered from provider `/models` endpoints (keyed `provider/model`).
    #[serde(default)]
    pub model_context_cache: HashMap<String, usize>,
    /// Cached model IDs discovered from each provider's `/models` endpoint (keyed by provider ID).
    #[serde(default)]
    pub discovered_models_cache: HashMap<String, Vec<String>>,
    /// Active custom agent profile ID (from `custom_agents`), if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_agent: Option<String>,
    /// User-defined agent profiles and their linked subagents.
    #[serde(default)]
    pub custom_agents: Vec<AgentProfileConfig>,
}

/// User-defined subagent profile linked under a parent [`AgentProfileConfig`].
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SubagentProfileConfig {
    /// Short slug identifier (e.g. `reviewer`, `tester`, `explorer`).
    pub id: String,
    /// Human-readable display name.
    #[serde(default)]
    pub name: String,
    /// Short role description telling the main agent when to delegate to this subagent.
    #[serde(default)]
    pub description: String,
    /// Custom system prompt / instructions for this subagent.
    #[serde(default)]
    pub system_prompt: String,
    /// Optional tool allowlist (empty = inherit all non-subagent tools).
    #[serde(default)]
    pub allowed_tools: Vec<String>,
}

/// User-defined main agent profile stored in `config.toml` under `[[custom_agents]]`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AgentProfileConfig {
    /// Short slug identifier (e.g. `architect`, `auditor`).
    pub id: String,
    /// Human-readable display name.
    #[serde(default)]
    pub name: String,
    /// Short description of this agent's role.
    #[serde(default)]
    pub description: String,
    /// Custom system prompt / instructions for this agent.
    #[serde(default)]
    pub system_prompt: String,
    /// Optional provider ID override when activating this agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    /// Optional model ID override when activating this agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Optional tool allowlist (empty = keep all active tools).
    #[serde(default)]
    pub allowed_tools: Vec<String>,
    /// Subagents linked to this agent that the main agent can spawn and coordinate.
    #[serde(default)]
    pub subagents: Vec<SubagentProfileConfig>,
}

fn default_lang() -> String { "en".to_string() }
fn default_schema_version() -> u32 { crate::resilience::CONFIG_SCHEMA_VERSION }

impl Default for JinConfig {
    fn default() -> Self {
        Self {
            schema_version: default_schema_version(),
            default_provider: "anthropic".to_string(),
            default_model: "claude-sonnet-4-20250514".to_string(),
            max_tool_iterations: 0,
            compaction_threshold: 100_000,
            compaction_keep_recent: 6,
            temperature: 0.4,
            thinking_level: ThinkingLevel::Medium,
            theme: "neo-terminal".to_string(),
            system_prompt: "You are Jin Agent, a fast, precise, production-grade software engineering agent written in Rust.".to_string(),
            memory_backend: "local".to_string(),
            cass_endpoint: None,
            api_keys: HashMap::new(),
            custom_models: Vec::new(),
            custom_providers: Vec::new(),
            language: default_lang(),
            bell_enabled: false,
            compact_mode: false,
            show_touch_bar: false,
            sidebar_width: 28,
            transparent_bg: false,
            ascii_mode: false,
            fallback_providers: Vec::new(),
            fast_model: None,
            strong_model: None,
            auto_verify: false,
            daily_budget_usd: 0.0,
            monthly_budget_usd: 0.0,
            proxy_url: None,
            hooks: Vec::new(),
            profiles: HashMap::new(),
            permission_allow: Vec::new(),
            permission_deny: Vec::new(),
            session_retention_days: 0,
            max_rpm: 0,
            model_context_cache: HashMap::new(),
            discovered_models_cache: HashMap::new(),
            active_agent: None,
            custom_agents: Vec::new(),
        }
    }
}

impl JinConfig {
    /// Returns `~/.jin/agent`.
    pub fn default_home_dir() -> PathBuf {
        dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")).join(".jin").join("agent")
    }
    /// Returns `~/.jin/agent/sessions`.
    pub fn default_sessions_dir() -> PathBuf { Self::default_home_dir().join("sessions") }
    /// Returns `~/.jin/agent/memory`.
    pub fn default_memory_dir() -> PathBuf { Self::default_home_dir().join("memory") }
    /// Returns `~/.jin/agent/skills`.
    pub fn default_skills_dir() -> PathBuf { Self::default_home_dir().join("skills") }
    /// Returns `~/.jin/agent/extensions`.
    pub fn default_extensions_dir() -> PathBuf { Self::default_home_dir().join("extensions") }
    /// Separate directory for Jin Desktop (Pure-Rust) UI extensions so they never collide with terminal TUI extensions.
    pub fn default_desktop_extensions_dir() -> PathBuf { Self::default_home_dir().join("desktop-extensions") }
    /// Returns `~/.jin/agent/config.toml`.
    pub fn default_config_path() -> PathBuf { Self::default_home_dir().join("config.toml") }

    /// Loads configuration from `path`, returning defaults when absent.
    pub fn load_from(path: &Path) -> Result<Self, CoreError> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = std::fs::read_to_string(path)?;
        let mut cfg = toml::from_str::<Self>(&raw)
            .map_err(|e| CoreError::Config(format!("failed to parse {}: {e}", path.display())))?;
        if cfg.schema_version < crate::resilience::CONFIG_SCHEMA_VERSION {
            if cfg.max_tool_iterations == 50 {
                cfg.max_tool_iterations = 0;
            }
            cfg.schema_version = crate::resilience::CONFIG_SCHEMA_VERSION;
        }
        Ok(cfg)
    }

    /// Persists configuration atomically as TOML with owner-only (`0600`) permissions on Unix.
    pub fn save_to(&self, path: &Path) -> Result<(), CoreError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let body = toml::to_string_pretty(self)
            .map_err(|e| CoreError::Config(format!("failed to serialize config: {e}")))?;
        let tmp = path.with_extension(format!("toml.{}.tmp", uuid::Uuid::new_v4().simple()));
        let write_res = (|| -> std::io::Result<()> {
            use std::io::Write;
            let mut opts = std::fs::OpenOptions::new();
            opts.create_new(true).write(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                opts.mode(0o600);
            }
            let mut f = opts.open(&tmp)?;
            f.write_all(body.as_bytes())?;
            f.flush()
        })();
        if let Err(err) = write_res {
            let _ = std::fs::remove_file(&tmp);
            return Err(CoreError::Io(err));
        }
        if let Err(err) = std::fs::rename(&tmp, path) {
            let _ = std::fs::remove_file(&tmp);
            return Err(CoreError::Io(err));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }

    /// Resolves an API key, preferring environment variables, then OS keyring/vault, then legacy config keys.
    pub fn resolve_api_key(&self, provider: &ProviderPreset) -> Option<String> {
        if !provider.api_key_env.is_empty() {
            if let Ok(val) = std::env::var(&provider.api_key_env) {
                if !val.trim().is_empty() {
                    return Some(val);
                }
            }
        }
        let vault = jin_security::KeyringStore::new(
            "jin-agent",
            Self::default_home_dir().join("keys.vault"),
        );
        if let Some(secret) = vault.get(&provider.id) {
            if !secret.trim().is_empty() {
                return Some(secret);
            }
        }
        self.api_keys.get(&provider.id).filter(|k| !k.trim().is_empty()).cloned()
    }

    /// Saves or updates an API key for `provider_id` in the in-memory `config.toml` map.
    pub fn set_api_key(&mut self, provider_id: impl Into<String>, key: impl Into<String>) {
        self.api_keys.insert(provider_id.into(), key.into());
    }

    /// Stores an API key in the OS keyring/local vault (matching `jin login`) so it never gets
    /// shadowed by stale keyring entries. Falls back to `config.toml` if the keyring fails.
    pub fn store_api_key(&mut self, provider_id: &str, key: &str) -> &'static str {
        let trimmed = key.trim();
        let vault = jin_security::KeyringStore::new(
            "jin-agent",
            Self::default_home_dir().join("keys.vault"),
        );
        match vault.set(provider_id, trimmed) {
            Ok(backend) => {
                self.api_keys.remove(provider_id);
                backend
            }
            Err(_) => {
                self.api_keys.insert(provider_id.to_string(), trimmed.to_string());
                "config.toml"
            }
        }
    }

    /// Removes any legacy plaintext API key stored in `config.toml` for `provider_id`.
    pub fn remove_api_key(&mut self, provider_id: &str) {
        self.api_keys.remove(provider_id);
    }

    /// Removes API key credentials for `provider_id` from both `config.toml` and the OS keyring/vault.
    pub fn purge_api_key(&mut self, provider_id: &str) {
        self.api_keys.remove(provider_id);
        let vault = jin_security::KeyringStore::new(
            "jin-agent",
            Self::default_home_dir().join("keys.vault"),
        );
        let _ = vault.remove(provider_id);
    }

    /// Records a discovered context window size from a remote `/models` response.
    pub fn cache_model_context(&mut self, provider: &str, model: &str, context_window: usize) {
        if context_window > 0 {
            self.model_context_cache
                .insert(format!("{provider}/{model}"), context_window);
        }
    }

    /// Persists the discovered model ID catalog for `provider` (deduplicated & sorted).
    /// Returns `true` if the stored catalog changed.
    pub fn cache_discovered_models(&mut self, provider: &str, mut models: Vec<String>) -> bool {
        models.retain(|m| !m.trim().is_empty());
        models.sort();
        models.dedup();
        if models.is_empty() {
            return false;
        }
        let unchanged = self
            .discovered_models_cache
            .get(provider)
            .is_some_and(|prev| prev == &models);
        if unchanged {
            return false;
        }
        self.discovered_models_cache
            .insert(provider.to_string(), models);
        true
    }

    /// Removes cached model catalog and context entries for `provider`.
    pub fn remove_discovered_models(&mut self, provider: &str) {
        self.discovered_models_cache.remove(provider);
        let prefix = format!("{provider}/");
        self.model_context_cache
            .retain(|k, _| !k.starts_with(&prefix));
    }

    /// Computes the auto-scaled compaction threshold for a model's real context window.
    ///
    /// When `self.compaction_threshold` is `0` or the untouched legacy default (`100_000`),
    /// returns ~80% of `context_window` so 1M/4M models use their real window and 32k/64k
    /// models compact safely before overflowing. Explicit user overrides are clamped below
    /// `context_window`.
    pub fn effective_compaction_threshold(&self, context_window: usize) -> usize {
        let win = context_window.max(4_096);
        let auto = self.compaction_threshold == 0 || self.compaction_threshold == 100_000;
        let max_safe = win.saturating_sub((win / 10).clamp(1_024, 32_768));
        if auto {
            (win.saturating_mul(4) / 5).min(max_safe).max(2_048)
        } else {
            self.compaction_threshold.min(max_safe).max(2_048)
        }
    }

    /// Resolves the active model's real context window and capability metadata.
    ///
    /// Resolution order:
    /// 1. Explicit `custom_models` entry in `config.toml`
    /// 2. Live/curated `bansos` catalog when `provider == "bansos"`
    /// 3. Remote `/models` metadata cached in `model_context_cache`
    /// 4. Well-known model family sizes (Gemini 2.x, GPT-4.1, Claude, etc.)
    /// 5. Provider preset default `compat.max_context_tokens`
    /// 6. Safe fallback `128_000`
    pub fn resolve_model_context(&self, provider: &str, model: &str) -> ModelContextInfo {
        let preset_compat = self
            .all_providers()
            .into_iter()
            .find(|p| p.id == provider)
            .map(|p| p.compat)
            .unwrap_or_default();
        let is_free = is_free_provider_or_model(provider, model);

        if let Some(custom) = self
            .custom_models
            .iter()
            .find(|m| m.provider == provider && m.id == model)
        {
            return ModelContextInfo {
                context_window: custom.compat.max_context_tokens.max(1_024),
                max_output_tokens: None,
                supports_thinking: custom.compat.supports_thinking,
                supports_vision: custom.compat.supports_vision,
                is_free,
                source: "custom",
            };
        }

        if provider == "bansos" {
            if let Some(def) = crate::bansos::lookup_model_def(model) {
                return ModelContextInfo {
                    context_window: def.context_window,
                    max_output_tokens: Some(def.max_tokens),
                    supports_thinking: def.reasoning,
                    supports_vision: def.input.iter().any(|i| i == "image"),
                    is_free: true,
                    source: "catalog",
                };
            }
        }

        let cache_key = format!("{provider}/{model}");
        if let Some(&cached) = self
            .model_context_cache
            .get(&cache_key)
            .or_else(|| self.model_context_cache.get(model))
        {
            if cached > 0 {
                return ModelContextInfo {
                    context_window: cached,
                    max_output_tokens: None,
                    supports_thinking: preset_compat.supports_thinking,
                    supports_vision: preset_compat.supports_vision,
                    is_free,
                    source: "discovered",
                };
            }
        }

        if let Some(inferred) = infer_known_model_context(model) {
            return ModelContextInfo {
                context_window: inferred,
                max_output_tokens: None,
                supports_thinking: preset_compat.supports_thinking,
                supports_vision: preset_compat.supports_vision,
                is_free,
                source: "family",
            };
        }

        if let Some(p) = self.all_providers().into_iter().find(|p| p.id == provider) {
            return ModelContextInfo {
                context_window: p.compat.max_context_tokens.max(1_024),
                max_output_tokens: None,
                supports_thinking: p.compat.supports_thinking,
                supports_vision: p.compat.supports_vision,
                is_free,
                source: "preset",
            };
        }

        ModelContextInfo {
            context_window: 128_000,
            max_output_tokens: None,
            supports_thinking: preset_compat.supports_thinking,
            supports_vision: preset_compat.supports_vision,
            is_free,
            source: "fallback",
        }
    }

    /// Finds compatibility flags for `(provider, model)` with real context window sizing.
    pub fn model_compat(&self, provider: &str, model: &str) -> ModelCompatFlags {
        if let Some(custom) = self.custom_models.iter().find(|m| m.provider == provider && m.id == model) {
            return custom.compat.clone();
        }
        let mut compat = self
            .all_providers()
            .into_iter()
            .find(|p| p.id == provider)
            .map(|p| p.compat)
            .unwrap_or_default();
        let info = self.resolve_model_context(provider, model);
        compat.max_context_tokens = info.context_window;
        compat.supports_thinking = info.supports_thinking;
        compat.supports_vision = info.supports_vision;
        compat
    }

    /// Returns all 44+ built-in presets merged with user custom providers.
    pub fn all_providers(&self) -> Vec<ProviderPreset> {
        let mut list = builtin_provider_presets();
        for custom in &self.custom_providers {
            if let Some(pos) = list.iter().position(|p| p.id == custom.id) {
                list[pos] = custom.clone();
            } else {
                list.push(custom.clone());
            }
        }
        list
    }

    /// Returns the currently active custom agent profile, if configured and present.
    pub fn active_agent_profile(&self) -> Option<&AgentProfileConfig> {
        let id = self.active_agent.as_deref()?;
        self.custom_agents.iter().find(|a| a.id == id)
    }

    /// Formats a linked subagent delegation roster appended to the main agent's system prompt.
    pub fn format_subagent_roster(agent: &AgentProfileConfig) -> String {
        if agent.subagents.is_empty() {
            return String::new();
        }
        let mut out = String::from(
            "\n\n## Linked Subagents\n\
             You can delegate focused work in parallel using the `subagent` tool with `name` set to one of the IDs below:\n",
        );
        for sub in &agent.subagents {
            let title = if sub.name.trim().is_empty() {
                sub.id.as_str()
            } else {
                sub.name.as_str()
            };
            let desc = if sub.description.trim().is_empty() {
                "Specialized helper subagent"
            } else {
                sub.description.trim()
            };
            let tools_note = if sub.allowed_tools.is_empty() {
                "all non-subagent tools".to_string()
            } else {
                sub.allowed_tools.join(", ")
            };
            out.push_str(&format!(
                "- `{}` ({title}): {desc} [tools: {tools_note}]\n",
                sub.id
            ));
        }
        out
    }

    /// Composes the effective base system prompt using the active custom agent profile
    /// (plus its linked subagent roster) or falling back to `base_fallback`.
    pub fn effective_system_prompt(&self, base_fallback: &str) -> String {
        if let Some(agent) = self.active_agent_profile() {
            let base = if agent.system_prompt.trim().is_empty() {
                base_fallback
            } else {
                agent.system_prompt.trim()
            };
            format!("{base}{}", Self::format_subagent_roster(agent))
        } else {
            base_fallback.to_string()
        }
    }
}

fn preset(
    id: &str,
    display_name: &str,
    protocol: ProviderProtocol,
    base_url: &str,
    default_model: &str,
    api_key_env: &str,
    supports_thinking: bool,
    supports_vision: bool,
    max_context_tokens: usize,
) -> ProviderPreset {
    ProviderPreset {
        id: id.to_string(),
        display_name: display_name.to_string(),
        protocol,
        base_url: base_url.to_string(),
        default_model: default_model.to_string(),
        api_key_env: api_key_env.to_string(),
        compat: ModelCompatFlags {
            supports_mid_convo_effort: matches!(id, "anthropic" | "openai" | "gemini"),
            vllm_priority: if id == "vllm" { Some(0) } else { None },
            supports_thinking,
            supports_vision,
            supports_tool_calls: true,
            max_context_tokens,
        },
    }
}

/// Returns the catalog of 44 built-in LLM provider presets.
pub fn builtin_provider_presets() -> Vec<ProviderPreset> {
    use ProviderProtocol::{Anthropic, Gemini, LocalEcho, OpenAiCompat};
    vec![
        preset("anthropic", "Anthropic Claude", Anthropic, "https://api.anthropic.com", "claude-sonnet-4-20250514", "ANTHROPIC_API_KEY", true, true, 200_000),
        preset("openai", "OpenAI", OpenAiCompat, "https://api.openai.com/v1", "gpt-4.1", "OPENAI_API_KEY", true, true, 1_000_000),
        preset("gemini", "Google Gemini", Gemini, "https://generativelanguage.googleapis.com/v1beta", "gemini-2.5-pro", "GEMINI_API_KEY", true, true, 1_000_000),
        preset("deepseek", "DeepSeek", OpenAiCompat, "https://api.deepseek.com/v1", "deepseek-reasoner", "DEEPSEEK_API_KEY", true, false, 128_000),
        preset("xai", "xAI Grok", OpenAiCompat, "https://api.x.ai/v1", "grok-3", "XAI_API_KEY", true, true, 131_072),
        preset("mistral", "Mistral AI", OpenAiCompat, "https://api.mistral.ai/v1", "mistral-large-latest", "MISTRAL_API_KEY", false, true, 128_000),
        preset("groq", "Groq", OpenAiCompat, "https://api.groq.com/openai/v1", "llama-3.3-70b-versatile", "GROQ_API_KEY", false, false, 128_000),
        preset("together", "Together AI", OpenAiCompat, "https://api.together.xyz/v1", "meta-llama/Llama-3.3-70B-Instruct-Turbo", "TOGETHER_API_KEY", false, true, 128_000),
        preset("fireworks", "Fireworks AI", OpenAiCompat, "https://api.fireworks.ai/inference/v1", "accounts/fireworks/models/deepseek-v3", "FIREWORKS_API_KEY", true, false, 128_000),
        preset("openrouter", "OpenRouter", OpenAiCompat, "https://openrouter.ai/api/v1", "anthropic/claude-sonnet-4", "OPENROUTER_API_KEY", true, true, 200_000),
        preset("cerebras", "Cerebras", OpenAiCompat, "https://api.cerebras.ai/v1", "llama-3.3-70b", "CEREBRAS_API_KEY", false, false, 128_000),
        preset("sambanova", "SambaNova", OpenAiCompat, "https://api.sambanova.ai/v1", "Meta-Llama-3.3-70B-Instruct", "SAMBANOVA_API_KEY", false, false, 128_000),
        preset("perplexity", "Perplexity", OpenAiCompat, "https://api.perplexity.ai", "sonar-pro", "PERPLEXITY_API_KEY", true, false, 128_000),
        preset("cohere", "Cohere", OpenAiCompat, "https://api.cohere.ai/compatibility/v1", "command-a-03-2025", "COHERE_API_KEY", false, false, 256_000),
        preset("qwen", "Alibaba Qwen", OpenAiCompat, "https://dashscope-intl.aliyuncs.com/compatible-mode/v1", "qwen-max", "DASHSCOPE_API_KEY", true, true, 128_000),
        preset("moonshot", "Moonshot Kimi", OpenAiCompat, "https://api.moonshot.cn/v1", "moonshot-v1-128k", "MOONSHOT_API_KEY", false, false, 128_000),
        preset("zhipu", "Zhipu GLM", OpenAiCompat, "https://open.bigmodel.cn/api/paas/v4", "glm-4-plus", "ZHIPU_API_KEY", true, true, 128_000),
        preset("siliconflow", "SiliconFlow", OpenAiCompat, "https://api.siliconflow.cn/v1", "deepseek-ai/DeepSeek-V3", "SILICONFLOW_API_KEY", true, false, 128_000),
        preset("minimax", "MiniMax", OpenAiCompat, "https://api.minimax.chat/v1", "MiniMax-Text-01", "MINIMAX_API_KEY", true, false, 128_000),
        preset("baichuan", "Baichuan", OpenAiCompat, "https://api.baichuan-ai.com/v1", "Baichuan4", "BAICHUAN_API_KEY", false, false, 128_000),
        preset("stepfun", "StepFun", OpenAiCompat, "https://api.stepfun.com/v1", "step-2-16k", "STEPFUN_API_KEY", false, false, 64_000),
        preset("yi", "01.AI Yi", OpenAiCompat, "https://api.lingyiwanwu.com/v1", "yi-lightning", "YI_API_KEY", false, false, 128_000),
        preset("novita", "Novita AI", OpenAiCompat, "https://api.novita.ai/v3/openai", "deepseek/deepseek_v3", "NOVITA_API_KEY", true, false, 128_000),
        preset("deepinfra", "DeepInfra", OpenAiCompat, "https://api.deepinfra.com/v1/openai", "meta-llama/Llama-3.3-70B-Instruct", "DEEPINFRA_API_KEY", false, false, 128_000),
        preset("lepton", "Lepton AI", OpenAiCompat, "https://llama3-1-405b.lepton.run/api/v1", "llama3-1-405b", "LEPTON_API_KEY", false, false, 128_000),
        preset("anyscale", "Anyscale", OpenAiCompat, "https://api.endpoints.anyscale.com/v1", "meta-llama/Meta-Llama-3-70B-Instruct", "ANYSCALE_API_KEY", false, false, 128_000),
        preset("huggingface", "HuggingFace Inference", OpenAiCompat, "https://router.huggingface.co/v1", "meta-llama/Llama-3.3-70B-Instruct", "HF_TOKEN", false, false, 128_000),
        preset("hyperbolic", "Hyperbolic", OpenAiCompat, "https://api.hyperbolic.xyz/v1", "deepseek-ai/DeepSeek-V3", "HYPERBOLIC_API_KEY", true, false, 128_000),
        preset("featherless", "Featherless AI", OpenAiCompat, "https://api.featherless.ai/v1", "meta-llama/Meta-Llama-3.1-70B-Instruct", "FEATHERLESS_API_KEY", false, false, 128_000),
        preset("chutes", "Chutes AI", OpenAiCompat, "https://llm.chutes.ai/v1", "deepseek-ai/DeepSeek-R1", "CHUTES_API_KEY", true, false, 128_000),
        preset("glama", "Glama", OpenAiCompat, "https://glama.ai/api/gateway/openai/v1", "anthropic/claude-sonnet-4", "GLAMA_API_KEY", true, true, 200_000),
        preset("requesty", "Requesty", OpenAiCompat, "https://router.requesty.ai/v1", "openai/gpt-4.1", "REQUESTY_API_KEY", true, true, 200_000),
        preset("nebius", "Nebius AI Studio", OpenAiCompat, "https://api.studio.nebius.ai/v1", "meta-llama/Llama-3.3-70B-Instruct", "NEBIUS_API_KEY", false, false, 128_000),
        preset("kluster", "Kluster AI", OpenAiCompat, "https://api.kluster.ai/v1", "klusterai/Meta-Llama-3.3-70B-Instruct-Turbo", "KLUSTER_API_KEY", false, false, 128_000),
        preset("nvidia", "NVIDIA NIM", OpenAiCompat, "https://integrate.api.nvidia.com/v1", "meta/llama-3.3-70b-instruct", "NVIDIA_API_KEY", false, false, 128_000),
        preset("azure-openai", "Azure OpenAI", OpenAiCompat, "https://YOUR_RESOURCE.openai.azure.com/openai/deployments/YOUR_DEPLOYMENT", "gpt-4o", "AZURE_OPENAI_API_KEY", false, true, 128_000),
        preset("cloudflare", "Cloudflare Workers AI", OpenAiCompat, "https://api.cloudflare.com/client/v4/accounts/ACCOUNT_ID/ai/v1", "@cf/meta/llama-3.3-70b-instruct-fp8-fast", "CLOUDFLARE_API_TOKEN", false, false, 128_000),
        preset("litellm", "LiteLLM Proxy", OpenAiCompat, "http://127.0.0.1:4000/v1", "gpt-4o", "LITELLM_API_KEY", true, true, 128_000),
        preset("vllm", "vLLM Local", OpenAiCompat, "http://127.0.0.1:8000/v1", "default", "VLLM_API_KEY", true, false, 128_000),
        preset("ollama", "Ollama Local", OpenAiCompat, "http://127.0.0.1:11434/v1", "qwen2.5-coder:7b", "", true, false, 64_000),
        preset("lmstudio", "LM Studio Local", OpenAiCompat, "http://127.0.0.1:1234/v1", "local-model", "", false, false, 64_000),
        preset("llamacpp", "llama.cpp Server", OpenAiCompat, "http://127.0.0.1:8080/v1", "local-model", "", false, false, 64_000),
        preset("localai", "LocalAI", OpenAiCompat, "http://127.0.0.1:8080/v1", "gpt-4", "", false, false, 64_000),
        preset("local-echo", "Local Offline Simulator", LocalEcho, "local://echo", "jin-echo-v1", "", true, false, 200_000),
    ]
}

/// Resolved context window and capability metadata for a `(provider, model)` pair.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelContextInfo {
    /// Effective context window in tokens.
    pub context_window: usize,
    /// Known max completion tokens, if reported by catalog/metadata.
    pub max_output_tokens: Option<usize>,
    /// Emits thinking/reasoning tokens.
    pub supports_thinking: bool,
    /// Accepts image/vision inputs.
    pub supports_vision: bool,
    /// Free or local zero-cost model.
    pub is_free: bool,
    /// Resolution source (`"custom"`, `"catalog"`, `"discovered"`, `"family"`, `"preset"`, `"fallback"`).
    pub source: &'static str,
}

/// Returns `true` when the provider or model ID represents a free or local zero-cost backend.
pub fn is_free_provider_or_model(provider: &str, model: &str) -> bool {
    let p = provider.to_ascii_lowercase();
    let m = model.to_ascii_lowercase();
    matches!(
        p.as_str(),
        "bansos" | "ollama" | "lmstudio" | "llamacpp" | "localai" | "vllm" | "local-echo"
    ) || m.ends_with(":free")
        || m.ends_with("-free")
        || m == "openrouter/free"
        || m == "kilo-auto/free"
        || m == "big-pickle"
}

/// Infers well-known real context window sizes for common model families when not in catalog/cache.
pub fn infer_known_model_context(model: &str) -> Option<usize> {
    let m = model.to_ascii_lowercase();
    if m.contains("gemini-2.5") || m.contains("gemini-2.0") || m.contains("gemini-1.5-pro") {
        return Some(1_048_576);
    }
    if m.contains("gemini-1.5") {
        return Some(1_000_000);
    }
    if m.contains("gpt-4.1") || m.contains("muse-ember") {
        return Some(1_048_576);
    }
    if m.contains("gpt-5") || m.contains("o3") || m.contains("o4-mini") || m.contains("claude") {
        return Some(200_000);
    }
    if m.contains("command-a") || m.contains("flint") || m.contains("iceman") {
        return Some(262_144);
    }
    if m.contains("grok-3") {
        return Some(131_072);
    }
    if m.contains("deepseek") || m.contains("gpt-4o") || m.contains("llama-3.3") || m.contains("qwen") || m.contains("glm-4") || m.contains("moonshot-v1-128k") {
        return Some(128_000);
    }
    None
}

/// Formats a token count compactly for terminal UI gauges (e.g. `850`, `18.4k`, `200k`, `1.0M`, `4.2M`).
pub fn format_compact_tokens(tokens: usize) -> String {
    if tokens >= 1_000_000 {
        let m = tokens as f64 / 1_000_000.0;
        if (m - m.round()).abs() < 0.05 && m >= 1.0 && m < 10.0 {
            format!("{:.1}M", m)
        } else {
            format!("{:.1}M", m)
        }
    } else if tokens >= 100_000 {
        format!("{}k", (tokens + 500) / 1_000)
    } else if tokens >= 1_000 {
        format!("{:.1}k", tokens as f64 / 1_000.0)
    } else {
        tokens.to_string()
    }
}

/// Optional per-project overrides loaded from `<workdir>/.jin/config.toml`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProjectConfigOverride {
    /// Override default provider.
    #[serde(default)]
    pub default_provider: Option<String>,
    /// Override default model.
    #[serde(default)]
    pub default_model: Option<String>,
    /// Override thinking level.
    #[serde(default)]
    pub thinking_level: Option<ThinkingLevel>,
    /// Override sampling temperature.
    #[serde(default)]
    pub temperature: Option<f32>,
    /// Override compaction threshold.
    #[serde(default)]
    pub compaction_threshold: Option<usize>,
    /// Override auto_verify post-edit check.
    #[serde(default)]
    pub auto_verify: Option<bool>,
    /// Override fast model.
    #[serde(default)]
    pub fast_model: Option<String>,
    /// Override strong model.
    #[serde(default)]
    pub strong_model: Option<String>,
    /// Extra text appended to the system prompt for this project.
    #[serde(default)]
    pub system_prompt_append: Option<String>,
    /// Project-level lifecycle hooks appended to global hooks.
    #[serde(default)]
    pub hooks: Vec<crate::resilience::HookConfig>,
    /// Project-level extra allowed shell prefixes.
    #[serde(default)]
    pub permission_allow: Vec<String>,
    /// Project-level extra denied shell patterns.
    #[serde(default)]
    pub permission_deny: Vec<String>,
}

impl JinConfig {
    /// Loads global configuration from `global_path` and merges `<workdir>/.jin/config.toml` if present.
    pub fn load_for_workdir(global_path: &Path, workdir: &Path) -> Result<Self, CoreError> {
        let mut cfg = Self::load_from(global_path)?;
        let project_cfg_path = workdir.join(".jin").join("config.toml");
        if project_cfg_path.is_file() {
            let raw = std::fs::read_to_string(&project_cfg_path)?;
            let ov = toml::from_str::<ProjectConfigOverride>(&raw).map_err(|e| {
                CoreError::Config(format!(
                    "failed to parse project config {}: {e}",
                    project_cfg_path.display()
                ))
            })?;
            if let Some(p) = ov.default_provider {
                cfg.default_provider = p;
            }
            if let Some(m) = ov.default_model {
                cfg.default_model = m;
            }
            if let Some(t) = ov.thinking_level {
                cfg.thinking_level = t;
            }
            if let Some(temp) = ov.temperature {
                cfg.temperature = temp;
            }
            if let Some(ct) = ov.compaction_threshold {
                cfg.compaction_threshold = ct;
            }
            if let Some(av) = ov.auto_verify {
                cfg.auto_verify = av;
            }
            if let Some(fm) = ov.fast_model {
                cfg.fast_model = Some(fm);
            }
            if let Some(sm) = ov.strong_model {
                cfg.strong_model = Some(sm);
            }
            if let Some(extra) = ov.system_prompt_append {
                if !extra.trim().is_empty() {
                    cfg.system_prompt.push_str("\n\n");
                    cfg.system_prompt.push_str(extra.trim());
                }
            }
            cfg.hooks.extend(ov.hooks);
            cfg.permission_allow.extend(ov.permission_allow);
            cfg.permission_deny.extend(ov.permission_deny);
        }
        Ok(cfg)
    }
}

/// Derives the canonical persistent rule key for a sensitive `(tool, args)` call.
pub fn rule_pattern_for_sensitive(tool: &str, args: &str) -> String {
    if tool == "bash" {
        let cmd = serde_json::from_str::<serde_json::Value>(args)
            .ok()
            .and_then(|v| v.get("command").and_then(|c| c.as_str()).map(str::to_string))
            .unwrap_or_default();
        let parts: Vec<&str> = cmd.split_whitespace().take(2).collect();
        let prefix = if parts.is_empty() { "bash".to_string() } else { parts.join(" ") };
        return format!("bash:{prefix}");
    }
    format!("tool:{tool}")
}

/// Loads merged [`jin_security::PermissionRules`] from `~/.jin/agent/rules.toml`, `<workdir>/.jin/rules.toml`, and [`JinConfig`].
pub fn load_rules_for_workdir(cfg: &JinConfig, workdir: &Path) -> jin_security::PermissionRules {
    let mut rules = jin_security::PermissionRules::default();
    let mut merge_file = |path: &Path| {
        if let Ok(raw) = std::fs::read_to_string(path) {
            if let Ok(file_rules) = toml::from_str::<jin_security::PermissionRules>(&raw) {
                for a in file_rules.allow_commands {
                    if !rules.allow_commands.contains(&a) {
                        rules.allow_commands.push(a);
                    }
                }
                for d in file_rules.deny_commands {
                    if !rules.deny_commands.contains(&d) {
                        rules.deny_commands.push(d);
                    }
                }
                for p in file_rules.deny_paths {
                    if !rules.deny_paths.contains(&p) {
                        rules.deny_paths.push(p);
                    }
                }
                for t in file_rules.allow_tools {
                    if !rules.allow_tools.contains(&t) {
                        rules.allow_tools.push(t);
                    }
                }
                if file_rules.workspace_root.is_some() {
                    rules.workspace_root = file_rules.workspace_root;
                }
            }
        }
    };
    merge_file(&JinConfig::default_home_dir().join("rules.toml"));
    merge_file(&workdir.join(".jin").join("rules.toml"));
    for a in &cfg.permission_allow {
        if !rules.allow_commands.contains(a) {
            rules.allow_commands.push(a.clone());
        }
    }
    for d in &cfg.permission_deny {
        if !rules.deny_commands.contains(d) {
            rules.deny_commands.push(d.clone());
        }
    }
    rules
}

/// Persists an allow rule for `(tool, args)` into `<workdir>/.jin/rules.toml` and returns the saved rule label.
pub fn save_allow_rule_for_workdir(
    workdir: &Path,
    tool: &str,
    args: &str,
) -> Result<String, CoreError> {
    let rules_path = workdir.join(".jin").join("rules.toml");
    let mut rules = if rules_path.is_file() {
        let raw = std::fs::read_to_string(&rules_path)?;
        toml::from_str::<jin_security::PermissionRules>(&raw).unwrap_or_default()
    } else {
        jin_security::PermissionRules::default()
    };
    let label = rule_pattern_for_sensitive(tool, args);
    if let Some(cmd_prefix) = label.strip_prefix("bash:") {
        if !rules.allow_commands.iter().any(|c| c == cmd_prefix) {
            rules.allow_commands.push(cmd_prefix.to_string());
        }
    } else if !rules.allow_tools.iter().any(|t| t == tool) {
        rules.allow_tools.push(tool.to_string());
    }
    if let Some(parent) = rules_path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let body = toml::to_string_pretty(&rules)
        .map_err(|e| CoreError::Config(format!("failed to serialize rules.toml: {e}")))?;
    crate::checkpoint::atomic_write_file(&rules_path, body.as_bytes())?;
    Ok(label)
}

