//! Support utilities for the TUI: persistent prompt history, prompt templates,
//! cost & context estimation, Git status/diff snapshot, `/doctor` diagnostics,
//! attachments, live `todo` / `submit_plan` parsers, extension/MCP listing,
//! fuzzy matching, risky-command detection, and exact wrapped line counting.

use jin_core::{
    build_repo_map, detect_merge_conflicts, format_compact_tokens, git_diff_staged,
    git_diff_working, is_free_provider_or_model, walk_workspace_files, JinConfig, ModelContextInfo,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Maximum number of prompts retained in `~/.jin/agent/history`.
const MAX_HISTORY_ENTRIES: usize = 500;

/// Attachment chip shown above the input bar.
#[derive(Debug, Clone)]
pub struct Attachment {
    /// Original path or resolved path.
    pub path: PathBuf,
    /// True for image files (png/jpg/jpeg/webp/gif).
    pub is_image: bool,
    /// Line count for text files.
    pub line_count: Option<usize>,
    /// Loaded UTF-8 preview/body for text attachments.
    pub content: Option<String>,
    /// Base64-encoded multimodal image payload when `is_image` is true.
    pub image: Option<jin_core::ImageAttachment>,
}

impl Attachment {
    /// Builds an attachment from `path`, reading line count & text content or base64-encoding images.
    pub fn from_path(path: PathBuf) -> Result<Self, String> {
        if !path.exists() {
            return Err(format!("File not found: {}", path.display()));
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let is_image = matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp");
        if is_image {
            let encoded = jin_core::ImageAttachment::from_path(&path)
                .map_err(|e| format!("Cannot load image {}: {e}", path.display()))?;
            return Ok(Self {
                path,
                is_image: true,
                line_count: None,
                content: None,
                image: Some(encoded),
            });
        }
        let raw = std::fs::read_to_string(&path)
            .map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
        let lines = raw.lines().count();
        let truncated = if raw.len() > 24_000 {
            let mut end = 24_000;
            while end > 0 && !raw.is_char_boundary(end) {
                end -= 1;
            }
            format!("{}\n... (truncated)", &raw[..end])
        } else {
            raw
        };
        Ok(Self {
            path,
            is_image: false,
            line_count: Some(lines),
            content: Some(truncated),
            image: None,
        })
    }

    /// Compact chip label rendered above the input box.
    pub fn chip_label(&self, ascii: bool) -> String {
        let name = self
            .path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| self.path.display().to_string());
        if self.is_image {
            let icon = if ascii { "[img]" } else { "🖼" };
            if let Some(ref img) = self.image {
                let kb = (img.bytes / 1024).max(1);
                format!("{icon} {name} · {kb}KB")
            } else {
                format!("{icon} {name}")
            }
        } else {
            let icon = if ascii { "[file]" } else { "📎" };
            let lc = self.line_count.unwrap_or(0);
            format!("{icon} {name} · {lc}L")
        }
    }
}

/// Live task item parsed from `todo` tool results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodoEntry {
    /// Numeric todo ID.
    pub id: usize,
    /// Status (`pending`, `in_progress`, `done`).
    pub status: String,
    /// Task title.
    pub title: String,
}

/// Parses the output format of `jin-core`'s `TodoTool`.
pub fn parse_todo_output(text: &str) -> Vec<TodoEntry> {
    if text.trim() == "(empty todo list)" {
        return Vec::new();
    }
    let mut items = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix('[') else {
            continue;
        };
        let Some(close) = rest.find(']') else {
            continue;
        };
        let status = rest[..close].trim().to_string();
        let after = rest[close + 1..].trim();
        let Some(num_rest) = after.strip_prefix('#') else {
            continue;
        };
        let Some(colon) = num_rest.find(':') else {
            continue;
        };
        let id = num_rest[..colon].trim().parse::<usize>().unwrap_or(0);
        let title = num_rest[colon + 1..].trim().to_string();
        if !title.is_empty() {
            items.push(TodoEntry { id, status, title });
        }
    }
    items
}

