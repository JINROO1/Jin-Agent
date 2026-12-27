//! Model catalog for `jin-bansos`: all curated OpenCode Zen & KiloCode free models,
//! `/v1/models` live subset, and atomic on-disk `bansos-models.json` catalog cache.

use crate::bansos::core::{
    agent_state_dir, atomic_write_0600, bansos_log, now_ms, API_MODELS_URL, KILO_MODELS_URL,
    Upstream,
};
use crate::bansos::wire::opencode_headers;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{OnceLock, RwLock};
use std::time::Duration;

/// Upstream provider wire API family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderApi {
    /// Standard OpenAI `/v1/chat/completions`.
    #[default]
    OpenAiCompletions,
    /// OpenAI `/v1/responses` (for Muse-class models).
    OpenAiResponses,
}

/// Curated free model definition matching `pi-bansos`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelDef {
    /// Model identifier sent upstream.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Emits reasoning / thinking tokens.
    pub reasoning: bool,
    /// Maximum context window (tokens).
    pub context_window: usize,
    /// Maximum output completion tokens.
    pub max_tokens: usize,
    /// Upstream wire protocol variant.
    pub api: ProviderApi,
    /// Supported modalities (e.g. `"text"`, `"image"`).
    pub input: Vec<String>,
    /// Optional thinking format (e.g. `"openrouter"` for Kilo models).
    pub thinking_format: Option<String>,
}

/// Model bound to its upstream lane (`opencode` or `kilo`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegisteredModel {
    /// Model specification.
    #[serde(flatten)]
    pub def: ModelDef,
    /// Upstream lane serving this model.
    pub source: Upstream,
}

/// Optional per-model context metadata extracted from upstream `/models` responses.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CachedModelMeta {
    /// Maximum context window reported by upstream `/models`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_window: Option<usize>,
    /// Maximum completion tokens reported by upstream `/models`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_tokens: Option<usize>,
}

/// On-disk cached list of live free model IDs (`~/.jin/agent/bansos-models.json`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogCache {
    /// UNIX epoch millis of the last successful refresh.
    #[serde(default)]
    pub fetched_at: u64,
    /// Live OpenCode model IDs seen at `/zen/v1/models`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opencode: Option<Vec<String>>,
    /// Live KiloCode model IDs seen at `/api/gateway/models`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kilo: Option<Vec<String>>,
    /// Remote context/output token metadata keyed by model ID.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<HashMap<String, CachedModelMeta>>,
}

fn md(
    id: &str,
    name: &str,
    reasoning: bool,
    context_window: usize,
    max_tokens: usize,
    image: bool,
    thinking_format: Option<&str>,
) -> ModelDef {
    ModelDef {
        id: id.to_string(),
        name: name.to_string(),
        reasoning,
        context_window,
        max_tokens,
        api: ProviderApi::OpenAiCompletions,
        input: if image {
            vec!["text".to_string(), "image".to_string()]
        } else {
            vec!["text".to_string()]
        },
        thinking_format: thinking_format.map(str::to_string),
    }
}

/// Returns all 11 curated OpenCode Zen free models (synced with `pi-bansos@0.9.5`).
pub fn known_opencode_models() -> Vec<ModelDef> {
    vec![
        md("big-pickle", "Big Pickle", true, 200_000, 32_000, false, None),
        md("deepseek-v4.1-flash-free", "DeepSeek V4.1 Flash Free", true, 200_000, 32_000, true, None),
        md("flint-v1.1-free", "Flint 1.1 Free", true, 262_144, 262_144, false, None),
        md("hy4-flash-free", "Hy4 Flash Free", true, 1_048_576, 65_536, true, None),
        md("iceman-free", "Iceman Free", true, 262_144, 131_072, false, None),
        md("mimo-v2.6-flash-free", "MiMo V2.6 Flash Free", true, 200_000, 32_000, true, None),
        md("muse-ember-1.1-free", "Muse Ember 1.1 Free", true, 1_048_576, 270_000, true, None),
        md("nemotron-3.5-lightning-free", "Nemotron 3.5 Lightning Free", true, 262_144, 262_144, false, None),
        md("nemotron-3.5-super-vl-free", "Nemotron 3.5 Super VL Free", true, 1_048_576, 131_072, true, None),
        md("seaglass-alpha-free", "Seaglass Alpha Free", true, 1_048_576, 131_072, false, None),
        md("subq-savant-1.4-free", "SubQ Savant 1.4 Free", true, 4_194_304, 4_194_304, true, None),
    ]
}

