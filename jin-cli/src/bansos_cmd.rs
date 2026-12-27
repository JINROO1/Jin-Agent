//! CLI handler for `jin bansos ...` subcommands: extension install/uninstall,
//! status, model catalog refresh, relay pool & Cloudflare/Vercel deployers,
//! WARP `/64` IPv6 hopping, and standalone OpenAI-compatible proxy mode.

use anyhow::{bail, Result};
use jin_core::bansos::{
    commit_relay_state, deploy_cloudflare_relay, deploy_vercel_relay, describe_proxy,
    ensure_alive_catalog, full_status_summary, get_alive_catalog, hop_and_track,
    install_embedded_extension, install_warp_binaries, models_from_cache, proactive_policy,
    recent_logs, refresh_catalog_cache, refresh_opencode_ua, remove_relay, resolve_relay_state,
    set_alive_catalog, set_relay, set_warp_auto_activated, shared_proxy,
    uninstall_embedded_extension, warp_engine, StatusBar, HOST,
};

fn print_bansos_help() {
    println!(
        r#"jin bansos — Free OpenCode Zen + KiloCode models, relays, and WARP /64 hop

USAGE:
  jin bansos install [--no-trust] [--refresh]   Install embedded jin-bansos extension
  jin bansos uninstall                          Remove jin-bansos extension & provider
  jin bansos status                             Show proxy, relay pool, WARP & models status
  jin bansos models [--refresh]                 List (or live-refresh) free models
  jin bansos on | off                           Enable or disable cloud relay egress
  jin bansos list                               List saved cloud relays
  jin bansos url <https://...>                  Save & activate a cloud relay URL
  jin bansos use <https://...>                  Switch active relay & turn relay ON
  jin bansos remove <https://...>               Remove a saved relay URL
  jin bansos show | hide                        Show/hide TUI status-bar indicator
  jin bansos deploy [cloudflare|vercel] [--token <T>] [--name <N>]
                                                Deploy a hardened relay Worker / Edge route
  jin bansos warp setup                         Download & verify wgcf + wireproxy (SHA-256)
  jin bansos warp on | off | hop | status       Manage WARP /64 IPv6 WireGuard egress
  jin bansos warp proactive <on|off>            Toggle proactive /64 rotation before limits
  jin bansos proxy [--port <PORT>]              Run the OpenAI-compatible loopback proxy
  jin bansos logs [--limit <N>]                 Show recent debug log lines"#
    );
}

