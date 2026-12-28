//! MCP stdio server (`jin mcp serve`), extension source installer, and
//! WASM plugin manifest/magic-byte validation.

use jin_core::{ToolContext, ToolRegistry};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

/// Metadata manifest describing a sandboxed WebAssembly plugin bundle.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WasmPluginManifest {
    /// Plugin identifier.
    pub name: String,
    /// Semantic version string.
    pub version: String,
    /// Relative path to `.wasm` module inside the plugin directory.
    pub module: String,
    /// Declared capability permissions (`fs:read`, `net`, etc.).
    #[serde(default)]
    pub capabilities: Vec<String>,
}

/// Validates that `bytes` begin with the WebAssembly binary header (`\0asm\x01\0\0\0`).
pub fn validate_wasm_module_bytes(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() < 8 {
        return Err("WASM module is smaller than 8-byte header".into());
    }
    if &bytes[..4] != b"\0asm" {
        return Err("missing WASM magic bytes (\\0asm)".into());
    }
    if &bytes[4..8] != [1, 0, 0, 0] {
        return Err(format!("unsupported WASM binary version: {:?}", &bytes[4..8]));
    }
    Ok(())
}

fn sanitize_extension_slug(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains(['/', '\\', '\0'])
        || trimmed.contains("..")
    {
        return Err(format!("invalid extension directory name '{raw}'"));
    }
    Ok(trimmed.to_string())
}

/// Installs an extension from a local path or git repository URL into `extensions_dir`.
/// Returns the destination directory path.
pub fn install_extension_source(source: &str, extensions_dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(extensions_dir).map_err(|e| e.to_string())?;
    let trimmed = source.trim();
    if trimmed.is_empty() {
        return Err("extension source cannot be empty".into());
    }
    if let Some(dest) = crate::bansos::install_builtin_extension(trimmed, extensions_dir)? {
        return Ok(dest);
    }
    let src_path = Path::new(trimmed);
    if src_path.exists() {
        let raw_name = src_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "extension".into());
        let name = sanitize_extension_slug(&raw_name)?;
        let dest = extensions_dir.join(&name);
        if dest.parent() != Some(extensions_dir) {
            return Err("extension destination escapes extensions directory".into());
        }
        if dest.exists() {
            std::fs::remove_dir_all(&dest).map_err(|e| e.to_string())?;
        }
        copy_dir_recursive(src_path, &dest).map_err(|e| e.to_string())?;
        return Ok(dest);
    }
    if trimmed.starts_with("https://") || trimmed.starts_with("git@") {
        let raw_slug = trimmed
            .trim_end_matches('/')
            .trim_end_matches(".git")
            .rsplit(['/', ':'])
            .next()
            .unwrap_or("extension");
        let slug = sanitize_extension_slug(raw_slug)?;
        let dest = extensions_dir.join(&slug);
        if dest.parent() != Some(extensions_dir) {
            return Err("extension destination escapes extensions directory".into());
        }
        if dest.exists() {
            return Err(format!("extension directory already exists: {}", dest.display()));
        }
        let status = Command::new("git")
            .args(["clone", "--depth", "1", trimmed])
            .arg(&dest)
            .status()
            .map_err(|e| format!("failed to run git clone: {e}"))?;
        if !status.success() {
            return Err(format!("git clone failed for '{trimmed}'"));
        }
        return Ok(dest);
    }
    Err(format!("unsupported extension source '{trimmed}' (expected local dir or https:// / git@ URL)"))
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            continue;
        }
        let p = entry.path();
        let target = dst.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_recursive(&p, &target)?;
        } else if file_type.is_file() {
            std::fs::copy(&p, &target)?;
        }
    }
    Ok(())
}

/// Runs a JSON-RPC 2.0 MCP server over stdin/stdout exposing registered `ToolRegistry` tools,
/// enforcing [`jin_security::CapabilityGate`] and [`jin_security::SecretRedactor`].
pub async fn serve_mcp_stdio(tools: Arc<ToolRegistry>, workdir: PathBuf) -> Result<(), String> {
    let gate = Arc::new(jin_security::CapabilityGate::new().map_err(|e| e.to_string())?);
    serve_mcp_stdio_with_gate(tools, workdir, gate).await
}

/// Runs a JSON-RPC 2.0 MCP server over async stdin/stdout using the supplied capability gate.
pub async fn serve_mcp_stdio_with_gate(
    tools: Arc<ToolRegistry>,
    workdir: PathBuf,
    gate: Arc<jin_security::CapabilityGate>,
) -> Result<(), String> {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut stdout = tokio::io::stdout();
    let redactor = jin_security::SecretRedactor::new();
    while let Some(line) = lines.next_line().await.map_err(|e| e.to_string())? {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(req) = serde_json::from_str::<Value>(trimmed) else {
            let err_resp = json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": { "code": -32700, "message": "Parse error" }
            });
            let out = format!("{err_resp}\n");
            stdout.write_all(out.as_bytes()).await.map_err(|e| e.to_string())?;
            stdout.flush().await.map_err(|e| e.to_string())?;
            continue;
        };
        let id = req.get("id").cloned().unwrap_or(Value::Null);
        let method = req.get("method").and_then(Value::as_str).unwrap_or("");
        let resp = match method {
            "initialize" => json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": "2024-11-05",
                    "serverInfo": { "name": "jin-agent", "version": env!("CARGO_PKG_VERSION") },
                    "capabilities": { "tools": {} }
                }
            }),
            "notifications/initialized" => continue,
            "tools/list" => {
                let items: Vec<Value> = tools
                    .active_schemas()
                    .into_iter()
                    .map(|s| {
                        json!({
                            "name": s.name,
                            "description": s.description,
                            "inputSchema": s.parameters
                        })
                    })
                    .collect();
                json!({ "jsonrpc": "2.0", "id": id, "result": { "tools": items } })
            }
            "tools/call" => {
                let params = req.get("params").cloned().unwrap_or_else(|| json!({}));
                let name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let args = params
                    .get("arguments")
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "{}".to_string());
                if let Err(sec_err) = gate.check(name, &args) {
                    json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {
                            "content": [{ "type": "text", "text": format!("Security policy blocked '{name}': {sec_err}") }],
                            "isError": true
                        }
                    })
                } else {
                    let ctx = ToolContext {
                        workdir: workdir.clone(),
                        session_id: None,
                        ask_handler: None,
                        progress_tx: None,
                    };
                    match tools.execute(name, &args, &ctx).await {
                        Ok(res) => json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": {
                                "content": [{ "type": "text", "text": redactor.redact(&res.output) }],
                                "isError": false
                            }
                        }),
                        Err(e) => json!({
                            "jsonrpc": "2.0",
                            "id": id,
                            "result": {
                                "content": [{ "type": "text", "text": redactor.redact(&e.to_string()) }],
                                "isError": true
                            }
                        }),
                    }
                }
            }
            "ping" => json!({ "jsonrpc": "2.0", "id": id, "result": {} }),
            other => json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": -32601, "message": format!("Method not found: {other}") }
            }),
        };
        let encoded = format!("{resp}\n");
        stdout.write_all(encoded.as_bytes()).await.map_err(|e| e.to_string())?;
        stdout.flush().await.map_err(|e| e.to_string())?;
    }
    Ok(())
}
