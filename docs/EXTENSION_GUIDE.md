# Jin Agent Extension Guide

This document is **embedded directly inside the Jin Agent binary** via `self_docs` (`docs/EXTENSION_GUIDE.md`). Whenever you ask Jin to create an extension, plugin, theme, panel, skill, or MCP integration for itself, Jin can read this exact specification offline.

## Overview

Jin Agent (`jin-ext`) supports seven complementary extension mechanisms, with **strict separation between Terminal (`tui`) and Desktop (`desktop`) UI extensions**:

1. **Manifest Extensions (`extension.toml`)** — Declare tools (shell or sandboxed WASM), LLM providers, and target-specific UI extensions (`target = "tui"` for terminal UI, `target = "desktop"` for Pure-Rust desktop UI, or `target = "both"` for functional-only tools/providers).
2. **Sandboxed WebAssembly Plugins (`.wasm`)** — Executed by Jin's built-in pure-Rust WASM MVP runtime (`jin-ext/src/wasm_runtime.rs`) with bounded memory (4 MiB max), fuel quotas, and import rejection. Zero native dependencies; works on Linux, macOS, Windows, and Termux.
3. **Terminal UI Customization (`target = "tui"`, `[ui]`, `[[widgets]]`, `[[commands]]`, `[[touch_buttons]]`, `[[keybindings]]`, `[[themes]]`, `[[panels]]`)** — Loaded exclusively by `jin-tui`. Customize branding, layout slots, live template variables, custom `/` commands, touch-bar buttons, global shortcuts, hex palettes (`/theme`), scrollable modals (`/ext panel`), and all **23 native modals**.
4. **Desktop UI Customization (`target = "desktop"`, `[desktop]`)** — Loaded exclusively by `jin-desktop` (Pure Rust). Customize accent colors, `--jin-*` CSS variables, dockable inspector/preview panels (`[[desktop.dock_panels]]`), toolbar actions (`[[desktop.toolbar_actions]]`), and preferred preview layout (`split|expanded|hidden`). See [`docs/DESKTOP_DESIGN.md`](./DESKTOP_DESIGN.md).
5. **Custom LLM Providers (`[[providers]]`)** — Register OpenAI/Anthropic/Gemini-compatible endpoints directly from `extension.toml` (shared across both hosts).
6. **Skills (`SKILL.md`) & MCP** — Reusable prompt instruction packages loaded on demand or globally (`tags: [global]`), plus JSON-RPC 2.0 MCP client/server (`jin mcp serve`).
7. **Live Trust & Hot-Reload (`/ext refresh`)** — Persist trust state with optional SHA-256 directory pins, enforce a live kill-switch, and reload UI extensions instantaneously without restarting Jin.

---

## Directory Layout (Separated UI Targets)

Terminal and Desktop UI extensions live in **separate directories** so neither interface inherits incompatible UI manifests:

```text
# Terminal UI (jin-tui) + shared functional extensions:
~/.jin/agent/extensions/my-tui-ext/
├── extension.toml       # target = "tui" (auto-inferred if [ui]/[[widgets]]/etc. present)
├── plugin.wasm          # Optional sandboxed WebAssembly module
├── ocean.toml           # Optional standalone theme file (if using theme = "ocean.toml")
└── SKILL.md             # Optional companion skill

# Desktop UI (jin-desktop, Pure Rust):
~/.jin/agent/desktop-extensions/my-desktop-ext/
└── extension.toml       # target = "desktop" (auto-inferred when [desktop] is present)
```

Functional-only manifests (declaring only `[[tools]]` and/or `[[providers]]`) default to `target = "both"` and work identically on Terminal and Desktop.

Trust decisions and optional SHA-256 directory pins are persisted atomically in `~/.jin/agent/extensions_trust.toml` (`0600` on Unix).

Lifecycle states: `pending` → `acknowledged` → `trusted` → `killed`.

