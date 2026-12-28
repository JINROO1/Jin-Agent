//! Extended CLI subcommands: `doctor`, `stats`, `commit`, `review`, `mcp`,
//! `self-update`, `watch`, `remote`, `repo-map`, `completions`, and `auth`.

use anyhow::{bail, Result};
use jin_core::{
    build_repo_map, detect_merge_conflicts, detect_project_verifier, git_diff_staged,
    git_diff_working, is_termux, review_diff_findings, suggest_conventional_commit, JinConfig,
    SessionManager, ToolRegistry, UsageStats,
};
use jin_ext::{load_mcp_configs, serve_mcp_stdio, McpClient, McpExposureMode, McpServerConfig};
use jin_security::{BudgetLedger, KeyringStore};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

/// Generates shell completion scripts without extra compile-heavy dependencies.
pub fn generate_completions(shell: &str) -> Result<String> {
    let cmds = "server client sessions tools providers extensions skills login auth doctor stats commit review mcp watch repo-map remote self-update completions bansos";
    let flags = "-p --print --mode -c --continue -s --session --no-session --name --fork --provider --model --profile --tools --max-iterations --thinking --theme --config --output-schema -h --help -V --version";
    let script = match shell.to_ascii_lowercase().as_str() {
        "bash" => format!(
            "_jin_completions() {{\n  local cur=\"${{COMP_WORDS[COMP_CWORD]}}\"\n  if [[ \"$cur\" == -* ]]; then\n    COMPREPLY=( $(compgen -W \"{flags}\" -- \"$cur\") )\n  else\n    COMPREPLY=( $(compgen -W \"{cmds}\" -- \"$cur\") )\n  fi\n}}\ncomplete -F _jin_completions jin\n"
        ),
        "zsh" => format!(
            "#compdef jin\n_jin() {{\n  local -a cmds flags\n  cmds=({})\n  flags=({})\n  if [[ $PREFIX == -* ]]; then\n    _describe 'flag' flags\n  else\n    _describe 'command' cmds\n  fi\n}}\n_jin \"$@\"\n",
            cmds, flags
        ),
        "fish" => {
            let mut out = String::new();
            for c in cmds.split_whitespace() {
                out.push_str(&format!("complete -c jin -f -n '__fish_use_subcommand' -a '{c}'\n"));
            }
            for f in flags.split_whitespace() {
                if let Some(long) = f.strip_prefix("--") {
                    out.push_str(&format!("complete -c jin -l '{long}'\n"));
                }
            }
            out
        }
        "powershell" | "pwsh" => format!(
            "Register-ArgumentCompleter -Native -CommandName jin -ScriptBlock {{\n  param($wordToComplete, $commandAst, $cursorPosition)\n  $items = '{cmds} {flags}'.Split(' ')\n  $items | Where-Object {{ $_ -like \"$wordToComplete*\" }} | ForEach-Object {{ [System.Management.Automation.CompletionResult]::new($_, $_, 'ParameterValue', $_) }}\n}}\n"
        ),
        other => bail!("unsupported shell '{other}' (expected bash|zsh|fish|powershell)"),
    };
    Ok(script)
}

/// Diagnoses environment health and optionally creates missing directories/config with `--fix`.
pub fn run_doctor(cfg: &JinConfig, config_path: &Path, fix: bool) -> Result<()> {
    let home = JinConfig::default_home_dir();
    let dirs = [
        home.clone(),
        JinConfig::default_sessions_dir(),
        JinConfig::default_memory_dir(),
        JinConfig::default_skills_dir(),
        JinConfig::default_extensions_dir(),
    ];
    println!("Jin Agent Doctor (v{})", env!("CARGO_PKG_VERSION"));
    println!("  OS/Env:           {} | Termux: {}", std::env::consts::OS, is_termux());
    println!("  Keyring backend:  {}", KeyringStore::detected_backend());
    println!("  Config path:      {} (schema v{})", config_path.display(), cfg.schema_version);
    println!("  Active provider:  {} / {}", cfg.default_provider, cfg.default_model);
    if !cfg.fallback_providers.is_empty() {
        println!("  Fallbacks:        {}", cfg.fallback_providers.join(", "));
    }

    for d in &dirs {
        if d.is_dir() {
            println!("  [OK] dir:         {}", d.display());
        } else if fix {
            std::fs::create_dir_all(d)?;
            println!("  [FIXED] created:  {}", d.display());
        } else {
            println!("  [WARN] missing:   {} (run with --fix)", d.display());
        }
    }

    if !config_path.exists() && fix {
        cfg.save_to(config_path)?;
        println!("  [FIXED] wrote:    {}", config_path.display());
    }

    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    if let Some(v) = detect_project_verifier(&cwd) {
        println!(
            "  [OK] project:     {} (check: `{}`, test: `{}`)",
            v.ecosystem,
            v.check_cmd.join(" "),
            v.test_cmd.join(" ")
        );
    }
    for bin in ["git", "curl", "ssh"] {
        let ok = Command::new(bin).arg("--version").output().is_ok();
        println!("  [{}] tool:       {bin}", if ok { "OK" } else { "WARN" });
    }
    if is_termux() {
        for bin in ["termux-clipboard-set", "termux-notification", "termux-wake-lock"] {
            let ok = Command::new(bin).arg("--help").output().is_ok();
            println!("  [{}] termux:     {bin}", if ok { "OK" } else { "INFO" });
        }
    }
    Ok(())
}

