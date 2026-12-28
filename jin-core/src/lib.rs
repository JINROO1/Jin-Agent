//! Core library for Jin Agent v1.0.2 in pure Rust.

pub mod agent;
pub mod ast_match;
pub mod bansos;
pub mod checkpoint;
pub mod compaction;
pub mod config;
pub mod error;
pub mod memory;
pub mod project;
pub mod providers;
pub mod resilience;
pub mod self_docs;
pub mod session;
pub mod subagent_runner;
pub mod tools;
pub mod tools_ext;

pub use agent::{
    compute_compact_diff, sensitive_action_for, Agent, AgentConfig, AgentEvent, ApprovalDecision,
    ApprovalHandler, ApprovalRequest, MAX_AUTO_VERIFY_RETRIES,
};
pub use ast_match::{search_dir as ast_search_dir, search_source_pattern as ast_search_source, AstMatch};
pub use checkpoint::{atomic_write_file, CheckpointManager, FileTransaction, TurnCheckpoint};
pub use compaction::{
    extract_engineering_state, CompactionReport, ContextCompactor, EngineeringStateSummary,
};
pub use config::{
    builtin_provider_presets, format_compact_tokens, infer_known_model_context,
    is_free_provider_or_model, load_rules_for_workdir, rule_pattern_for_sensitive,
    save_allow_rule_for_workdir, AgentProfileConfig, CustomModelConfig, JinConfig, JinProfile,
    ModelCompatFlags, ModelContextInfo, ProjectConfigOverride, ProviderPreset, ProviderProtocol,
    SubagentProfileConfig, ThinkingLevel,
};
pub use error::CoreError;
pub use memory::{MemoryBank, MemoryEntry, MemoryKind, CASS_API_KEY_ENV};
pub use project::{
    build_repo_map, build_workspace_snapshot, create_worktree, detect_merge_conflicts,
    detect_project_verifier, format_instructions_prompt, format_verification_summary,
    git_diff_staged, git_diff_working, inspect_sqlite_header, load_hierarchical_instructions,
    read_csv_preview, read_gzip_text, read_pdf_text_fallback, remove_worktree,
    review_diff_findings, suggest_conventional_commit, walk_workspace_files, ConflictHunk,
    InstructionFile, ProjectVerifier, ReviewFinding,
};
pub use providers::{ChatRequest, Provider, ProviderRegistry, StreamChunk, ToolSchema};
pub use resilience::{
    build_gemini_models_candidates, build_http_client, build_openai_models_candidates,
    extract_model_context_window, fetch_models_for_provider, fetch_provider_models,
    fetch_provider_models_with_meta, fuzzy_tool_name, is_read_only_tool, is_termux,
    parse_models_payload, prune_sessions, repair_tool_call_json, route_model, run_hooks, termux_clipboard_get, termux_clipboard_set,
    termux_notify, termux_wake_lock, validate_json_schema_subset, HookConfig, HookEvent,
    LoopDetector, ProviderRateLimiter, RetryPolicy, UsageStats, CONFIG_SCHEMA_VERSION,
};
pub use self_docs::{
    build_create_extension_prompt, get_embedded_doc, list_embedded_docs, search_embedded_docs,
    EmbeddedDoc, SelfDocsTool, EMBEDDED_DOCS,
};
pub use session::{ImageAttachment, Message, Role, SearchHit, Session, SessionManager, ToolCallRecord};
pub use subagent_runner::{AgentSubagentRunner, SubagentAgentTemplate};
pub use tools::{AskHandler, TodoItem, Tool, ToolContext, ToolRegistry, ToolResult};

#[cfg(test)]
mod tests {
    use super::*;
    use jin_security::CapabilityGate;
    use jin_subagent::SubagentManager;
    use std::sync::{Arc, Mutex as StdMutex};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use tokio::sync::mpsc;

    #[test]
    fn provider_catalog_has_over_40_providers() {
        let presets = builtin_provider_presets();
        assert!(presets.len() >= 40);
        for id in ["anthropic", "openai", "deepseek", "vllm", "gemini"] {
            assert!(presets.iter().any(|p| p.id == id));
        }
    }

