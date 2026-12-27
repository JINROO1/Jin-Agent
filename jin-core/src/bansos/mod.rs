//! Pure-Rust rewrite of `pi-bansos` (`jin-bansos`): keyless free OpenAI-compatible
//! model proxy (OpenCode Zen/Inference + KiloCode gateway), tool-gate wire
//! aliasing, health triage & Kilo fallback, Cloudflare Workers / Vercel relay
//! pool + deployment, and WARP `/64` IPv6 egress hopping.

pub mod core;
pub mod health;
pub mod installer;
pub mod models;
pub mod proxy;
pub mod relay;
pub mod stream;
pub mod warp;
pub mod wire;

#[cfg(test)]
mod tests;

pub use self::core::{
    agent_state_dir, atomic_write_0600, bansos_extension_dir, bansos_log, configured_port,
    is_extension_installed, now_ms, recent_logs, LocalRateLimiter, RateLimitResult, Upstream,
    API_MODELS_URL, DAILY_LIMIT, DAY_MS, DEFAULT_KILO_FALLBACK_MODEL, DEFAULT_PORT, HOST,
    HOUR_MS, KILO_CHAT_URL, KILO_HOURLY_LIMIT, KILO_MODELS_URL, OPENCODE_CIPHER_LIST,
    OPENCODE_UA_FALLBACK, OPENCODE_USER_AGENT_ENV, RELAY_MAX_TOKENS, UPSTREAM_OPENCODE,
};
pub use self::health::{
    clamp_retry_after_seconds, classify_upstream_error, client_retry_after_header,
    retry_after_seconds, Cooldown, UpstreamErrorKind, UpstreamHealth, MAX_CLIENT_RETRY_AFTER_SEC,
};
pub use self::installer::{
    default_bansos_provider_preset, install_embedded_extension, install_embedded_extension_at,
    uninstall_embedded_extension, uninstall_embedded_extension_at, BansosInstallReport,
    BANSOS_EXTENSION_NAME, BANSOS_EXTENSION_README, BANSOS_EXTENSION_SKILL,
    BANSOS_EXTENSION_TOML,
};
pub use self::models::{
    all_curated_models, ensure_alive_catalog, get_alive_catalog, is_kilo_model,
    kilo_max_tokens_for, known_kilo_models, known_opencode_models, load_catalog_cache,
    lookup_model_def, models_cache_file, models_from_cache, parse_catalog_entries,
    parse_catalog_ids, refresh_catalog_cache, refresh_catalog_cache_with_urls, save_catalog_cache,
    set_alive_catalog, CachedModelMeta, CatalogCache, ModelDef, ProviderApi, RegisteredModel,
};
pub use self::proxy::{
    describe_proxy, get_proxy_state, release_shared_proxy, sanitize_opencode_headers,
    shared_proxy, start_proxy_with_config, validate_proxy_path, ProxyConfig, ProxyHandle,
    ProxyState,
};
pub use self::relay::{
    auto_deploy_relay_if_env_available, build_client, build_cloudflare_relay_worker,
    builtin_default_relays, cloudflare_script_name, commit_relay_state, deploy_cloudflare_relay,
    deploy_vercel_relay, ensure_relay, format_reqwest_error, get_relay_hits, get_relay_state,
    legacy_relay_state_file, load_relay_state, note_relay_hit, relay_fetch, relay_state_file,
    remove_relay, resolve_ipv4_addrs, resolve_relay_state, save_relay_state,
    send_request_with_fallback, set_relay, set_relay_state, KnownRelay, RelayPoolHealth,
    RelayState, StatusBar, WarpConfig, DEFAULT_RELAY_URL, FALLBACK_RELAY_URL,
    RELAY_CONNECT_TIMEOUT_MS, VERCEL_RELAY_WORKER,
};
pub use self::stream::{
    build_kilo_fallback_body, rewrite_model_in_json, rewrite_model_in_sse_line,
    StreamLineRestorer, ToolAliasRestorer, MAX_CARRY_CHARS,
};
pub use self::warp::{
    configured_warp_port, ensure_warp_binaries_for_auto_hop, expand_ipv6,
    extract_file_from_tar_gz, get_warp_hits, hop_and_track, install_warp_binaries,
    is_warp_auto_activated, normalize_wireguard_profile, note_warp_hit, prefix64,
    proactive_hop_allowed, proactive_hop_settings_from_env, proactive_policy,
    proactive_turn_opening, same_block, set_warp_auto_activated, warp_engine,
    warp_recovery_available, HopResult, ProactiveHopDecision, ProactiveHopPolicy,
    ProactiveHopReason, ProactiveHopSettings, WarpHopEngine, WarpStatus, BURNT_BLOCKS_MAX,
    DEFAULT_MAX_HOPS, DEFAULT_WARP_PROXY_PORT, HOP_COOLDOWN_MS, MIN_PROACTIVE_HOP_INTERVAL_MS,
    PROACTIVE_HOP_BACKOFF_MS, PROACTIVE_HOP_WAIT_MS, READY_TIMEOUT_MS,
};
pub use self::wire::{
    burn_opencode_session, client_session_key, current_opencode_session,
    ensure_chat_fingerprint_tools, ensure_env_fingerprint, ensure_responses_fingerprint_tools,
    env_fingerprint_note, generate_request_id, generate_session_id, get_opencode_ua,
    is_valid_opencode_ua, is_valid_session_id, opencode_exact_tools, opencode_headers,
    refresh_opencode_ua, transform_opencode_body, OpencodeTransformResult,
};