/// Structured plan parsed from `submit_plan` tool arguments.
#[derive(Debug, Clone)]
pub struct PendingPlan {
    /// Plan title.
    pub title: String,
    /// Ordered step descriptions.
    pub steps: Vec<String>,
}

/// Attempts to parse `submit_plan` JSON arguments.
pub fn parse_submit_plan_args(args_json: &str) -> Option<PendingPlan> {
    let v: serde_json::Value = serde_json::from_str(args_json).ok()?;
    let title = v.get("title")?.as_str()?.to_string();
    let steps = v
        .get("steps")?
        .as_array()?
        .iter()
        .filter_map(|s| s.as_str().map(str::to_string))
        .collect::<Vec<_>>();
    if steps.is_empty() {
        return None;
    }
    Some(PendingPlan { title, steps })
}

/// Reusable prompt template saved in `~/.jin/agent/templates.toml`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptTemplate {
    /// Short identifier.
    pub name: String,
    /// Short description.
    pub description: String,
    /// Prompt text inserted or sent.
    pub body: String,
}

#[derive(Debug, Serialize, Deserialize, Default)]
struct TemplatesFile {
    #[serde(default)]
    templates: Vec<PromptTemplate>,
}

/// Returns built-in templates merged with `~/.jin/agent/templates.toml`.
pub fn load_templates(path: &Path) -> Vec<PromptTemplate> {
    let mut list = vec![
        PromptTemplate {
            name: "review".into(),
            description: "Review recent code changes for bugs & security".into(),
            body: "Review the recent changes carefully. Report real bugs, edge cases, security issues, and concrete improvements.".into(),
        },
        PromptTemplate {
            name: "debug".into(),
            description: "Diagnose a failure step by step".into(),
            body: "Find the root cause of this error, verify the exact line involved, and propose the minimal safe fix:".into(),
        },
        PromptTemplate {
            name: "docs".into(),
            description: "Write concise Rust doc comments / README updates".into(),
            body: "Add concise, accurate documentation comments to the public APIs in this module without changing behavior.".into(),
        },
        PromptTemplate {
            name: "refactor".into(),
            description: "Simplify and modularize without changing behavior".into(),
            body: "Refactor the target module to reduce duplication and improve clarity while preserving all existing behavior and tests.".into(),
        },
        PromptTemplate {
            name: "tests".into(),
            description: "Add focused unit tests for edge cases".into(),
            body: "Write clean, deterministic unit tests covering the core happy path and key edge cases of this code.".into(),
        },
    ];
    if let Ok(raw) = std::fs::read_to_string(path) {
        if let Ok(file) = toml::from_str::<TemplatesFile>(&raw) {
            for t in file.templates {
                if let Some(pos) = list.iter().position(|x| x.name == t.name) {
                    list[pos] = t;
                } else {
                    list.push(t);
                }
            }
        }
    }
    list
}

/// Loads persistent prompt history from `~/.jin/agent/history`.
pub fn load_history(path: &Path) -> Vec<String> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    raw.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.replace("\\n", "\n"))
        .rev()
        .take(MAX_HISTORY_ENTRIES)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect()
}

/// Persists prompt history atomically to `~/.jin/agent/history`.
pub fn save_history(path: &Path, history: &[String]) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let start = history.len().saturating_sub(MAX_HISTORY_ENTRIES);
    let body = history[start..]
        .iter()
        .map(|h| h.replace('\n', "\\n"))
        .collect::<Vec<_>>()
        .join("\n");
    let _ = std::fs::write(path, body);
}

/// Resolves full model context metadata using `cfg` (custom > bansos catalog > cache > family > preset > fallback).
pub fn context_info_for(cfg: &JinConfig, provider: &str, model: &str) -> ModelContextInfo {
    cfg.resolve_model_context(provider, model)
}

/// Looks up the real context window size (tokens) for `(provider, model)` using default config/catalogs.
pub fn context_limit_for(provider: &str, model: &str) -> usize {
    JinConfig::default().resolve_model_context(provider, model).context_window
}

/// Formats a token count compactly (e.g. `18.4k`, `200k`, `1.0M`).
pub fn format_tokens_compact(tokens: usize) -> String {
    format_compact_tokens(tokens)
}