/// Executes `jin bansos <subcommand ...>`.
pub async fn run_bansos_command(args: &[String]) -> Result<()> {
    let sub = args.first().map(|s| s.to_ascii_lowercase()).unwrap_or_else(|| "help".to_string());
    let rest = if args.is_empty() { &[] } else { &args[1..] };

    match sub.as_str() {
        "help" | "-h" | "--help" => {
            print_bansos_help();
            Ok(())
        }
        "install" => {
            let trust = !rest.iter().any(|a| a == "--no-trust");
            let refresh = rest.iter().any(|a| a == "--refresh");
            let report = install_embedded_extension(trust).map_err(|e| anyhow::anyhow!(e))?;
            println!("Installed jin-bansos to {}", report.dest_dir.display());
            println!("  SHA-256:  {}", report.sha256);
            println!("  Trusted:  {}", report.trusted);
            println!(
                "  Provider: {}",
                if report.provider_registered {
                    "registered 'bansos' in config.toml"
                } else {
                    "already configured"
                }
            );
            if refresh {
                refresh_opencode_ua().await;
                let live_ids = refresh_catalog_cache().await;
                set_alive_catalog(models_from_cache(&live_ids));
                let models = get_alive_catalog();
                println!("  Models:   {} active free models", models.len());
            } else {
                let models = ensure_alive_catalog().await;
                println!("  Models:   {} curated/cached free models", models.len());
            }
            println!("\nQuick start:");
            println!("  jin --provider bansos --model kilo-auto/free");
            println!("  jin bansos status");
            Ok(())
        }
        "uninstall" => {
            let removed = uninstall_embedded_extension().map_err(|e| anyhow::anyhow!(e))?;
            if removed {
                println!("Uninstalled jin-bansos extension and removed 'bansos' provider registration.");
            } else {
                println!("jin-bansos was not installed.");
            }
            Ok(())
        }
        "status" => {
            println!("{}", full_status_summary().await);
            Ok(())
        }
        "models" | "refresh-models" => {
            let refresh = sub == "refresh-models" || rest.iter().any(|a| a == "--refresh" || a == "-r");
            let models = if refresh {
                refresh_opencode_ua().await;
                let live = refresh_catalog_cache().await;
                set_alive_catalog(models_from_cache(&live));
                get_alive_catalog()
            } else {
                ensure_alive_catalog().await
            };
            println!("jin-bansos active free models ({}):", models.len());
            for m in models {
                println!(
                    "  {:<32} [{:<8}] ctx={:<7} max={:<6} reasoning={}",
                    m.def.id,
                    m.source.as_str(),
                    m.def.context_window,
                    m.def.max_tokens,
                    m.def.reasoning
                );
            }
            Ok(())
        }
        "on" => {
            let next = commit_relay_state(|s| {
                if s.url.is_empty() {
                    if let Some(first) = s.relays.first().cloned() {
                        s.url = first.url;
                    }
                }
                s.enabled = !s.url.is_empty();
            })
            .map_err(|e| anyhow::anyhow!(e))?;
            if next.enabled {
                println!("Relay ON -> {}", next.url);
            } else {
                println!("No relay URL saved yet. Run `jin bansos deploy` or `jin bansos url <URL>`.");
            }
            Ok(())
        }
        "off" => {
            commit_relay_state(|s| s.enabled = false).map_err(|e| anyhow::anyhow!(e))?;
            println!("Relay OFF (direct / WARP egress)");
            Ok(())
        }
        "show" => {
            commit_relay_state(|s| s.status_bar = StatusBar::Shown).map_err(|e| anyhow::anyhow!(e))?;
            println!("Bansos status bar indicator shown.");
            Ok(())
        }
        "hide" => {
            commit_relay_state(|s| s.status_bar = StatusBar::Hidden).map_err(|e| anyhow::anyhow!(e))?;
            println!("Bansos status bar indicator hidden.");
            Ok(())
        }
        "list" => {
            let s = resolve_relay_state();
            if s.relays.is_empty() {
                println!("No saved relays.");
            } else {
                println!("Saved relays (status: {}):", if s.enabled { "ON" } else { "OFF" });
                for r in &s.relays {
                    let star = if r.url == s.url { "★" } else { " " };
                    let auth_tag = if r.auth.is_some() { " [auth]" } else { "" };
                    println!("  {star} {} ({}){auth_tag}", r.url, r.label.as_deref().unwrap_or("manual"));
                }
            }
            Ok(())
        }
        "url" | "use" => {
            let Some(url) = rest.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                bail!("usage: jin bansos {sub} <https://relay-url>");
            };
            let label = rest.get(1).map(|s| s.as_str()).unwrap_or("manual");
            let next = commit_relay_state(|s| set_relay(s, true, url, Some(label), None))
                .map_err(|e| anyhow::anyhow!(e))?;
            println!("Relay ON -> {}", next.url);
            Ok(())
        }
        "remove" => {
            let Some(url) = rest.first().map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                bail!("usage: jin bansos remove <https://relay-url>");
            };
            let next = commit_relay_state(|s| {
                remove_relay(s, url);
                if s.url == url {
                    if let Some(first) = s.relays.first() {
                        s.url = first.url.clone();
                    } else {
                        s.url.clear();
                        s.enabled = false;
                    }
                }
            })
            .map_err(|e| anyhow::anyhow!(e))?;
            println!("Removed relay '{url}'. Saved relays: {}", next.relays.len());
            Ok(())
        }
        "deploy" => handle_cli_deploy(rest).await,
        "warp" => handle_cli_warp(rest).await,
        "proxy" => {
            if let Some(idx) = rest.iter().position(|a| a == "--port") {
                if let Some(port_s) = rest.get(idx + 1) {
                    std::env::set_var("BANSOS_PORT", port_s);
                }
            }
            refresh_opencode_ua().await;
            let _ = ensure_alive_catalog().await;
            let port = shared_proxy().await.map_err(|e| anyhow::anyhow!(e))?;
            println!("jin-bansos OpenAI-compatible proxy listening on http://{HOST}:{port}/v1");
            println!("Press Ctrl+C to stop.");
            tokio::signal::ctrl_c().await?;
            Ok(())
        }
        "logs" => {
            let limit = rest
                .windows(2)
                .find(|w| w[0] == "--limit")
                .and_then(|w| w[1].parse::<usize>().ok())
                .unwrap_or(50);
            let lines = recent_logs(limit);
            if lines.is_empty() {
                println!("No recent bansos log entries. ({})", describe_proxy());
            } else {
                for l in lines {
                    println!("{l}");
                }
            }
            Ok(())
        }
        other => bail!("unknown `jin bansos` subcommand '{other}'. Run `jin bansos help`."),
    }
}

