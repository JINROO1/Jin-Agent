//! Two-stage capability gate combining explicit tool allow/deny policies,
//! risk scoring, resource quotas, and command mediation.

use crate::error::SecurityError;
use crate::mediation::CommandMediator;
use crate::quota::{QuotaSnapshot, QuotaTracker, ResourceQuota};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

/// Coarse risk classification assigned to each tool call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RiskLevel {
    /// Read-only inspection tools.
    Low,
    /// Local edits or metadata updates.
    Medium,
    /// Shell execution, network access, or subagent spawning.
    High,
    /// Policy-sensitive or destructive operations.
    Critical,
}

impl RiskLevel {
    /// Numeric risk points charged against the runtime risk budget.
    pub fn points(self) -> u64 {
        match self {
            RiskLevel::Low => 1,
            RiskLevel::Medium => 3,
            RiskLevel::High => 10,
            RiskLevel::Critical => 25,
        }
    }
}

/// Configurable allow/deny policy for stage-1 capability checks.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CapabilityPolicy {
    /// Explicitly denied tool names.
    pub denied_tools: HashSet<String>,
    /// Optional explicit allowlist.
    pub allowed_tools: Option<HashSet<String>>,
    /// Block shell execution entirely when `true`.
    pub disable_shell: bool,
    /// Block paths containing parent traversal (`..`) when `true`.
    pub block_path_traversal: bool,
    /// Resource quotas applied to runtime execution.
    pub quota: ResourceQuota,
}

/// Result of evaluating a tool call through the two-stage gate.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CapabilityDecision {
    /// Tool evaluated.
    pub tool: String,
    /// Whether execution was permitted.
    pub allowed: bool,
    /// Assigned risk classification.
    pub risk: RiskLevel,
    /// Optional explanation if denied or annotated.
    pub reason: Option<String>,
}

/// Thread-safe two-stage capability gate.
#[derive(Debug, Clone)]
pub struct CapabilityGate {
    policy: Arc<Mutex<CapabilityPolicy>>,
    mediator: Arc<CommandMediator>,
    quota_tracker: Arc<Mutex<QuotaTracker>>,
    audit_log: Arc<Mutex<Vec<CapabilityDecision>>>,
}

impl CapabilityGate {
    /// Creates a new gate using default policies and compiled mediation rules.
    pub fn new() -> Result<Self, SecurityError> {
        Self::with_policy(CapabilityPolicy::default())
    }

    /// Creates a new gate with a custom [`CapabilityPolicy`].
    pub fn with_policy(policy: CapabilityPolicy) -> Result<Self, SecurityError> {
        let quota = policy.quota.clone();
        Ok(Self {
            policy: Arc::new(Mutex::new(policy)),
            mediator: Arc::new(CommandMediator::new()?),
            quota_tracker: Arc::new(Mutex::new(QuotaTracker::new(quota))),
            audit_log: Arc::new(Mutex::new(Vec::new())),
        })
    }

    /// Classifies the risk level of a tool invocation.
    pub fn classify_risk(&self, tool_name: &str, args_json: &str) -> RiskLevel {
        match tool_name {
            "read" | "grep" | "find" | "ls" | "current_time" | "recall" | "reflect"
            | "ast_grep" | "subagent_agents" | "subagent_status" | "subagent_wait" => {
                RiskLevel::Low
            }
            "write" | "edit" | "hashline_edit" | "todo" | "retain" | "memory_edit" | "learn"
            | "submit_plan" | "ask" | "manage_skill" => RiskLevel::Medium,
            "bash" => {
                if let Ok(v) = serde_json::from_str::<serde_json::Value>(args_json) {
                    if let Some(cmd) = v.get("command").and_then(|c| c.as_str()) {
                        if self.mediator.is_elevated(cmd) {
                            return RiskLevel::Critical;
                        }
                    }
                }
                RiskLevel::High
            }
            "web_search" | "subagent" | "subagent_steer" | "subagent_resume" | "subagent_stop"
            | "subagent_reply" | "subagent_workflow" | "codemode" => RiskLevel::High,
            _ => RiskLevel::Medium,
        }
    }