- Untrusted or killed extensions **never** execute tools or panels and **never** modify TUI or Desktop layouts, chrome, widgets, commands, touch buttons, keybindings, themes, or providers.
- A live **kill-switch** (`jin extensions kill <name>` or pressing `k` inside `/ext`) immediately blocks subsequent tool/panel execution and removes all UI customizations.

---

## Where to Put Each Extension Type (Minimal-Scope Rules)

When creating an extension (manually or via `/create extension <prompt>`), **emit only the manifest section(s) requested by the user** and install under `~/.jin/agent/extensions/<slug>/extension.toml` (lowercase kebab-case). Do **not** bundle unrequested commands, widgets, panels, tools, keybindings, touch buttons, or `[ui]` overrides.

| What the user asked for | Exact file / TOML section | Where it appears in Jin |
| --- | --- | --- |
| **Theme / color palette** | **Only** `[[themes]]` in `extension.toml` (no extra commands/widgets/panels/`[ui]`) | Automatically listed **inside `/theme`** right alongside the 29 built-in themes (`29 + N` total), with color swatches, `[Dark]`/`[Light]` + `[ext]` tags, **live preview** on navigation/click, `Enter` to apply & persist, and `Esc` to revert. Also usable directly via `/theme <name>`. |
| **Tool / capability** | `[[tools]]` (+ optional `plugin.wasm`) | Registered in the agent tool list and `/tools manage`. |
| **Slash command** | `[[commands]]` (`output_mode`: `note\|toast\|panel\|prompt`) | Indexed in `/` autocomplete, Command Palette (`Ctrl+K`), and `/help`. |
| **UI widget / status badge** | `[[widgets]]` (`slot`: `header\|sidebar\|welcome\|footer\|status_bar`) | Rendered inside the chosen TUI layout slot. |
| **Interactive modal panel** | `[[panels]]` | Opened via `/ext panel <id>`. |
| **Custom LLM provider** | `[[providers]]` | Shown in `/provider` and `jin providers`. |
| **Global shortcut** | `[[keybindings]]` | Active globally in the TUI and listed in `/help`. |
| **Touch-bar button** | `[[touch_buttons]]` | Appended to the bottom touch/quick-action bar. |
| **UI chrome, layout, or modal titles** | `[ui]` and `[ui.modal_title_overrides]` | Applied across the TUI chrome and 23 native modals (only when explicitly requested). |
| **Prompt-only instructions / skill** | `~/.jin/agent/skills/<skill-name>/SKILL.md` | Loaded by the skill system (no `extension.toml` needed). |

### Example: Minimal Theme-Only Extension

If the user asks *"create a synthwave sunset theme"*, write **only** `~/.jin/agent/extensions/sunset-theme/extension.toml`:

```toml
name = "sunset-theme"
version = "1.0.0"
description = "Warm sunset palette for /theme"

[[themes]]
name = "sunset-glow"
description = "Deep plum with coral and amber accents"
bg = "#140e1a"
panel_bg = "#1d1526"
border = "#3d2a4d"
border_focused = "#ff7a59"
accent = "#ff7a59"
accent_alt = "#ffd166"
fg = "#f7edf8"
muted = "#9b87a8"
tool_ok = "#6ee7b7"
tool_err = "#fb7185"
thinking = "#c084fc"
user_bg = "#261a33"
```

Once trusted (`jin extensions ack sunset-theme && jin extensions trust sunset-theme` or `Enter` in `/ext`) and refreshed (`/ext refresh`), `/theme` immediately shows **30 themes** (29 built-in + `sunset-glow`) with live preview.

---

## Complete `extension.toml` Schema