/// Returns all 11 curated KiloCode gateway free models (synced with `pi-bansos@0.9.5`).
pub fn known_kilo_models() -> Vec<ModelDef> {
    vec![
        md("kilo-auto/free", "Kilo Auto Free", false, 256_000, 32_768, false, None),
        md("liquid/lfm-3-1.7b:free", "LFM 3 1.7B Free", true, 262_144, 8_192, false, Some("openrouter")),
        md("meta/muse-ember-1.1:free", "Muse Ember 1.1 Free", true, 1_048_576, 524_288, true, Some("openrouter")),
        md("nvidia/nemotron-3-nano-omni-30b-a3b-reasoning:free", "Nemotron 3 Nano Omni Free", true, 256_000, 65_536, true, Some("openrouter")),
        md("nvidia/nemotron-3-ultra-550b-a55b:free", "Nemotron 3 Ultra Free", true, 1_000_000, 65_536, false, Some("openrouter")),
        md("nvidia/nemotron-3.5-lightning:free", "Nemotron 3.5 Lightning Free", true, 1_000_000, 65_536, false, Some("openrouter")),
        md("nvidia/nemotron-3.5-super-vl:free", "Nemotron 3.5 Super VL Free", true, 1_000_000, 131_072, true, Some("openrouter")),
        md("openrouter/free", "OpenRouter Free (auto)", false, 200_000, 65_536, true, None),
        md("recursive/flint-v1.1:free", "Flint 1.1 Free (Kilo)", true, 262_144, 235_929, false, Some("openrouter")),
        md("reflection/beam-contributor", "Beam 1.0 Contributor", true, 1_048_576, 131_072, false, Some("openrouter")),
        md("stealth/glyph-cluster", "Glyph Cluster", true, 256_000, 256_000, false, Some("openrouter")),
    ]
}

/// Returns all curated OpenCode + KiloCode models regardless of cache state.
pub fn all_curated_models() -> Vec<RegisteredModel> {
    let mut out: Vec<RegisteredModel> = known_opencode_models()
        .into_iter()
        .map(|def| RegisteredModel {
            def,
            source: Upstream::Opencode,
        })
        .collect();
    out.extend(known_kilo_models().into_iter().map(|def| RegisteredModel {
        def,
        source: Upstream::Kilo,
    }));
    out
}

/// Returns `true` when `model_id` belongs to the KiloCode gateway catalog.
pub fn is_kilo_model(model_id: &str) -> bool {
    known_kilo_models().iter().any(|m| m.id == model_id)
}

/// Returns the default max-token cap configured for a Kilo model ID.
pub fn kilo_max_tokens_for(model_id: &str) -> u64 {
    known_kilo_models()
        .into_iter()
        .find(|m| m.id == model_id)
        .map(|m| m.max_tokens as u64)
        .unwrap_or(32_768)
}

/// Returns path to `~/.jin/agent/bansos-models.json`.
pub fn models_cache_file() -> PathBuf {
    agent_state_dir().join("bansos-models.json")
}

/// Loads `bansos-models.json` from disk, returning empty cache on error or missing file.
pub fn load_catalog_cache() -> CatalogCache {
    let path = models_cache_file();
    let Ok(raw) = std::fs::read_to_string(path) else {
        return CatalogCache::default();
    };
    serde_json::from_str::<CatalogCache>(&raw).unwrap_or_default()
}

/// Saves `cache` atomically (`0600`) to `bansos-models.json`.
pub fn save_catalog_cache(cache: &CatalogCache) {
    let path = models_cache_file();
    if let Ok(json) = serde_json::to_vec(cache) {
        if let Err(err) = atomic_write_0600(&path, &json) {
            bansos_log("warn", "model cache save failed", Some(&err.to_string()));
        }
    }
}

fn apply_cached_meta(def: &mut ModelDef, meta_map: Option<&HashMap<String, CachedModelMeta>>) {
    if let Some(meta) = meta_map.and_then(|m| m.get(&def.id)) {
        if let Some(ctx) = meta.context_window.filter(|&v| v > 0) {
            def.context_window = ctx;
        }
        if let Some(max_out) = meta.max_tokens.filter(|&v| v > 0) {
            def.max_tokens = max_out;
        }
    }
}

/// Filters curated models to those confirmed in `cache` plus pinned extras (`openrouter/free`),
/// overlaying any real context metadata returned by upstream `/models`.
pub fn models_from_cache(cache: &CatalogCache) -> Vec<RegisteredModel> {
    let opencode_set: HashSet<&str> = cache
        .opencode
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .map(String::as_str)
        .collect();
    let kilo_set: HashSet<&str> = cache
        .kilo
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .map(String::as_str)
        .collect();
    let meta_ref = cache.meta.as_ref();

    let mut out = Vec::new();
    for mut m in known_opencode_models() {
        if opencode_set.contains(m.id.as_str()) {
            apply_cached_meta(&mut m, meta_ref);
            out.push(RegisteredModel {
                def: m,
                source: Upstream::Opencode,
            });
        }
    }
    for mut m in known_kilo_models() {
        if kilo_set.contains(m.id.as_str()) || m.id == "openrouter/free" {
            apply_cached_meta(&mut m, meta_ref);
            out.push(RegisteredModel {
                def: m,
                source: Upstream::Kilo,
            });
        }
    }
    out
}

/// Looks up a model definition by ID from the live catalog first, then all curated models.
pub fn lookup_model_def(model_id: &str) -> Option<ModelDef> {
    if let Some(live) = get_alive_catalog().into_iter().find(|m| m.def.id == model_id) {
        return Some(live.def);
    }
    all_curated_models()
        .into_iter()
        .find(|m| m.def.id == model_id)
        .map(|m| m.def)
}

