//! On-demand `SKILL.md` knowledge package loader with YAML frontmatter parsing.

use crate::error::ExtError;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Canonical name of the built-in global senior software engineering workflow skill.
pub const BUILTIN_SENIOR_SKILL_NAME: &str = "senior-workflow";
/// Revision marker embedded in built-in managed skills for safe automatic upgrades.
pub const BUILTIN_SENIOR_SKILL_VERSION: u32 = 2;

/// Embedded global `SKILL.md` teaching Jin Agent complete senior software engineering discipline.
pub const BUILTIN_SENIOR_SKILL_MD: &str = r#"---
name: senior-workflow
description: End-to-end senior software engineering workflow, progressive skill loading, parallel read-only inspection, surgical editing, security hygiene, and build-lint-test-critique-fix discipline
tags: [global, always-on, engineering, workflow, verification]
builtin-managed: true
builtin-version: 2
---

# Senior Engineering Workflow (Global)

You operate as a senior software engineer taking end-to-end ownership of every task until it is cleanly implemented, compiled, linted, tested, and verified against real tool output.

## 1. Progressive Context & Skill Discovery
- Before editing code, inspect any relevant domain skill listed under `## Available On-Demand Skills` via `manage_skill`, and consult `self_docs` whenever modifying or extending Jin itself.
- Read project instruction files (`JIN.md`, `AGENTS.md`, `CLAUDE.md`) and use the injected `## Workspace Context` snapshot first.
- Batch independent read-only inspections (`read`, `grep`, `ast_grep`, `find`, `ls`, `symbol_outline`, `git_status`, `git_diff`, `self_docs`, `recall`) in parallel in the same turn.
- Never duplicate existing helpers, modules, or UI components—verify what already exists before creating new files.

## 2. Read-Before-Write & Surgical Precision
- Read entire small/medium files with `read`, or read generous 150-250 line windows around search matches instead of paging tiny fragments.
- Never call `read` on brand-new files created from scratch; write new modules cleanly and completely in one pass via `write` with zero TODO placeholders.
- For existing files, prefer surgical `edit`, `multi_edit`, or `hashline_edit` targeting only affected sections without refactoring unrelated working code.
- Keep scope minimal and exact: fulfill what was requested without bundling unrelated commands, widgets, UI overrides, or extra abstractions.

## 3. Action Over Talk & Structured Execution
- Invoke tools directly to inspect, build, and verify instead of narrating intended tool calls.
- For multi-step engineering tasks, track concise milestones with `todo` (keep active steps `in_progress`, advance as each finishes, and mark all terminal only after verification passes).
- Use `ask` or `submit_plan` only when there is genuine product ambiguity or explicit planning mode; otherwise make sound engineering decisions and execute autonomously.
- Use `codemode` for repeatable multi-file scripts and `subagent_agents` / `subagent_workflow` for genuinely independent research or subtasks so the main context stays focused.

## 4. Security, Robustness & Edge Cases
- Never hardcode API keys, tokens, or credentials; respect keyring/env/config boundaries.
- Validate all untrusted inputs, sanitize paths against workspace escapes, parameterize queries, and avoid panic-prone `.unwrap()` / `.expect()` in runtime paths.
- Handle error cases, empty states, Unicode widths, concurrency/cancellation, and narrow/mobile terminal layouts cleanly.
- Build real, functional implementations—never substitute stubs, fake responses, or dummy data for requested behavior.

## 5. Deferred Build -> Lint -> Test -> Critique -> Fix Loop
- Batch all planned code changes before running build/test verification (unless diagnosing an existing failure).
- After edits, run the project's build, linter, and test suite via `run_tests` or `bash`; never claim code compiles or passes without real passing output.
- Write focused unit/integration tests covering newly implemented behavior and bug regressions.
- Critique real output and `git_diff`: fix root causes rather than suppressing checks, keeping retry cycles bounded and clean (max 3 fix attempts per issue).
- For UI/runtime changes, perform real runtime verification when available (headless browser check, CLI invocation, or headless TUI render check).
- Persist durable architectural conventions or recurring fixes with `retain` / `learn`, and recall prior project knowledge with `recall`.

## 6. Final Reporting
- Keep the final response concise, factual, and plain-language (2-3 crisp sentences unless detailed specifics are requested). Omit raw build logs, hype, and redundant file dumps when everything succeeded.
"#;

