//! Codemode runner executing sandboxed JavaScript snippets with concurrent
//! `Promise.all([tools.a(...), tools.b(...)])` dispatch through `ToolRegistry`.

use crate::error::ExtError;
use crate::js_engine::{evaluate_js, ToolInvoker, ToolTrace, DEFAULT_STEP_LIMIT};
use async_trait::async_trait;
use jin_core::{ToolContext, ToolRegistry};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::Arc;
use std::time::Instant;

/// Parsed single tool call summary exposed for diagnostics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CodemodeCall {
    /// Target tool name.
    pub tool: String,
    /// Raw JSON argument string.
    pub args_json: String,
}

/// Result produced by a single codemode tool call.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodemodeCallResult {
    /// Tool invoked.
    pub tool: String,
    /// Success flag.
    pub success: bool,
    /// Tool output or error text.
    pub output: String,
    /// Elapsed wall time in milliseconds.
    pub elapsed_ms: u64,
}

impl From<ToolTrace> for CodemodeCallResult {
    fn from(t: ToolTrace) -> Self {
        Self { tool: t.tool, success: t.success, output: t.output, elapsed_ms: t.elapsed_ms }
    }
}

/// Aggregate result returned by [`CodemodeRunner::execute`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CodemodeExecutionReport {
    /// True when invocations were dispatched concurrently via `Promise.all`.
    pub parallel: bool,
    /// Individual results preserving invocation order.
    pub results: Vec<CodemodeCallResult>,
    /// Final return value produced by the script.
    pub return_value: Value,
    /// Interpreter steps consumed (enforcing sandbox step quota).
    pub steps: usize,
    /// Total elapsed wall time in milliseconds.
    pub total_elapsed_ms: u64,
}

struct RegistryInvoker {
    tools: Arc<ToolRegistry>,
    ctx: ToolContext,
    gate: Arc<jin_security::CapabilityGate>,
    redactor: jin_security::SecretRedactor,
}

#[async_trait]
impl ToolInvoker for RegistryInvoker {
    async fn call(&self, tool: &str, args_json: &str) -> Result<String, String> {
        if let Err(sec_err) = self.gate.check(tool, args_json) {
            return Err(format!("Security policy blocked '{tool}': {sec_err}"));
        }
        self.tools
            .execute(tool, args_json, &self.ctx)
            .await
            .map(|r| self.redactor.redact(&r.output))
            .map_err(|e| self.redactor.redact(&e.to_string()))
    }
}

/// Executes sandboxed JavaScript codemode snippets against a [`ToolRegistry`].
pub struct CodemodeRunner {
    tools: Arc<ToolRegistry>,
    step_limit: usize,
    gate: Arc<jin_security::CapabilityGate>,
}

impl CodemodeRunner {
    /// Builds a new runner bound to `tools` with the default step quota and capability gate.
    pub fn new(tools: Arc<ToolRegistry>) -> Result<Self, ExtError> {
        Ok(Self {
            tools,
            step_limit: DEFAULT_STEP_LIMIT,
            gate: Arc::new(jin_security::CapabilityGate::new()?),
        })
    }
    /// Attaches a shared [`jin_security::CapabilityGate`] to mediate codemode tool calls.
    pub fn with_gate(mut self, gate: Arc<jin_security::CapabilityGate>) -> Self {
        self.gate = gate;
        self
    }
    /// Overrides the maximum interpreter step quota.
    pub fn with_step_limit(mut self, limit: usize) -> Self {
        self.step_limit = limit.max(1);
        self
    }
    /// Executes a sandboxed JavaScript snippet against the bound [`ToolRegistry`].
    pub async fn execute(&self, script: &str, ctx: &ToolContext) -> Result<CodemodeExecutionReport, ExtError> {
        let started = Instant::now();
        let invoker = Arc::new(RegistryInvoker {
            tools: Arc::clone(&self.tools),
            ctx: ctx.clone(),
            gate: Arc::clone(&self.gate),
            redactor: jin_security::SecretRedactor::new(),
        });
        let outcome = evaluate_js(script, invoker, self.step_limit).await?;
        Ok(CodemodeExecutionReport {
            parallel: outcome.parallel,
            results: outcome.traces.into_iter().map(Into::into).collect(),
            return_value: outcome.return_value,
            steps: outcome.steps,
            total_elapsed_ms: started.elapsed().as_millis() as u64,
        })
    }
}