```toml
name = "my-ext"
version = "1.0.0"
description = "Full-stack extension with WASM, tools, provider, theme, panel, widgets, commands, keys, and UI layout"
capabilities = ["fs:read", "net:http"]

# Optional standalone theme TOML file relative to extension root:
# theme = "ocean.toml"

# 1. Process-based tool (JSON args on stdin, output on stdout, 30s timeout, secret-redacted)
[[tools]]
name = "my_echo"
description = "Processes JSON input via shell command"
command = "cat"

# Optional JSON Schema for LLM tool calling:
[tools.schema]
type = "object"
[tools.schema.properties.message]
type = "string"

# 2. Sandboxed WebAssembly tool (pure-Rust MVP runtime, fuel & memory bounded)
[[tools]]
name = "my_wasm_tool"
description = "Runs sandboxed plugin.wasm"
wasm_module = "plugin.wasm"
wasm_export = "run"          # Optional; defaults to "run"
wasm_fuel = 1000000          # Optional; defaults to 1_000_000 steps

# 3. Custom LLM provider (automatically shown in `jin providers` and `/provider`)
[[providers]]
id = "my-ext-llm"
base_url = "https://api.example.com/v1"
default_model = "my-model-v1"
api_key_env = "MY_EXT_API_KEY"

# 4. Custom UI theme palette (auto-listed in `/theme` alongside the 29 built-ins with live preview, and via `/theme ext-ocean`)
[[themes]]
name = "ext-ocean"
description = "Deep ocean blue with cyan and emerald accents"
bg = "#07111a"
panel_bg = "#0c1926"
border = "#1e3a52"
border_focused = "#38bdf8"
accent = "#38bdf8"
accent_alt = "#34d399"
fg = "#e6f1fa"
muted = "#7c9ab3"
tool_ok = "#4ade80"
tool_err = "#f87171"
thinking = "#c084fc"
user_bg = "#0d1f30"

# 5. Interactive TUI modal panel (opened via `/ext panel my_dashboard`)
[[panels]]
id = "my_dashboard"
title = "My Extension Dashboard"
description = "Shows live extension output inside a scrollable modal"
command = "echo 'Hello from extension panel'"
# Or back the panel with WASM instead of a shell command:
# wasm_module = "plugin.wasm"
# wasm_export = "run"

# 6. Custom slash commands (indexed in `/` autocomplete, Command Palette, and `/help`)
[[commands]]
name = "/deploy"             # Leading `/` optional
description = "Run build health check and open report"
command = "cargo check --quiet && echo 'Build OK'"
# Optional alternatives:
# wasm_module = "plugin.wasm"
# wasm_export = "run"
# open_panel = "my_dashboard"  # If set, opens this [[panels]] id instead of running command
output_mode = "toast"        # "note" (default) | "toast" | "panel" | "prompt"

# 7. Custom UI widgets placed into any TUI slot
[[widgets]]
id = "hdr_branch"
slot = "header"              # "header" | "sidebar" | "welcome" | "footer" | "status_bar"
text = "git:{branch}"
color = "#38bdf8"
order = 10

[[widgets]]
id = "side_metrics"
slot = "sidebar"
title = "Workspace Status"
text = "{provider}/{model} · {tokens} tok · {workdir}"
# Optional dynamic output via shell or WASM (evaluated safely when trusted):
# command = "git status -s | wc -l"
# wasm_module = "plugin.wasm"
color = "#34d399"
order = 20

[[widgets]]
id = "footer_lang"
slot = "footer"
text = "Theme:{theme} ({lang})"
color = "#c084fc"
order = 30

# 8. Custom Touch Bar buttons (shown when touch bar is active)
[[touch_buttons]]
label = "[Dash]"
command = "/ext panel my_dashboard"
color = "#38bdf8"

# 9. Custom global keybindings (displayed in `/help` and dispatched globally)
[[keybindings]]
key = "F5"                   # Supports chords like "Ctrl+B", "Alt+D", "F5".."F12"
command = "/deploy"
description = "Run /deploy check"

# 10. Global TUI chrome, layout rearrangement, and native modal overrides
[ui]
brand_title = "My Studio TUI"
welcome_subtitle = "Custom workspace powered by Jin extensions"
input_placeholder = "Ask anything or run /deploy..."
status_ready = "ONLINE"
header_position = "top"      # "top" (default) | "bottom" | "hidden"
sidebar_position = "right"   # "right" (default) | "left"
input_position = "bottom"    # "bottom" (default) | "top"
hide_default_welcome = false # true hides built-in welcome box so `welcome` widgets take over
modal_footer_banner = "Ext Active: my-ext"

[ui.modal_title_overrides]
help = "Studio Shortcuts"
palette = "Quick Actions"
provider = "Choose Endpoint"
theme = "Visual Palettes"
```