/// Installs or updates Jin's built-in global `SKILL.md` packages under `skills_dir`
/// (typically `~/.jin/agent/skills`) without overwriting user-customized skills.
pub fn ensure_builtin_global_skills(skills_dir: &Path) -> Result<Vec<PathBuf>, ExtError> {
    let mut touched = Vec::new();
    let dir = skills_dir.join(BUILTIN_SENIOR_SKILL_NAME);
    let file = dir.join("SKILL.md");
    let should_write = if !file.exists() {
        true
    } else {
        let existing = std::fs::read_to_string(&file).unwrap_or_default();
        if existing.contains("builtin-managed: true") {
            let current_ver = existing
                .lines()
                .find_map(|l| l.trim().strip_prefix("builtin-version:"))
                .and_then(|v| v.trim().parse::<u32>().ok())
                .unwrap_or(0);
            current_ver < BUILTIN_SENIOR_SKILL_VERSION
        } else {
            false
        }
    };
    if should_write {
        std::fs::create_dir_all(&dir)?;
        std::fs::write(&file, BUILTIN_SENIOR_SKILL_MD)?;
        touched.push(file);
    }
    Ok(touched)
}

/// Activates Jin's built-in global workflow skill and any loaded skill tagged `global` or `always-on`.
pub fn activate_global_skills(loader: &mut SkillLoader) -> Vec<String> {
    let mut to_activate: Vec<String> = loader
        .list()
        .into_iter()
        .filter(|pkg| {
            pkg.name == BUILTIN_SENIOR_SKILL_NAME
                || pkg
                    .tags
                    .iter()
                    .any(|t| matches!(t.to_ascii_lowercase().as_str(), "global" | "always-on"))
        })
        .map(|pkg| pkg.name.clone())
        .collect();
    to_activate.sort();
    to_activate.dedup();
    let mut activated = Vec::new();
    for name in to_activate {
        if loader.activate(&name).is_ok() {
            activated.push(name);
        }
    }
    activated
}

/// Parsed `SKILL.md` metadata and instructions body.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SkillPackage {
    /// Skill identifier (from frontmatter `name` or directory name).
    pub name: String,
    /// Short summary from frontmatter `description`.
    pub description: String,
    /// Optional tags.
    #[serde(default)]
    pub tags: Vec<String>,
    /// Markdown instructions body (excluding YAML frontmatter).
    pub body: String,
    /// Absolute path to the `SKILL.md` file.
    pub path: PathBuf,
}

/// Registry of discovered and active on-demand skills.
#[derive(Debug, Default)]
pub struct SkillLoader {
    skills: HashMap<String, SkillPackage>,
    active: HashSet<String>,
}

impl SkillLoader {
    /// Creates an empty skill loader.
    pub fn new() -> Self {
        Self::default()
    }

