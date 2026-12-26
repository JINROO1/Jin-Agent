//! On-demand `SKILL.md` knowledge package loader with YAML frontmatter parsing.

use crate::error::ExtError;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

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
