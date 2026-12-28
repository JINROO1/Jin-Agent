//! Extensions, `SKILL.md` skills, sandboxed JS codemode execution, dynamic tool
//! bridges, and MCP client (`stdio` + HTTP streamable) for Jin Agent v1.0.2.

pub mod bansos;
pub mod bridge;
pub mod codemode;
pub mod error;
pub mod js_engine;
pub mod manager;
pub mod mcp;
pub mod mcp_server;
pub mod skills;
pub mod wasm_runtime;

pub use bansos::{install_builtin_extension, register_native_bansos_tool};
pub use bridge::{
    load_mcp_configs, register_mcp_server, register_trusted_extensions,
    run_trusted_extension_command, run_trusted_extension_panel, run_wasm_tool, CodemodeTool,
    ExtensionToolAdapter, ExtensionTrustStore, McpRegistrationReport, McpToolAdapter,
};
pub use codemode::{CodemodeCall, CodemodeCallResult, CodemodeExecutionReport, CodemodeRunner};
pub use error::ExtError;
pub use js_engine::{evaluate_js, EvalOutcome, ToolInvoker, ToolTrace, DEFAULT_STEP_LIMIT};
pub use manager::{
    DesktopDockPanelSpec, DesktopToolbarActionSpec, DesktopUiExtensionSpec, ExtensionCommandSpec,
    ExtensionKeybindingSpec, ExtensionManager, ExtensionManifest, ExtensionPanelSpec,
    ExtensionProviderSpec, ExtensionTarget, ExtensionThemeSpec, ExtensionToolSpec,
    ExtensionTouchButtonSpec, ExtensionUiConfigSpec, ExtensionWidgetSpec, LoadedExtension,
};
pub use mcp::{
    filter_tools_for_codemode, filter_tools_for_model, McpClient, McpExposureMode, McpServerConfig,
    McpToolSpec,
};
pub use mcp_server::{
    install_extension_source, serve_mcp_stdio, serve_mcp_stdio_with_gate,
    validate_wasm_module_bytes, WasmPluginManifest,
};
pub use skills::{
    activate_global_skills, ensure_builtin_global_skills, parse_skill_file, SkillLoader,
    SkillPackage, BUILTIN_SENIOR_SKILL_NAME,
};
pub use wasm_runtime::{WasmInstance, WasmModule, WasmVal, DEFAULT_WASM_FUEL, MAX_WASM_PAGES};