/// Estimates session cost in USD based on rough per-million blended token rates.
/// Free/local backends (`bansos`, `ollama`, `vllm`, etc.) always report `$0.00`.
pub fn estimate_cost_usd(provider: &str, model: &str, total_tokens: usize) -> f64 {
    if is_free_provider_or_model(provider, model) {
        return 0.0;
    }
    let m = model.to_ascii_lowercase();
    let rate_per_m = if m.contains("opus") {
        25.0
    } else if m.contains("sonnet") || m.contains("claude") {
        6.0
    } else if m.contains("haiku") || m.contains("mini") || m.contains("flash") || m.contains("lite") {
        0.6
    } else if m.contains("deepseek") {
        0.8
    } else if m.contains("gemini-2.5-pro") || m.contains("gpt-4.1") {
        3.5
    } else if m.contains("grok") {
        5.0
    } else {
        2.0
    };
    (total_tokens as f64 / 1_000_000.0) * rate_per_m
}

/// Estimates equivalent commercial API spend saved when using free/local models (~$3/1M blended).
pub fn estimate_savings_usd(provider: &str, model: &str, total_tokens: usize) -> f64 {
    if !is_free_provider_or_model(provider, model) {
        return 0.0;
    }
    (total_tokens as f64 / 1_000_000.0) * 3.0
}

/// Git repository snapshot used by the header, sidebar, and `/diff`.
#[derive(Debug, Clone, Default)]
pub struct GitSnapshot {
    /// Current branch name (if inside a Git repo).
    pub branch: Option<String>,
    /// Number of modified/untracked files.
    pub dirty_count: usize,
    /// Full `git diff` output.
    pub diff_text: String,
}

/// Reads lightweight Git status & diff for `workdir`.
pub fn collect_git_snapshot(workdir: &Path, include_diff: bool) -> GitSnapshot {
    let branch = Command::new("git")
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .current_dir(workdir)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty());
    if branch.is_none() {
        return GitSnapshot::default();
    }
    let dirty_count = Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(workdir)
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .filter(|l| !l.trim().is_empty())
                .count()
        })
        .unwrap_or(0);
    let diff_text = if include_diff {
        let mut out = Command::new("git")
            .args(["diff", "--no-color"])
            .current_dir(workdir)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
            .unwrap_or_default();
        if out.trim().is_empty() {
            out = Command::new("git")
                .args(["diff", "--cached", "--no-color"])
                .current_dir(workdir)
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
                .unwrap_or_default();
        }
        out
    } else {
        String::new()
    };
    GitSnapshot {
        branch,
        dirty_count,
        diff_text,
    }
}

/// Checks whether the active provider has an API key available (env or config) or needs none.
pub fn provider_has_api_key(provider_id: &str, cfg: &JinConfig) -> bool {
    let Some(preset) = cfg.all_providers().into_iter().find(|p| p.id == provider_id) else {
        return true;
    };
    if preset.api_key_env.is_empty() {
        return true;
    }
    cfg.resolve_api_key(&preset).is_some()
}