    #[test]
    fn session_persist_search_and_cross_dir_fork() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let mgr = SessionManager::new(tmp.path());
        let old_dir = tmp.path().join("deleted_project");
        let new_dir = tmp.path().join("current_project");
        let mut session = Session::new("alpha", &old_dir);
        session.add_user_message("Refactor the Rust parser module");
        session.add_assistant_message("Done refactoring parser.", Some("check lifetimes".into()), vec![]);
        assert!(mgr.save(&session).expect("save").is_some());
        let loaded = mgr.load_latest_for_workdir(&old_dir).expect("load latest");
        assert_eq!(loaded.id, session.id);
        assert_eq!(loaded.search("parser").len(), 2);
        let forked = mgr.fork_to_workdir(&session.id.to_string(), "alpha-fork", &new_dir).expect("fork");
        assert_eq!(forked.parent_id, Some(session.id));
        assert_eq!(forked.workdir, new_dir);
    }

    #[test]
    fn compaction_projects_old_tool_outputs_and_keeps_recent() {
        let mut session = Session::new("compact-test", "/tmp");
        session.add_user_message("search code");
        session.add_tool_result("c1", "grep", &"line of output\n".repeat(40), true);
        for i in 0..6 { session.add_user_message(&format!("recent user message {i}")); }
        let compactor = ContextCompactor::new(50, 4);
        assert!(compactor.should_compact(&session));
        let report = compactor.compact(&mut session);
        assert!(report.projected_tool_results >= 1);
        assert!(report.compacted_tokens < report.original_tokens);
    }

    #[tokio::test]
    async fn core_tools_and_memory_bank() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let memory = Arc::new(MemoryBank::new(tmp.path().join("mem"), None));
        let registry = ToolRegistry::with_builtins(memory, tmp.path().join("skills"), None);
        let ctx = ToolContext { workdir: tmp.path().to_path_buf(), session_id: None, ask_handler: None, progress_tx: None };
        registry.execute("write", r#"{"path":"demo.rs","content":"fn main() {\n    println!(\"hi\");\n}\n"}"#, &ctx).await.expect("write");
        registry.execute("edit", r#"{"path":"demo.rs","old":"hi","new":"hello"}"#, &ctx).await.expect("edit");
        let hashed = registry.execute("read", r#"{"path":"demo.rs","start_line":2,"end_line":2,"with_hashes":true}"#, &ctx).await.expect("read");
        let hash = hashed.output.split(':').nth(1).expect("colon").split('|').next().expect("pipe");
        registry.execute("hashline_edit", &format!(r#"{{"path":"demo.rs","line":2,"expected_hash":"{hash}","new_content":"    println!(\"rust\");"}}"#), &ctx).await.expect("hashline");
        assert!(registry.execute("grep", r#"{"pattern":"rust"}"#, &ctx).await.expect("grep").output.contains("demo.rs"));
        assert!(registry.execute("find", r#"{"glob":"*.rs"}"#, &ctx).await.expect("find").output.contains("demo.rs"));
        assert!(registry.execute("ls", "{}", &ctx).await.expect("ls").output.contains("demo.rs"));
        assert!(registry.execute("current_time", "{}", &ctx).await.expect("time").output.contains("UTC:"));
        assert!(registry.execute("ast_grep", r#"{"pattern":"println!($MSG)","lang":"rs"}"#, &ctx).await.expect("ast").output.contains("demo.rs"));
        registry.execute("todo", r#"{"action":"add","title":"write tests"}"#, &ctx).await.expect("todo");
        assert!(registry.execute("todo", r#"{"action":"list"}"#, &ctx).await.expect("list").output.contains("write tests"));
        registry.execute("retain", r#"{"content":"prefer rustls","tags":["rust"]}"#, &ctx).await.expect("retain");
        assert!(registry.execute("recall", r#"{"query":"rustls"}"#, &ctx).await.expect("recall").output.contains("prefer rustls"));
        assert!(registry.execute("reflect", r#"{"topic":"rust"}"#, &ctx).await.expect("reflect").output.contains("synthesizing"));
        registry.set_active_tools(Some(vec!["todo".into()]), true);
        let active = registry.active_tool_names();
        assert!(active.contains(&"read".to_string()) && active.contains(&"todo".to_string()) && !active.contains(&"web_search".to_string()));
    }

    #[tokio::test]
    async fn agent_loop_streams_and_executes_tool_call() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let cfg = JinConfig { default_provider: "local-echo".into(), default_model: "jin-echo-v1".into(), ..Default::default() };
        let agent_cfg = AgentConfig { provider: "local-echo".into(), model: "jin-echo-v1".into(), ..Default::default() };
        let tools = Arc::new(ToolRegistry::with_builtins(Arc::new(MemoryBank::new(tmp.path().join("mem"), None)), tmp.path().join("skills"), None));
        let mut agent = Agent::new(agent_cfg, Session::ephemeral("test", tmp.path()), tools, Arc::new(ProviderRegistry::from_config(&cfg)), Arc::new(CapabilityGate::new().expect("gate")));
        let (tx, mut rx) = mpsc::channel(64);
        let resp = agent.run_prompt("/tool-demo list dir", tx, None).await.expect("run");
        assert!(resp.contains("Tool execution completed"));
        let mut saw_tool = false;
        while let Ok(evt) = rx.try_recv() {
            if matches!(evt, AgentEvent::ToolExecutionFinished { tool, success: true, .. } if tool == "ls") { saw_tool = true; }
        }
        assert!(saw_tool);
    }

    #[test]
    fn ast_match_handles_nested_calls_comments_and_variadics() {
        let src = r#"
// println!("ignored comment");
/* println!("ignored block"); */
fn run() {
    println!("val={}", compute(1, (2 + 3)));
    let x = call(a, b, c);
}
"#;
        let hits = ast_search_source(src, "println!($FMT, $ARG)", Some("rs"));
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].line, 5);
        assert_eq!(hits[0].captures.get("$FMT").map(String::as_str), Some("\"val={}\""));
        assert_eq!(hits[0].captures.get("$ARG").map(String::as_str), Some("compute(1, (2 + 3))"));

        let var_hits = ast_search_source(src, "call($$$ARGS)", Some("rs"));
        assert_eq!(var_hits.len(), 1);
        assert!(var_hits[0].captures.get("$$$ARGS").is_some_and(|s| s.contains("b")));

        let py = "# foo(ignored)\nfoo(bar(1, 2))\n";
        let py_hits = ast_search_source(py, "foo($X)", Some("py"));
        assert_eq!(py_hits.len(), 1);
        assert_eq!(py_hits[0].line, 2);
    }

    #[tokio::test]
    async fn memory_bank_syncs_with_http_cass_endpoint() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("local_addr");
        let store: Arc<StdMutex<Vec<MemoryEntry>>> = Arc::new(StdMutex::new(Vec::new()));
        let store_srv = Arc::clone(&store);
        let server = tokio::spawn(async move {
            for _ in 0..3 {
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
                let first_line = req.lines().next().unwrap_or("");
                let body = req.split("\r\n\r\n").nth(1).unwrap_or("");
                let (status, resp_body) = if first_line.starts_with("POST /memories") {
                    let entry: MemoryEntry = serde_json::from_str(body).expect("entry json");
                    store_srv.lock().expect("lock").push(entry.clone());
                    ("201 Created", serde_json::to_string(&entry).expect("ser"))
                } else if first_line.starts_with("GET /memories/search") {
                    let items = store_srv.lock().expect("lock").clone();
                    ("200 OK", serde_json::to_string(&items).expect("ser"))
                } else if first_line.starts_with("DELETE /memories/") {
                    store_srv.lock().expect("lock").clear();
                    ("200 OK", "{}".to_string())
                } else {
                    ("404 Not Found", "{}".to_string())
                };
                let http_resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    resp_body.len(),
                    resp_body
                );
                sock.write_all(http_resp.as_bytes()).await.expect("write");
            }
        });

        let tmp = tempfile::tempdir().expect("tempdir");
        let bank = MemoryBank::new(tmp.path(), Some(format!("http://{addr}")))
            .with_api_key(Some("test-token".to_string()));
        let saved = bank.retain_async("use rustls", vec!["sec".into()], 8).await.expect("retain");
        let found = bank.recall_async("rustls", 5).await.expect("recall");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, saved.id);
        let deleted = bank.edit_async(saved.id, None, None, true).await.expect("delete");
        assert!(deleted.is_none());
        server.await.expect("server");
    }

    #[tokio::test]
    async fn real_agent_subagent_runner_executes_isolated_llm_loop() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let cfg = JinConfig { default_provider: "local-echo".into(), default_model: "jin-echo-v1".into(), ..Default::default() };
        let memory = Arc::new(MemoryBank::new(tmp.path().join("mem"), None));
        let parent_tools = Arc::new(ToolRegistry::with_builtins(Arc::clone(&memory), tmp.path().join("skills"), None));
        let template = SubagentAgentTemplate {
            provider: "local-echo".into(),
            model: "jin-echo-v1".into(),
            max_tool_iterations: 5,
            temperature: 0.2,
            thinking_level: ThinkingLevel::Low,
            system_prompt: "Test subagent".into(),
            compaction_threshold: 50_000,
            compaction_keep_recent: 4,
            compat: ModelCompatFlags::default(),
            workdir: tmp.path().to_path_buf(),
            skills_dir: tmp.path().join("skills"),
        };
        let runner = Arc::new(AgentSubagentRunner::new(
            template,
            Arc::new(ProviderRegistry::from_config(&cfg)),
            Arc::new(CapabilityGate::new().expect("gate")),
            memory,
            parent_tools,
            None,
        ));
        let mgr = SubagentManager::new(runner, None);
        let id = mgr.spawn("worker", "/tool-demo list", vec!["ls".into()], None, None).await;
        let rec = mgr.wait(&id, std::time::Duration::from_secs(5)).await.expect("wait");
        assert_eq!(rec.state, jin_subagent::SubagentState::Completed);
        assert!(rec.result.unwrap_or_default().contains("Tool execution completed"));
    }

    #[test]
    fn checkpoints_and_atomic_file_transactions_rollback_cleanly() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let a = tmp.path().join("a.txt");
        let b = tmp.path().join("b.txt");
        atomic_write_file(&a, b"v1").expect("write a");

        let mut cp = CheckpointManager::new(5);
        cp.begin_turn("turn-1");
        cp.snapshot_file(&a);
        cp.snapshot_file(&b);
        atomic_write_file(&a, b"v2").expect("modify a");
        atomic_write_file(&b, b"new-b").expect("create b");
        cp.commit_turn();
        assert_eq!(cp.len(), 1);

        let undone = cp.rollback_last().expect("rollback").expect("some checkpoint");
        assert_eq!(undone.0, "turn-1");
        assert_eq!(std::fs::read_to_string(&a).expect("read a"), "v1");
        assert!(!b.exists());

        let mut tx = FileTransaction::new();
        tx.stage_write(&a, b"tx-a".to_vec());
        tx.stage_write(&b, b"tx-b".to_vec());
        assert_eq!(tx.commit().expect("commit tx"), 2);
        assert_eq!(std::fs::read_to_string(&a).expect("read a"), "tx-a");
        assert_eq!(std::fs::read_to_string(&b).expect("read b"), "tx-b");
    }

    #[test]
    fn project_helpers_and_resilience_utilities_work() {
        let tmp = tempfile::tempdir().expect("tempdir");
        std::fs::write(tmp.path().join("Cargo.toml"), "[package]\nname = \"demo\"\n").expect("cargo");
        std::fs::write(tmp.path().join("JIN.md"), "Always avoid unwrap().").expect("jin.md");
        let instr = load_hierarchical_instructions(None, tmp.path());
        assert!(instr.iter().any(|f| f.content.contains("unwrap")));
        assert_eq!(detect_project_verifier(tmp.path()).map(|v| v.ecosystem), Some("rust".into()));
        assert!(build_repo_map(tmp.path(), 20).contains("Cargo.toml"));

        let hunks = detect_merge_conflicts("<<<<<<< HEAD\nlet x = 1;\n=======\nlet x = 2;\n>>>>>>> branch\n");
        assert_eq!(hunks.len(), 1);
        assert_eq!(hunks[0].ours, "let x = 1;");
        assert_eq!(hunks[0].theirs, "let x = 2;");

        let diff = "+++ b/jin-core/src/lib.rs\n+let x = foo.unwrap();\n";
        assert!(suggest_conventional_commit(diff).contains("jin-core"));
        assert!(!review_diff_findings(diff).is_empty());

        let repaired = repair_tool_call_json("```json\n{\"path\":\"a.rs\",}\n```");
        assert_eq!(serde_json::from_str::<serde_json::Value>(&repaired).expect("valid")["path"], "a.rs");
        let trunc = repair_tool_call_json("{\"pattern\":\"fn main\"");
        assert_eq!(serde_json::from_str::<serde_json::Value>(&trunc).expect("valid")["pattern"], "fn main");

        let tools = vec!["read".to_string(), "hashline_edit".to_string(), "grep".to_string()];
        assert_eq!(fuzzy_tool_name("hashline-edit", &tools), Some("hashline_edit"));
        assert_eq!(fuzzy_tool_name("grop", &tools), Some("grep"));
        assert_eq!(route_model("find foo", "mid", Some("fast"), Some("strong")), "fast");
        assert_eq!(route_model("refactor the concurrency engine", "mid", Some("fast"), Some("strong")), "strong");

        let mut ld = LoopDetector::new(3);
        assert!(!ld.observe("read", "{}"));
        assert!(!ld.observe("read", "{}"));
        assert!(ld.observe("read", "{}"));
    }

    #[test]
    fn session_auto_title_and_checkpoint_summaries_work() {
        let mut s = Session::new("default", "/tmp");
        assert!(s.auto_title_if_untitled("Fix the Termux DNS timeout issue\nextra line"));
        assert_eq!(s.name, "Fix the Termux DNS timeout issue");
        assert!(!s.auto_title_if_untitled("Another prompt should not overwrite"));
        assert_eq!(s.name, "Fix the Termux DNS timeout issue");

        let mut cmd_s = Session::new("new", "/tmp");
        assert!(!cmd_s.auto_title_if_untitled("/help"));
        assert!(cmd_s.auto_title_if_untitled(&"x".repeat(60)));
        assert!(cmd_s.name.ends_with('…'));

        let tmp = tempfile::tempdir().expect("tempdir");
        let f = tmp.path().join("x.txt");
        atomic_write_file(&f, b"0").expect("init");
        let mut cp = CheckpointManager::new(10);
        cp.begin_turn("t1");
        cp.snapshot_file(&f);
        atomic_write_file(&f, b"1").expect("w1");
        cp.commit_turn();
        cp.begin_turn("t2");
        cp.snapshot_file(&f);
        atomic_write_file(&f, b"2").expect("w2");
        cp.commit_turn();
        let summaries = cp.summaries();
        assert_eq!(summaries.len(), 2);
        assert_eq!(summaries[0].0, "t2");
        assert_eq!(summaries[1].0, "t1");
        let undone = cp.rollback_n(2).expect("rollback_n");
        assert_eq!(undone.len(), 2);
        assert_eq!(std::fs::read_to_string(&f).expect("read"), "0");
    }

    #[test]
    fn web_fetch_ssrf_guard_and_html_stripping() {
        use crate::tools_ext::{html_to_text, is_globally_routable_ip, validate_fetch_url};
        use std::net::IpAddr;

        for bad in [
            "file:///etc/passwd",
            "ftp://example.com/a",
            "http://user:pass@example.com/",
            "http://localhost:3000/",
            "http://foo.localhost/",
            "http://127.0.0.1/",
            "http://10.0.0.1/",
            "http://172.16.0.1/",
            "http://192.168.1.10/",
            "http://169.254.169.254/latest/meta-data/",
            "http://100.64.0.1/",
            "http://[::1]/",
            "http://[fe80::1]/",
            "http://[fc00::1]/",
            "http://metadata.google.internal/",
        ] {
            assert!(validate_fetch_url(bad).is_err(), "expected SSRF block for {bad}");
        }
        assert!(validate_fetch_url("https://example.com/docs").is_ok());
        assert!(is_globally_routable_ip("1.1.1.1".parse::<IpAddr>().expect("ip")));
        assert!(!is_globally_routable_ip("::ffff:127.0.0.1".parse::<IpAddr>().expect("ip")));

        let html = "<!DOCTYPE html><html><head><style>body{color:red}</style><script>alert(1)</script></head><body><!-- secret --><h1>Hello &amp; Welcome</h1><p>Line <b>two</b> &lt;ok&gt;.</p></body></html>";
        let text = html_to_text(html);
        assert!(text.contains("Hello & Welcome"));
        assert!(text.contains("Line two <ok>."));
        assert!(!text.contains("alert(1)"));
        assert!(!text.contains("color:red"));
        assert!(!text.contains("secret"));
    }

    #[tokio::test]
    async fn extended_file_outline_and_git_tools() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let memory = Arc::new(MemoryBank::new(tmp.path().join("mem"), None));
        let reg = ToolRegistry::with_builtins(memory, tmp.path().join("skills"), None);
        let ctx = ToolContext { workdir: tmp.path().to_path_buf(), session_id: None, ask_handler: None, progress_tx: None };

        // Ensure all new tools are registered and read-only classification matches.
        for t in [
            "web_fetch", "multi_edit", "delete_file", "move_file",
            "git_status", "git_diff", "git_log", "git_commit",
            "symbol_outline", "run_tests", "termux_api",
        ] {
            assert!(reg.get_tool(t).is_some(), "missing tool {t}");
        }
        assert!(is_read_only_tool("web_fetch"));
        assert!(is_read_only_tool("git_status"));
        assert!(is_read_only_tool("symbol_outline"));
        assert!(!is_read_only_tool("delete_file"));

        // multi_edit atomicity: second failing edit must leave first file untouched.
        std::fs::write(tmp.path().join("a.rs"), "pub fn alpha() {}\n").expect("a");
        std::fs::write(tmp.path().join("b.rs"), "pub struct Beta;\n").expect("b");
        let bad = reg.execute(
            "multi_edit",
            r#"{"edits":[{"path":"a.rs","old_text":"alpha","new_text":"gamma"},{"path":"b.rs","old_text":"MISSING","new_text":"Delta"}]}"#,
            &ctx,
        ).await;
        assert!(bad.is_err());
        assert!(std::fs::read_to_string(tmp.path().join("a.rs")).expect("r").contains("alpha"));

        reg.execute(
            "multi_edit",
            r#"{"edits":[{"path":"a.rs","old_text":"alpha","new_text":"gamma"},{"path":"b.rs","old_text":"Beta","new_text":"Delta"}]}"#,
            &ctx,
        ).await.expect("multi_edit ok");
        assert!(std::fs::read_to_string(tmp.path().join("a.rs")).expect("r").contains("gamma"));
        assert!(std::fs::read_to_string(tmp.path().join("b.rs")).expect("r").contains("Delta"));

        // symbol_outline
        let outline = reg.execute("symbol_outline", r#"{"path":"a.rs"}"#, &ctx).await.expect("outline");
        assert!(outline.output.contains("pub fn gamma()"));

        // move_file & delete_file + escape rejection
        assert!(reg.execute("delete_file", r#"{"path":"../escape.txt"}"#, &ctx).await.is_err());
        assert!(reg.execute("move_file", r#"{"source":"a.rs","dest":"../escape.rs"}"#, &ctx).await.is_err());
        reg.execute("move_file", r#"{"source":"a.rs","dest":"sub/gamma.rs"}"#, &ctx).await.expect("move");
        assert!(!tmp.path().join("a.rs").exists());
        assert!(tmp.path().join("sub/gamma.rs").exists());
        reg.execute("delete_file", r#"{"path":"sub/gamma.rs"}"#, &ctx).await.expect("delete");
        assert!(!tmp.path().join("sub/gamma.rs").exists());

        // git_status / git_commit / git_log / git_diff inside temp git repo
        let ok = std::process::Command::new("git").arg("init").current_dir(tmp.path()).status().expect("git init").success();
        assert!(ok);
        std::process::Command::new("git").args(["config", "user.email", "test@jin.local"]).current_dir(tmp.path()).status().expect("email");
        std::process::Command::new("git").args(["config", "user.name", "Jin Test"]).current_dir(tmp.path()).status().expect("name");
        let st = reg.execute("git_status", "{}", &ctx).await.expect("git_status");
        assert!(st.output.contains("b.rs"));
        let commit = reg.execute("git_commit", r#"{"message":"feat: initial","stage_all":true}"#, &ctx).await.expect("git_commit");
        assert!(commit.output.contains("feat: initial"));
        let log = reg.execute("git_log", r#"{"limit":5}"#, &ctx).await.expect("git_log");
        assert!(log.output.contains("feat: initial"));
        std::fs::write(tmp.path().join("b.rs"), "pub struct DeltaV2;\n").expect("b2");
        let diff = reg.execute("git_diff", "{}", &ctx).await.expect("git_diff");
        assert!(diff.output.contains("DeltaV2"));
    }

    #[test]
    fn dynamic_model_context_priority_scaling_and_free_detection() {
        let mut cfg = JinConfig::default();

        // Curated bansos catalog windows (real limits, not hardcoded 128k).
        let hy = cfg.resolve_model_context("bansos", "hy4-flash-free");
        assert_eq!(hy.context_window, 1_048_576);
        assert!(hy.is_free);
        let subq = cfg.resolve_model_context("bansos", "subq-savant-1.4-free");
        assert_eq!(subq.context_window, 4_194_304);
        assert!(subq.is_free);

        // Family inference fallback.
        assert_eq!(cfg.resolve_model_context("gemini", "gemini-2.5-pro").context_window, 1_048_576);
        assert_eq!(cfg.resolve_model_context("anthropic", "claude-sonnet-4").context_window, 200_000);
        assert_eq!(cfg.resolve_model_context("ollama", "llama3").context_window, 64_000);

        // Remote model_context_cache overrides family inference.
        cfg.cache_model_context("openai", "custom-alpha-1", 512_000);
        let cached = cfg.resolve_model_context("openai", "custom-alpha-1");
        assert_eq!(cached.context_window, 512_000);
        assert_eq!(cached.source, "discovered");

        // Explicit custom_models entry overrides everything including bansos catalog.
        cfg.custom_models.push(CustomModelConfig {
            provider: "bansos".into(),
            id: "hy4-flash-free".into(),
            base_url: None,
            compat: ModelCompatFlags {
                max_context_tokens: 300_000,
                supports_thinking: true,
                ..Default::default()
            },
        });
        let overridden = cfg.resolve_model_context("bansos", "hy4-flash-free");
        assert_eq!(overridden.context_window, 300_000);
        assert_eq!(overridden.source, "custom");

        // Compaction threshold auto-scales to ~80% when untouched default (100_000 or 0).
        cfg.compaction_threshold = 100_000;
        assert_eq!(cfg.effective_compaction_threshold(32_000), 25_600);
        assert_eq!(cfg.effective_compaction_threshold(200_000), 160_000);
        assert_eq!(cfg.effective_compaction_threshold(1_048_576), 838_860);

        // Explicit custom override is respected and clamped inside [4_000, 90% window].
        cfg.compaction_threshold = 50_000;
        assert_eq!(cfg.effective_compaction_threshold(200_000), 50_000);
        assert_eq!(cfg.effective_compaction_threshold(32_000), 28_800);

        assert!(is_free_provider_or_model("bansos", "any"));
        assert!(is_free_provider_or_model("ollama", "qwen2.5-coder"));
        assert!(is_free_provider_or_model("openrouter", "model:free"));
        assert!(!is_free_provider_or_model("anthropic", "claude-sonnet-4"));
        assert_eq!(format_compact_tokens(850), "850");
        assert_eq!(format_compact_tokens(18_400), "18.4k");
        assert_eq!(format_compact_tokens(1_048_576), "1.0M");
    }

    #[test]
    fn bansos_catalog_meta_parsing_and_backward_compat() {
        let payload = serde_json::json!({
            "data": [
                {
                    "id": "alpha-1m",
                    "context_length": 1000000,
                    "max_output_tokens": 32768
                },
                {
                    "id": "beta-nested",
                    "top_provider": {
                        "context_length": 262144,
                        "max_completion_tokens": 16384
                    }
                }
            ]
        });
        let (ids, meta) = bansos::parse_catalog_entries(&payload).expect("parsed");
        assert_eq!(ids, vec!["alpha-1m", "beta-nested"]);
        assert_eq!(meta["alpha-1m"].context_window, Some(1_000_000));
        assert_eq!(meta["alpha-1m"].max_tokens, Some(32_768));
        assert_eq!(meta["beta-nested"].context_window, Some(262_144));
        assert_eq!(meta["beta-nested"].max_tokens, Some(16_384));

        // Legacy cache JSON without `meta` must still deserialize cleanly.
        let legacy: bansos::CatalogCache =
            serde_json::from_str(r#"{"fetched_at":1,"opencode":["big-pickle"],"kilo":null}"#)
                .expect("legacy cache deserializes");
        assert!(legacy.meta.is_none());
        assert_eq!(legacy.opencode.unwrap_or_default(), vec!["big-pickle"]);
    }

    #[test]
    fn compact_diff_and_sensitive_action_classification() {
        let (add, del, diff) = compute_compact_diff("a\nb\nc\n", "a\nB\nc\n", 20);
        assert_eq!(add, 1);
        assert_eq!(del, 1);
        assert!(diff.contains("-b"));
        assert!(diff.contains("+B"));
        let (add2, del2, diff2) = compute_compact_diff("a\nb\nc\n", "a\nb\nc\nd\n", 20);
        assert_eq!(add2, 1);
        assert_eq!(del2, 0);
        assert!(diff2.contains("+d"));

        assert!(sensitive_action_for("delete_file", r#"{"path":"foo.rs"}"#).is_some());
        assert!(sensitive_action_for("git_commit", r#"{"message":"fix"}"#).is_some());
        assert!(sensitive_action_for("bash", r#"{"command":"rm -rf build"}"#).is_some());
        assert!(sensitive_action_for("bash", r#"{"command":"cargo test"}"#).is_none());
        assert!(sensitive_action_for("read", r#"{"path":"Cargo.toml"}"#).is_none());
    }

    #[tokio::test]
    async fn attachments_bash_streaming_bg_jobs_project_rules_and_smart_compact() {
        let tmp = tempfile::tempdir().expect("tempdir");

        // 1. ImageAttachment + Session markdown export + JSON roundtrip.
        let img_path = tmp.path().join("screen.png");
        std::fs::write(&img_path, [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]).expect("write png");
        let att = ImageAttachment::from_path(&img_path).expect("from_path");
        assert_eq!(att.mime, "image/png");
        assert!(!att.base64.is_empty());
        let mut s = Session::ephemeral("att", tmp.path());
        s.add_user_message_with_attachments("Inspect image", vec![att]);
        let md = s.export_markdown();
        assert!(md.contains("[image:") && md.contains("screen.png"));
        let raw_json = serde_json::to_string(&s).expect("serialize");
        let roundtrip: Session = serde_json::from_str(&raw_json).expect("deserialize");
        assert_eq!(roundtrip.messages()[0].attachments.len(), 1);

        // 2. BashTool streaming lines & background job lifecycle (start -> list -> tail -> kill).
        let memory = Arc::new(MemoryBank::new(tmp.path().join("mem"), None));
        let reg = ToolRegistry::with_builtins(Arc::clone(&memory), tmp.path().join("skills"), None);
        let (ptx, mut prx) = mpsc::channel(32);
        let ctx_stream = ToolContext {
            workdir: tmp.path().to_path_buf(),
            session_id: None,
            ask_handler: None,
            progress_tx: Some(ptx),
        };
        let res = reg
            .execute("bash", r#"{"command":"printf 'line1\\nline2\\n'"}"#, &ctx_stream)
            .await
            .expect("bash stream");
        assert!(res.output.contains("line1"));
        drop(ctx_stream);
        let mut streamed = Vec::new();
        while let Ok(line) = prx.try_recv() {
            streamed.push(line);
        }
        assert!(streamed.iter().any(|l| l.contains("line1")));

        let ctx_bg = ToolContext::for_workdir(tmp.path().to_path_buf());
        let bg = reg
            .execute("bash", r#"{"command":"sleep 5","background":true}"#, &ctx_bg)
            .await
            .expect("bg start");
        assert!(bg.output.contains("Started background job"));
        let job_id = bg
            .output
            .split_whitespace()
            .find(|w| w.starts_with("bg-"))
            .expect("job id")
            .trim_end_matches(':');
        let list_out = reg
            .execute("bash", r#"{"bg_action":"list"}"#, &ctx_bg)
            .await
            .expect("bg list");
        assert!(list_out.output.contains(job_id));
        let _ = reg
            .execute("bash", &format!(r#"{{"bg_action":"tail","job_id":"{job_id}"}}"#), &ctx_bg)
            .await
            .expect("bg tail");
        let killed = reg
            .execute("bash", &format!(r#"{{"bg_action":"kill","job_id":"{job_id}"}}"#), &ctx_bg)
            .await
            .expect("bg kill");
        assert!(killed.output.contains("Kill signal sent") || killed.output.contains("already finished"));

        // 3. Project .jin/config.toml overrides + persistent .jin/rules.toml + walk_workspace_files.
        std::fs::create_dir_all(tmp.path().join(".jin")).expect("jin dir");
        std::fs::create_dir_all(tmp.path().join("src")).expect("src dir");
        std::fs::create_dir_all(tmp.path().join("target/debug")).expect("target dir");
        std::fs::write(tmp.path().join("src/main.rs"), "fn main() {}\n").expect("main.rs");
        std::fs::write(tmp.path().join("target/debug/bin"), "ignored").expect("target bin");
        std::fs::write(
            tmp.path().join(".jin/config.toml"),
            "default_model = \"custom-proj-model\"\nauto_verify = true\n",
        )
        .expect("proj config");
        let global_cfg = tmp.path().join("nonexistent-global.toml");
        let merged = JinConfig::load_for_workdir(&global_cfg, tmp.path()).expect("load_for_workdir");
        assert_eq!(merged.default_model, "custom-proj-model");
        assert!(merged.auto_verify);

        assert_eq!(
            rule_pattern_for_sensitive("bash", r#"{"command":"git push origin main"}"#),
            "bash:git push"
        );
        save_allow_rule_for_workdir(tmp.path(), "bash", r#"{"command":"git push origin main"}"#)
            .expect("save bash rule");
        save_allow_rule_for_workdir(tmp.path(), "delete_file", r#"{"path":"foo.txt"}"#)
            .expect("save tool rule");
        let rules = load_rules_for_workdir(&merged, tmp.path());
        assert!(rules.is_tool_allowed("delete_file"));
        assert_eq!(
            rules.check_command("git push origin main"),
            jin_security::PermissionDecision::Allow
        );

        let files = walk_workspace_files(tmp.path(), 50);
        assert!(files.iter().any(|f| f == "src/main.rs"));
        assert!(!files.iter().any(|f| f.contains("target/")));

        // 4. Smart compaction + MemoryBank injection wiring.
        memory.retain("Always run cargo test before commit", vec!["workflow".into()], 8).expect("retain");
        let cfg = JinConfig { default_provider: "local-echo".into(), default_model: "jin-echo-v1".into(), ..Default::default() };
        let agent_cfg = AgentConfig { provider: "local-echo".into(), model: "jin-echo-v1".into(), compaction_threshold: 20, compaction_keep_recent: 2, ..Default::default() };
        let mut sess = Session::ephemeral("compact", tmp.path());
        for i in 0..8 {
            sess.add_user_message(&format!("Older user prompt {i} about architecture"));
            sess.add_assistant_message(&format!("Detailed answer {i} with explanation"), None, vec![]);
        }
        let mut agent = Agent::new(
            agent_cfg,
            sess,
            Arc::new(reg),
            Arc::new(ProviderRegistry::from_config(&cfg)),
            Arc::new(CapabilityGate::new().expect("gate")),
        )
        .with_memory_bank(memory)
        .with_auto_verify(true)
        .with_permission_rules(Arc::new(std::sync::RwLock::new(rules)));
        let report = agent.compact_smart().await;
        assert!(report.folded_messages >= 1 || report.projected_tool_results >= 1);
    }

    #[tokio::test]
    async fn unlimited_iterations_zero_completes_multi_step_turn_and_migrates_legacy_limit() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let cfg_path = tmp.path().join("config.toml");
        std::fs::write(
            &cfg_path,
            "schema_version = 2\ndefault_provider = \"local-echo\"\ndefault_model = \"jin-echo-v1\"\nmax_tool_iterations = 50\ncompaction_threshold = 100000\ncompaction_keep_recent = 6\ntemperature = 0.4\nthinking_level = \"medium\"\ntheme = \"neo-terminal\"\nsystem_prompt = \"Jin\"\nmemory_backend = \"local\"\n",
        )
        .expect("write legacy cfg");
        let migrated = JinConfig::load_from(&cfg_path).expect("load migrated");
        assert_eq!(migrated.max_tool_iterations, 0);
        assert_eq!(migrated.schema_version, CONFIG_SCHEMA_VERSION);

        // Explicit positive limit stays respected in config.
        let explicit_path = tmp.path().join("explicit.toml");
        std::fs::write(
            &explicit_path,
            "schema_version = 2\ndefault_provider = \"local-echo\"\ndefault_model = \"jin-echo-v1\"\nmax_tool_iterations = 12\ncompaction_threshold = 100000\ncompaction_keep_recent = 6\ntemperature = 0.4\nthinking_level = \"medium\"\ntheme = \"neo-terminal\"\nsystem_prompt = \"Jin\"\nmemory_backend = \"local\"\n",
        )
        .expect("write explicit cfg");
        let explicit = JinConfig::load_from(&explicit_path).expect("load explicit");
        assert_eq!(explicit.max_tool_iterations, 12);

        let memory = Arc::new(MemoryBank::new(tmp.path().join("mem"), None));
        let reg = Arc::new(ToolRegistry::with_builtins(memory, tmp.path().join("skills"), None));
        let agent_cfg = AgentConfig {
            provider: "local-echo".into(),
            model: "jin-echo-v1".into(),
            max_tool_iterations: 0,
            ..Default::default()
        };
        let mut agent = Agent::new(
            agent_cfg,
            Session::ephemeral("unlim", tmp.path()),
            reg,
            Arc::new(ProviderRegistry::from_config(&migrated)),
            Arc::new(CapabilityGate::new().expect("gate")),
        );
        let (tx, _rx) = mpsc::channel(32);
        let out = agent.run_prompt("/tool-demo list", tx, None).await.expect("unlimited turn succeeds");
        assert!(out.contains("Tool execution completed"));
    }

    #[tokio::test]
    async fn model_discovery_handles_candidates_payloads_fallbacks_pagination_and_cache_persistence() {
        assert_eq!(env!("CARGO_PKG_VERSION"), "1.0.2");

        // 1. URL candidate normalization (trailing slash, already /models, missing /v1, Ollama).
        assert_eq!(
            build_openai_models_candidates("https://api.example.com/v1/models/"),
            vec!["https://api.example.com/v1/models"]
        );
        assert_eq!(
            build_openai_models_candidates("https://api.example.com/"),
            vec![
                "https://api.example.com/models",
                "https://api.example.com/v1/models",
            ]
        );
        let ollama = build_openai_models_candidates("http://127.0.0.1:11434/v1");
        assert!(ollama.contains(&"http://127.0.0.1:11434/v1/models".to_string()));
        assert!(ollama.contains(&"http://127.0.0.1:11434/api/tags".to_string()));

        // 2. Multi-shape payload parsing.
        let ollama_body = serde_json::json!({
            "models": [{ "name": "qwen2.5-coder:7b" }, { "model": "deepseek-r1:8b" }]
        });
        let parsed_ollama = parse_models_payload(ProviderProtocol::OpenAiCompat, &ollama_body);
        assert_eq!(parsed_ollama.len(), 2);
        assert_eq!(parsed_ollama[0].0, "deepseek-r1:8b");
        assert_eq!(parsed_ollama[1].0, "qwen2.5-coder:7b");

        let bare_array = serde_json::json!(["alpha-1", { "id": "beta-2", "context_window": 131072 }]);
        let parsed_array = parse_models_payload(ProviderProtocol::OpenAiCompat, &bare_array);
        assert_eq!(parsed_array, vec![("alpha-1".into(), None), ("beta-2".into(), Some(131072))]);

        let gemini_body = serde_json::json!({
            "models": [
                { "name": "models/text-embedding-004", "supportedGenerationMethods": ["embedContent"], "inputTokenLimit": 2048 },
                { "name": "models/gemini-2.5-pro", "supportedGenerationMethods": ["generateContent"], "inputTokenLimit": 1048576 }
            ]
        });
        let parsed_gemini = parse_models_payload(ProviderProtocol::Gemini, &gemini_body);
        assert_eq!(parsed_gemini, vec![("gemini-2.5-pro".into(), Some(1_048_576))]);

        // 3. Live local mock server: OpenAI-compat falls back /models (404) -> /v1/models (200) with Bearer token.
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let server = tokio::spawn(async move {
            for _ in 0..6 {
                let Ok((mut sock, _)) = listener.accept().await else { break; };
                let mut buf = vec![0u8; 4096];
                let n = sock.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let first_line = req.lines().next().unwrap_or("");
                let resp = if first_line.starts_with("GET /models ") {
                    ("404 Not Found", r#"{"error":"not found"}"#.to_string())
                } else if first_line.starts_with("GET /v1/models ") && req.to_ascii_lowercase().contains("authorization: bearer sk-test-custom") {
                    ("200 OK", r#"{"data":[{"id":"custom-z"},{"id":"custom-a","context_length":65536}]}"#.to_string())
                } else if first_line.starts_with("GET /v1beta/models") && first_line.contains("pageToken=p2") && req.to_ascii_lowercase().contains("x-goog-api-key: gk-123") {
                    ("200 OK", r#"{"models":[{"name":"models/gem-b","supportedGenerationMethods":["generateContent"],"inputTokenLimit":1000000}]}"#.to_string())
                } else if first_line.starts_with("GET /v1beta/models") && req.to_ascii_lowercase().contains("x-goog-api-key: gk-123") {
                    ("200 OK", r#"{"models":[{"name":"models/gem-a","supportedGenerationMethods":["generateContent"],"inputTokenLimit":100000}],"nextPageToken":"p2"}"#.to_string())
                } else if first_line.starts_with("GET /v1/models") && first_line.contains("after_id=ant-1") && req.to_ascii_lowercase().contains("x-api-key: ak-123") {
                    ("200 OK", r#"{"data":[{"id":"ant-2","max_input_tokens":200000}],"has_more":false}"#.to_string())
                } else if first_line.starts_with("GET /v1/models") && req.to_ascii_lowercase().contains("x-api-key: ak-123") {
                    ("200 OK", r#"{"data":[{"id":"ant-1","max_input_tokens":200000}],"has_more":true,"last_id":"ant-1"}"#.to_string())
                } else {
                    ("401 Unauthorized", r#"{"error":"bad auth or route"}"#.to_string())
                };
                let http = format!(
                    "HTTP/1.1 {}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                    resp.0,
                    resp.1.len(),
                    resp.1
                );
                let _ = sock.write_all(http.as_bytes()).await;
            }
        });

        let custom_preset = ProviderPreset {
            id: "my-custom".into(),
            display_name: "My Custom".into(),
            protocol: ProviderProtocol::OpenAiCompat,
            base_url: format!("http://{addr}"),
            default_model: "default".into(),
            api_key_env: String::new(),
            compat: ModelCompatFlags::default(),
        };
        let oai_models = fetch_models_for_provider(&custom_preset, Some("sk-test-custom"), None)
            .await
            .expect("openai fallback succeeds");
        assert_eq!(
            oai_models,
            vec![("custom-a".into(), Some(65536)), ("custom-z".into(), None)]
        );

        let gem_preset = ProviderPreset {
            id: "gem-custom".into(),
            display_name: "Gemini Custom".into(),
            protocol: ProviderProtocol::Gemini,
            base_url: format!("http://{addr}"),
            default_model: "default".into(),
            api_key_env: String::new(),
            compat: ModelCompatFlags::default(),
        };
        let gem_models = fetch_models_for_provider(&gem_preset, Some("gk-123"), None)
            .await
            .expect("gemini pagination succeeds");
        assert_eq!(
            gem_models,
            vec![("gem-a".into(), Some(100_000)), ("gem-b".into(), Some(1_000_000))]
        );

        let ant_preset = ProviderPreset {
            id: "ant-custom".into(),
            display_name: "Anthropic Custom".into(),
            protocol: ProviderProtocol::Anthropic,
            base_url: format!("http://{addr}"),
            default_model: "default".into(),
            api_key_env: String::new(),
            compat: ModelCompatFlags::default(),
        };
        let ant_models = fetch_models_for_provider(&ant_preset, Some("ak-123"), None)
            .await
            .expect("anthropic pagination succeeds");
        assert_eq!(
            ant_models,
            vec![("ant-1".into(), Some(200_000)), ("ant-2".into(), Some(200_000))]
        );

        server.abort();

        // 4. Discovered model catalog persists even without context lengths.
        let tmp = tempfile::tempdir().expect("tempdir");
        let cfg_path = tmp.path().join("config.toml");
        let mut cfg = JinConfig::default();
        assert!(cfg.cache_discovered_models("my-custom", vec!["custom-z".into(), "custom-a".into(), "custom-a".into()]));
        assert!(!cfg.cache_discovered_models("my-custom", vec!["custom-a".into(), "custom-z".into()]));
        cfg.save_to(&cfg_path).expect("save cfg");
        let loaded = JinConfig::load_from(&cfg_path).expect("reload cfg");
        assert_eq!(
            loaded.discovered_models_cache.get("my-custom"),
            Some(&vec!["custom-a".to_string(), "custom-z".to_string()])
        );
    }

    #[test]
    fn engineering_workflow_primitives_preserve_state_detect_lint_and_snapshot() {
        // 1. self_docs is safe for parallel read-only execution batches.
        assert!(is_read_only_tool("self_docs"));
        assert_eq!(MAX_AUTO_VERIFY_RETRIES, 3);

        // 2. Node verifier detects npm run lint when present and workspace snapshot skips generated dirs.
        let tmp = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            tmp.path().join("package.json"),
            r#"{"name":"demo","scripts":{"build":"vite build","lint":"eslint .","test":"vitest"}}"#,
        )
        .expect("write pkg");
        std::fs::write(tmp.path().join("JIN.md"), "# Rules\n").expect("write JIN.md");
        std::fs::create_dir_all(tmp.path().join("node_modules/pkg")).expect("mkdir nm");
        std::fs::create_dir_all(tmp.path().join("target/debug")).expect("mkdir target");
        std::fs::create_dir_all(tmp.path().join(".git")).expect("mkdir git");
        std::fs::create_dir_all(tmp.path().join("src")).expect("mkdir src");

        let verifier = detect_project_verifier(tmp.path()).expect("verifier");
        assert_eq!(verifier.ecosystem, "node");
        assert_eq!(verifier.lint_cmd, Some(vec!["npm".into(), "run".into(), "lint".into()]));

        let snap = build_workspace_snapshot(tmp.path(), 16);
        assert!(snap.contains("Ecosystem: node"));
        assert!(snap.contains("Lint: `npm run lint`"));
        assert!(snap.contains("Instruction files: JIN.md"));
        assert!(snap.contains("src/"));
        assert!(!snap.contains("node_modules"));
        assert!(!snap.contains("target/"));
        assert!(!snap.contains(".git/"));

        // 3. Verification output formatter keeps head and tail error lines intact.
        let long_out = format!("START-INFO\n{}\nROOT-CAUSE-ERROR-AT-END", "x".repeat(600));
        let formatted = format_verification_summary(&long_out, 240);
        assert!(formatted.contains("START-INFO"));
        assert!(formatted.contains("ROOT-CAUSE-ERROR-AT-END"));
        assert!(formatted.contains("omitted"));

        // 4. Deterministic compaction preserves goals, modified files, verification status, and errors.
        let mut session = Session::ephemeral("eng-state", tmp.path());
        session.add_user_message("Refactor parser and fix clippy warning");
        session.add_assistant_message(
            "Editing parser.",
            None,
            vec![ToolCallRecord {
                id: "c1".into(),
                name: "multi_edit".into(),
                arguments: r#"{"edits":[{"path":"src/parser.rs"},{"path":"src/lib.rs"}]}"#.into(),
            }],
        );
        session.add_tool_result("c1", "multi_edit", &"ok ".repeat(120), true);
        session.add_tool_result("c2", "run_tests", "test result: ok. 12 passed", true);
        session.add_tool_result("c3", "bash", "error[E0308]: mismatched types", false);
        for i in 0..8 {
            session.add_user_message(&format!("Follow-up {i} {}", "padding ".repeat(60)));
        }

        let compactor = ContextCompactor::new(150, 2);
        let report = compactor.compact(&mut session);
        assert!(report.folded_messages > 0);
        let summary = &session.messages()[0].content;
        assert!(summary.contains("Goals:"));
        assert!(summary.contains("Refactor parser and fix clippy warning"));
        assert!(summary.contains("Modified files: src/parser.rs, src/lib.rs"));
        assert!(summary.contains("Verification: run_tests(ok)"));
        assert!(summary.contains("Unresolved errors: bash: error[E0308]: mismatched types"));
    }

    #[tokio::test]
    async fn gemini_models_discovery_handles_candidates_fallbacks_and_redaction() {
        // 1. Candidate URL normalization (including /openai suffix, /v1beta <-> /v1 fallback, /models, bare host).
        assert_eq!(
            build_gemini_models_candidates("https://generativelanguage.googleapis.com/v1beta/openai"),
            vec![
                "https://generativelanguage.googleapis.com/v1beta/models",
                "https://generativelanguage.googleapis.com/v1/models",
            ]
        );
        assert_eq!(
            build_gemini_models_candidates("https://generativelanguage.googleapis.com/v1beta/"),
            vec![
                "https://generativelanguage.googleapis.com/v1beta/models",
                "https://generativelanguage.googleapis.com/v1/models",
            ]
        );
        assert_eq!(
            build_gemini_models_candidates("https://proxy.example.com/v1"),
            vec![
                "https://proxy.example.com/v1/models",
                "https://proxy.example.com/v1beta/models",
            ]
        );
        assert_eq!(
            build_gemini_models_candidates("https://proxy.example.com/custom/models/"),
            vec!["https://proxy.example.com/custom/models"]
        );
        assert_eq!(
            build_gemini_models_candidates("https://proxy.example.com"),
            vec![
                "https://proxy.example.com/v1beta/models",
                "https://proxy.example.com/v1/models",
            ]
        );

        let make_preset = |addr: std::net::SocketAddr, path: &str| ProviderPreset {
            id: "gemini-test".into(),
            display_name: "Gemini Test".into(),
            protocol: ProviderProtocol::Gemini,
            base_url: format!("http://{addr}{path}"),
            default_model: "default".into(),
            api_key_env: String::new(),
            compat: ModelCompatFlags::default(),
        };

        // 2. HTTP 400 on pageSize=1000 -> retry without pageSize succeeds; also accepts quoted/zero-width key.
        {
            let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
            let addr = listener.local_addr().expect("addr");
            let server = tokio::spawn(async move {
                for _ in 0..2 {
                    let Ok((mut sock, _)) = listener.accept().await else { break; };
                    let mut buf = vec![0u8; 4096];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]).to_string();
                    let first = req.lines().next().unwrap_or("");
                    let resp = if first.contains("pageSize=1000") {
                        ("400 Bad Request", r#"{"error":{"message":"Unknown parameter pageSize"}}"#)
                    } else if req.to_ascii_lowercase().contains("x-goog-api-key: gk-clean") {
                        ("200 OK", r#"{"models":[{"name":"models/gemini-2.5-flash","supportedGenerationMethods":["generateContent"],"inputTokenLimit":1048576}]}"#)
                    } else {
                        ("401 Unauthorized", r#"{"error":{"message":"bad key"}}"#)
                    };
                    let http = format!(
                        "HTTP/1.1 {}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                        resp.0, resp.1.len(), resp.1
                    );
                    let _ = sock.write_all(http.as_bytes()).await;
                }
            });
            let models = fetch_models_for_provider(
                &make_preset(addr, "/v1beta/openai"),
                Some("\u{200b}\"gk-clean\"\u{feff}"),
                None,
            )
            .await
            .expect("pageSize fallback succeeds");
            assert_eq!(models, vec![("gemini-2.5-flash".into(), Some(1_048_576))]);
            server.abort();
        }

        // 3. HTTP 403 when x-goog-api-key is sent -> retry with ?key= succeeds.
        {
            let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
            let addr = listener.local_addr().expect("addr");
            let server = tokio::spawn(async move {
                for _ in 0..2 {
                    let Ok((mut sock, _)) = listener.accept().await else { break; };
                    let mut buf = vec![0u8; 4096];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]).to_string();
                    let first = req.lines().next().unwrap_or("");
                    let lower = req.to_ascii_lowercase();
                    let resp = if lower.contains("x-goog-api-key:") {
                        ("403 Forbidden", r#"{"error":{"message":"header stripped"}}"#)
                    } else if first.contains("key=gk-query") {
                        ("200 OK", r#"{"models":[{"name":"models/gemini-2.5-pro","supportedGenerationMethods":["generateContent"]}]}"#)
                    } else {
                        ("401 Unauthorized", r#"{"error":{"message":"missing key"}}"#)
                    };
                    let http = format!(
                        "HTTP/1.1 {}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                        resp.0, resp.1.len(), resp.1
                    );
                    let _ = sock.write_all(http.as_bytes()).await;
                }
            });
            let models = fetch_models_for_provider(
                &make_preset(addr, "/v1beta"),
                Some("gk-query"),
                None,
            )
            .await
            .expect("query key fallback succeeds");
            assert_eq!(models, vec![("gemini-2.5-pro".into(), None)]);
            server.abort();
        }

        // 4. HTTP 404 on /v1beta/models -> falls back to /v1/models and succeeds.
        {
            let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
            let addr = listener.local_addr().expect("addr");
            let server = tokio::spawn(async move {
                for _ in 0..2 {
                    let Ok((mut sock, _)) = listener.accept().await else { break; };
                    let mut buf = vec![0u8; 4096];
                    let n = sock.read(&mut buf).await.unwrap_or(0);
                    let req = String::from_utf8_lossy(&buf[..n]).to_string();
                    let first = req.lines().next().unwrap_or("");
                    let resp = if first.starts_with("GET /v1beta/models") {
                        ("404 Not Found", r#"{"error":{"message":"route missing"}}"#)
                    } else if first.starts_with("GET /v1/models") {
                        ("200 OK", r#"{"models":[{"name":"models/gemini-2.0-flash","supportedGenerationMethods":["generateContent"]}]}"#)
                    } else {
                        ("404 Not Found", r#"{"error":{"message":"other"}}"#)
                    };
                    let http = format!(
                        "HTTP/1.1 {}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                        resp.0, resp.1.len(), resp.1
                    );
                    let _ = sock.write_all(http.as_bytes()).await;
                }
            });
            let models = fetch_models_for_provider(
                &make_preset(addr, "/v1beta"),
                Some("gk-v1"),
                None,
            )
            .await
            .expect("v1 fallback succeeds");
            assert_eq!(models, vec![("gemini-2.0-flash".into(), None)]);
            server.abort();
        }

        // 5. Error JSON body detail is surfaced and the API key is redacted.
        {
            let secret = "AIzaSecretLeakCheck12345";
            let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
            let addr = listener.local_addr().expect("addr");
            let server = tokio::spawn(async move {
                let body = format!(r#"{{"error":{{"message":"API key not valid: {secret}"}}}}"#);
                for _ in 0..3 {
                    let Ok((mut sock, _)) = listener.accept().await else { break; };
                    let mut buf = vec![0u8; 4096];
                    let _ = sock.read(&mut buf).await;
                    let http = format!(
                        "HTTP/1.1 400 Bad Request\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                        body.len(), body
                    );
                    let _ = sock.write_all(http.as_bytes()).await;
                }
            });
            let err = fetch_models_for_provider(
                &make_preset(addr, "/v1beta"),
                Some(secret),
                None,
            )
            .await
            .expect_err("invalid key must return error");
            assert!(err.contains("API key not valid"), "unexpected err: {err}");
            assert!(!err.contains(secret), "secret leaked in err: {err}");
            assert!(err.contains("[REDACTED]"), "missing redaction marker in err: {err}");
            server.abort();
        }
    }
}
