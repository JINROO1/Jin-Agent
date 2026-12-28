//! Project-level intelligence: hierarchical `JIN.md`/`AGENTS.md` instruction
//! loading, automatic build/test verifier detection, compact repo map
//! generation, git diff/commit/review/worktree helpers, conflict detection,
//! and lightweight CSV/Gzip/PDF/SQLite inspection helpers.

use ignore::WalkBuilder;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Instruction file discovered along the directory hierarchy.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstructionFile {
    /// Path to the loaded markdown file.
    pub path: PathBuf,
    /// Raw UTF-8 contents (trimmed).
    pub content: String,
}

/// Loads `JIN.md` and `AGENTS.md` hierarchically from `global_home` and from
/// `repo_root`/ancestors down to `target_dir`.
pub fn load_hierarchical_instructions(
    global_home: Option<&Path>,
    target_dir: &Path,
) -> Vec<InstructionFile> {
    let mut loaded = Vec::new();
    let names = ["JIN.md", "AGENTS.md"];

    if let Some(home) = global_home {
        for name in names {
            push_if_readable(&mut loaded, home.join(name));
        }
    }

    let start = std::fs::canonicalize(target_dir).unwrap_or_else(|_| target_dir.to_path_buf());
    let mut ancestors: Vec<PathBuf> = start.ancestors().map(Path::to_path_buf).collect();
    ancestors.reverse();

    for dir in ancestors {
        for name in names {
            let candidate = dir.join(name);
            if !loaded.iter().any(|f| f.path == candidate) {
                push_if_readable(&mut loaded, candidate);
            }
        }
        if dir.join(".git").exists() && dir != start {
            // Continue descending toward `start` so nested package instructions apply.
        }
    }
    loaded
}

fn push_if_readable(out: &mut Vec<InstructionFile>, path: PathBuf) {
    if !path.is_file() {
        return;
    }
    if let Ok(raw) = std::fs::read_to_string(&path) {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            out.push(InstructionFile {
                path,
                content: trimmed.to_string(),
            });
        }
    }
}

/// Formats loaded instruction files into a single system-prompt section.
pub fn format_instructions_prompt(files: &[InstructionFile]) -> String {
    if files.is_empty() {
        return String::new();
    }
    let mut buf = String::from("## Project Instructions\n");
    for f in files {
        buf.push_str(&format!("\n### {}\n{}\n", f.path.display(), f.content));
    }
    buf
}

/// Detected build/check/test command set for a repository.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProjectVerifier {
    /// Ecosystem label (`rust`, `node`, `python`, `go`).
    pub ecosystem: String,
    /// Fast type/syntax check command.
    pub check_cmd: Vec<String>,
    /// Optional lint command (e.g. `npm run lint` when declared in `package.json`).
    #[serde(default)]
    pub lint_cmd: Option<Vec<String>>,
    /// Test suite command.
    pub test_cmd: Vec<String>,
}

/// Detects the primary ecosystem and verification commands in `root`.
pub fn detect_project_verifier(root: &Path) -> Option<ProjectVerifier> {
    if root.join("Cargo.toml").is_file() {
        return Some(ProjectVerifier {
            ecosystem: "rust".into(),
            check_cmd: vec!["cargo".into(), "check".into()],
            lint_cmd: None,
            test_cmd: vec!["cargo".into(), "test".into()],
        });
    }
    let pkg_json = root.join("package.json");
    if pkg_json.is_file() {
        let lint_cmd = std::fs::read_to_string(&pkg_json)
            .ok()
            .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
            .and_then(|v| {
                v.get("scripts")
                    .and_then(|s| s.get("lint"))
                    .and_then(|l| l.as_str())
                    .filter(|s| !s.trim().is_empty())
                    .map(|_| vec!["npm".into(), "run".into(), "lint".into()])
            });
        return Some(ProjectVerifier {
            ecosystem: "node".into(),
            check_cmd: vec!["npm".into(), "run".into(), "build".into()],
            lint_cmd,
            test_cmd: vec!["npm".into(), "test".into()],
        });
    }
    if root.join("pyproject.toml").is_file() || root.join("requirements.txt").is_file() {
        return Some(ProjectVerifier {
            ecosystem: "python".into(),
            check_cmd: vec!["python3".into(), "-m".into(), "compileall".into(), ".".into()],
            lint_cmd: None,
            test_cmd: vec!["pytest".into()],
        });
    }
    if root.join("go.mod").is_file() {
        return Some(ProjectVerifier {
            ecosystem: "go".into(),
            check_cmd: vec!["go".into(), "vet".into(), "./...".into()],
            lint_cmd: None,
            test_cmd: vec!["go".into(), "test".into(), "./...".into()],
        });
    }
    None
}