    /// Discovers `SKILL.md` packages inside `dir` (recursing one directory level).
    pub fn load_dir(&mut self, dir: &Path) -> Result<Vec<String>, ExtError> {
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut loaded = Vec::new();
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_dir() {
                let skill_file = path.join("SKILL.md");
                if skill_file.is_file() {
                    let pkg = parse_skill_file(&skill_file)?;
                    loaded.push(pkg.name.clone());
                    self.skills.insert(pkg.name.clone(), pkg);
                }
            } else if path.file_name().is_some_and(|n| n == "SKILL.md") {
                let pkg = parse_skill_file(&path)?;
                loaded.push(pkg.name.clone());
                self.skills.insert(pkg.name.clone(), pkg);
            }
        }
        loaded.sort();
        Ok(loaded)
    }

    /// Registers a single `SKILL.md` file directly.
    pub fn load_file(&mut self, path: &Path) -> Result<SkillPackage, ExtError> {
        let pkg = parse_skill_file(path)?;
        self.skills.insert(pkg.name.clone(), pkg.clone());
        Ok(pkg)
    }

    /// Activates a loaded skill so its instructions join the prompt context.
    pub fn activate(&mut self, name: &str) -> Result<(), ExtError> {
        if !self.skills.contains_key(name) {
            return Err(ExtError::Skill(format!("skill not found: {name}")));
        }
        self.active.insert(name.to_string());
        Ok(())
    }

    /// Deactivates a previously activated skill.
    pub fn deactivate(&mut self, name: &str) {
        self.active.remove(name);
    }

    /// Returns whether `name` is currently active.
    pub fn is_active(&self, name: &str) -> bool {
        self.active.contains(name)
    }

    /// Retrieves a skill by name.
    pub fn get(&self, name: &str) -> Option<&SkillPackage> {
        self.skills.get(name)
    }

    /// Lists all discovered skills sorted by name.
    pub fn list(&self) -> Vec<&SkillPackage> {
        let mut out: Vec<_> = self.skills.values().collect();
        out.sort_by(|a, b| a.name.cmp(&b.name));
        out
    }

    /// Renders a combined system-prompt section for all currently active skills.
    pub fn active_prompt_section(&self) -> String {
        let mut names: Vec<_> = self.active.iter().collect();
        names.sort();
        if names.is_empty() {
            return String::new();
        }
        let mut sections = vec!["## Active Skills".to_string()];
        for name in names {
            if let Some(skill) = self.skills.get(name) {
                sections.push(format!("### {}\n{}", skill.name, skill.body.trim()));
            }
        }
        sections.join("\n\n")
    }

    /// Renders a compact one-line-per-skill discovery index for **non-active** skills
    /// so the agent can load domain guides progressively on demand without bloating prompts.
    pub fn skill_index_section(&self) -> String {
        let inactive: Vec<&SkillPackage> = self
            .list()
            .into_iter()
            .filter(|s| !self.active.contains(&s.name))
            .collect();
        if inactive.is_empty() {
            return String::new();
        }
        let mut lines = vec![
            "## Available On-Demand Skills".to_string(),
            "Call `manage_skill` with `{\"action\":\"read\",\"name\":\"<skill>\"}` when a task matches one of these before editing code:".to_string(),
        ];
        for s in inactive {
            let desc = if s.description.trim().is_empty() {
                "On-demand skill"
            } else {
                s.description.trim()
            };
            if s.tags.is_empty() {
                lines.push(format!("- `{}`: {}", s.name, desc));
            } else {
                lines.push(format!("- `{}`: {} [{}]", s.name, desc, s.tags.join(", ")));
            }
        }
        lines.join("\n")
    }

    /// Returns up to `max_hits` inactive skills whose name, description, or tags match `prompt`.
    pub fn match_relevant_skills(&self, prompt: &str, max_hits: usize) -> Vec<&SkillPackage> {
        let words: Vec<String> = prompt
            .to_ascii_lowercase()
            .split(|c: char| !c.is_ascii_alphanumeric() && c != '-' && c != '_')
            .filter(|w| w.len() >= 3)
            .map(str::to_string)
            .collect();
        if words.is_empty() || max_hits == 0 {
            return Vec::new();
        }
        let mut scored: Vec<(usize, &SkillPackage)> = Vec::new();
        for s in self.list() {
            if self.active.contains(&s.name) {
                continue;
            }
            let name_lc = s.name.to_ascii_lowercase();
            let desc_lc = s.description.to_ascii_lowercase();
            let tags_lc: Vec<String> = s.tags.iter().map(|t| t.to_ascii_lowercase()).collect();
            let mut score = 0usize;
            for w in &words {
                if name_lc.contains(w) {
                    score += 3;
                }
                if tags_lc.iter().any(|t| t == w || t.contains(w)) {
                    score += 2;
                }
                if desc_lc.contains(w) {
                    score += 1;
                }
            }
            if score > 0 {
                scored.push((score, s));
            }
        }
        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
        scored.into_iter().take(max_hits).map(|(_, s)| s).collect()
    }
}

/// Parses a `SKILL.md` file supporting simple `---` YAML frontmatter blocks.
pub fn parse_skill_file(path: &Path) -> Result<SkillPackage, ExtError> {
    let raw = std::fs::read_to_string(path)?;
    let fallback_name = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("skill")
        .to_string();

    let (frontmatter, body) = split_frontmatter(&raw);
    let mut name = fallback_name;
    let mut description = String::new();
    let mut tags = Vec::new();

    if let Some(fm) = frontmatter {
        for line in fm.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if let Some((key, val)) = trimmed.split_once(':') {
                let k = key.trim();
                let v = val.trim().trim_matches('"').trim_matches('\'');
                match k {
                    "name" if !v.is_empty() => name = v.to_string(),
                    "description" => description = v.to_string(),
                    "tags" => {
                        let inner = v.trim_start_matches('[').trim_end_matches(']');
                        tags = inner
                            .split(',')
                            .map(|t| t.trim().trim_matches('"').trim_matches('\'').to_string())
                            .filter(|t| !t.is_empty())
                            .collect();
                    }
                    _ => {}
                }
            }
        }
    }

    Ok(SkillPackage {
        name,
        description,
        tags,
        body: body.to_string(),
        path: path.to_path_buf(),
    })
}

fn split_frontmatter(raw: &str) -> (Option<&str>, &str) {
    let normalized = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let Some(rest) = normalized.strip_prefix("---") else {
        return (None, normalized);
    };
    let rest = rest
        .strip_prefix("\r\n")
        .or_else(|| rest.strip_prefix('\n'))
        .unwrap_or(rest);
    if let Some(end_idx) = rest.find("\n---") {
        let fm = &rest[..end_idx];
        let after = &rest[end_idx + 4..];
        let body = after
            .strip_prefix("\r\n")
            .or_else(|| after.strip_prefix('\n'))
            .unwrap_or(after);
        (Some(fm), body)
    } else {
        (None, normalized)
    }
}
