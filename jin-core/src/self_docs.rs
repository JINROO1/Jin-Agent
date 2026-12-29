//! Embedded self-documentation compiled directly into the Jin Agent binary.
//!
//! Enables the agent (via the built-in `self_docs` tool) and users (via `jin docs`)
//! to inspect the exact extension schema, WASM plugin ABI, custom themes/panels,
//! CLI flags, and TUI guides completely offline.

use crate::error::CoreError;
use crate::tools::{Tool, ToolContext, ToolResult};
use async_trait::async_trait;
use serde_json::{json, Value};

/// Metadata and contents of an embedded documentation file.
#[derive(Debug, Clone, Copy)]
pub struct EmbeddedDoc {
    /// Canonical relative repository path (e.g. `docs/EXTENSION_GUIDE.md`).
    pub path: &'static str,
    /// Short alias accepted by `read` / `jin docs`.
    pub alias: &'static str,
    /// Human-readable title.
    pub title: &'static str,
    /// Full Markdown body embedded at compile time.
    pub content: &'static str,
}

/// All documentation files compiled into the binary.
pub const EMBEDDED_DOCS: &[EmbeddedDoc] = &[
    EmbeddedDoc {
        path: "README.md",
        alias: "readme",
        title: "Jin Agent Overview",
        content: include_str!("../../README.md"),
    },
    EmbeddedDoc {
        path: "docs/EXTENSION_GUIDE.md",
        alias: "extension",
        title: "Extension, WASM, Theme, Panel, Skill & MCP Guide",
        content: include_str!("../../docs/EXTENSION_GUIDE.md"),
    },
    EmbeddedDoc {
        path: "docs/USER_GUIDE.md",
        alias: "user",
        title: "User Guide (CLI, TUI, Providers, Agents, Termux)",
        content: include_str!("../../docs/USER_GUIDE.md"),
    },
    EmbeddedDoc {
        path: "docs/TUI_DESIGN.md",
        alias: "tui",
        title: "Neo-Terminal TUI Design (Themes, 23 Modals, i18n)",
        content: include_str!("../../docs/TUI_DESIGN.md"),
    },
    EmbeddedDoc {
        path: "docs/ARCHITECTURE.md",
        alias: "architecture",
        title: "Dual-Host Architecture (Shared Core, Terminal & Desktop)",
        content: include_str!("../../docs/ARCHITECTURE.md"),
    },
    EmbeddedDoc {
        path: "docs/DESKTOP_DESIGN.md",
        alias: "desktop",
        title: "Jin Desktop Design (Pure Rust, Live Preview, Desktop Extensions)",
        content: include_str!("../../docs/DESKTOP_DESIGN.md"),
    },
];

/// Returns all embedded documentation entries.
pub fn list_embedded_docs() -> &'static [EmbeddedDoc] {
    EMBEDDED_DOCS
}

/// Finds an embedded document by canonical path, filename, or short alias (case-insensitive).
pub fn get_embedded_doc(key: &str) -> Option<&'static EmbeddedDoc> {
    let q = key.trim().to_ascii_lowercase();
    if q.is_empty() {
        return None;
    }
    EMBEDDED_DOCS.iter().find(|d| {
        let p = d.path.to_ascii_lowercase();
        let fname = p.rsplit('/').next().unwrap_or(&p);
        p == q
            || fname == q
            || d.alias == q
            || (q == "extensions" && d.alias == "extension")
            || (q == "guide" && d.alias == "user")
            || (q == "wasm" && d.alias == "extension")
            || (q == "arch" && d.alias == "architecture")
            || (q == "tauri" && d.alias == "desktop")
    })
}

/// Searches all embedded documentation lines case-insensitively and returns matching snippets.
pub fn search_embedded_docs(query: &str, max_hits: usize) -> Vec<(String, usize, String)> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let mut hits = Vec::new();
    for doc in EMBEDDED_DOCS {
        for (idx, line) in doc.content.lines().enumerate() {
            if line.to_ascii_lowercase().contains(&q) {
                hits.push((doc.path.to_string(), idx + 1, line.to_string()));
                if hits.len() >= max_hits {
                    return hits;
                }
            }
        }
    }
    hits
}

