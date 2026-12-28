//! JSON schemas and metadata for all 9 subagent tools in Jin Agent v1.0.2.

use serde::{Deserialize, Serialize};
use serde_json::json;

/// Descriptor for a single subagent tool exposed to the LLM.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentToolSpec {
    /// Tool identifier.
    pub name: &'static str,
    /// Concise description shown to models.
    pub description: &'static str,
    /// JSON Schema describing tool arguments.
    pub schema: serde_json::Value,
}

/// Registry exposing the 9 canonical subagent tools.
pub struct SubagentToolRegistry;

impl SubagentToolRegistry {
    /// Returns the full list of all 9 subagent tool specifications.
    pub fn specs() -> Vec<SubagentToolSpec> {
        vec![
            SubagentToolSpec {
                name: "subagent",
                description: "Spawn an isolated background subagent inheriting parent tools.",
                schema: json!({
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" },
                        "prompt": { "type": "string" },
                        "wait": { "type": "boolean" },
                        "timeout_secs": { "type": "integer", "default": 120 }
                    },
                    "required": ["prompt"]
                }),
            },
            SubagentToolSpec {
                name: "subagent_agents",
                description: "List all active, paused, completed, and failed subagents.",
                schema: json!({ "type": "object", "properties": {} }),
            },
            SubagentToolSpec {
                name: "subagent_status",
                description: "Inspect status, inbox, and output of a specific subagent by ID.",
                schema: json!({ "type": "object", "properties": { "id": { "type": "string" } }, "required": ["id"] }),
            },
            SubagentToolSpec {
                name: "subagent_steer",
                description: "Inject steering guidance into a running subagent.",
                schema: json!({ "type": "object", "properties": { "id": { "type": "string" }, "instruction": { "type": "string" } }, "required": ["id", "instruction"] }),
            },
            SubagentToolSpec {
                name: "subagent_resume",
                description: "Resume a stopped, paused, or failed subagent with optional instructions.",
                schema: json!({ "type": "object", "properties": { "id": { "type": "string" }, "prompt": { "type": "string" } }, "required": ["id"] }),
            },
            SubagentToolSpec {
                name: "subagent_stop",
                description: "Terminate a running subagent task.",
                schema: json!({ "type": "object", "properties": { "id": { "type": "string" } }, "required": ["id"] }),
            },
            SubagentToolSpec {
                name: "subagent_wait",
                description: "Wait for a background subagent to finish and return its output.",
                schema: json!({ "type": "object", "properties": { "id": { "type": "string" }, "timeout_secs": { "type": "integer", "default": 120 } }, "required": ["id"] }),
            },
            SubagentToolSpec {
                name: "subagent_reply",
                description: "Send a reply message directly to a subagent inbox.",
                schema: json!({ "type": "object", "properties": { "id": { "type": "string" }, "message": { "type": "string" } }, "required": ["id", "message"] }),
            },
            SubagentToolSpec {
                name: "subagent_workflow",
                description: "Execute sequential or parallel multi-step subagent workflows.",
                schema: json!({
                    "type": "object",
                    "properties": {
                        "name": { "type": "string" },
                        "mode": { "type": "string", "enum": ["sequential", "parallel"] },
                        "steps": {
                            "type": "array",
                            "items": {
                                "type": "object",
                                "properties": { "name": { "type": "string" }, "prompt": { "type": "string" } },
                                "required": ["name", "prompt"]
                            }
                        }
                    },
                    "required": ["name", "mode", "steps"]
                }),
            },
        ]
    }

    /// Returns `(name, description)` pairs.
    pub fn tools_list() -> Vec<(&'static str, &'static str)> {
        Self::specs().into_iter().map(|s| (s.name, s.description)).collect()
    }
}
