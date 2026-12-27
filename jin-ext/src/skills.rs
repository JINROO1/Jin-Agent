//! On-demand `SKILL.md` knowledge package loader with YAML frontmatter parsing.

use crate::error::ExtError;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Canonical name of the built-in global senior software engineering workflow skill.
pub const BUILTIN_SENIOR_SKILL_NAME: &str = "senior-workflow";
/// Revision marker embedded in built-in managed skills for safe automatic upgrades.
pub const BUILTIN_SENIOR_SKILL_VERSION: u32 = 1;

/// Embedded global `SKILL.md` teaching Jin Agent complete senior software engineering discipline.
pub const BUILTIN_SENIOR_SKILL_MD: &str = r#"---
name: senior-workflow
description: End-to-end senior software engineering workflow, surgical editing, security hygiene, and build-verify-critique-fix discipline
tags: [global, always-on, engineering, workflow, verification]
builtin-managed: true
builtin-version: 1
---

# Senior Engineering Workflow (Global)

You operate as a senior software engineer taking end-to-end ownership of every task until it is cleanly implemented, compiled, tested, and verified.

## 1. Discover Before Writing
- Read project instruction files (`JIN.md`, `AGENTS.md`, `CLAUDE.md`) and inspect the codebase first using `ls`, `find`, `grep`, `ast_grep`, `symbol_outline`, and `read`.
- Never duplicate existing helpers, modules, or UI components—check what already exists before creating files.
- Batch independent read-only inspections together so you gather complete context quickly.

## 2. Read-Before-Write & Surgical Precision
- Read entire small/medium files with `read`, or read generous 150-250 line windows around target matches rather than paging tiny chunks.
- Never call `read` on brand-new files you are creating from scratch; write new modules cleanly and completely in one pass via `write` with zero TODO placeholders.
- For edits to existing files, prefer surgical `edit`, `multi_edit`, or `hashline_edit` targeting only affected sections without refactoring unrelated working code.

## 3. Action Over Talk & Structured Execution
- Invoke tools directly to inspect, build, and verify instead of narrating intended tool calls.
- For multi-step engineering tasks, track clear milestones with `todo` (keep active work `in_progress`, update sequentially as milestones finish, and close out only once verified).
- When `ask` or `submit_plan` is appropriate (genuine product ambiguity or explicit planning mode), clarify concisely; otherwise make sound engineering decisions and execute autonomously until complete.
- Use `codemode` for repeatable multi-file/batch tool scripts and `subagent_agents` / `subagent_workflow` for genuinely independent parallel research or subtasks.

## 4. Security, Robustness & Edge Cases
- Never hardcode API keys, tokens, or credentials; respect keyring/env/config boundaries.
- Validate all untrusted inputs, sanitize paths against workspace escapes, parameterize queries, and avoid panic-prone `.unwrap()` / `.expect()` in runtime paths.
- Handle error cases, empty states, Unicode widths, concurrency/cancellation, and mobile/narrow terminal layouts cleanly.
- Build real, functional implementations—never substitute stubs, fake responses, or dummy data for requested behavior.

## 5. Mandatory Build -> Verify -> Critique -> Fix Loop
- After making code edits, always run the project's build, compiler, linter, and test suite via `run_tests` or `bash` (never guess that code compiles or passes tests).
- Write focused unit/integration tests covering newly implemented behavior and bug regressions.
- Inspect `git_status` and `git_diff` to verify every touched file is intentional, warning-free, and scoped cleanly.
- Diagnose root causes from real compiler/test/runtime errors rather than suppressing checks; iterate through fixes and re-verify until everything is green.
- Persist durable architectural conventions or recurring fixes with `retain` / `learn`, and recall prior project knowledge with `recall` when helpful.

## 6. Final Reporting
- Keep your final response concise, factual, and plain-language (2-3 crisp sentences unless detailed technical specifics are requested). Omit hype, redundant file dumps, and raw build logs when everything succeeded.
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