/// Built-in `self_docs` tool giving Jin offline access to its own embedded documentation.
pub struct SelfDocsTool;

#[async_trait]
impl Tool for SelfDocsTool {
    fn name(&self) -> &str {
        "self_docs"
    }

    fn description(&self) -> &str {
        "Read or search Jin Agent's own embedded documentation (README, ARCHITECTURE, DESKTOP_DESIGN, EXTENSION_GUIDE with WASM/themes/panels/MCP/skills schemas, USER_GUIDE, TUI_DESIGN). Always consult this before creating an extension, plugin, theme, panel, or skill for Jin."
    }

    fn schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "action": {
                    "type": "string",
                    "enum": ["list", "read", "search"],
                    "description": "Operation to perform: list docs, read a doc, or search across all embedded docs."
                },
                "doc": {
                    "type": "string",
                    "description": "Doc alias or path for action='read' (readme, architecture, desktop, extension, user, tui, or docs/EXTENSION_GUIDE.md)."
                },
                "query": {
                    "type": "string",
                    "description": "Search term for action='search'."
                }
            },
            "required": ["action"]
        })
    }

    fn is_essential(&self) -> bool {
        true
    }

    async fn execute(&self, args_json: &str, _ctx: &ToolContext) -> Result<ToolResult, CoreError> {
        let parsed: Value = if args_json.trim().is_empty() {
            json!({ "action": "list" })
        } else {
            serde_json::from_str(args_json).map_err(|e| CoreError::Tool {
                tool: "self_docs".into(),
                message: format!("invalid JSON arguments: {e}"),
            })?
        };
        let action = parsed
            .get("action")
            .and_then(|v| v.as_str())
            .unwrap_or("list")
            .trim()
            .to_ascii_lowercase();

        match action.as_str() {
            "list" => {
                let mut out = String::from("Embedded Jin Agent documentation:\n");
                for d in EMBEDDED_DOCS {
                    out.push_str(&format!(
                        "- {} (alias: {}) — {} [{} bytes]\n",
                        d.path,
                        d.alias,
                        d.title,
                        d.content.len()
                    ));
                }
                Ok(ToolResult::text(out))
            }
            "read" => {
                let target = parsed
                    .get("doc")
                    .and_then(|v| v.as_str())
                    .unwrap_or("extension");
                let Some(doc) = get_embedded_doc(target) else {
                    return Err(CoreError::Tool {
                        tool: "self_docs".into(),
                        message: format!(
                            "unknown embedded doc '{target}'. Available: readme, architecture, desktop, extension, user, tui"
                        ),
                    });
                };
                Ok(ToolResult::text(format!(
                    "# Embedded Document: {}\n\n{}",
                    doc.path, doc.content
                )))
            }
            "search" => {
                let query = parsed
                    .get("query")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim();
                if query.is_empty() {
                    return Err(CoreError::Tool {
                        tool: "self_docs".into(),
                        message: "missing required 'query' parameter for action='search'".into(),
                    });
                }
                let hits = search_embedded_docs(query, 40);
                if hits.is_empty() {
                    return Ok(ToolResult::text(format!(
                        "No embedded documentation lines matched '{query}'."
                    )));
                }
                let mut out = format!("Matches for '{query}' ({}):\n", hits.len());
                for (path, line_no, text) in hits {
                    out.push_str(&format!("{path}:{line_no}: {text}\n"));
                }
                Ok(ToolResult::text(out))
            }
            other => Err(CoreError::Tool {
                tool: "self_docs".into(),
                message: format!("unknown action '{other}' (expected list|read|search)"),
            }),
        }
    }
}