/// Builds a concise diagnostic report for `/doctor`.
pub fn collect_doctor_lines(provider: &str, model: &str, cfg: &JinConfig) -> Vec<(bool, String)> {
    let home = JinConfig::default_home_dir();
    let cfg_path = JinConfig::default_config_path();
    let ext_dir = JinConfig::default_extensions_dir();
    let mcp_path = home.join("mcp.json");
    let kb_path = home.join("keybindings.toml");
    let key_ok = provider_has_api_key(provider, cfg);
    let ext_count = std::fs::read_dir(&ext_dir)
        .map(|it| it.flatten().count())
        .unwrap_or(0);
    let mcp_count = std::fs::read_to_string(&mcp_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .and_then(|v| {
            v.get("servers")
                .and_then(|s| s.as_array().map(|a| a.len()))
                .or_else(|| v.as_array().map(|a| a.len()))
        })
        .unwrap_or(0);
    let is_termux = std::env::var_os("TERMUX_VERSION").is_some();
    let env_label = if is_termux {
        "Termux / Android"
    } else {
        std::env::consts::OS
    };
    let mut lines = vec![
        (true, format!("Version: jin {} ({env_label} / {})", env!("CARGO_PKG_VERSION"), std::env::consts::ARCH)),
        (true, format!("Active model: {provider} / {model} (ctx {} tok)", context_limit_for(provider, model))),
        (key_ok, format!("API key ({provider}): {}", if key_ok { "configured" } else { "MISSING — run /login" })),
        (home.exists(), format!("Home dir: {} ({})", home.display(), if home.exists() { "present" } else { "will be created" })),
        (cfg_path.exists(), format!("config.toml: {}", if cfg_path.exists() { "loaded" } else { "using defaults" })),
        (kb_path.exists(), format!("keybindings.toml: {}", if kb_path.exists() { "custom" } else { "defaults" })),
        (true, format!("Extensions dir: {ext_count} item(s)")),
        (true, format!("MCP servers configured: {mcp_count}")),
    ];
    let term = std::env::var("TERM").unwrap_or_else(|_| "unknown".into());
    let colorterm = std::env::var("COLORTERM").unwrap_or_else(|_| "none".into());
    lines.push((true, format!("Terminal: TERM={term} COLORTERM={colorterm}")));
    lines
}

/// Lists workspace files matching `query` via fuzzy/prefix ranking for `@file` autocomplete (capped at 12).
pub fn suggest_files(workdir: &Path, query: &str) -> Vec<String> {
    let needle = query.trim().to_ascii_lowercase();
    let files = walk_workspace_files(workdir, 600);
    if needle.is_empty() {
        return files.into_iter().take(12).collect();
    }
    let mut scored: Vec<(u8, String)> = files
        .into_iter()
        .filter_map(|rel| {
            let low = rel.to_ascii_lowercase();
            let base = low.rsplit('/').next().unwrap_or(&low);
            if low.starts_with(&needle) {
                Some((0, rel))
            } else if base.starts_with(&needle) {
                Some((1, rel))
            } else if low.contains(&needle) {
                Some((2, rel))
            } else if fuzzy_match(&low, &needle) {
                Some((3, rel))
            } else {
                None
            }
        })
        .collect();
    scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    scored.into_iter().take(12).map(|(_, p)| p).collect()
}

/// Built-in smart `@context` mention tokens offered in autocomplete.
pub const AT_MENTIONS: &[(&str, &str)] = &[
    ("@diff", "Uncommitted git diff"),
    ("@staged", "Staged git diff"),
    ("@errors", "Recent tool/turn errors"),
    ("@repo", "Compact repository map"),
];

/// Returns `@context` suggestions (special tokens + fuzzy matching workspace files).
pub fn suggest_at_mentions(workdir: &Path, token: &str) -> Vec<(String, String)> {
    let needle = token.to_ascii_lowercase();
    let mut out = Vec::new();
    for (kw, desc) in AT_MENTIONS {
        let bare = &kw[1..];
        if needle.is_empty() || bare.starts_with(&needle) || fuzzy_match(bare, &needle) {
            out.push(((*kw).to_string(), (*desc).to_string()));
        }
    }
    for rel in suggest_files(workdir, token) {
        out.push((format!("@{rel}"), "file".into()));
    }
    out.truncate(12);
    out
}

/// Splits unified `git diff` output into per-file `(path, patch)` chunks.
pub fn parse_diff_files(diff_text: &str) -> Vec<(String, String)> {
    let trimmed = diff_text.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<(String, String)> = Vec::new();
    let mut cur_path: Option<String> = None;
    let mut cur_buf = String::new();
    for line in diff_text.lines() {
        if let Some(rest) = line.strip_prefix("diff --git ") {
            if let Some(p) = cur_path.take() {
                out.push((p, std::mem::take(&mut cur_buf)));
            }
            let path = rest
                .split_whitespace()
                .nth(1)
                .map(|b| b.strip_prefix("b/").unwrap_or(b).to_string())
                .unwrap_or_else(|| rest.to_string());
            cur_path = Some(path);
            cur_buf.push_str(line);
            cur_buf.push('\n');
        } else {
            cur_buf.push_str(line);
            cur_buf.push('\n');
        }
    }
    if let Some(p) = cur_path {
        out.push((p, cur_buf));
    } else if !cur_buf.trim().is_empty() {
        out.push(("diff".to_string(), cur_buf));
    }
    out
}

/// Scans workspace files for unresolved Git merge conflict markers (`<<<<<<<`).
pub fn find_workspace_conflicts(workdir: &Path) -> Vec<String> {
    let mut conflicted = Vec::new();
    for rel in walk_workspace_files(workdir, 400) {
        let full = workdir.join(&rel);
        let Ok(content) = std::fs::read_to_string(&full) else {
            continue;
        };
        if !detect_merge_conflicts(&content).is_empty() {
            conflicted.push(rel);
        }
    }
    conflicted
}

fn cap_utf8(s: &str, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s.to_string();
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n... (truncated)", &s[..end])
}

fn parse_file_range(spec: &str) -> (&str, Option<(usize, usize)>) {
    if let Some((path, rest)) = spec.rsplit_once(':') {
        if path.is_empty() {
            return (spec, None);
        }
        if let Some((a, b)) = rest.split_once('-') {
            if let (Ok(start), Ok(end)) = (a.parse::<usize>(), b.parse::<usize>()) {
                if start >= 1 && end >= start {
                    return (path, Some((start, end)));
                }
            }
        } else if let Ok(line) = rest.parse::<usize>() {
            if line >= 1 {
                let start = line.saturating_sub(5).max(1);
                let end = line.saturating_add(15);
                return (path, Some((start, end)));
            }
        }
    }
    (spec, None)
}

/// Expands inline `@diff`, `@staged`, `@errors`, `@repo`, `@file`, and `@file:start-end`
/// mentions inside `prompt`, returning `(expanded_prompt, labels_injected)`.
pub fn expand_at_mentions(
    prompt: &str,
    workdir: &Path,
    recent_errors: &[String],
) -> (String, Vec<String>) {
    let mut blocks = Vec::new();
    let mut labels = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let canon_root = std::fs::canonicalize(workdir).unwrap_or_else(|_| workdir.to_path_buf());

    for raw_tok in prompt.split_whitespace() {
        let trimmed = raw_tok.trim_end_matches(|c: char| matches!(c, ',' | '.' | ';' | ')' | ']' | '?'));
        let Some(spec) = trimmed.strip_prefix('@') else {
            continue;
        };
        if spec.is_empty() || !seen.insert(spec.to_string()) {
            continue;
        }
        match spec.to_ascii_lowercase().as_str() {
            "diff" => {
                let diff = git_diff_working(workdir).unwrap_or_default();
                let body = if diff.trim().is_empty() {
                    "(working tree diff is empty)".to_string()
                } else {
                    cap_utf8(&diff, 16_000)
                };
                blocks.push(format!("--- @diff ---\n{body}"));
                labels.push("@diff".into());
            }
            "staged" => {
                let diff = git_diff_staged(workdir).unwrap_or_default();
                let body = if diff.trim().is_empty() {
                    "(staged diff is empty)".to_string()
                } else {
                    cap_utf8(&diff, 16_000)
                };
                blocks.push(format!("--- @staged ---\n{body}"));
                labels.push("@staged".into());
            }
            "errors" => {
                let body = if recent_errors.is_empty() {
                    "(no recent errors in active session)".to_string()
                } else {
                    recent_errors
                        .iter()
                        .map(|e| format!("- {e}"))
                        .collect::<Vec<_>>()
                        .join("\n")
                };
                blocks.push(format!("--- @errors ---\n{}", cap_utf8(&body, 8_000)));
                labels.push("@errors".into());
            }
            "repo" => {
                let map = build_repo_map(workdir, 80);
                blocks.push(format!("--- @repo ---\n{}", cap_utf8(&map, 8_000)));
                labels.push("@repo".into());
            }
            _ => {
                let (rel_path, range) = parse_file_range(spec);
                let candidate = workdir.join(rel_path);
                if !candidate.is_file() {
                    continue;
                }
                let Ok(canon) = std::fs::canonicalize(&candidate) else {
                    continue;
                };
                if !canon.starts_with(&canon_root) {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(&canon) else {
                    continue;
                };
                let body = if let Some((start, end)) = range {
                    text.lines()
                        .enumerate()
                        .skip(start.saturating_sub(1))
                        .take(end.saturating_sub(start) + 1)
                        .map(|(i, l)| format!("{:>4}| {l}", i + 1))
                        .collect::<Vec<_>>()
                        .join("\n")
                } else {
                    text
                };
                blocks.push(format!("--- @{spec} ---\n{}", cap_utf8(&body, 16_000)));
                labels.push(format!("@{spec}"));
            }
        }
    }

    if blocks.is_empty() {
        (prompt.to_string(), labels)
    } else {
        (format!("{prompt}\n\n{}", blocks.join("\n\n")), labels)
    }
}

/// Compact summary row for extensions shown in `/ext`.
#[derive(Debug, Clone)]
pub struct ExtRow {
    /// Extension name.
    pub name: String,
    /// Lifecycle state (`pending`, `acknowledged`, `trusted`, `killed`).
    pub state: String,
}

/// Reads discovered extensions & persisted trust states without depending on `jin-ext`.
pub fn load_extension_rows() -> Vec<ExtRow> {
    let ext_dir = JinConfig::default_extensions_dir();
    let trust_path = JinConfig::default_home_dir().join("extensions_trust.toml");
    let trust_map: std::collections::HashMap<String, String> = std::fs::read_to_string(&trust_path)
        .ok()
        .and_then(|s| toml::from_str::<toml::Value>(&s).ok())
        .and_then(|v| {
            v.get("states")
                .or_else(|| v.get("entries"))
                .or(Some(&v))
                .and_then(|t| t.as_table())
                .map(|tbl| {
                    tbl.iter()
                        .filter_map(|(k, val)| {
                            let st = val
                                .as_str()
                                .map(str::to_string)
                                .or_else(|| val.get("state").and_then(|x| x.as_str()).map(str::to_string))?;
                            Some((k.clone(), st))
                        })
                        .collect()
                })
        })
        .unwrap_or_default();

    let mut rows = Vec::new();
    let Ok(entries) = std::fs::read_dir(&ext_dir) else {
        return rows;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let manifest = if path.is_dir() {
            path.join("extension.toml")
        } else if path.extension().is_some_and(|e| e == "toml") {
            path
        } else {
            continue;
        };
        if let Ok(raw) = std::fs::read_to_string(&manifest) {
            if let Ok(val) = toml::from_str::<toml::Value>(&raw) {
                if let Some(name) = val.get("name").and_then(|v| v.as_str()) {
                    let state = trust_map
                        .get(name)
                        .cloned()
                        .unwrap_or_else(|| "pending".into());
                    rows.push(ExtRow {
                        name: name.to_string(),
                        state,
                    });
                }
            }
        }
    }
    rows.sort_by(|a, b| a.name.cmp(&b.name));
    rows
}

/// Persists a new trust state for `name` inside `~/.jin/agent/extensions_trust.toml`.
pub fn set_extension_trust_state(name: &str, state: &str) -> Result<(), String> {
    let trust_path = JinConfig::default_home_dir().join("extensions_trust.toml");
    let mut table: toml::map::Map<String, toml::Value> = std::fs::read_to_string(&trust_path)
        .ok()
        .and_then(|s| toml::from_str::<toml::Value>(&s).ok())
        .and_then(|v| v.as_table().cloned())
        .unwrap_or_default();
    let states_val = table
        .entry("states")
        .or_insert_with(|| toml::Value::Table(toml::map::Map::new()));
    if let Some(states) = states_val.as_table_mut() {
        states.insert(name.into(), toml::Value::String(state.into()));
    }
    if let Some(parent) = trust_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let body = toml::to_string_pretty(&toml::Value::Table(table))
        .map_err(|e| format!("failed to serialize trust store: {e}"))?;
    std::fs::write(&trust_path, body).map_err(|e| format!("failed to write trust store: {e}"))
}

/// Reads configured MCP server summaries from `~/.jin/agent/mcp.json`.
pub fn load_mcp_summaries() -> Vec<String> {
    let path = JinConfig::default_home_dir().join("mcp.json");
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return Vec::new();
    };
    let arr = val
        .get("servers")
        .and_then(|v| v.as_array())
        .or_else(|| val.as_array());
    let Some(list) = arr else {
        return Vec::new();
    };
    list.iter()
        .map(|s| {
            let name = s.get("name").and_then(|v| v.as_str()).unwrap_or("mcp");
            let mode = s.get("exposure").and_then(|v| v.as_str()).unwrap_or("direct");
            let kind = if s.get("url").is_some() { "http" } else { "stdio" };
            format!("{name} [{kind} · {mode}]")
        })
        .collect()
}

/// Case-insensitive fuzzy subsequence matcher (used by the command palette & pickers).
pub fn fuzzy_match(haystack: &str, query: &str) -> bool {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return true;
    }
    let mut chars = haystack.to_ascii_lowercase().chars().collect::<Vec<_>>().into_iter();
    for qc in q.chars() {
        if !chars.any(|hc| hc == qc) {
            return false;
        }
    }
    true
}