/// Builds a lightweight single-level workspace snapshot for automatic session grounding.
/// Skips generated/VCS directories (`.git`, `target`, `node_modules`) for fast startup.
pub fn build_workspace_snapshot(root: &Path, max_entries: usize) -> String {
    let Ok(rd) = std::fs::read_dir(root) else {
        return String::new();
    };
    let mut dirs = Vec::new();
    let mut files = Vec::new();
    let mut instruction_files = Vec::new();
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if matches!(name.as_str(), ".git" | "target" | "node_modules") {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            dirs.push(format!("{name}/"));
        } else {
            if matches!(name.as_str(), "JIN.md" | "AGENTS.md" | "CLAUDE.md") {
                instruction_files.push(name.clone());
            }
            files.push(name);
        }
    }
    if dirs.is_empty() && files.is_empty() {
        return String::new();
    }
    dirs.sort();
    files.sort();
    instruction_files.sort();

    let cap = max_entries.max(4);
    let mut combined = Vec::with_capacity(dirs.len() + files.len());
    combined.extend(dirs);
    combined.extend(files);
    let total = combined.len();
    combined.truncate(cap);

    let mut out = format!("## Workspace Context\nRoot: {}\n", root.display());
    if let Some(v) = detect_project_verifier(root) {
        let lint_part = v
            .lint_cmd
            .as_ref()
            .map(|c| format!(" | Lint: `{}`", c.join(" ")))
            .unwrap_or_default();
        out.push_str(&format!(
            "Ecosystem: {} | Check: `{}`{} | Test: `{}`\n",
            v.ecosystem,
            v.check_cmd.join(" "),
            lint_part,
            v.test_cmd.join(" ")
        ));
    }
    if !instruction_files.is_empty() {
        out.push_str(&format!("Instruction files: {}\n", instruction_files.join(", ")));
    }
    out.push_str("Top-level: ");
    out.push_str(&combined.join(", "));
    if total > cap {
        out.push_str(&format!(" (+{} more)", total - cap));
    }
    out
}

/// Truncates verification output while keeping both the start and final error lines intact.
pub fn format_verification_summary(output: &str, max_chars: usize) -> String {
    let trimmed = output.trim();
    let total = trimmed.chars().count();
    let cap = max_chars.max(200);
    if total <= cap {
        return trimmed.to_string();
    }
    let head_len = cap / 3;
    let tail_len = cap.saturating_sub(head_len + 32);
    let head: String = trimmed.chars().take(head_len).collect();
    let tail: String = trimmed
        .chars()
        .rev()
        .take(tail_len)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let omitted = total.saturating_sub(head_len + tail_len);
    format!("{head}\n... ({omitted} chars omitted) ...\n{tail}")
}

/// Builds a compact repository map listing top directories, file counts by
/// extension, key manifests, and detected build/test commands.
pub fn build_repo_map(root: &Path, max_files: usize) -> String {
    let mut ext_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut entries: Vec<String> = Vec::new();
    let mut total = 0usize;

    for result in WalkBuilder::new(root).hidden(true).git_ignore(true).build().flatten() {
        let p = result.path();
        if !p.is_file() {
            continue;
        }
        total += 1;
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| format!(".{s}"))
            .unwrap_or_else(|| "(no ext)".into());
        *ext_counts.entry(ext).or_insert(0) += 1;
        if entries.len() < max_files {
            if let Ok(rel) = p.strip_prefix(root) {
                entries.push(rel.to_string_lossy().into_owned());
            }
        }
    }

    let mut out = format!("Repository map for {}\nTotal indexed files: {total}\n", root.display());
    if let Some(v) = detect_project_verifier(root) {
        out.push_str(&format!(
            "Ecosystem: {} | Check: `{}` | Test: `{}`\n",
            v.ecosystem,
            v.check_cmd.join(" "),
            v.test_cmd.join(" ")
        ));
    }
    let mut sorted_ext: Vec<(String, usize)> = ext_counts.into_iter().collect();
    sorted_ext.sort_by(|a, b| b.1.cmp(&a.1));
    out.push_str("Extensions: ");
    out.push_str(
        &sorted_ext
            .iter()
            .take(8)
            .map(|(k, v)| format!("{k}({v})"))
            .collect::<Vec<_>>()
            .join(", "),
    );
    out.push_str("\n\nFiles:\n");
    for rel in entries {
        out.push_str(&format!("  {rel}\n"));
    }
    if total > max_files {
        out.push_str(&format!("  ... (+{} more files)\n", total - max_files));
    }
    out
}

/// Merge conflict hunk detected in source text.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConflictHunk {
    /// 1-based line number of `<<<<<<<`.
    pub start_line: usize,
    /// 1-based line number of `>>>>>>>`.
    pub end_line: usize,
    /// HEAD / current side content.
    pub ours: String,
    /// Incoming side content.
    pub theirs: String,
}