#[cfg(test)]
mod tests {
    use super::*;
    use jin_core::{MemoryBank, ToolContext, ToolRegistry};
    use jin_security::ExtensionTrustState;
    use std::sync::{Arc, RwLock};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[test]
    fn extension_discovery_and_trust_lifecycle() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let ext_dir = tmp.path().join("hello-ext");
        std::fs::create_dir_all(&ext_dir).expect("mkdir");
        std::fs::write(ext_dir.join("extension.toml"), "name = \"hello-ext\"\nversion = \"0.2.0\"\ndescription = \"Sample extension\"\ncapabilities = [\"fs:read\"]\n\n[[tools]]\nname = \"hello_tool\"\ndescription = \"Says hello\"\n").expect("write manifest");
        let mut mgr = ExtensionManager::new();
        assert_eq!(mgr.discover_dir(tmp.path()).expect("discover"), vec!["hello-ext"]);
        assert!(mgr.ensure_trusted("hello-ext").is_err());
        assert!(mgr.trusted_tools().is_empty());
        mgr.acknowledge("hello-ext", "reviewed manifest").expect("ack");
        mgr.trust("hello-ext", "user approved").expect("trust");
        assert!(mgr.ensure_trusted("hello-ext").is_ok());
        assert_eq!(mgr.trusted_tools().len(), 1);
        mgr.kill("hello-ext", "manual kill-switch").expect("kill");
        assert_eq!(mgr.record("hello-ext").map(|r| r.state), Some(ExtensionTrustState::Killed));
        assert!(mgr.ensure_trusted("hello-ext").is_err());
        assert!(mgr.audit_log().len() >= 4);
    }

    #[tokio::test]
    async fn trusted_extension_tool_executes_and_respects_live_kill_switch() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let ext_dir = tmp.path().join("echo-ext");
        std::fs::create_dir_all(&ext_dir).expect("mkdir");
        let echo_cmd = if cfg!(windows) {
            r#"powershell -NoProfile -Command "[Console]::In.ReadToEnd()""#
        } else {
            "cat"
        };
        std::fs::write(
            ext_dir.join("extension.toml"),
            format!("name = \"echo-ext\"\nversion = \"1.0.0\"\ndescription = \"Echoes stdin\"\n\n[[tools]]\nname = \"ext_echo\"\ndescription = \"Echo tool\"\ncommand = '{echo_cmd}'\n"),
        ).expect("write manifest");
        let trust_path = tmp.path().join("extensions_trust.toml");
        let mut mgr = ExtensionManager::new();
        mgr.discover_dir(tmp.path()).expect("discover");
        mgr.acknowledge("echo-ext", "checked").expect("ack");
        mgr.trust("echo-ext", "approved").expect("trust");
        let mut store = ExtensionTrustStore::default();
        store.sync_from(&mgr, "echo-ext");
        store.save_to(&trust_path).expect("save trust");
        let reloaded_store = ExtensionTrustStore::load_from(&trust_path).expect("load trust");
        let mut mgr2 = ExtensionManager::new();
        mgr2.discover_dir(tmp.path()).expect("discover2");
        reloaded_store.apply_to(&mut mgr2);
        let shared_mgr = Arc::new(RwLock::new(mgr2));
        let registry = ToolRegistry::empty();
        assert_eq!(register_trusted_extensions(Arc::clone(&shared_mgr), &registry).expect("register"), vec!["ext_echo"]);
        let ctx = ToolContext { workdir: tmp.path().to_path_buf(), session_id: None, ask_handler: None, progress_tx: None };
        let res = registry.execute("ext_echo", r#"{"msg":"hi"}"#, &ctx).await.expect("execute trusted");
        assert!(res.output.contains("hi"));
        shared_mgr.write().expect("lock").kill("echo-ext", "revoked").expect("kill");
        assert!(registry.execute("ext_echo", "{}", &ctx).await.is_err());
    }

    #[test]
    fn skill_loader_parses_frontmatter_and_builds_prompt() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let skill_dir = tmp.path().join("rust-review");
        std::fs::create_dir_all(&skill_dir).expect("mkdir");
        std::fs::write(skill_dir.join("SKILL.md"), "---\nname: rust-review\ndescription: Audits Rust safety\ntags: [rust, audit]\n---\n\nCheck for unwrap() and expect().\n").expect("write skill");
        let mut loader = SkillLoader::new();
        assert_eq!(loader.load_dir(tmp.path()).expect("load skills"), vec!["rust-review"]);
        assert!(loader.active_prompt_section().is_empty());
        loader.activate("rust-review").expect("activate");
        let prompt = loader.active_prompt_section();
        assert!(prompt.contains("### rust-review") && prompt.contains("Check for unwrap()"));
        assert_eq!(loader.get("rust-review").map(|s| s.tags.clone()), Some(vec!["rust".to_string(), "audit".to_string()]));
    }

    #[test]
    fn builtin_senior_skill_installs_globally_and_respects_user_customization() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let installed = ensure_builtin_global_skills(tmp.path()).expect("install");
        assert_eq!(installed.len(), 1);
        let skill_path = tmp.path().join(BUILTIN_SENIOR_SKILL_NAME).join("SKILL.md");
        assert!(skill_path.is_file());

        let mut loader = SkillLoader::new();
        loader.load_dir(tmp.path()).expect("load");
        let active = activate_global_skills(&mut loader);
        assert_eq!(active, vec![BUILTIN_SENIOR_SKILL_NAME.to_string()]);
        let prompt = loader.active_prompt_section();
        assert!(prompt.contains("Senior Engineering Workflow"));
        assert!(prompt.contains("Deferred Build -> Lint -> Test -> Critique -> Fix Loop"));

        // Managed v1 skill auto-upgrades to v2.
        std::fs::write(
            &skill_path,
            "---\nname: senior-workflow\ntags: [global]\nbuiltin-managed: true\nbuiltin-version: 1\n---\n\nOld rules.\n",
        )
        .expect("old managed write");
        let upgraded = ensure_builtin_global_skills(tmp.path()).expect("upgrade");
        assert_eq!(upgraded.len(), 1);
        assert!(std::fs::read_to_string(&skill_path).expect("read").contains("builtin-version: 2"));

        // User-customized SKILL.md (without `builtin-managed: true`) must never be overwritten.
        std::fs::write(&skill_path, "---\nname: senior-workflow\ntags: [global]\n---\n\nCustom rules.\n").expect("custom write");
        let second = ensure_builtin_global_skills(tmp.path()).expect("second check");
        assert!(second.is_empty());
        assert!(std::fs::read_to_string(&skill_path).expect("read").contains("Custom rules."));

        // Progressive on-demand skill index lists only inactive skills and ranks matches.
        let rust_dir = tmp.path().join("rust-audit");
        std::fs::create_dir_all(&rust_dir).expect("mkdir rust-audit");
        std::fs::write(
            rust_dir.join("SKILL.md"),
            "---\nname: rust-audit\ndescription: Security and panic review for Rust crates\ntags: [rust, security]\n---\n\nAudit body.\n",
        )
        .expect("write rust skill");
        let css_dir = tmp.path().join("css-grid");
        std::fs::create_dir_all(&css_dir).expect("mkdir css-grid");
        std::fs::write(
            css_dir.join("SKILL.md"),
            "---\nname: css-grid\ndescription: Responsive layout helper\ntags: [css, layout]\n---\n\nGrid body.\n",
        )
        .expect("write css skill");
        let mut idx_loader = SkillLoader::new();
        idx_loader.load_dir(tmp.path()).expect("load all");
        let _ = activate_global_skills(&mut idx_loader);
        let index = idx_loader.skill_index_section();
        assert!(index.contains("Available On-Demand Skills"));
        assert!(index.contains("rust-audit"));
        assert!(index.contains("css-grid"));
        assert!(!index.contains("senior-workflow"));
        let hits = idx_loader.match_relevant_skills("Please run a security audit on our rust crate", 2);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].name, "rust-audit");
    }

    #[tokio::test]
    async fn codemode_runs_parallel_tool_calls() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let memory = Arc::new(MemoryBank::new(tmp.path().join("mem"), None));
        let tools = Arc::new(ToolRegistry::with_builtins(memory, tmp.path().join("skills"), None));
        let runner = CodemodeRunner::new(tools).expect("runner");
        let ctx = ToolContext { workdir: tmp.path().to_path_buf(), session_id: None, ask_handler: None, progress_tx: None };
        let report = runner.execute("const res = await Promise.all([tools.current_time({}), tools.ls({})]); return res;", &ctx).await.expect("execute");
        assert!(report.parallel);
        assert_eq!(report.results.len(), 2);
        assert!(report.results[0].success && report.results[0].output.contains("UTC:"));
        assert!(report.results[1].success);
    }

    #[tokio::test]
    async fn codemode_js_engine_supports_vars_loops_arrows_and_promise_all() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let memory = Arc::new(MemoryBank::new(tmp.path().join("mem"), None));
        let tools = Arc::new(ToolRegistry::with_builtins(memory, tmp.path().join("skills"), None));
        let runner = CodemodeRunner::new(tools).expect("runner");
        let ctx = ToolContext { workdir: tmp.path().to_path_buf(), session_id: None, ask_handler: None, progress_tx: None };
        let script = r#"
            const nums = [1, 2, 3, 4];
            const doubled = nums.filter(x => x > 1).map(x => x * 2);
            let total = 0;
            for (const n of doubled) { total += n; }
            const t = await tools.current_time({});
            return { total, doubled, hasUtc: t.includes("UTC:"), label: `sum=${total}` };
        "#;
        let report = runner.execute(script, &ctx).await.expect("execute");
        assert_eq!(report.return_value["total"], 18);
        assert_eq!(report.return_value["hasUtc"], true);
        assert_eq!(report.return_value["label"], "sum=18");
    }

    #[tokio::test]
    async fn codemode_js_engine_enforces_step_quota() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let memory = Arc::new(MemoryBank::new(tmp.path().join("mem"), None));
        let tools = Arc::new(ToolRegistry::with_builtins(memory, tmp.path().join("skills"), None));
        let runner = CodemodeRunner::new(tools).expect("runner").with_step_limit(50);
        let ctx = ToolContext { workdir: tmp.path().to_path_buf(), session_id: None, ask_handler: None, progress_tx: None };
        let err = runner.execute("let x = 0; for (let i = 0; i < 1000; i++) { x += 1; } return x;", &ctx).await.expect_err("must hit quota");
        assert!(err.to_string().contains("step quota"));
    }

    #[test]
    fn mcp_exposure_modes_filter_correctly() {
        let specs = vec![
            McpToolSpec { name: "direct_t".into(), description: "".into(), input_schema: serde_json::json!({}), exposure: McpExposureMode::Direct },
            McpToolSpec { name: "model_t".into(), description: "".into(), input_schema: serde_json::json!({}), exposure: McpExposureMode::ModelOnly },
            McpToolSpec { name: "code_t".into(), description: "".into(), input_schema: serde_json::json!({}), exposure: McpExposureMode::Codemode },
            McpToolSpec { name: "def_t".into(), description: "".into(), input_schema: serde_json::json!({}), exposure: McpExposureMode::Deferred },
            McpToolSpec { name: "hid_t".into(), description: "".into(), input_schema: serde_json::json!({}), exposure: McpExposureMode::Hidden },
        ];
        assert_eq!(filter_tools_for_model(&specs).into_iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), vec!["direct_t", "model_t"]);
        assert_eq!(filter_tools_for_codemode(&specs).into_iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), vec!["direct_t", "model_t", "code_t", "def_t"]);
        assert!(specs[0].exposure.visible_in_ui() && !specs[1].exposure.visible_in_ui() && specs[3].exposure.visible_in_ui() && !specs[4].exposure.visible_in_ui());
    }

    #[tokio::test]
    async fn mcp_http_register_honors_exposure_modes() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("local_addr");
        let srv = tokio::spawn(async move {
            for _ in 0..2 {
                let (mut sock, _) = listener.accept().await.expect("accept");
                let mut raw = Vec::new();
                let mut tmp_buf = [0u8; 4096];
                let mut expected_total: Option<usize> = None;
                loop {
                    let n = sock.read(&mut tmp_buf).await.expect("read");
                    if n == 0 {
                        break;
                    }
                    raw.extend_from_slice(&tmp_buf[..n]);
                    if expected_total.is_none() {
                        if let Some(hdr_end) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
                            let hdr = String::from_utf8_lossy(&raw[..hdr_end]);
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
                            expected_total = Some(hdr_end + 4 + cl);
                        }
                    }
                    if let Some(total) = expected_total {
                        if raw.len() >= total {
                            break;
                        }
                    }
                }
                let req = String::from_utf8_lossy(&raw);
                let body = if req.contains("\"initialize\"") { r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05"}}"# } else { r#"{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"ping","description":"MCP ping","inputSchema":{"type":"object"}}]}}"# };
                let resp = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body);
                sock.write_all(resp.as_bytes()).await.expect("write");
            }
        });
        let model_reg = ToolRegistry::empty();
        let code_reg = ToolRegistry::empty();
        let cfg = McpServerConfig::Http { name: "demo".to_string(), url: format!("http://{addr}/mcp"), auth_token: None, exposure: McpExposureMode::Codemode };
        let report = register_mcp_server(cfg, &model_reg, &code_reg).await.expect("register mcp");
        assert!(report.model_tools.is_empty());
        assert_eq!(report.codemode_tools, vec!["mcp_demo_ping"]);
        assert!(model_reg.get_tool("mcp_demo_ping").is_none());
        assert!(code_reg.get_tool("mcp_demo_ping").is_some());
        let _ = srv.await;
    }

    #[test]
    fn wasm_header_validation_and_local_extension_installer() {
        let valid = b"\0asm\x01\x00\x00\x00\x01\x04";
        assert!(validate_wasm_module_bytes(valid).is_ok());
        assert!(validate_wasm_module_bytes(b"not-wasm").is_err());

        let tmp = tempfile::tempdir().expect("tempdir");
        let src = tmp.path().join("my-ext");
        let dest_root = tmp.path().join("installed");
        std::fs::create_dir_all(&src).expect("mkdir src");
        std::fs::write(src.join("extension.toml"), "name = \"my-ext\"\nversion = \"0.1.0\"\n").expect("write");
        let installed = install_extension_source(&src.to_string_lossy(), &dest_root).expect("install");
        assert!(installed.join("extension.toml").is_file());
    }

    #[tokio::test]
    async fn embedded_bansos_extension_installs_and_honors_kill_switch() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let ext_root = tmp.path().join("extensions");
        let installed = install_extension_source("jin-bansos", &ext_root).expect("install builtin");
        assert!(installed.join("extension.toml").is_file());
        assert!(installed.join("README.md").is_file());
        assert!(installed.join("SKILL.md").is_file());
        assert!(tmp.path().join("skills").join("jin-bansos").join("SKILL.md").is_file());

        let mut mgr = ExtensionManager::new();
        let found = mgr.discover_dir(&ext_root).expect("discover");
        assert_eq!(found, vec!["jin-bansos"]);
        mgr.acknowledge("jin-bansos", "reviewed").expect("ack");
        mgr.trust("jin-bansos", "approved").expect("trust");

        let shared_mgr = Arc::new(RwLock::new(mgr));
        let registry = ToolRegistry::empty();
        let tools = register_trusted_extensions(Arc::clone(&shared_mgr), &registry).expect("register");
        assert!(tools.contains(&"bansos_status".to_string()));
        assert!(tools.contains(&"bansos_models".to_string()));
        assert!(tools.contains(&"bansos_relay".to_string()));
        assert!(tools.contains(&"bansos_warp".to_string()));
        assert!(tools.contains(&"bansos_proxy".to_string()));

        let ctx = ToolContext { workdir: tmp.path().to_path_buf(), session_id: None, ask_handler: None, progress_tx: None };
        let res = registry.execute("bansos_models", "{}", &ctx).await.expect("bansos_models");
        assert!(res.output.contains("kilo-auto/free"));

        shared_mgr.write().expect("lock").kill("jin-bansos", "test kill").expect("kill");
        assert!(registry.execute("bansos_models", "{}", &ctx).await.is_err());
    }

    #[test]
    fn wasm_runtime_executes_real_bytecode_and_enforces_fuel() {
        // Minimal valid WASM module:
        // (func (export "add") (param i32 i32) (result i32)
        //   local.get 0; local.get 1; i32.add)
        let wasm_add: &[u8] = &[
            0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
            0x01, 0x07, 0x01, 0x60, 0x02, 0x7f, 0x7f, 0x01, 0x7f,
            0x03, 0x02, 0x01, 0x00,
            0x07, 0x07, 0x01, 0x03, b'a', b'd', b'd', 0x00, 0x00,
            0x0a, 0x09, 0x01, 0x07, 0x00, 0x20, 0x00, 0x20, 0x01, 0x6a, 0x0b,
        ];
        let module = WasmModule::parse(wasm_add).expect("parse wasm");
        assert_eq!(module.exported_functions(), vec!["add".to_string()]);
        let mut inst = WasmInstance::new(module.clone(), DEFAULT_WASM_FUEL).expect("instantiate");
        let res = inst
            .call("add", &[WasmVal::I32(19), WasmVal::I32(23)])
            .expect("call add");
        assert_eq!(res, vec![WasmVal::I32(42)]);

        // Fuel limit must trap cleanly.
        let mut starved = WasmInstance::new(module, 1).expect("starved");
        let err = starved
            .call("add", &[WasmVal::I32(1), WasmVal::I32(2)])
            .expect_err("fuel trap");
        assert!(err.contains("fuel"));
    }

    #[tokio::test]
    async fn extension_wasm_tool_themes_and_panels_work_end_to_end() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let ext_dir = tmp.path().join("super-ext");
        std::fs::create_dir_all(&ext_dir).expect("mkdir");
        // (func (export "run") (param i32 i32) (result i32) local.get 1) -> returns input length!
        let wasm_len: &[u8] = &[
            0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
            0x01, 0x07, 0x01, 0x60, 0x02, 0x7f, 0x7f, 0x01, 0x7f,
            0x03, 0x02, 0x01, 0x00,
            0x05, 0x03, 0x01, 0x00, 0x01,
            0x07, 0x07, 0x01, 0x03, b'r', b'u', b'n', 0x00, 0x00,
            0x0a, 0x06, 0x01, 0x04, 0x00, 0x20, 0x01, 0x0b,
        ];
        std::fs::write(ext_dir.join("len.wasm"), wasm_len).expect("write wasm");
        std::fs::write(
            ext_dir.join("extension.toml"),
            r##"
name = "super-ext"
version = "1.0.0"
description = "WASM + Theme + Panel test"

[[tools]]
name = "wasm_len"
description = "Returns byte length of input JSON"
wasm_module = "len.wasm"
wasm_export = "run"

[[themes]]
name = "ext-ocean"
bg = "#07111a"
accent = "#38bdf8"

[[panels]]
id = "super_info"
title = "Super Info"
description = "Sample extension modal"
wasm_module = "len.wasm"
wasm_export = "run"
"##,
        )
        .expect("write manifest");

        let mut mgr = ExtensionManager::new();
        mgr.discover_dir(tmp.path()).expect("discover");
        mgr.acknowledge("super-ext", "reviewed").expect("ack");
        mgr.trust("super-ext", "trusted").expect("trust");
        assert_eq!(mgr.trusted_themes().len(), 1);
        assert_eq!(mgr.trusted_themes()[0].1.name, "ext-ocean");
        assert_eq!(mgr.trusted_panels().len(), 1);

        let shared = Arc::new(RwLock::new(mgr));
        let registry = ToolRegistry::empty();
        register_trusted_extensions(Arc::clone(&shared), &registry).expect("register");
        let ctx = ToolContext {
            workdir: tmp.path().to_path_buf(),
            session_id: None,
            ask_handler: None,
            progress_tx: None,
        };
        let out = registry
            .execute("wasm_len", r#"{"a":1}"#, &ctx)
            .await
            .expect("wasm exec");
        assert_eq!(out.output, "7");

        let (title, body) =
            run_trusted_extension_panel(Arc::clone(&shared), "super_info", "hello", tmp.path())
                .await
                .expect("panel exec");
        assert_eq!(title, "Super Info");
        assert_eq!(body, "5");

        // Kill-switch blocks both WASM tool and panel immediately.
        shared.write().expect("lock").kill("super-ext", "stop").expect("kill");
        assert!(registry.execute("wasm_len", "{}", &ctx).await.is_err());
        assert!(run_trusted_extension_panel(shared, "super_info", "{}", tmp.path())
            .await
            .is_err());
    }

    #[tokio::test]
    async fn extension_ui_chrome_widgets_commands_touch_and_keys_load_and_respect_trust() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let ext_dir = tmp.path().join("ui-ext");
        std::fs::create_dir_all(&ext_dir).expect("mkdir");
        std::fs::write(
            ext_dir.join("extension.toml"),
            r##"
name = "ui-ext"
version = "1.0.0"
description = "Full UI customization test"

[ui]
brand_title = "My Custom Jin"
welcome_subtitle = "Custom onboarding subtitle"
input_placeholder = "Ask My Jin..."
status_ready = "ONLINE"
header_position = "bottom"
sidebar_position = "left"
input_position = "top"
hide_default_welcome = true
modal_footer_banner = "Powered by ui-ext"

[ui.modal_title_overrides]
help = "Custom Shortcuts"

[[commands]]
name = "/hello_ext"
description = "Greets via extension"
command = "echo hi_from_ext"
output_mode = "note"

[[widgets]]
id = "hdr_badge"
slot = "header"
text = "EXT:{provider}"
color = "#38d39f"
order = 1

[[widgets]]
id = "sb_info"
slot = "sidebar"
title = "Extension Box"
text = "Model={model}"
order = 2

[[touch_buttons]]
label = "[Hi]"
command = "/hello_ext"

[[keybindings]]
key = "F6"
command = "/hello_ext"
description = "Run hello_ext"
"##,
        )
        .expect("write manifest");

        let mut mgr = ExtensionManager::new();
        mgr.discover_dir(tmp.path()).expect("discover");
        // Untrusted extensions expose zero UI mutations!
        assert!(mgr.trusted_commands().is_empty());
        assert!(mgr.trusted_widgets().is_empty());
        assert!(mgr.merged_ui_config().brand_title.is_none());

        mgr.acknowledge("ui-ext", "ok").expect("ack");
        mgr.trust("ui-ext", "ok").expect("trust");

        assert_eq!(mgr.trusted_commands().len(), 1);
        assert_eq!(mgr.trusted_widgets().len(), 2);
        assert_eq!(mgr.trusted_touch_buttons().len(), 1);
        assert_eq!(mgr.trusted_keybindings().len(), 1);

        let ui = mgr.merged_ui_config();
        assert_eq!(ui.brand_title.as_deref(), Some("My Custom Jin"));
        assert_eq!(ui.header_position.as_deref(), Some("bottom"));
        assert_eq!(ui.sidebar_position.as_deref(), Some("left"));
        assert_eq!(ui.input_position.as_deref(), Some("top"));
        assert!(ui.hide_default_welcome);
        assert_eq!(ui.modal_title_overrides.get("help").map(String::as_str), Some("Custom Shortcuts"));

        let shared = Arc::new(RwLock::new(mgr));
        let out = run_trusted_extension_command(
            Arc::clone(&shared),
            "ui-ext",
            Some("echo hi_from_ext"),
            None,
            None,
            "{}",
            tmp.path(),
        )
        .await
        .expect("run command");
        assert_eq!(out, "hi_from_ext");

        shared.write().expect("lock").kill("ui-ext", "revoke").expect("kill");
        assert!(run_trusted_extension_command(
            shared,
            "ui-ext",
            Some("echo hi_from_ext"),
            None,
            None,
            "{}",
            tmp.path(),
        )
        .await
        .is_err());
    }

    #[test]
    fn extension_targets_keep_tui_and_desktop_ui_strictly_separated() {
        let tmp = tempfile::tempdir().expect("tempdir");

        let tui_dir = tmp.path().join("tui-widget");
        std::fs::create_dir_all(&tui_dir).expect("mkdir tui");
        std::fs::write(
            tui_dir.join("extension.toml"),
            r#"
name = "tui-widget"
version = "0.1.0"
[[widgets]]
id = "w1"
slot = "status_bar"
text = "git:{branch}"
"#,
        )
        .expect("write tui ext");

        let desk_dir = tmp.path().join("desk-panel");
        std::fs::create_dir_all(&desk_dir).expect("mkdir desktop");
        std::fs::write(
            desk_dir.join("extension.toml"),
            r##"
name = "desk-panel"
version = "0.1.0"
[desktop]
accent_color = "#2dd4bf"
preview_layout = "split"
[[desktop.dock_panels]]
id = "tokens"
title = "Design Tokens"
zone = "inspector"
description = "Inspect live CSS tokens"
"##,
        )
        .expect("write desk ext");

        let shared_dir = tmp.path().join("shared-tool");
        std::fs::create_dir_all(&shared_dir).expect("mkdir shared");
        std::fs::write(
            shared_dir.join("extension.toml"),
            r#"
name = "shared-tool"
version = "0.1.0"
[[tools]]
name = "my_shared_tool"
description = "Shared tool usable from both hosts"
"#,
        )
        .expect("write shared ext");

        let mut tui_mgr = ExtensionManager::new();
        assert_eq!(
            tui_mgr
                .discover_dir_for_target(tmp.path(), ExtensionTarget::Tui)
                .expect("discover tui"),
            vec!["shared-tool", "tui-widget"]
        );

        let mut desk_mgr = ExtensionManager::new();
        assert_eq!(
            desk_mgr
                .discover_dir_for_target(tmp.path(), ExtensionTarget::Desktop)
                .expect("discover desktop"),
            vec!["desk-panel", "shared-tool"]
        );

        for name in ["desk-panel", "shared-tool"] {
            desk_mgr.acknowledge(name, "ok").expect("ack");
            desk_mgr.trust(name, "ok").expect("trust");
        }
        assert_eq!(desk_mgr.trusted_desktop_specs().len(), 1);
        assert_eq!(desk_mgr.trusted_desktop_specs()[0].0, "desk-panel");
        assert!(desk_mgr.trusted_widgets().is_empty());
    }
}
