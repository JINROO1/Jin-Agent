//! Real LLM-backed [`SubagentRunner`] that executes isolated [`Agent`] loops
//! using the shared provider registry, security gate, and restricted inherited tools.

use crate::agent::{Agent, AgentConfig, AgentEvent};
use crate::config::{ModelCompatFlags, ThinkingLevel};
use crate::memory::MemoryBank;
use crate::providers::ProviderRegistry;
use crate::session::Session;
use crate::tools::ToolRegistry;
use async_trait::async_trait;
use jin_security::CapabilityGate;
use jin_subagent::{SubagentEvent, SubagentId, SubagentMessage, SubagentRunner};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::{mpsc, watch};

/// Configuration template used when spawning isolated LLM-backed subagents.
#[derive(Debug, Clone)]
pub struct SubagentAgentTemplate {
    /// Provider ID inherited by subagents.
    pub provider: String,
    /// Model ID inherited by subagents.
    pub model: String,
    /// Maximum tool iterations per subagent turn.
    pub max_tool_iterations: usize,
    /// Temperature.
    pub temperature: f32,
    /// Reasoning effort level.
    pub thinking_level: ThinkingLevel,
    /// System prompt prefix for subagents.
    pub system_prompt: String,
    /// Context compaction threshold.
    pub compaction_threshold: usize,
    /// Recent messages preserved verbatim during compaction.
    pub compaction_keep_recent: usize,
    /// Compatibility flags.
    pub compat: ModelCompatFlags,
    /// Working directory for subagent tool execution.
    pub workdir: PathBuf,
    /// Skills directory.
    pub skills_dir: PathBuf,
}

/// Real [`SubagentRunner`] executing each subagent inside its own isolated [`Agent`].
pub struct AgentSubagentRunner {
    template: SubagentAgentTemplate,
    providers: Arc<ProviderRegistry>,
    gate: Arc<CapabilityGate>,
    memory: Arc<MemoryBank>,
    parent_tools: Arc<ToolRegistry>,
    event_tx: Option<mpsc::Sender<AgentEvent>>,
}

impl AgentSubagentRunner {
    /// Builds a runner sharing providers, security gate, memory bank, and parent tool pool.
    pub fn new(
        template: SubagentAgentTemplate,
        providers: Arc<ProviderRegistry>,
        gate: Arc<CapabilityGate>,
        memory: Arc<MemoryBank>,
        parent_tools: Arc<ToolRegistry>,
        event_tx: Option<mpsc::Sender<AgentEvent>>,
    ) -> Self {
        Self {
            template,
            providers,
            gate,
            memory,
            parent_tools,
            event_tx,
        }
    }

    fn build_scoped_registry(&self, inherited_tools: &[String]) -> Arc<ToolRegistry> {
        let scoped = ToolRegistry::with_builtins(
            Arc::clone(&self.memory),
            self.template.skills_dir.clone(),
            None,
        );
        for (name, _) in self.parent_tools.list_tools() {
            if !name.starts_with("subagent") {
                if let Some(tool) = self.parent_tools.get_tool(&name) {
                    scoped.register(tool);
                }
            }
        }
        if !inherited_tools.is_empty() {
            let allow: Vec<String> = inherited_tools
                .iter()
                .filter(|n| !n.starts_with("subagent"))
                .cloned()
                .collect();
            scoped.set_active_tools(Some(allow), false);
        }
        Arc::new(scoped)
    }
}

#[async_trait]
impl SubagentRunner for AgentSubagentRunner {
    async fn run(
        &self,
        id: SubagentId,
        prompt: String,
        inherited_tools: Vec<String>,
        steer_rx: watch::Receiver<Vec<SubagentMessage>>,
        cancel_rx: watch::Receiver<bool>,
    ) -> Result<String, String> {
        if *cancel_rx.borrow() {
            return Err("cancelled before start".to_string());
        }

        let tools = self.build_scoped_registry(&inherited_tools);
        let session = Session::ephemeral(format!("subagent-{id}"), &self.template.workdir);
        let cfg = AgentConfig {
            model: self.template.model.clone(),
            provider: self.template.provider.clone(),
            max_tool_iterations: self.template.max_tool_iterations.min(25),
            temperature: self.template.temperature,
            thinking_level: self.template.thinking_level,
            system_prompt: format!(
                "{}\n\nYou are an isolated background subagent of Jin Agent (id: {id}). Complete your assigned task concisely.",
                self.template.system_prompt
            ),
            compaction_threshold: self.template.compaction_threshold,
            compaction_keep_recent: self.template.compaction_keep_recent,
            compat: self.template.compat.clone(),
        };

        let mut agent = Agent::new(
            cfg,
            session,
            tools,
            Arc::clone(&self.providers),
            Arc::clone(&self.gate),
        );

        let steering_notes: Vec<String> = steer_rx
            .borrow()
            .iter()
            .map(|m| format!("[{}]: {}", m.sender, m.content))
            .collect();
        let full_prompt = if steering_notes.is_empty() {
            prompt
        } else {
            format!("{prompt}\n\nSteering notes:\n{}", steering_notes.join("\n"))
        };

        let (tx, mut rx) = mpsc::channel::<AgentEvent>(64);
        let parent_tx = self.event_tx.clone();
        let drain = tokio::spawn(async move {
            while let Some(evt) = rx.recv().await {
                if let Some(ref outer) = parent_tx {
                    if let AgentEvent::Error { message } = evt {
                        let _ = outer
                            .send(AgentEvent::SubagentWakeup {
                                event: SubagentEvent::Failed {
                                    id,
                                    name: format!("subagent-{id}"),
                                    error: message,
                                },
                            })
                            .await;
                    }
                }
            }
        });

        let result = agent.run_prompt(&full_prompt, tx, Some(cancel_rx)).await;
        let _ = drain.await;
        result.map_err(|e| e.to_string())
    }
}