async fn handle_cli_deploy(rest: &[String]) -> Result<()> {
    let mut target = "cloudflare";
    let mut token: Option<String> = None;
    let mut name: Option<String> = None;
    let mut positional = Vec::new();
    let mut i = 0;
    while i < rest.len() {
        match rest[i].as_str() {
            "--token" if i + 1 < rest.len() => {
                token = Some(rest[i + 1].clone());
                i += 2;
            }
            "--name" if i + 1 < rest.len() => {
                name = Some(rest[i + 1].clone());
                i += 2;
            }
            "cloudflare" | "cf" | "vercel" => {
                target = if rest[i] == "vercel" { "vercel" } else { "cloudflare" };
                i += 1;
            }
            other => {
                positional.push(other.to_string());
                i += 1;
            }
        }
    }
    if token.is_none() {
        token = positional.first().cloned().or_else(|| {
            let env_key = if target == "vercel" {
                "VERCEL_TOKEN"
            } else {
                "CLOUDFLARE_API_TOKEN"
            };
            std::env::var(env_key).ok().filter(|s| !s.trim().is_empty())
        });
    }
    if name.is_none() && positional.len() >= 2 {
        name = Some(positional[1].clone());
    }
    let Some(tok) = token.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) else {
        bail!(
            "missing API token. Pass `--token <TOKEN>` or set {}",
            if target == "vercel" { "VERCEL_TOKEN" } else { "CLOUDFLARE_API_TOKEN" }
        );
    };
    let deploy_name = name.unwrap_or_else(|| format!("bansos-relay-{}", jin_core::bansos::now_ms() / 1000));
    if target == "vercel" {
        let url = deploy_vercel_relay(&tok, &deploy_name, |msg| println!("  {msg}"))
            .await
            .map_err(|e| anyhow::anyhow!(e))?;
        let next = commit_relay_state(|s| set_relay(s, true, &url, Some(&format!("deployed {deploy_name}")), None))
            .map_err(|e| anyhow::anyhow!(e))?;
        println!("Vercel relay live & active -> {}", next.url);
    } else {
        let (url, auth) = deploy_cloudflare_relay(&tok, &deploy_name, |msg| println!("  {msg}"))
            .await
            .map_err(|e| anyhow::anyhow!(e))?;
        let next = commit_relay_state(|s| {
            set_relay(s, true, &url, Some(&format!("deployed {deploy_name}")), Some(&auth))
        })
        .map_err(|e| anyhow::anyhow!(e))?;
        println!("Cloudflare Workers relay live & active -> {}", next.url);
    }
    Ok(())
}

