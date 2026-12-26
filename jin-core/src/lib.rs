//! Core library for Jin Agent v0.91.x in pure Rust.

pub mod agent;
pub mod ast_match;
pub mod compaction;
pub mod config;
pub mod error;
pub mod memory;
pub mod providers;
pub mod session;
pub mod subagent_runner;
pub mod tools;

pub use agent::{Agent, AgentConfig, AgentEvent};
pub use ast_match::{search_dir as ast_search_dir, search_source_pattern as ast_search_source, AstMatch};
pub use compaction::{CompactionReport, ContextCompactor};
pub use config::{builtin_provider_presets, CustomModelConfig, ModelCompatFlags, JinConfig, ProviderPreset, ProviderProtocol, ThinkingLevel};
pub use error::CoreError;
pub use memory::{MemoryBank, MemoryEntry, MemoryKind, CASS_API_KEY_ENV};
pub use providers::{ChatRequest, Provider, ProviderRegistry, StreamChunk, ToolSchema};
pub use session::{Message, Role, SearchHit, Session, SessionManager, ToolCallRecord};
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
        let ctx = ToolContext { workdir: tmp.path().to_path_buf(), session_id: None, ask_handler: None };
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
                let mut buf = vec![0u8; 8192];
                let n = sock.read(&mut buf).await.expect("read");
                let req = String::from_utf8_lossy(&buf[..n]);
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
}