/// Prints 100% local usage statistics computed from saved sessions.
pub fn run_stats(reset: bool) -> Result<()> {
    let home = JinConfig::default_home_dir();
    let stats_path = home.join("stats.json");
    if reset {
        std::fs::create_dir_all(&home)?;
        let now_unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        std::fs::write(&stats_path, serde_json::to_string_pretty(&json!({ "reset_at_unix": now_unix }))?)?;
        println!("Reset local stats baseline at {}", stats_path.display());
        return Ok(());
    }
    let reset_at_unix: Option<i64> = if stats_path.exists() {
        std::fs::read_to_string(&stats_path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
            .and_then(|v| v.get("reset_at_unix").and_then(Value::as_i64))
    } else {
        None
    };
    let mgr = SessionManager::new(JinConfig::default_sessions_dir());
    let mut sessions = mgr.list_all().unwrap_or_default();
    if let Some(cutoff) = reset_at_unix {
        sessions.retain(|s| s.updated_at.timestamp() >= cutoff);
    }
    let stats = UsageStats::from_sessions(&sessions);
    let ledger = BudgetLedger::load_from(&home.join("budget_ledger.json"));
    println!("Jin Agent Local Usage Stats (100% offline)");
    if reset_at_unix.is_some() {
        println!("  Baseline:         since last --reset");
    }
    println!("  Sessions:         {}", stats.sessions);
    println!("  Messages:         {}", stats.messages);
    println!("  Est. tokens:      {}", stats.estimated_tokens);
    println!("  Est. cost (blended $3/1M): ${:.4}", stats.estimated_usd());
    println!("  Budget spent:     today ${:.4} | month ${:.4}", ledger.spent_today(), ledger.spent_this_month());
    println!("  Tool calls:       {} (errors: {})", stats.tool_calls, stats.tool_errors);
    if !stats.tool_breakdown.is_empty() {
        println!("  Top tools:");
        let mut items: Vec<_> = stats.tool_breakdown.iter().collect();
        items.sort_by(|a, b| b.1.cmp(a.1));
        for (tool, count) in items.into_iter().take(10) {
            println!("    {:<20} {count}", tool);
        }
    }
    Ok(())
}

/// Suggests (or applies with `--apply`) a Conventional Commit message from the current git diff.
pub fn run_commit_helper(apply: bool) -> Result<()> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let staged = git_diff_staged(&cwd).unwrap_or_default();
    let diff = if staged.trim().is_empty() {
        git_diff_working(&cwd).unwrap_or_default()
    } else {
        staged
    };
    if diff.trim().is_empty() {
        println!("No staged or working-tree changes found.");
        return Ok(());
    }
    let msg = suggest_conventional_commit(&diff);
    println!("Suggested commit: {msg}");
    if apply {
        let status = Command::new("git")
            .args(["commit", "-m", &msg])
            .current_dir(&cwd)
            .status()?;
        if !status.success() {
            bail!("git commit failed (stage files first with `git add`)");
        }
    }
    Ok(())
}