/// Formats the compact `bansos` status bar indicator when installed and shown.
pub fn status_bar_text() -> Option<String> {
    if !is_extension_installed() {
        return None;
    }
    let state = get_relay_state();
    if state.status_bar == StatusBar::Hidden {
        return None;
    }
    if matches!(get_proxy_state(), ProxyState::Failed(_)) {
        return Some("bansos: proxy down".to_string());
    }
    if get_alive_catalog().is_empty() {
        return Some("bansos: no models".to_string());
    }
    let warp_manual = state.warp.as_ref().is_some_and(|w| w.enabled);
    let warp_auto = is_warp_auto_activated();
    if warp_manual || warp_auto {
        let label = if warp_auto && !warp_manual {
            "warp(auto)"
        } else {
            "warp"
        };
        return Some(if state.enabled {
            format!("{label}+relay: ON")
        } else {
            format!("{label}: ON")
        });
    }
    Some(if state.enabled {
        "relay: ON".to_string()
    } else {
        "relay: OFF".to_string()
    })
}

/// Returns a multi-line human-readable status summary matching `/bansos status`.
pub async fn full_status_summary() -> String {
    let state = resolve_relay_state();
    let ws = warp_engine().lock().await.status();
    let warp_on = state.warp.as_ref().is_some_and(|w| w.enabled) || is_warp_auto_activated();
    let warp_mode = if is_warp_auto_activated() && !state.warp.as_ref().is_some_and(|w| w.enabled)
    {
        "ON (auto)"
    } else {
        "ON"
    };
    let proactive_summary = {
        let p = proactive_policy().lock();
        match p {
            Ok(guard)
                if guard.settings().enabled
                    && state.warp.as_ref().and_then(|w| w.proactive) != Some(false) =>
            {
                guard.summary(now_ms())
            }
            _ => "OFF".to_string(),
        }
    };
    let installed_str = if is_extension_installed() {
        "installed"
    } else {
        "not installed (`jin bansos install`)"
    };
    let relay_line = if state.enabled {
        format!(
            "Relay ON -> {} | hits={} | saved={}",
            state.url,
            get_relay_hits(),
            state.relays.len()
        )
    } else {
        format!(
            "Relay OFF (direct) | hits={} | saved={}",
            get_relay_hits(),
            state.relays.len()
        )
    };
    let ip_suffix = ws
        .last_ip
        .as_deref()
        .map(|ip| format!(" ({ip})"))
        .unwrap_or_default();
    let bins = if ws.installed {
        "installed"
    } else {
        "missing (/bansos warp setup)"
    };
    let warp_line = format!(
        "WARP {} | running={}{} | hops={} | proactive={} | hits={} | binaries={}",
        if warp_on { warp_mode } else { "OFF" },
        ws.running,
        ip_suffix,
        ws.hops,
        proactive_summary,
        get_warp_hits(),
        bins
    );
    let catalog_count = get_alive_catalog().len();
    let status_bar_str = match state.status_bar {
        StatusBar::Shown => "shown",
        StatusBar::Hidden => "hidden",
    };
    [
        format!("jin-bansos extension: {installed_str}"),
        relay_line,
        warp_line,
        describe_proxy(),
        format!("Free models active: {catalog_count}"),
        format!("Status bar: {status_bar_str}"),
    ]
    .join("\n")
}