/// Scans `content` for Git merge conflict markers (`<<<<<<<`, `=======`, `>>>>>>>`).
pub fn detect_merge_conflicts(content: &str) -> Vec<ConflictHunk> {
    let mut hunks = Vec::new();
    let mut in_conflict = false;
    let mut after_sep = false;
    let mut start_line = 0usize;
    let mut ours = Vec::new();
    let mut theirs = Vec::new();

    for (idx, line) in content.lines().enumerate() {
        let line_no = idx + 1;
        if line.starts_with("<<<<<<<") {
            in_conflict = true;
            after_sep = false;
            start_line = line_no;
            ours.clear();
            theirs.clear();
        } else if in_conflict && line.starts_with("=======") {
            after_sep = true;
        } else if in_conflict && line.starts_with(">>>>>>>") {
            hunks.push(ConflictHunk {
                start_line,
                end_line: line_no,
                ours: ours.join("\n"),
                theirs: theirs.join("\n"),
            });
            in_conflict = false;
            after_sep = false;
        } else if in_conflict {
            if after_sep {
                theirs.push(line);
            } else {
                ours.push(line);
            }
        }
    }
    hunks
}

/// Returns the staged `git diff --cached` output for `workdir`.
pub fn git_diff_staged(workdir: &Path) -> Result<String, String> {
    run_git(workdir, &["diff", "--cached"])
}

/// Returns the unstaged `git diff` output for `workdir`.
pub fn git_diff_working(workdir: &Path) -> Result<String, String> {
    run_git(workdir, &["diff"])
}

/// Suggests a Conventional Commit message based on changed paths and diff content.
pub fn suggest_conventional_commit(diff: &str) -> String {
    let mut files = Vec::new();
    for line in diff.lines() {
        if let Some(rest) = line.strip_prefix("+++ b/") {
            let trimmed = rest.trim();
            if trimmed != "/dev/null" {
                files.push(trimmed.to_string());
            }
        }
    }
    let only_docs = !files.is_empty() && files.iter().all(|f| f.ends_with(".md") || f.starts_with("docs/"));
    let only_tests = !files.is_empty() && files.iter().all(|f| f.contains("test") || f.contains("spec"));
    let only_ci = !files.is_empty() && files.iter().all(|f| f.starts_with(".github/"));
    let has_fix = diff.to_ascii_lowercase().contains("fix") || diff.to_ascii_lowercase().contains("bug");

    let kind = if only_docs {
        "docs"
    } else if only_tests {
        "test"
    } else if only_ci {
        "ci"
    } else if has_fix {
        "fix"
    } else {
        "feat"
    };

    let scope = files
        .first()
        .and_then(|f| f.split('/').next())
        .filter(|s| !s.is_empty() && !s.contains('.'))
        .map(|s| format!("({s})"))
        .unwrap_or_default();

    let summary = match files.len() {
        0 => "update workspace changes".to_string(),
        1 => format!("update {}", files[0]),
        n => format!("update {n} files"),
    };
    format!("{kind}{scope}: {summary}")
}

/// Heuristic code-review finding extracted from a unified diff.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReviewFinding {
    /// Severity (`high`, `medium`, `info`).
    pub severity: String,
    /// File path when known.
    pub file: String,
    /// Concise description of the finding.
    pub message: String,
}

/// Reviews added lines of a unified diff for common risks: secret leaks,
/// Rust `unwrap()`/`expect()`, debug leftovers, and TODO markers.
pub fn review_diff_findings(diff: &str) -> Vec<ReviewFinding> {
    let mut findings = Vec::new();
    let mut current_file = String::new();
    let secret_re = Regex::new(r"(sk-[A-Za-z0-9_-]{16,}|AKIA[0-9A-Z]{16}|ghp_[A-Za-z0-9_]{20,})").ok();

    for line in diff.lines() {
        if let Some(rest) = line.strip_prefix("+++ b/") {
            current_file = rest.trim().to_string();
            continue;
        }
        let Some(added) = line.strip_prefix('+') else {
            continue;
        };
        if added.starts_with("++") {
            continue;
        }
        if let Some(ref re) = secret_re {
            if re.is_match(added) {
                findings.push(ReviewFinding {
                    severity: "high".into(),
                    file: current_file.clone(),
                    message: "Possible hardcoded secret or token detected".into(),
                });
            }
        }
        if current_file.ends_with(".rs") && (added.contains(".unwrap(") || added.contains(".expect(")) {
            findings.push(ReviewFinding {
                severity: "medium".into(),
                file: current_file.clone(),
                message: "Added unwrap()/expect() in Rust code — prefer proper error handling".into(),
            });
        }
        if added.contains("TODO") || added.contains("FIXME") {
            findings.push(ReviewFinding {
                severity: "info".into(),
                file: current_file.clone(),
                message: format!("Marker left in added line: {}", added.trim().chars().take(80).collect::<String>()),
            });
        }
        if added.contains("console.log(") || added.contains("dbg!(") {
            findings.push(ReviewFinding {
                severity: "info".into(),
                file: current_file.clone(),
                message: "Debug print statement added".into(),
            });
        }
    }
    findings
}