/// Computes an accurate wrapped line count for a slice of display strings inside `inner_width`.
pub fn count_wrapped_lines(line_char_widths: &[usize], inner_width: usize) -> usize {
    let w = inner_width.max(1);
    line_char_widths
        .iter()
        .map(|&len| if len == 0 { 1 } else { len.div_ceil(w) })
        .sum()
}

/// Formats a compact JSON argument preview for tool cards (e.g. file path or command).
pub fn summarize_tool_args(tool: &str, args_json: &str) -> String {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(args_json) else {
        return args_json.chars().take(60).collect();
    };
    let key = match tool {
        "bash" => v.get("command"),
        "read" | "write" | "edit" | "hashline_edit" => v.get("path"),
        "grep" | "ast_grep" | "find" => v.get("pattern"),
        "web_search" => v.get("query"),
        "subagent" => v.get("task").or_else(|| v.get("prompt")),
        _ => v.get("path").or_else(|| v.get("command")).or_else(|| v.get("query")),
    };
    if let Some(s) = key.and_then(|x| x.as_str()) {
        s.lines().next().unwrap_or("").chars().take(64).collect()
    } else {
        String::new()
    }
}

/// Detects potentially destructive shell commands for optional interactive confirmation.
pub fn is_risky_command(cmd: &str) -> bool {
    let l = cmd.to_ascii_lowercase();
    l.contains("rm -rf")
        || l.contains("rm -r ")
        || l.contains("dd if=")
        || l.contains("mkfs")
        || l.contains("git push --force")
        || l.contains("git reset --hard")
        || l.contains("chmod -r 777")
}

/// Parsed intent for `/create ...` slash commands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CreateCommandAction {
    /// Prefill `/create extension ` in the prompt editor when prompt text is omitted.
    PrefillExtension,
    /// Unknown `/create` target; show usage hint.
    InvalidUsage,
    /// Valid `/create extension <prompt>` request.
    ExtensionPrompt(String),
}

/// Parses arguments passed to `/create` (supports `/create extension <prompt>` and `/create ext <prompt>`).
pub fn parse_create_command_arg(arg: &str) -> CreateCommandAction {
    let trimmed = arg.trim();
    if trimmed.is_empty() {
        return CreateCommandAction::PrefillExtension;
    }
    let mut parts = trimmed.splitn(2, char::is_whitespace);
    let sub = parts.next().unwrap_or("").trim().to_ascii_lowercase();
    let rest = parts.next().unwrap_or("").trim();
    if sub != "extension" && sub != "ext" {
        return CreateCommandAction::InvalidUsage;
    }
    if rest.is_empty() {
        return CreateCommandAction::PrefillExtension;
    }
    CreateCommandAction::ExtensionPrompt(rest.to_string())
}
