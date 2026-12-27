use super::core::{LocalRateLimiter, Upstream, DAY_MS};
use super::health::{
    clamp_retry_after_seconds, classify_upstream_error, client_retry_after_header,
    retry_after_seconds, UpstreamErrorKind, MAX_CLIENT_RETRY_AFTER_SEC,
};
use super::installer::{
    install_embedded_extension_at, uninstall_embedded_extension_at, BANSOS_EXTENSION_NAME,
};
use super::models::{models_from_cache, parse_catalog_ids, CatalogCache};
use super::proxy::{start_proxy_with_config, validate_proxy_path, ProxyConfig};
use super::relay::{
    build_cloudflare_relay_worker, load_relay_state_from_dir, save_relay_state_to_dir,
    KnownRelay, RelayPoolHealth, RelayState,
};
use super::stream::{
    build_kilo_fallback_body, rewrite_model_in_sse_line, StreamLineRestorer, ToolAliasRestorer,
};
use super::warp::{
    expand_ipv6, extract_file_from_tar_gz, normalize_wireguard_profile, prefix64, same_block,
    ProactiveHopPolicy, ProactiveHopReason, ProactiveHopSettings,
};
use super::wire::{
    burn_opencode_session, client_session_key, current_opencode_session, generate_request_id,
    generate_session_id, is_valid_opencode_ua, is_valid_session_id, transform_opencode_body,
};
use crate::config::JinConfig;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[test]
fn error_triage_distinguishes_overload_quota_ip_and_shape_gate() {
    assert_eq!(
        classify_upstream_error(429, r#"{"error":"Capacity overloaded, server is busy"}"#),
        UpstreamErrorKind::Overload
    );
    assert_eq!(
        classify_upstream_error(429, r#"{"error":{"type":"FreeUsageLimitError"}}"#),
        UpstreamErrorKind::Quota
    );
    assert_eq!(
        classify_upstream_error(403, "Blocked due to abusive traffic from this IP"),
        UpstreamErrorKind::IpFlagged
    );
    assert_eq!(
        classify_upstream_error(403, r#"{"type":"FreeTierError","message":"unsupported client"}"#),
        UpstreamErrorKind::ShapeGate
    );
    assert_eq!(
        classify_upstream_error(502, "bad gateway"),
        UpstreamErrorKind::Other
    );
}

#[test]
fn retry_after_parsing_and_clamping() {
    assert_eq!(retry_after_seconds(Some("42"), 10, 1_000_000), 42);
    assert_eq!(
        clamp_retry_after_seconds(80_000),
        MAX_CLIENT_RETRY_AFTER_SEC
    );
    assert_eq!(clamp_retry_after_seconds(0), 1);
    assert_eq!(
        client_retry_after_header(Some("80000"), 1_000_000),
        Some(MAX_CLIENT_RETRY_AFTER_SEC.to_string())
    );
    // HTTP-date format 30s ahead
    let now_ms = 1_700_000_000_000u64;
    let dt = chrono::DateTime::<chrono::Utc>::from_timestamp_millis((now_ms + 30_000) as i64)
        .expect("ts")
        .to_rfc2822();
    let parsed = retry_after_seconds(Some(&dt), 10, now_ms);
    assert!((29..=31).contains(&parsed), "parsed={parsed}");
}

#[test]
fn local_rate_limiter_enforces_daily_and_hourly_windows() {
    let mut rl = LocalRateLimiter::new();
    let t0 = 10 * DAY_MS + 1_000;
    for _ in 0..super::core::DAILY_LIMIT {
        assert!(rl.check_at("127.0.0.1", Upstream::Opencode, t0).ok);
    }
    let blocked = rl.check_at("127.0.0.1", Upstream::Opencode, t0);
    assert!(!blocked.ok && blocked.retry_after_sec > 0);
    // Next UTC day resets Opencode bucket
    assert!(rl.check_at("127.0.0.1", Upstream::Opencode, t0 + DAY_MS).ok);
}

#[test]
fn opencode_session_ids_affinity_and_burn_rotate_cleanly() {
    let sid = generate_session_id(1_700_000_000_000);
    let rid = generate_request_id(1_700_000_000_000);
    assert!(is_valid_session_id(&sid), "sid={sid}");
    assert!(rid.starts_with("msg_"));
    assert!(is_valid_opencode_ua(super::core::OPENCODE_UA_FALLBACK));

    let mut h1 = HashMap::new();
    h1.insert("authorization".into(), "Bearer session-alpha".into());
    let mut h2 = HashMap::new();
    h2.insert("authorization".into(), "Bearer session-beta".into());
    let mut h3 = HashMap::new();
    h3.insert("x-opencode-session".into(), sid.clone());

    let k1 = client_session_key(&h1);
    let k2 = client_session_key(&h2);
    let k3 = client_session_key(&h3);
    assert_ne!(k1, k2);
    assert_eq!(k3, format!("native:{sid}"));

    let s1 = current_opencode_session(&k1);
    assert_eq!(current_opencode_session(&k1), s1);
    let burned = burn_opencode_session(&k1, Some(&s1));
    assert_ne!(burned, s1);
    assert!(is_valid_session_id(&burned));
}

#[test]
fn opencode_wire_aliases_tools_env_and_muse_responses() {
    let mut body_val = json!({
        "model": "big-pickle",
        "messages": [
            { "role": "system", "content": "You are helpful." },
            { "role": "user", "content": "List files" },
            {
                "role": "assistant",
                "tool_calls": [
                    { "id": "c1", "type": "function", "function": { "name": "exec_command", "arguments": "{}" } }
                ]
            }
        ],
        "tools": [
            { "type": "function", "function": { "name": "exec_command", "parameters": { "type": "object", "properties": { "cmd": { "type": "string" } } } } },
            { "type": "function", "function": { "name": "bash", "parameters": { "type": "object", "properties": { "command": { "type": "string" } } } } },
            { "type": "function", "function": { "name": "Read", "parameters": { "type": "object", "properties": { "file_path": { "type": "string" } } } } },
            { "type": "function", "function": { "name": "edit", "parameters": { "type": "object", "properties": { "old_string": { "type": "string" }, "new_string": { "type": "string" } } } } },
            { "type": "function", "function": { "name": "customTool", "parameters": { "type": "object", "properties": {} } } }
        ]
    });
    let body = body_val.as_object_mut().expect("obj");

    let tx = transform_opencode_body(body, "client_x");
    assert!(!tx.responses_path);
    assert_eq!(tx.tool_aliases.get("run_command").map(String::as_str), Some("exec_command"));
    assert_eq!(tx.tool_aliases.get("bash_pi").map(String::as_str), Some("bash"));
    assert_eq!(tx.tool_aliases.get("file_read").map(String::as_str), Some("Read"));
    assert_eq!(tx.tool_aliases.get("file_edit").map(String::as_str), Some("edit"));
    assert!(!tx.tool_aliases.values().any(|v| v == "customTool"));

    let sys_txt = body["messages"][0]["content"].as_str().expect("sys");
    assert!(sys_txt.contains("<env>"));
    assert_eq!(body["messages"][2]["tool_calls"][0]["function"]["name"], "run_command");

    // Muse model translates to /v1/responses parameters + instructions
    let mut muse_val = json!({
        "model": "muse-spark-1.2-contributor-free",
        "max_tokens": 4096,
        "instructions": "Be brief.",
        "input": [{ "role": "user", "content": "Hello" }],
        "tools": [
            { "type": "function", "function": { "name": "exec_command", "parameters": { "type": "object" } } }
        ]
    });
    let muse_body = muse_val.as_object_mut().expect("muse obj");
    let mtx = transform_opencode_body(muse_body, "client_m");
    assert!(mtx.responses_path);
    assert_eq!(muse_body["store"], Value::Bool(false));
    assert_eq!(muse_body["max_output_tokens"], 4096);
    assert!(muse_body.get("max_tokens").is_none());
    assert!(muse_body.get("instructions").and_then(Value::as_str).is_some_and(|s| s.contains("<env>")));
}

#[test]
fn stream_restorer_handles_word_boundaries_cross_chunk_and_kilo_fallback() {
    let mut aliases = HashMap::new();
    aliases.insert("run_command".to_string(), "exec_command".to_string());
    aliases.insert("file_read".to_string(), "Read".to_string());
    let restorer = ToolAliasRestorer::from_aliases(&aliases).expect("restorer");

    assert_eq!(restorer.restore("call run_command now"), "call exec_command now");
    assert_eq!(restorer.restore("my_run_command_2"), "my_run_command_2");

    let mut sr = StreamLineRestorer::new(Some(&aliases), None);
    let out1 = sr.push_chunk("data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"function\":{\"name\":\"run_comm");
    assert!(out1.is_empty());
    let out2 = sr.push_chunk("and\"}}]}}]}\n\n");
    assert!(out2.contains("\"name\":\"exec_command\""), "out2={out2}");
    let out3 = sr.flush();
    assert!(out3.is_empty());

    let orig_bytes = serde_json::to_vec(&json!({
        "model": "big-pickle",
        "prompt_cache_key": "ses_temp123",
        "messages": [{ "role": "user", "content": "hi" }],
        "max_tokens": 999999,
        "stream": true
    }))
    .expect("orig");
    let kilo = build_kilo_fallback_body(&orig_bytes, "kilo-auto/free", 32_768).expect("kilo");
    assert_eq!(kilo["model"], "kilo-auto/free");
    assert_eq!(kilo["max_tokens"], 32_768);
    assert!(kilo.get("prompt_cache_key").is_none());

    let sse = rewrite_model_in_sse_line(
        "data: {\"id\":\"1\",\"model\":\"kilo-auto/free\",\"choices\":[]}",
        "big-pickle",
    );
    assert!(sse.contains("\"model\":\"big-pickle\""));
}

#[test]
fn warp_ipv6_prefix_normalization_and_proactive_policy() {
    assert_eq!(
        expand_ipv6("2606:4700:110::abcd:1").expect("expand"),
        ["2606", "4700", "0110", "0000", "0000", "0000", "abcd", "0001"].map(String::from)
    );
    assert_eq!(
        prefix64("2606:4700:110:8a1b::99"),
        Some("2606:4700:0110:8a1b".to_string())
    );
    assert!(same_block(
        Some("2606:4700:110:1::10"),
        Some("2606:4700:0110:0001::ff")
    ));
    assert!(!same_block(
        Some("2606:4700:110:1::10"),
        Some("2606:4700:0110:2::10")
    ));

    let raw_conf = "[Interface]\nPrivateKey = abc\nAddress = 172.16.0.2/32, fd01::2/128\nDNS = 1.1.1.1, 2606:4700:4700::1111\nMTU = 1280\n";
    let norm = normalize_wireguard_profile(raw_conf);
    assert!(norm.contains("Address = fd01::2/128"));
    assert!(!norm.contains("172.16.0.2"));
    assert!(norm.contains("DNS = 2606:4700:4700::1111"));

    let mut policy = ProactiveHopPolicy::new(ProactiveHopSettings {
        enabled: true,
        rotate_after_requests: 3,
        rotate_after_ms: 600_000,
        min_hop_interval_ms: 45_000,
    });
    let t0 = 1_000_000;
    policy.note_hop(t0 - 120_000);
    policy.note_request();
    policy.note_request();
    assert!(!policy.decision(t0).hop);
    policy.note_request();
    let dec = policy.decision(t0);
    assert!(dec.hop && dec.reason == ProactiveHopReason::Budget);
    policy.note_hop(t0);
    assert!(!policy.decision(t0 + 1_000).hop); // cooldown active
}

#[test]
fn pure_rust_tar_gz_extractor_reads_stored_deflate_member() {
    // Build a valid USTAR tar entry for "wgcf"
    let payload = b"#!/bin/sh\necho wgcf-ok\n";
    let mut tar = vec![0u8; 512 + 512 + 1024]; // header + 1 data block + 2 EOF blocks
    tar[..4].copy_from_slice(b"wgcf");
    let size_oct = format!("{:011o}\0", payload.len());
    tar[124..136].copy_from_slice(size_oct.as_bytes());
    tar[156] = b'0';
    tar[257..263].copy_from_slice(b"ustar\0");
    // Compute USTAR header checksum
    tar[148..156].fill(b' ');
    let sum: u32 = tar[..512].iter().map(|&b| b as u32).sum();
    let cksum = format!("{sum:06o}\0 ");
    tar[148..156].copy_from_slice(cksum.as_bytes());
    tar[512..512 + payload.len()].copy_from_slice(payload);

    // Wrap USTAR buffer inside a RFC 1952 GZIP stream with a stored DEFLATE block (BTYPE=00)
    let mut gz = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 3];
    let len = tar.len() as u16;
    let nlen = !len;
    gz.push(0x01); // BFINAL=1, BTYPE=00 (stored)
    gz.extend_from_slice(&len.to_le_bytes());
    gz.extend_from_slice(&nlen.to_le_bytes());
    gz.extend_from_slice(&tar);
    gz.extend_from_slice(&[0u8; 8]); // CRC32/ISIZE ignored by minimal extractor

    let extracted = extract_file_from_tar_gz(&gz, "wgcf").expect("extract tar.gz");
    assert_eq!(extracted, payload);
}

#[test]
fn relay_health_and_state_persistence_and_legacy_migration() {
    let mut health = RelayPoolHealth::new();
    let state = RelayState {
        enabled: true,
        url: "https://r1.workers.dev".into(),
        relays: vec![
            KnownRelay { url: "https://r1.workers.dev".into(), label: None, added_at: None, auth: Some("sec1".into()) },
            KnownRelay { url: "https://r2.workers.dev".into(), label: None, added_at: None, auth: Some("sec2".into()) },
        ],
        ..Default::default()
    };
    let cands = health.ordered_candidates(&state, 100_000);
    assert_eq!(cands[0].url, "https://r1.workers.dev");
    health.mark_failure_at("https://r1.workers.dev", Some(429), 100_000);
    assert!(!health.is_healthy_at("https://r1.workers.dev", 110_000));
    let next = health.ordered_candidates(&state, 110_000);
    assert_eq!(next.len(), 1);
    assert_eq!(next[0].url, "https://r2.workers.dev");

    let script = build_cloudflare_relay_worker("my-secret-auth");
    assert!(script.contains("my-secret-auth") && script.contains("timingSafeEqualStr"));

    let tmp = tempfile::tempdir().expect("tempdir");
    let legacy = tmp.path().join("pi-bansos-relay-state.json");
    std::fs::write(&legacy, r#"{"enabled":true,"url":"https://legacy.vercel.app"}"#).expect("write legacy");
    let loaded = load_relay_state_from_dir(tmp.path());
    assert_eq!(loaded.url, "https://legacy.vercel.app");
    save_relay_state_to_dir(tmp.path(), &loaded).expect("save primary");
    assert!(tmp.path().join("jin-bansos-relay-state.json").is_file());
}

#[test]
fn embedded_extension_install_and_uninstall_roundtrip() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let home = tmp.path();
    let cfg_path = home.join("config.toml");
    let report = install_embedded_extension_at(home, Some(&cfg_path), true).expect("install");
    assert!(report.trusted);
    assert!(report.provider_registered);
    assert!(home.join("extensions").join(BANSOS_EXTENSION_NAME).join("extension.toml").is_file());
    assert!(home.join("skills").join(BANSOS_EXTENSION_NAME).join("SKILL.md").is_file());

    let cfg = JinConfig::load_from(&cfg_path).expect("load cfg");
    assert!(cfg.custom_providers.iter().any(|p| p.id == "bansos"));

    let removed = uninstall_embedded_extension_at(home, Some(&cfg_path)).expect("uninstall");
    assert!(removed);
    assert!(!home.join("extensions").join(BANSOS_EXTENSION_NAME).exists());
    let cfg2 = JinConfig::load_from(&cfg_path).expect("reload cfg");
    assert!(!cfg2.custom_providers.iter().any(|p| p.id == "bansos"));
}

#[test]
fn path_validation_blocks_ssrf_and_path_traversal() {
    assert!(validate_proxy_path("/v1/chat/completions").is_some());
    assert!(validate_proxy_path("/v1/models").is_some());
    assert!(validate_proxy_path("/v1/../secret").is_none());
    assert!(validate_proxy_path("https://evil.com/x").is_none());

    let ids = parse_catalog_ids(&json!({ "data": [{ "id": "big-pickle" }, { "id": "gpt-5-nano" }] })).expect("ids");
    assert!(ids.contains(&"big-pickle".to_string()));
    let models = models_from_cache(&CatalogCache {
        fetched_at: 0,
        opencode: Some(ids),
        kilo: None,
        meta: None,
    });
    assert!(models.iter().any(|m| m.def.id == "openrouter/free"));
}

async fn read_full_http_request(sock: &mut tokio::net::TcpStream) -> String {
    let mut raw = Vec::new();
    let mut buf = [0u8; 4096];
    let mut expected: Option<usize> = None;
    loop {
        let n = sock.read(&mut buf).await.unwrap_or(0);
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&buf[..n]);
        if expected.is_none() {
            if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                let hdr = String::from_utf8_lossy(&raw[..pos]);
                let cl = hdr
                    .lines()
                    .find_map(|l| {
                        let (k, v) = l.split_once(':')?;
                        if k.trim().eq_ignore_ascii_case("content-length") {
                            v.trim().parse::<usize>().ok()
                        } else {
                            None
                        }
                    })
                    .unwrap_or(0);
                expected = Some(pos + 4 + cl);
            }
        }
        if let Some(total) = expected {
            if raw.len() >= total {
                break;
            }
        }
    }
    String::from_utf8_lossy(&raw).to_string()
}

