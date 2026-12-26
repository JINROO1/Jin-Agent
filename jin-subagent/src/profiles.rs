//! Specialized subagent profiles, per-subagent execution budgets, and disk
//! persistence for resuming background subagents after restarts or network drops.

use crate::types::SubagentRecord;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Resource budget limiting a single background subagent run.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SubagentBudget {
    /// Maximum tokens consumed (`0` = unlimited).
    pub max_tokens: usize,
    /// Maximum reasoning/tool iterations.
    pub max_iterations: usize,
    /// Maximum wall-clock seconds (`0` = unlimited).
    pub max_secs: u64,
}

impl Default for SubagentBudget {
    fn default() -> Self {
        Self {
            max_tokens: 50_000,
            max_iterations: 20,
            max_secs: 300,
        }
    }
}

/// Reusable preconfigured subagent role profile.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SubagentProfile {
    /// Profile identifier (`explorer`, `reviewer`, `tester`, `docs`).
    pub id: String,
    /// Short human-readable description.
    pub description: String,
    /// Default system prompt addition.
    pub system_hint: String,
    /// Recommended tool allowlist.
    pub tools: Vec<String>,
    /// Suggested resource budget.
    pub budget: SubagentBudget,
}

/// Built-in specialized subagent profiles ready for immediate use.
pub fn builtin_subagent_profiles() -> Vec<SubagentProfile> {
    vec![
        SubagentProfile {
            id: "explorer".into(),
            description: "Fast read-only repository explorer".into(),
            system_hint: "Inspect files and summarize architecture without modifying disk.".into(),
            tools: vec!["read".into(), "grep".into(), "ast_grep".into(), "find".into(), "ls".into()],
            budget: SubagentBudget { max_tokens: 30_000, max_iterations: 15, max_secs: 180 },
        },
        SubagentProfile {
            id: "reviewer".into(),
            description: "Code reviewer auditing bugs, safety, and diffs".into(),
            system_hint: "Check for logic bugs, unwrap/expect in production code, and secret leaks.".into(),
            tools: vec!["read".into(), "grep".into(), "ast_grep".into(), "bash".into()],
            budget: SubagentBudget { max_tokens: 40_000, max_iterations: 12, max_secs: 240 },
        },
        SubagentProfile {
            id: "tester".into(),
            description: "Runs tests and diagnoses failures".into(),
            system_hint: "Write focused tests, run them, and report exact root causes.".into(),
            tools: vec!["read".into(), "edit".into(), "write".into(), "bash".into(), "grep".into()],
            budget: SubagentBudget { max_tokens: 60_000, max_iterations: 20, max_secs: 360 },
        },
        SubagentProfile {
            id: "docs".into(),
            description: "Documentation and README maintainer".into(),
            system_hint: "Keep docs concise, accurate, and synchronized with actual behavior.".into(),
            tools: vec!["read".into(), "edit".into(), "write".into(), "find".into()],
            budget: SubagentBudget { max_tokens: 25_000, max_iterations: 10, max_secs: 180 },
        },
    ]
}

/// Persists subagent records atomically to JSON for crash/restart recovery.
pub fn save_subagent_records(path: &Path, records: &[SubagentRecord]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let body = serde_json::to_string_pretty(records)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, body)?;
    std::fs::rename(&tmp, path)
}

/// Loads persisted subagent records from `path`, returning an empty list if absent.
pub fn load_subagent_records(path: &Path) -> Vec<SubagentRecord> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_exist_and_records_roundtrip() {
        let profiles = builtin_subagent_profiles();
        assert!(profiles.iter().any(|p| p.id == "explorer"));
        assert!(profiles.iter().any(|p| p.id == "reviewer"));
        assert!(profiles.iter().any(|p| p.id == "tester"));
        assert!(profiles.iter().any(|p| p.id == "docs"));
        let tmp = std::env::temp_dir().join("jin-subagent-test.json");
        save_subagent_records(&tmp, &[]).expect("save");
        assert!(load_subagent_records(&tmp).is_empty());
        let _ = std::fs::remove_file(&tmp);
    }
}