---

## Full TUI Customization Reference

When an extension is `trusted`, `jin-ext` aggregates all active manifests in alphabetical order and applies them cleanly across `jin-tui`:

### `[ui]` Chrome, Layout & Native Modals

| Key | Type / Values | Effect |
| :--- | :--- | :--- |
| `brand_title` | string | Overrides the header brand title and welcome banner heading. |
| `welcome_subtitle` | string | Overrides the hint line rendered below the welcome banner. |
| `input_placeholder` | string | Overrides the placeholder shown in an empty prompt editor. |
| `status_ready` | string | Overrides the idle status label (`READY`) in the header bar. |
| `header_position` | `"top"` \| `"bottom"` \| `"hidden"` | Moves the 1-row header bar to top/bottom or hides it completely. |
| `sidebar_position` | `"right"` \| `"left"` | Moves the Inspector sidebar to the left or right column. |
| `input_position` | `"bottom"` \| `"top"` | Places the prompt input area above or below the transcript. |
| `hide_default_welcome` | boolean | Hides Jin's default welcome card when `true` so `[[widgets]]` in `slot = "welcome"` own the initial view. |
| `modal_title_overrides` | table `<modal_key> = "..."` | Overrides the window title of any of Jin's **23 native modals**. |
| `modal_footer_banner` | string | Injects a bottom border banner across all native modal popups. |

All 23 valid keys for `[ui.modal_title_overrides]`:
`help`, `tree`, `palette`, `reverse_search`, `provider`, `model`, `theme`, `login`, `add_provider`, `diff`, `agents`, `agent`, `agent_editor`, `tools_ext`, `ext_panel`, `templates`, `copy`, `doctor`, `pins`, `ask`, `plan`, `approval`, `confirm`.

### `[[widgets]]` Layout Slots & Template Tokens

- **Supported `slot` values:** `"header"`, `"sidebar"`, `"welcome"`, `"footer"`, `"status_bar"` (`footer` and `status_bar` render in a 1-row extension footer strip; `sidebar` renders structured sections inside the Inspector; `welcome` appends cards/lines to the empty-session welcome view; `header` appends colored badges to the header bar).
- **Dynamic template placeholders** expanded live on every frame:
  - `{provider}` — Active LLM provider ID
  - `{model}` — Active model ID
  - `{branch}` — Current Git branch (or `-`)
  - `{tokens}` — Compact session token count
  - `{workdir}` — Current working directory name
  - `{theme}` — Active theme name
  - `{lang}` — Active TUI language (`en` / `es`)
- If `command` or `wasm_module` is set on a widget, Jin executes it safely under trust/mediator/redaction rules during UI reload and appends its output.
- Optional `color = "#RRGGBB"` and `order = <i32>` control styling and sort order.

### `[[commands]]` Slash Commands & Output Modes

Each entry registers `/<name>` inside `/` slash autocomplete, the fuzzy Command Palette (`Ctrl+K` / `Ctrl+P`), and `/help`:
- If `open_panel` is set, invoking `/<name>` directly opens that `[[panels]]` modal.
- Otherwise `command` (or `wasm_module` + `wasm_export`) runs under `CommandMediator` with secret redaction and renders according to `output_mode`:
  - `"note"` (default) — Inserts a formatted note into the conversation transcript.
  - `"toast"` — Displays a temporary toast banner in the status bar.
  - `"panel"` — Opens a scrollable extension modal displaying the command output.
  - `"prompt"` — Inserts the generated text into the prompt editor buffer so you can review or edit before sending.

