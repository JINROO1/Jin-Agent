//! JSON-lines RPC protocol, stdio loop, authenticated TCP/HTTP server, and client.

pub mod client;
pub mod error;
pub mod protocol;
pub mod server;
pub mod stdio;

pub use client::RpcClient;
pub use error::RpcError;
pub use protocol::{
    constant_time_eq, verify_bearer_token, RpcRequest, RpcResponse, AUTH_TOKEN_ENV,
};
pub use server::serve_rpc;
pub use stdio::{handle_request, run_stdio_rpc, RpcRuntime};

#[cfg(test)]
mod tests {
    use super::*;
    use jin_core::{Agent, AgentConfig, MemoryBank, JinConfig, ProviderRegistry, Session, ToolRegistry};
    use jin_security::CapabilityGate;
    use serde_json::json;
    use std::sync::Arc;

    fn test_runtime() -> (Arc<RpcRuntime>, tempfile::TempDir) {
        let tmp = tempfile::tempdir().expect("tempdir");
        let cfg = JinConfig {
            default_provider: "local-echo".into(),
            default_model: "jin-echo-v1".into(),
            ..Default::default()
        };
        let agent_cfg = AgentConfig {
            provider: "local-echo".into(),
            model: "jin-echo-v1".into(),
            ..Default::default()
        };
        let tools = Arc::new(ToolRegistry::with_builtins(
            Arc::new(MemoryBank::new(tmp.path().join("mem"), None)),
            tmp.path().join("skills"),
            None,
        ));
        let agent = Agent::new(
            agent_cfg,
            Session::ephemeral("rpc-test", tmp.path()),
            tools,
            Arc::new(ProviderRegistry::from_config(&cfg)),
            Arc::new(CapabilityGate::new().expect("gate")),
        );
        (Arc::new(RpcRuntime::new(agent, None)), tmp)
    }

    #[test]
    fn bearer_token_verification_is_strict() {
        assert!(verify_bearer_token(Some("Bearer secret-123"), "secret-123"));
        assert!(verify_bearer_token(Some("bearer secret-123"), "secret-123"));
        assert!(!verify_bearer_token(Some("Bearer wrong"), "secret-123"));
        assert!(!verify_bearer_token(Some("Basic secret-123"), "secret-123"));
        assert!(!verify_bearer_token(None, "secret-123"));
        assert!(!verify_bearer_token(Some("Bearer "), ""));
    }

    #[tokio::test]
    async fn rpc_queue_state_and_prompt_roundtrip() {
        let (rt, _tmp) = test_runtime();

        let enq = handle_request(
            &rt,
            RpcRequest::new(Some("1".into()), "enqueue", json!({ "prompt": "step 1" })),
            None,
        )
        .await;
        assert!(enq.success);
        assert_eq!(enq.data.and_then(|d| d.get("queued").cloned()), Some(json!(1)));

        let cleared = handle_request(
            &rt,
            RpcRequest::new(Some("2".into()), "clear_queue", json!({})),
            None,
        )
        .await;
        assert!(cleared.success);
        assert_eq!(
            cleared.data.and_then(|d| d.get("cleared").cloned()),
            Some(json!(1))
        );

        let prompt_resp = handle_request(
            &rt,
            RpcRequest::new(Some("3".into()), "prompt", json!({ "prompt": "hello rpc" })),
            None,
        )
        .await;
        assert!(prompt_resp.success);
        let text = prompt_resp
            .data
            .and_then(|d| d.get("response").and_then(|v| v.as_str()).map(ToString::to_string))
            .unwrap_or_default();
        assert!(text.contains("local-echo") || text.contains("hello rpc"));

        let state = handle_request(
            &rt,
            RpcRequest::new(Some("4".into()), "get_state", json!({})),
            None,
        )
        .await;
        assert!(state.success);
        assert_eq!(
            state.data.and_then(|d| d.get("model").cloned()),
            Some(json!("jin-echo-v1"))
        );
    }

    #[tokio::test]
    async fn rpc_set_active_tools_updates_registry() {
        let (rt, _tmp) = test_runtime();
        let resp = handle_request(
            &rt,
            RpcRequest::new(
                Some("5".into()),
                "set_active_tools",
                json!({ "tools": ["todo"], "include_essentials": true }),
            ),
            None,
        )
        .await;
        assert!(resp.success);
        let active: Vec<String> = resp
            .data
            .and_then(|d| d.get("active_tools").cloned())
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        assert!(active.contains(&"read".to_string()));
        assert!(active.contains(&"todo".to_string()));
        assert!(!active.contains(&"web_search".to_string()));
    }
}
