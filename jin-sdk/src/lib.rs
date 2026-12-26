//! Embeddable Rust SDK for constructing and running Jin Agent v0.91.x programmatically.

pub use jin_core::{
    builtin_provider_presets, Agent, AgentConfig, AgentEvent, CoreError, MemoryBank, JinConfig,
    ProviderRegistry, Session, SessionManager, ThinkingLevel, ToolContext, ToolRegistry,
};
pub use jin_ext::{CodemodeRunner, ExtensionManager, McpClient, McpExposureMode, SkillLoader};
pub use jin_security::{CapabilityGate, CapabilityPolicy, CommandMediator, ResourceQuota};
pub use jin_subagent::{SubagentManager, WorkflowMode, WorkflowSpec};

use anyhow::Result;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::mpsc;

/// Ergonomic builder for constructing an [`Agent`] instance with sane defaults.
pub struct AgentBuilder {
    config: JinConfig,
    provider: Option<String>,
    model: Option<String>,
    max_iterations: Option<usize>,
    thinking: Option<ThinkingLevel>,
    system_prompt: Option<String>,
    workdir: PathBuf,
    persist_session: bool,
    session_name: String,
    active_tools: Option<Vec<String>>,
    enable_subagents: bool,
}

impl Default for AgentBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl AgentBuilder {
    /// Starts a builder using default [`JinConfig`] values.
    pub fn new() -> Self {
        Self {
            config: JinConfig::default(),
            provider: None,
            model: None,
            max_iterations: None,
            thinking: None,
            system_prompt: None,
            workdir: std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
            persist_session: false,
            session_name: "sdk-session".to_string(),
            active_tools: None,
            enable_subagents: true,
        }
    }

    /// Supplies a loaded [`JinConfig`].
    pub fn with_config(mut self, config: JinConfig) -> Self {
        self.config = config;
        self
    }

    /// Sets provider ID.
    pub fn provider(mut self, provider: impl Into<String>) -> Self {
        self.provider = Some(provider.into());
        self
    }

    /// Sets model ID.
    pub fn model(mut self, model: impl Into<String>) -> Self {
        self.model = Some(model.into());
        self
    }

    /// Sets maximum tool-call iterations.
    pub fn max_iterations(mut self, limit: usize) -> Self {
        self.max_iterations = Some(limit);
        self
    }

    /// Sets reasoning effort level.
    pub fn thinking(mut self, level: ThinkingLevel) -> Self {
        self.thinking = Some(level);
        self
    }

    /// Sets custom system prompt.
    pub fn system_prompt(mut self, prompt: impl Into<String>) -> Self {
        self.system_prompt = Some(prompt.into());
        self
    }

    /// Sets working directory for tools and sessions.
    pub fn workdir(mut self, workdir: impl Into<PathBuf>) -> Self {
        self.workdir = workdir.into();
        self
    }

    /// Enables or disables automatic session persistence.
    pub fn persist_session(mut self, persist: bool) -> Self {
        self.persist_session = persist;
        self
    }

    /// Sets the session display name.
    pub fn session_name(mut self, name: impl Into<String>) -> Self {
        self.session_name = name.into();
        self
    }

    /// Restricts active tools (essentials remain active).
    pub fn active_tools(mut self, tools: Vec<String>) -> Self {
        self.active_tools = Some(tools);
        self
    }

    /// Enables or disables the 9 subagent bridge tools.
    pub fn enable_subagents(mut self, enabled: bool) -> Self {
        self.enable_subagents = enabled;
        self
    }

    /// Builds the configured [`Agent`].
    pub fn build(self) -> Result<Agent> {
        let provider = self
            .provider
            .unwrap_or_else(|| self.config.default_provider.clone());
        let model = self
            .model
            .unwrap_or_else(|| self.config.default_model.clone());
        let compat = self.config.model_compat(&provider, &model);
        let agent_cfg = AgentConfig {
            provider,
            model,
            max_tool_iterations: self.max_iterations.unwrap_or(self.config.max_tool_iterations),
            temperature: self.config.temperature,
            thinking_level: self.thinking.unwrap_or(self.config.thinking_level),
            system_prompt: self
                .system_prompt
                .unwrap_or_else(|| self.config.system_prompt.clone()),
            compaction_threshold: self.config.compaction_threshold,
            compaction_keep_recent: self.config.compaction_keep_recent,
            compat,
        };

        let subagents = if self.enable_subagents {
            Some(Arc::new(SubagentManager::standalone()))
        } else {
            None
        };
        let memory = Arc::new(MemoryBank::new(
            self.workdir.join(".jin").join("memory"),
            self.config.cass_endpoint.clone(),
        ));
        let tools = Arc::new(ToolRegistry::with_builtins(
            memory,
            JinConfig::default_skills_dir(),
            subagents,
        ));
        if self.active_tools.is_some() {
            tools.set_active_tools(self.active_tools, true);
        }

        let providers = Arc::new(ProviderRegistry::from_config(&self.config));
        let gate = Arc::new(CapabilityGate::new()?);
        let session = if self.persist_session {
            Session::new(self.session_name, self.workdir)
        } else {
            Session::ephemeral(self.session_name, self.workdir)
        };

        let mut agent = Agent::new(agent_cfg, session, tools, providers, gate);
        if self.persist_session {
            agent = agent.with_session_manager(SessionManager::new(JinConfig::default_sessions_dir()));
        }
        Ok(agent)
    }
}

/// Runs a single prompt end-to-end and returns the final assistant reply.
pub async fn run_once(agent: &mut Agent, prompt: &str) -> Result<String> {
    let (tx, mut rx) = mpsc::channel(64);
    let drain = tokio::spawn(async move {
        while rx.recv().await.is_some() {}
    });
    let output = agent.run_prompt(prompt, tx, None).await?;
    let _ = drain.await;
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn builder_runs_local_echo_prompt() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let mut agent = AgentBuilder::new()
            .provider("local-echo")
            .model("jin-echo-v1")
            .workdir(tmp.path())
            .build()
            .expect("build agent");
        let reply = run_once(&mut agent, "hello sdk").await.expect("run once");
        assert!(reply.contains("hello sdk") || reply.contains("local-echo"));
    }
}