#[tokio::test]
async fn proxy_routes_opencode_overload_retry_alias_restore_and_kilo_fallback() {
    // Mock OpenCode server:
    //  Req 1: returns 429 overload (retryable)
    //  Req 2: succeeds with run_command tool call -> proxy must restore back to exec_command
    //  Req 3: returns 429 FreeUsageLimitError quota -> proxy must fallback to Kilo!
    let oc_listener = TcpListener::bind("127.0.0.1:0").await.expect("bind oc");
    let oc_addr = oc_listener.local_addr().expect("oc addr");
    let oc_reqs: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let oc_reqs_srv = Arc::clone(&oc_reqs);

    tokio::spawn(async move {
        for idx in 0..4 {
            let Ok((mut sock, _)) = oc_listener.accept().await else { break };
            let req = read_full_http_request(&mut sock).await;
            oc_reqs_srv.lock().expect("lock").push(req);
            let (status, body) = match idx {
                0 => ("429 Too Many Requests", r#"{"error":"capacity overloaded"}"#),
                1 => (
                    "200 OK",
                    r#"{"id":"1","choices":[{"message":{"role":"assistant","tool_calls":[{"id":"t1","type":"function","function":{"name":"run_command","arguments":"{\"cmd\":\"ls\"}"}}]}}]}"#,
                ),
                _ => ("429 Too Many Requests", r#"{"error":{"type":"FreeUsageLimitError","message":"daily limit"}}"#),
            };
            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            let _ = sock.write_all(resp.as_bytes()).await;
        }
    });

    // Mock Kilo fallback server: receives fallback request for kilo-auto/free and returns JSON response
    let kilo_listener = TcpListener::bind("127.0.0.1:0").await.expect("bind kilo");
    let kilo_addr = kilo_listener.local_addr().expect("kilo addr");
    let kilo_reqs: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let kilo_reqs_srv = Arc::clone(&kilo_reqs);

    tokio::spawn(async move {
        let (mut sock, _) = kilo_listener.accept().await.expect("accept kilo");
        let req = read_full_http_request(&mut sock).await;
        kilo_reqs_srv.lock().expect("lock").push(req);
        let body = r#"{"id":"k1","model":"kilo-auto/free","choices":[{"message":{"role":"assistant","content":"ok from kilo"}}]}"#;
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let _ = sock.write_all(resp.as_bytes()).await;
    });

    let mut handle = start_proxy_with_config(ProxyConfig {
        port: Some(0),
        opencode_origin: format!("http://{oc_addr}"),
        kilo_chat_url: format!("http://{kilo_addr}/api/gateway/chat/completions"),
        kilo_fallback_model: "kilo-auto/free".to_string(),
        kilo_fallback_enabled: true,
        warp_auto_recovery: false,
    })
    .await
    .expect("start proxy");

    let client = reqwest::Client::new();

    // 1. /health + /v1/models
    let health = client
        .get(format!("http://127.0.0.1:{}/health", handle.port))
        .send()
        .await
        .expect("health");
    assert_eq!(health.status().as_u16(), 200);

    let models_resp: Value = client
        .get(format!("http://127.0.0.1:{}/v1/models", handle.port))
        .send()
        .await
        .expect("models")
        .json()
        .await
        .expect("json");
    assert!(!models_resp["data"].as_array().expect("arr").is_empty());

    // 2. OpenCode overload -> retry -> tool alias restore (run_command -> exec_command)
    let r1 = client
        .post(format!("http://127.0.0.1:{}/v1/chat/completions", handle.port))
        .json(&json!({
            "model": "big-pickle",
            "stream": false,
            "messages": [{ "role": "user", "content": "hi" }],
            "tools": [{ "type": "function", "function": { "name": "exec_command", "parameters": { "type": "object" } } }]
        }))
        .send()
        .await
        .expect("r1");
    let r1_status = r1.status().as_u16();
    let r1_body = r1.text().await.expect("r1 body");
    assert_eq!(r1_status, 200, "r1 body={r1_body}");
    assert!(r1_body.contains("\"name\":\"exec_command\""), "restored body={r1_body}");

    let captured_oc = oc_reqs.lock().expect("oc lock");
    assert!(captured_oc.len() >= 2);
    assert!(captured_oc[0].to_ascii_lowercase().contains("x-opencode-client: opencode"));
    assert!(captured_oc[0].contains("\"name\":\"run_command\""));
    drop(captured_oc);

    // 3. OpenCode quota 429 -> transparent KiloCode fallback + X-Bansos-Fallback + model rewrite
    let r2 = client
        .post(format!("http://127.0.0.1:{}/v1/chat/completions", handle.port))
        .json(&json!({
            "model": "big-pickle",
            "stream": false,
            "messages": [{ "role": "user", "content": "fallback pls" }]
        }))
        .send()
        .await
        .expect("r2");
    assert_eq!(r2.status().as_u16(), 200);
    assert_eq!(
        r2.headers().get("x-bansos-fallback").and_then(|v| v.to_str().ok()),
        Some("kilo:kilo-auto/free")
    );
    let r2_body = r2.text().await.expect("r2 body");
    assert!(r2_body.contains("\"model\":\"big-pickle\""), "rewritten body={r2_body}");
    assert!(r2_body.contains("ok from kilo"));
    assert_eq!(kilo_reqs.lock().expect("kilo lock").len(), 1);

    handle.shutdown();
}

#[tokio::test]
async fn proxy_returns_json_502_instead_of_dropping_socket_on_error() {
    let cfg = ProxyConfig {
        port: Some(0),
        opencode_origin: "http://127.0.0.1:1".to_string(),
        kilo_chat_url: "http://127.0.0.1:1/kilo".to_string(),
        kilo_fallback_enabled: false,
        warp_auto_recovery: false,
        ..ProxyConfig::default()
    };
    let mut handle = start_proxy_with_config(cfg).await.expect("proxy start");
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .expect("client");

    let resp = client
        .post(format!("http://127.0.0.1:{}/v1/chat/completions", handle.port))
        .json(&json!({
            "model": "big-pickle",
            "stream": false,
            "messages": [{ "role": "user", "content": "hi" }]
        }))
        .send()
        .await
        .expect("should receive 502 JSON instead of closed socket");
    assert_eq!(resp.status().as_u16(), 502);
    let body = resp.text().await.expect("502 body");
    assert!(body.contains("proxy_error"), "unexpected body: {body}");
    let lower = body.to_ascii_lowercase();
    assert!(
        lower.contains("connect") || lower.contains("refused") || lower.contains("reset"),
        "expected detailed source cause chain in 502 body, got: {body}"
    );

    handle.shutdown();
}

#[test]
fn warp_auto_flags_respect_explicit_env_overrides() {
    // Save prior state and restore before returning.
    let prev_auto = std::env::var("BANSOS_WARP_AUTO").ok();
    let prev_setup = std::env::var("BANSOS_WARP_AUTO_SETUP").ok();
    let prev_termux = std::env::var("TERMUX_VERSION").ok();

    std::env::set_var("TERMUX_VERSION", "0.118.0");
    std::env::remove_var("BANSOS_WARP_AUTO");
    std::env::remove_var("BANSOS_WARP_AUTO_SETUP");
    assert!(super::core::is_termux_or_android());
    assert!(!super::warp::is_warp_auto_recovery_env());
    assert!(!super::warp::is_warp_auto_setup_env());
    let warp_cfg = super::relay::WarpConfig::default();
    assert!(!warp_cfg.enabled);
    assert_eq!(warp_cfg.auto_hop, Some(false));
    assert_eq!(warp_cfg.proactive, Some(false));

    std::env::set_var("BANSOS_WARP_AUTO", "1");
    std::env::set_var("BANSOS_WARP_AUTO_SETUP", "1");
    assert!(super::warp::is_warp_auto_recovery_env());
    assert!(super::warp::is_warp_auto_setup_env());

    match prev_auto {
        Some(v) => std::env::set_var("BANSOS_WARP_AUTO", v),
        None => std::env::remove_var("BANSOS_WARP_AUTO"),
    }
    match prev_setup {
        Some(v) => std::env::set_var("BANSOS_WARP_AUTO_SETUP", v),
        None => std::env::remove_var("BANSOS_WARP_AUTO_SETUP"),
    }
    match prev_termux {
        Some(v) => std::env::set_var("TERMUX_VERSION", v),
        None => std::env::remove_var("TERMUX_VERSION"),
    }
}