/// Extracts model IDs and optional context/output token metadata from an OpenAI-style `{ "data": [...] }` response.
pub fn parse_catalog_entries(data: &Value) -> Option<(Vec<String>, HashMap<String, CachedModelMeta>)> {
    let items = data.get("data")?.as_array()?;
    let mut ids = Vec::with_capacity(items.len());
    let mut meta = HashMap::new();
    for item in items {
        let Some(id) = item.get("id").and_then(Value::as_str) else {
            continue;
        };
        ids.push(id.to_string());
        let context_window = crate::resilience::extract_model_context_window(item);
        let max_tokens = ["max_output_tokens", "max_tokens", "output_token_limit"]
            .iter()
            .find_map(|k| item.get(*k).and_then(Value::as_u64))
            .or_else(|| {
                item.get("top_provider")
                    .and_then(|tp| tp.get("max_completion_tokens"))
                    .and_then(Value::as_u64)
            })
            .filter(|&v| v > 0)
            .map(|v| v as usize);
        if context_window.is_some() || max_tokens.is_some() {
            meta.insert(id.to_string(), CachedModelMeta { context_window, max_tokens });
        }
    }
    Some((ids, meta))
}

/// Extracts model IDs from an OpenAI-style `{ "data": [{ "id": "..." }] }` response.
pub fn parse_catalog_ids(data: &Value) -> Option<Vec<String>> {
    parse_catalog_entries(data).map(|(ids, _)| ids)
}

async fn fetch_catalog_entries(
    url: &str,
    with_opencode_headers: bool,
) -> Option<(Vec<String>, HashMap<String, CachedModelMeta>)> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
        .ok()?;
    let mut req = client.get(url);
    if with_opencode_headers {
        for (k, v) in opencode_headers("default") {
            req = req.header(&k, v);
        }
    }
    let resp = req.send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let json: Value = resp.json().await.ok()?;
    parse_catalog_entries(&json)
}

/// Refreshes both OpenCode and Kilo catalogs concurrently, keeping last-known data per source on failure.
pub async fn refresh_catalog_cache() -> CatalogCache {
    refresh_catalog_cache_with_urls(API_MODELS_URL, KILO_MODELS_URL).await
}

/// Refreshes catalogs from explicit endpoints (primarily for tests or custom gateways).
pub async fn refresh_catalog_cache_with_urls(opencode_url: &str, kilo_url: &str) -> CatalogCache {
    let (opencode, kilo) = tokio::join!(
        fetch_catalog_entries(opencode_url, true),
        fetch_catalog_entries(kilo_url, false),
    );
    let prior = load_catalog_cache();
    let changed = opencode.is_some() || kilo.is_some();
    let mut merged_meta = prior.meta.unwrap_or_default();
    let oc_ids = opencode.map(|(ids, m)| {
        merged_meta.extend(m);
        ids
    });
    let kilo_ids = kilo.map(|(ids, m)| {
        merged_meta.extend(m);
        ids
    });
    let next = CatalogCache {
        fetched_at: if changed { now_ms() } else { prior.fetched_at },
        opencode: oc_ids.or(prior.opencode),
        kilo: kilo_ids.or(prior.kilo),
        meta: if merged_meta.is_empty() { None } else { Some(merged_meta) },
    };
    if changed {
        save_catalog_cache(&next);
        set_alive_catalog(models_from_cache(&next));
    }
    next
}

static ALIVE_CATALOG: OnceLock<RwLock<Vec<RegisteredModel>>> = OnceLock::new();

fn catalog_lock() -> &'static RwLock<Vec<RegisteredModel>> {
    ALIVE_CATALOG.get_or_init(|| {
        let cached = load_catalog_cache();
        let initial = if cached.opencode.as_ref().is_some_and(|v| !v.is_empty())
            || cached.kilo.as_ref().is_some_and(|v| !v.is_empty())
        {
            models_from_cache(&cached)
        } else {
            all_curated_models()
        };
        RwLock::new(initial)
    })
}

/// Returns the currently active free model catalog served at `/v1/models`.
pub fn get_alive_catalog() -> Vec<RegisteredModel> {
    match catalog_lock().read() {
        Ok(guard) => guard.clone(),
        Err(_) => all_curated_models(),
    }
}

/// Replaces the in-memory live free model catalog.
pub fn set_alive_catalog(models: Vec<RegisteredModel>) {
    if let Ok(mut g) = catalog_lock().write() {
        *g = models;
    }
}

/// Loads cached models immediately or refreshes from upstream if the cache has never been populated.
pub async fn ensure_alive_catalog() -> Vec<RegisteredModel> {
    let cached = load_catalog_cache();
    let usable = cached.opencode.as_ref().map_or(0, Vec::len)
        + cached.kilo.as_ref().map_or(0, Vec::len)
        > 0;
    if usable {
        let models = models_from_cache(&cached);
        set_alive_catalog(models.clone());
        return models;
    }
    let refreshed = refresh_catalog_cache().await;
    let models = if refreshed.opencode.is_some() || refreshed.kilo.is_some() {
        models_from_cache(&refreshed)
    } else {
        all_curated_models()
    };
    set_alive_catalog(models.clone());
    models
}