/// Audits the current git diff for secrets, merge conflicts, unwrap/expect, and TODOs.
pub fn run_review() -> Result<()> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let staged = git_diff_staged(&cwd).unwrap_or_default();
    let working = git_diff_working(&cwd).unwrap_or_default();
    let diff = format!("{staged}\n{working}");
    if diff.trim().is_empty() {
        println!("No diff changes to review.");
        return Ok(());
    }
    let conflicts = detect_merge_conflicts(&diff);
    if !conflicts.is_empty() {
        println!("Merge conflicts detected: {}", conflicts.len());
    }
    let findings = review_diff_findings(&diff);
    if findings.is_empty() && conflicts.is_empty() {
        println!("Clean diff — no issues detected.");
        return Ok(());
    }
    for f in findings {
        println!("[{}] {}: {}", f.severity.to_ascii_uppercase(), f.file, f.message);
    }
    Ok(())
}

/// Manages `mcp.json` (`list`, `add`, `remove`, `test`) or starts Jin as a stdio MCP server (`serve`).
pub async fn run_mcp_command(
    action: &str,
    name: Option<&str>,
    target: Option<&str>,
    mcp_path: &Path,
    tools: Arc<ToolRegistry>,
) -> Result<()> {
    if action == "serve" {
        let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        serve_mcp_stdio(tools, cwd)
            .await
            .map_err(|e| anyhow::anyhow!(e))?;
        return Ok(());
    }

    let mut servers: Vec<McpServerConfig> = if mcp_path.exists() {
        load_mcp_configs(mcp_path).map_err(|e| anyhow::anyhow!("failed to parse {}: {e}", mcp_path.display()))?
    } else {
        Vec::new()
    };

    fn server_name(srv: &McpServerConfig) -> &str {
        match srv {
            McpServerConfig::Stdio { name, .. } | McpServerConfig::Http { name, .. } => name.as_str(),
        }
    }

    let save_servers = |list: &[McpServerConfig]| -> Result<()> {
        if let Some(parent) = mcp_path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let payload = json!({ "servers": list });
        std::fs::write(mcp_path, serde_json::to_string_pretty(&payload)?)?;
        Ok(())
    };

    match action {
        "list" => {
            if servers.is_empty() {
                println!("No MCP servers configured in {}", mcp_path.display());
            } else {
                println!("Configured MCP servers ({}):", servers.len());
                for srv in &servers {
                    match srv {
                        McpServerConfig::Http { name, url, .. } => println!("  {:<20} http   {url}", name),
                        McpServerConfig::Stdio { name, command, args, .. } => {
                            let joined = if args.is_empty() { command.clone() } else { format!("{command} {}", args.join(" ")) };
                            println!("  {:<20} stdio  {joined}", name);
                        }
                    }
                }
            }
        }
        "add" => {
            let (Some(n), Some(t)) = (name, target) else {
                bail!("usage: jin mcp add <name> <url-or-command>");
            };
            let entry = if t.starts_with("http://") || t.starts_with("https://") {
                McpServerConfig::Http {
                    name: n.to_string(),
                    url: t.to_string(),
                    auth_token: None,
                    exposure: McpExposureMode::Direct,
                }
            } else {
                let mut parts = t.split_whitespace();
                let command = parts.next().unwrap_or(t).to_string();
                let args: Vec<String> = parts.map(ToString::to_string).collect();
                McpServerConfig::Stdio {
                    name: n.to_string(),
                    command,
                    args,
                    exposure: McpExposureMode::Direct,
                }
            };
            servers.retain(|s| server_name(s) != n);
            servers.push(entry);
            save_servers(&servers)?;
            println!("Added MCP server '{n}' to {}", mcp_path.display());
        }
        "remove" => {
            let Some(n) = name else {
                bail!("usage: jin mcp remove <name>");
            };
            let before = servers.len();
            servers.retain(|s| server_name(s) != n);
            if servers.len() < before {
                save_servers(&servers)?;
                println!("Removed MCP server '{n}'");
            } else {
                println!("MCP server '{n}' not found");
            }
        }
        "test" => {
            if servers.is_empty() {
                println!("No MCP servers configured in {}", mcp_path.display());
                return Ok(());
            }
            println!("Testing {} MCP server(s) from {}...", servers.len(), mcp_path.display());
            let mut failed = 0usize;
            for srv in servers {
                let label = server_name(&srv).to_string();
                match McpClient::connect(srv).await {
                    Ok(client) => match client.initialize().await {
                        Ok(_) => match client.list_tools().await {
                            Ok(list) => println!("  [OK]   {label}: connected ({} tool(s))", list.len()),
                            Err(e) => {
                                failed += 1;
                                println!("  [FAIL] {label}: tools/list failed: {e}");
                            }
                        },
                        Err(e) => {
                            failed += 1;
                            println!("  [FAIL] {label}: initialize failed: {e}");
                        }
                    },
                    Err(e) => {
                        failed += 1;
                        println!("  [FAIL] {label}: connect failed: {e}");
                    }
                }
            }
            if failed > 0 {
                bail!("{failed} MCP server check(s) failed");
            }
        }
        other => bail!("unknown mcp action '{other}' (expected list|add|remove|test|serve)"),
    }
    Ok(())
}