### `[[touch_buttons]]` & `[[keybindings]]`

- `[[touch_buttons]]` appends interactive colored buttons (`label`, `command`, optional hex `color`) directly to the touch bar (e.g. for Termux or mouse-driven workflows).
- `[[keybindings]]` binds global key chords (such as `F5`–`F12`, `Ctrl+<key>`, `Alt+<key>`) to any slash command—built-in or extension-defined—and automatically lists them inside `/help`.

---

## Sandboxed WASM Plugin ABI

The built-in pure-Rust WASM runtime supports WebAssembly binary format v1 (`\0asm\x01\0\0\0`) with:

- **Max linear memory:** `64` pages (`4 MiB`).
- **Default fuel limit:** `1_000_000` instructions per invocation (overridable via `wasm_fuel`).
- **Host imports:** Rejected for sandbox isolation.
- **Supported MVP opcodes:** `i32`/`i64` arithmetic, bitwise, comparisons, locals, globals, `block`/`loop`/`if`/`else`/`br`/`br_if`/`call`/`return`, `select`, `drop`, `i32.load`/`store`, `i32.load8_u`/`load8_s`/`store8`, `memory.size`/`memory.grow`, and active data segments.

### Export Conventions

When Jin calls `wasm_export` with `args_json`:

1. **`(param i32 i32) (result i64)` (Recommended JSON ABI):**
   - If module exports `alloc(len: i32) -> i32`, Jin calls `alloc(args.len())` to reserve buffer space; otherwise Jin writes `args_json` at offset `0`.
   - Jin invokes `run(ptr, len)`.
   - Return `(out_ptr << 32) | out_len` packed into an `i64`; Jin reads that UTF-8 slice from linear memory and returns it as tool/panel/command output (secret-redacted).
2. **`(param i32 i32) (result i32)`:**
   - Jin writes `args_json` into memory and invokes `run(ptr, len)`; the returned `i32` is formatted as text.
3. **`() -> i32 | i64 | void`:**
   - Invoked directly with zero arguments.

Path traversal checks guarantee `wasm_module` resolves strictly inside the extension directory.

---

## Managing Extensions (CLI & TUI)

```bash
# Install from local directory, Git URL, or built-in "jin-bansos"
jin extensions install ./my-ext --sha256 <expected-hex>
jin extensions install https://github.com/user/jin-my-ext.git
jin extensions install jin-bansos

# Inspect and approve lifecycle
jin extensions
jin extensions ack my-ext
jin extensions trust my-ext

# Emergency kill-switch (blocks tools/panels and strips UI overrides immediately)
jin extensions kill my-ext
```

Inside the TUI:
- `/create extension <prompt>` — Instruct Jin to consult all relevant embedded documentation (`EXTENSION_GUIDE.md`, `TUI_DESIGN.md`, `USER_GUIDE.md` via `self_docs`) and generate a complete, compliant extension under `~/.jin/agent/extensions/<slug>/`.
- `/ext` — Manage discovered extensions, trust/kill state (`Enter` to trust, `k` to kill—immediately hot-reloads UI state), tools, and MCP servers.
- `/ext refresh` (or `/ext reload`) — Hot-reload all trusted extension UI overrides (`[ui]`, `[[widgets]]`, `[[commands]]`, `[[touch_buttons]]`, `[[keybindings]]`, `[[themes]]`, `[[panels]]`).
- `/ext panel <id>` — Execute and display a trusted extension panel modal (`Up`/`Down`/`PgUp`/`PgDn` or mouse wheel to scroll, `r` to refresh, `Esc` to close).
- `/theme` — Open the unified live-preview theme picker listing all **29 built-in themes + trusted extension `[[themes]]` (`29 + N`)** with color swatches, `[ext]` tag, `Enter` to apply & persist, and `Esc` to revert.
- `/theme <name>` — Apply and persist a built-in or trusted extension `[[themes]]` palette immediately.