async fn handle_cli_warp(rest: &[String]) -> Result<()> {
    let sub = rest.first().map(|s| s.to_ascii_lowercase()).unwrap_or_else(|| "status".to_string());
    match sub.as_str() {
        "setup" => {
            let bin_dir = warp_engine().lock().await.bin_dir.clone();
            let (wgcf, wireproxy) = install_warp_binaries(&bin_dir, |msg| println!("  {msg}"))
                .await
                .map_err(|e| anyhow::anyhow!(e))?;
            println!("WARP binaries ready:");
            println!("  wgcf:      {}", wgcf.display());
            println!("  wireproxy: {}", wireproxy.display());
            Ok(())
        }
        "on" => {
            let (ok, proxy_url, err_opt) = {
                let mut eng = warp_engine().lock().await;
                let ok = eng.ensure_started().await;
                let st = eng.status();
                (ok, st.proxy_url, st.last_error)
            };
            if !ok {
                bail!("{}", err_opt.unwrap_or_else(|| "WARP failed to start".to_string()));
            }
            commit_relay_state(|s| {
                let mut w = s.warp.take().unwrap_or_default();
                w.enabled = true;
                s.warp = Some(w);
            })
            .map_err(|e| anyhow::anyhow!(e))?;
            println!("WARP ON via {proxy_url}");
            Ok(())
        }
        "off" => {
            warp_engine().lock().await.stop().await;
            set_warp_auto_activated(false);
            commit_relay_state(|s| {
                let mut w = s.warp.take().unwrap_or_default();
                w.enabled = false;
                s.warp = Some(w);
            })
            .map_err(|e| anyhow::anyhow!(e))?;
            println!("WARP OFF");
            Ok(())
        }
        "hop" => {
            let prev_ip = warp_engine().lock().await.last_ip().map(str::to_string);
            let res = hop_and_track(true).await;
            if res.ok {
                println!(
                    "WARP hopped IPv6 /64: {} -> {}",
                    prev_ip.as_deref().unwrap_or("?"),
                    res.ip.as_deref().unwrap_or("?")
                );
            } else {
                bail!("WARP hop failed: {}", res.error.unwrap_or_else(|| "unknown error".into()));
            }
            Ok(())
        }
        "proactive" => {
            let val = rest.get(1).map(|s| s.to_ascii_lowercase());
            match val.as_deref() {
                Some("on") => {
                    commit_relay_state(|s| {
                        let mut w = s.warp.take().unwrap_or_default();
                        w.proactive = Some(true);
                        s.warp = Some(w);
                    })
                    .map_err(|e| anyhow::anyhow!(e))?;
                    if let Ok(mut p) = proactive_policy().lock() {
                        p.set_enabled(true);
                    }
                    println!("WARP proactive /64 rotation ON");
                }
                Some("off") => {
                    commit_relay_state(|s| {
                        let mut w = s.warp.take().unwrap_or_default();
                        w.proactive = Some(false);
                        s.warp = Some(w);
                    })
                    .map_err(|e| anyhow::anyhow!(e))?;
                    if let Ok(mut p) = proactive_policy().lock() {
                        p.set_enabled(false);
                    }
                    println!("WARP proactive /64 rotation OFF");
                }
                _ => {
                    let s = resolve_relay_state();
                    let disabled = s.warp.as_ref().and_then(|w| w.proactive) == Some(false);
                    if let Ok(p) = proactive_policy().lock() {
                        println!(
                            "Proactive /64 rotation: {} ({})",
                            if disabled { "OFF (config)" } else if p.settings().enabled { "ON" } else { "OFF" },
                            p.summary(jin_core::bansos::now_ms())
                        );
                    }
                }
            }
            Ok(())
        }
        "status" => {
            let ws = warp_engine().lock().await.status();
            println!("WARP status:");
            println!("  installed:         {}", ws.installed);
            println!("  running:           {}", ws.running);
            println!("  proxy_url:         {}", ws.proxy_url);
            println!("  last_ip:           {}", ws.last_ip.as_deref().unwrap_or("(none)"));
            println!("  hops:              {}", ws.hops);
            println!("  burnt_blocks_today:{}", ws.burnt_blocks_today);
            Ok(())
        }
        other => bail!("unknown warp subcommand '{other}' (expected setup|on|off|hop|proactive|status)"),
    }
}