/// Checks GitHub Releases for a newer Jin Agent version and optionally prints upgrade instructions.
pub async fn run_self_update(check_only: bool) -> Result<()> {
    let current = env!("CARGO_PKG_VERSION");
    let client = jin_core::build_http_client(None, 12).map_err(|e| anyhow::anyhow!(e))?;
    let resp = client
        .get("https://api.github.com/repos/JINROO1/Jin-Agent/releases/latest")
        .header("User-Agent", "jin-agent-cli")
        .send()
        .await;
    match resp {
        Ok(r) if r.status().is_success() => {
            let body: Value = r.json().await.unwrap_or_default();
            let latest = body.get("tag_name").and_then(Value::as_str).unwrap_or("unknown");
            println!("Current version: v{current}");
            println!("Latest release:  {latest}");
            if check_only {
                return Ok(());
            }
            if latest.trim_start_matches('v') == current {
                println!("You are already running the latest version.");
            } else {
                println!("Upgrade with:");
                println!("  curl -fsSL https://raw.githubusercontent.com/JINROO1/Jin-Agent/main/install.sh | bash");
            }
        }
        Ok(r) => {
            println!("Current version: v{current} (release lookup returned HTTP {})", r.status());
        }
        Err(e) => {
            println!("Current version: v{current} (offline or unreachable: {e})");
        }
    }
    Ok(())
}

/// Watches repository source files for newly added `TODO:` or `FIXME:` markers.
pub async fn run_watch(interval_secs: u64) -> Result<()> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let interval = Duration::from_secs(interval_secs.max(1));
    println!("Watching {} for new TODO:/FIXME: comments every {}s (Ctrl+C to stop)...", cwd.display(), interval.as_secs());
    let mut seen: BTreeMap<String, usize> = scan_todo_counts(&cwd);
    loop {
        tokio::time::sleep(interval).await;
        let current = scan_todo_counts(&cwd);
        for (file, count) in &current {
            let prev = seen.get(file).copied().unwrap_or(0);
            if *count > prev {
                println!("[watch] {file}: {} new TODO/FIXME marker(s) (total {count})", count - prev);
            }
        }
        seen = current;
    }
}

fn scan_todo_counts(root: &Path) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    scan_todo_counts_recursive(root, root, &mut counts);
    counts
}

fn scan_todo_counts_recursive(root: &Path, dir: &Path, counts: &mut BTreeMap<String, usize>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_symlink() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name == "target" || name == "node_modules" {
            continue;
        }
        let p = entry.path();
        if ft.is_dir() {
            scan_todo_counts_recursive(root, &p, counts);
        } else if ft.is_file() {
            if let Ok(text) = std::fs::read_to_string(&p) {
                let hits = text
                    .lines()
                    .filter(|l| l.contains("TODO:") || l.contains("FIXME:"))
                    .count();
                if hits > 0 {
                    let rel = p
                        .strip_prefix(root)
                        .unwrap_or(&p)
                        .to_string_lossy()
                        .into_owned();
                    counts.insert(rel, hits);
                }
            }
        }
    }
}

/// Executes a remote command on `host` over SSH.
pub fn run_remote_ssh(host: &str, command: &str) -> Result<()> {
    let status = Command::new("ssh").args([host, command]).status()?;
    if !status.success() {
        bail!("ssh command exited with status {status}");
    }
    Ok(())
}

/// Prints a compact repository map for the current directory.
pub fn run_repo_map(max_files: usize) {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    print!("{}", build_repo_map(&cwd, max_files));
}