    /// Evaluates stage 1 (capability/quota) and stage 2 (argument/command mediation).
    pub fn check(&self, tool_name: &str, args_json: &str) -> Result<CapabilityDecision, SecurityError> {
        let risk = self.classify_risk(tool_name, args_json);

        let (denied, allow_mismatch, disable_shell, block_traversal) = {
            let policy = self.policy.lock().map_err(|_| SecurityError::CapabilityViolation {
                tool: tool_name.to_string(),
                reason: "policy lock poisoned".to_string(),
            })?;
            let denied = policy.denied_tools.contains(tool_name);
            let allow_mismatch = policy
                .allowed_tools
                .as_ref()
                .is_some_and(|set| !set.contains(tool_name));
            (denied, allow_mismatch, policy.disable_shell, policy.block_path_traversal)
        };

        if denied {
            return self.record_denial(tool_name, risk, "tool explicitly denied by policy");
        }
        if allow_mismatch {
            return self.record_denial(tool_name, risk, "tool is not in the active allowlist");
        }
        if tool_name == "bash" && disable_shell {
            return self.record_denial(tool_name, risk, "shell execution is disabled by policy");
        }

        if let Ok(v) = serde_json::from_str::<serde_json::Value>(args_json) {
            if tool_name == "bash" {
                if let Some(cmd) = v.get("command").and_then(|c| c.as_str()) {
                    if let Err(err) = self.mediator.validate_command(cmd) {
                        self.push_audit(CapabilityDecision {
                            tool: tool_name.to_string(),
                            allowed: false,
                            risk: RiskLevel::Critical,
                            reason: Some(err.to_string()),
                        });
                        return Err(err);
                    }
                }
                let max_timeout = self.max_command_timeout_secs();
                if let Some(timeout_secs) = v.get("timeout_secs").and_then(|t| t.as_u64()) {
                    if timeout_secs > max_timeout {
                        let err = SecurityError::QuotaExceeded {
                            resource: "command_timeout_secs".to_string(),
                            used: timeout_secs,
                            limit: max_timeout,
                        };
                        self.push_audit(CapabilityDecision {
                            tool: tool_name.to_string(),
                            allowed: false,
                            risk,
                            reason: Some(err.to_string()),
                        });
                        return Err(err);
                    }
                }
            }
            if block_traversal {
                if let Some(path) = v.get("path").and_then(|p| p.as_str()) {
                    if path.split(['/', '\\']).any(|seg| seg == "..") {
                        return self.record_denial(tool_name, risk, "path traversal ('..') blocked by policy");
                    }
                }
            }
        }

        let bytes_hint = args_json.len() as u64;
        {
            let mut tracker = self.quota_tracker.lock().map_err(|_| {
                SecurityError::CapabilityViolation {
                    tool: tool_name.to_string(),
                    reason: "quota lock poisoned".to_string(),
                }
            })?;
            if let Err(err) = tracker.record_tool_call(risk.points(), bytes_hint) {
                self.push_audit(CapabilityDecision {
                    tool: tool_name.to_string(),
                    allowed: false,
                    risk,
                    reason: Some(err.to_string()),
                });
                return Err(err);
            }
        }

        let decision = CapabilityDecision {
            tool: tool_name.to_string(),
            allowed: true,
            risk,
            reason: None,
        };
        self.push_audit(decision.clone());
        Ok(decision)
    }

    /// Returns a copy of the security decision audit log.
    pub fn audit_log(&self) -> Vec<CapabilityDecision> {
        match self.audit_log.lock() {
            Ok(guard) => guard.clone(),
            Err(_) => Vec::new(),
        }
    }

    /// Updates the denied-tools list at runtime.
    pub fn deny_tool(&self, tool: impl Into<String>) {
        if let Ok(mut policy) = self.policy.lock() {
            policy.denied_tools.insert(tool.into());
        }
    }

    /// Resets runtime quota counters.
    pub fn reset_quota(&self) {
        if let Ok(mut tracker) = self.quota_tracker.lock() {
            tracker.reset();
        }
    }

    /// Returns a snapshot of current quota consumption.
    pub fn quota_snapshot(&self) -> QuotaSnapshot {
        self.quota_tracker.lock().map(|t| t.snapshot()).unwrap_or_default()
    }

    /// Returns the configured maximum bash command timeout in seconds.
    pub fn max_command_timeout_secs(&self) -> u64 {
        self.policy
            .lock()
            .map(|p| p.quota.max_command_timeout_secs)
            .unwrap_or_else(|_| ResourceQuota::default().max_command_timeout_secs)
    }

    fn record_denial(&self, tool: &str, risk: RiskLevel, reason: &str) -> Result<CapabilityDecision, SecurityError> {
        self.push_audit(CapabilityDecision {
            tool: tool.to_string(),
            allowed: false,
            risk,
            reason: Some(reason.to_string()),
        });
        Err(SecurityError::CapabilityViolation {
            tool: tool.to_string(),
            reason: reason.to_string(),
        })
    }

    fn push_audit(&self, decision: CapabilityDecision) {
        if let Ok(mut log) = self.audit_log.lock() {
            log.push(decision);
        }
    }
}

impl Default for CapabilityGate {
    fn default() -> Self {
        Self {
            policy: Arc::new(Mutex::new(CapabilityPolicy::default())),
            mediator: Arc::new(CommandMediator::default()),
            quota_tracker: Arc::new(Mutex::new(QuotaTracker::new(ResourceQuota::default()))),
            audit_log: Arc::new(Mutex::new(Vec::new())),
        }
    }
}