/// Creates a detached temporary `git worktree` for isolated subagent edits.
pub fn create_worktree(repo_root: &Path, worktree_dir: &Path) -> Result<PathBuf, String> {
    if let Some(parent) = worktree_dir.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let dir_str = worktree_dir.to_string_lossy().into_owned();
    run_git(repo_root, &["worktree", "add", "--detach", &dir_str])?;
    Ok(worktree_dir.to_path_buf())
}

/// Removes a previously created `git worktree`.
pub fn remove_worktree(repo_root: &Path, worktree_dir: &Path) -> Result<(), String> {
    let dir_str = worktree_dir.to_string_lossy().into_owned();
    run_git(repo_root, &["worktree", "remove", "--force", &dir_str]).map(|_| ())
}

fn run_git(workdir: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(workdir)
        .args(args)
        .output()
        .map_err(|e| format!("failed to run git: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Returns a readable row preview of a CSV file.
pub fn read_csv_preview(path: &Path, max_rows: usize) -> Result<String, String> {
    let raw = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let lines: Vec<&str> = raw.lines().take(max_rows.max(1)).collect();
    Ok(lines.join("\n"))
}

/// Reads text from a `.gz` archive via the system `gzip -dc` command when available.
pub fn read_gzip_text(path: &Path, max_bytes: usize) -> Result<String, String> {
    let out = Command::new("gzip")
        .args(["-dc"])
        .arg(path)
        .output()
        .map_err(|e| format!("gzip command unavailable: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let slice = &out.stdout[..out.stdout.len().min(max_bytes)];
    Ok(String::from_utf8_lossy(slice).into_owned())
}

/// Extracts printable text from a PDF using `pdftotext` when installed, or a basic ASCII scan fallback.
pub fn read_pdf_text_fallback(path: &Path, max_chars: usize) -> Result<String, String> {
    if let Ok(out) = Command::new("pdftotext").arg(path).arg("-").output() {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            return Ok(text.chars().take(max_chars).collect());
        }
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let mut text = String::new();
    let mut run = String::new();
    for &b in &bytes {
        if b.is_ascii_graphic() || b == b' ' {
            run.push(b as char);
        } else {
            if run.len() >= 6 {
                text.push_str(&run);
                text.push('\n');
                if text.len() >= max_chars {
                    break;
                }
            }
            run.clear();
        }
    }
    Ok(text.chars().take(max_chars).collect())
}

/// Inspects a SQLite file header (`SQLite format 3\0`) and extracts page size & encoding summary.
pub fn inspect_sqlite_header(path: &Path) -> Result<String, String> {
    let data = std::fs::read(path).map_err(|e| e.to_string())?;
    if data.len() < 100 || !data.starts_with(b"SQLite format 3\0") {
        return Err("not a valid SQLite 3 database header".into());
    }
    let raw_page_size = u16::from_be_bytes([data[16], data[17]]);
    let page_size = if raw_page_size == 1 {
        65536u32
    } else {
        raw_page_size as u32
    };
    let page_count = u32::from_be_bytes([data[28], data[29], data[30], data[31]]);
    let encoding = u32::from_be_bytes([data[56], data[57], data[58], data[59]]);
    let enc_label = match encoding {
        1 => "UTF-8",
        2 => "UTF-16le",
        3 => "UTF-16be",
        _ => "unknown",
    };
    Ok(format!(
        "SQLite 3 DB | page_size={page_size} bytes | pages={page_count} | encoding={enc_label} | file_size={} bytes",
        data.len()
    ))
}

/// Lists relative workspace file paths while respecting `.gitignore` and skipping `.git`, `target`, and `node_modules`.
pub fn walk_workspace_files(workdir: &Path, limit: usize) -> Vec<String> {
    let mut files = Vec::new();
    let cap = limit.max(1);
    for entry in WalkBuilder::new(workdir)
        .hidden(false)
        .git_ignore(true)
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            name != ".git" && name != "target" && name != "node_modules"
        })
        .build()
        .flatten()
    {
        if !entry.file_type().is_some_and(|ft| ft.is_file()) {
            continue;
        }
        if let Ok(rel) = entry.path().strip_prefix(workdir) {
            let s = rel.to_string_lossy().replace('\\', "/");
            if !s.is_empty() {
                files.push(s);
                if files.len() >= cap {
                    break;
                }
            }
        }
    }
    files.sort();
    files
}