/// Builds an instruction prompt for creating a Jin extension via `/create extension <prompt>`,
/// directing the agent to consult all relevant embedded `self_docs` first.
pub fn build_create_extension_prompt(
    user_prompt: &str,
    extensions_dir: &std::path::Path,
) -> String {
    let ext_dir = extensions_dir.display();
    let req = user_prompt.trim();
    format!(
        "Create a Jin Agent extension for the request below.\n\n\
        MANDATORY FIRST STEP — CONSULT EMBEDDED DOCUMENTATION:\n\
        Before writing any files, invoke the `self_docs` tool to read the full official Jin documentation:\n\
        1. `self_docs` with `{{\"action\": \"read\", \"doc\": \"extension\"}}` (`docs/EXTENSION_GUIDE.md`: full `extension.toml` schema, `[ui]`, `[[widgets]]`, `[[commands]]`, `[[touch_buttons]]`, `[[keybindings]]`, `[[themes]]`, `[[panels]]`, `[[tools]]`, `[[providers]]`, sandboxed WASM ABI, `SKILL.md`, trust lifecycle).\n\
        2. `self_docs` with `{{\"action\": \"read\", \"doc\": \"tui\"}}` (`docs/TUI_DESIGN.md`: TUI layout slots, 23 modal keys, live i18n, rendering architecture) — essential whenever customizing any TUI element.\n\
        3. `self_docs` with `{{\"action\": \"read\", \"doc\": \"user\"}}` (`docs/USER_GUIDE.md`: `/ext`, `/ext refresh`, `/ext panel`, `/theme`, CLI commands) or `{{\"action\": \"search\", \"query\": \"...\"}}` if you need specific reference checks.\n\n\
        TARGET LOCATION & STRICT MINIMAL-SCOPE PLACEMENT RULES:\n\
        - **Never mix Terminal UI and Desktop UI extensions:**\n\
          * Terminal UI extensions (`target = \"tui\"`: `[ui]`, `[[widgets]]`, `[[commands]]`, `[[touch_buttons]]`, `[[keybindings]]`, `[[themes]]`, `[[panels]]`) belong in `{ext_dir}/<extension-slug>/extension.toml`.\n\
          * Desktop UI extensions (`target = \"desktop\"`: `[desktop]`, `css_vars`, `[[desktop.dock_panels]]`, `[[desktop.toolbar_actions]]`) belong in `~/.jin/agent/desktop-extensions/<extension-slug>/extension.toml` (consult `self_docs` `doc=\"desktop\"` and `doc=\"architecture\"` first!).\n\
          * Functional-only extensions (`[[tools]]`, `[[providers]]`) default to `target = \"both\"` and work on both hosts.\n\
        - Never scatter files elsewhere or modify Jin's source code.\n\
        - Optionally inspect `{ext_dir}` first to avoid name collisions with existing extensions.\n\
        - **Minimal scope — emit ONLY the manifest section(s) the user actually asked for.** Do NOT add unrequested `[ui]` overrides, `[[widgets]]`, `[[commands]]`, `[[panels]]`, `[[tools]]`, `[[touch_buttons]]`, or `[[keybindings]]`.\n\
        - Placement map by request type:\n\
          * **Theme / color palette** -> ONLY `[[themes]]` (`name`, optional `description`, hex colors). Trusted themes automatically appear **inside `/theme` right alongside the 29 built-in themes** (`29 + N` total) with color swatches, `[ext]` badge, live preview, `Enter` to apply/persist, and `Esc` to revert. Do NOT create extra slash commands, widgets, panels, or `[ui]` overrides for a theme request.\n\
          * **Tool / capability** -> `[[tools]]` (plus optional `plugin.wasm` using the pure-Rust WASM MVP ABI documented in `docs/EXTENSION_GUIDE.md`).\n\
          * **Slash command** -> `[[commands]]` (`output_mode`: `note|toast|panel|prompt`).\n\
          * **UI widget / status item** -> `[[widgets]]` (`slot`: `header|sidebar|welcome|footer|status_bar`; template vars: `{{provider}}`, `{{model}}`, `{{branch}}`, `{{tokens}}`, `{{workdir}}`, `{{theme}}`, `{{lang}}`).\n\
          * **Interactive modal panel** -> `[[panels]]` (opened via `/ext panel <id>`).\n\
          * **Custom LLM provider** -> `[[providers]]` (shown in `/provider` and `jin providers`).\n\
          * **Global shortcut / keybinding** -> `[[keybindings]]` (registered in `/help`).\n\
          * **Touch-bar button** -> `[[touch_buttons]]`.\n\
          * **Chrome / layout / modal title overrides** -> `[ui]` (with the 23 canonical keys under `[ui.modal_title_overrides]`) ONLY when explicitly requested.\n\
          * **Prompt-only workflow instructions** -> `SKILL.md` under `~/.jin/agent/skills/<skill-name>/SKILL.md` (not `extension.toml`).\n\
        - Validate generated TOML/files before finishing, then report the exact file path(s), where the new item appears (e.g., `/theme` as `+1` theme next to the 29 defaults), and how to activate it (`/ext` to trust or `jin extensions ack <name> && jin extensions trust <name>`, plus `/ext refresh` in the TUI).\n\n\
        USER REQUEST:\n\
        {req}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn self_docs_lists_reads_and_searches_embedded_guides() {
        let ctx = ToolContext::for_workdir(std::env::temp_dir());
        let tool = SelfDocsTool;

        let list = tool.execute(r#"{"action":"list"}"#, &ctx).await.expect("list");
        assert!(list.output.contains("docs/EXTENSION_GUIDE.md"));
        assert!(list.output.contains("docs/USER_GUIDE.md"));
        assert!(list.output.contains("docs/TUI_DESIGN.md"));
        assert!(list.output.contains("docs/ARCHITECTURE.md"));
        assert!(list.output.contains("docs/DESKTOP_DESIGN.md"));
        assert!(list.output.contains("README.md"));

        let arch = tool
            .execute(r#"{"action":"read","doc":"architecture"}"#, &ctx)
            .await
            .expect("read arch");
        assert!(arch.output.contains("desktop-extensions"));
        let desk = tool
            .execute(r#"{"action":"read","doc":"desktop"}"#, &ctx)
            .await
            .expect("read desktop");
        assert!(desk.output.contains("Live Preview"));

        let ext = tool
            .execute(r#"{"action":"read","doc":"extension"}"#, &ctx)
            .await
            .expect("read ext");
        assert!(ext.output.contains("wasm_module"));
        assert!(ext.output.contains("[[panels]]"));
        assert!(ext.output.contains("[[themes]]"));
        assert!(ext.output.contains("[ui]"));
        assert!(ext.output.contains("[[widgets]]"));
        assert!(ext.output.contains("[[commands]]"));
        assert!(ext.output.contains("[[touch_buttons]]"));
        assert!(ext.output.contains("[[keybindings]]"));
        assert!(ext.output.contains("modal_title_overrides"));
        assert!(ext.output.contains("header_position"));
        assert!(ext.output.contains("Minimal-Scope Rules"));
        assert!(ext.output.contains("29 + N"));

        let hits = tool
            .execute(r#"{"action":"search","query":"wasm_fuel"}"#, &ctx)
            .await
            .expect("search");
        assert!(hits.output.contains("EXTENSION_GUIDE.md"));
    }

    #[test]
    fn create_extension_prompt_references_all_relevant_self_docs_and_target_dir() {
        let dir = std::path::Path::new("/tmp/jin-home/extensions");
        let prompt = build_create_extension_prompt("Add a git status sidebar widget and /gitdash command", dir);
        assert!(prompt.contains("self_docs"));
        assert!(prompt.contains(r#""doc": "extension""#));
        assert!(prompt.contains(r#""doc": "tui""#));
        assert!(prompt.contains(r#""doc": "user""#));
        assert!(prompt.contains("/tmp/jin-home/extensions"));
        assert!(prompt.contains("Add a git status sidebar widget and /gitdash command"));
        assert!(prompt.contains("/ext refresh"));
        assert!(prompt.contains("Minimal scope"));
        assert!(prompt.contains("ONLY `[[themes]]`"));
        assert!(prompt.contains("29 + N"));
    }
}