---

## `SKILL.md` Knowledge Packages

Place `SKILL.md` files under `~/.jin/agent/skills/<skill-name>/SKILL.md`:

```markdown
---
name: rust-audit
description: Audits Rust crates for unwrap(), panics, and security bugs
tags: [rust, security]   # Add `global` or `always-on` to load automatically
---

# Rust Audit Instructions
1. Check every runtime path for `.unwrap()` or `.expect()`.
2. Validate file paths against workspace escapes.
```

---

## MCP Client & Server

Configure MCP servers in `~/.jin/agent/mcp.json`:

```json
{
  "servers": [
    {
      "transport": "stdio",
      "name": "fs",
      "command": "npx",
      "args": ["-y", "@modelcontextprotocol/server-filesystem", "."],
      "exposure": "direct"
    },
    {
      "transport": "http",
      "name": "remote",
      "url": "https://mcp.example.com/mcp",
      "auth_token": "optional-bearer-token",
      "exposure": "codemode"
    }
  ]
}
```

Exposure modes:
- `direct` — Visible to model and UI.
- `model-only` — Callable by model, hidden from standard UI lists.
- `codemode` — Available exclusively inside sandboxed JS `codemode` scripts.
- `deferred` — Listed in UI, lazily callable via `codemode`.
- `hidden` — Registered internally only.

Run Jin itself as an MCP stdio server:

```bash
jin mcp serve
```

---

## Desktop-Only Extensions (`target = "desktop"`)

Desktop UI extensions live in **`~/.jin/agent/desktop-extensions/<slug>/extension.toml`** and are loaded exclusively by `jin-desktop-host` (`jin-desktop`, Pure Rust)—never by `jin-tui`.

Once trusted in **Desktop Extensions** (persisted with SHA-256 pinning in `~/.jin/agent/extensions_trust.toml`), Jin Desktop applies:

- **`accent_color`**: validated hex token applied to the active theme accent.
- **`[desktop.css_vars]`**: allowlisted `--jin-*` CSS custom properties (`url(...)`, `{`, `}`, `;`, `@import` are stripped for safety).
- **`[[desktop.dock_panels]]`**: confined HTML panels (`entry = "panel.html"` inside the extension folder) rendered in an isolated sandboxed iframe modal.
- **`[[desktop.toolbar_actions]]`**: top-bar action buttons supporting `"panel:<id>"`, `"preview:expand"`, and `"preview:split"`.

```toml
name = "design-tokens"
version = "0.1.0"
target = "desktop"
description = "Inspect active CSS variables beside the Live Preview"

[desktop]
accent_color = "#2dd4bf"
preview_layout = "split" # split | expanded | hidden

[desktop.css_vars]
--jin-accent = "#2dd4bf"

[[desktop.dock_panels]]
id = "tokens"
title = "Design Tokens"
zone = "inspector"       # inspector | drawer | preview_tab
entry = "panel.html"     # Confined HTML file resolved inside extension root
description = "Inspect active palette variables"

[[desktop.toolbar_actions]]
label = "Tokens"
action = "panel:tokens"  # panel:<id> | preview:expand | preview:split
tooltip = "Open Design Tokens panel"
```

---

## Self-Documentation Tool (`self_docs`)

Jin compiles its core docs right into the binary. Use the built-in tool:
- `self_docs` with `{"action": "list"}` — List embedded documents (`readme`, `architecture`, `desktop`, `extension`, `user`, `tui`).
- `self_docs` with `{"action": "read", "doc": "EXTENSION_GUIDE.md"}` — Read a full doc (or alias `architecture` / `desktop`).
- `self_docs` with `{"action": "search", "query": "wasm_module"}` — Search across all embedded docs.

Or from the shell: `jin docs --list` / `jin docs architecture` / `jin docs desktop`.
