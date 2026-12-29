# Jin Agent User Guide

**Jin Agent** (`jin`) is an autonomous coding agent written in **pure Rust** (single static binary for Linux, macOS, Windows, and **Termux/Android**). It ships with the *Neo-Terminal* TUI (`jin-tui`), 44+ LLM providers (+ custom and extension providers), **41 built-in tools** (including embedded **`self_docs`**), parallel subagents, custom agents with a multiline prompt editor (`/agent`), **29+ themes** (7 pure `#000000` AMOLED + extension themes), sandboxed **WASM plugins**, custom extension **UI panels**, MCP client & server, and RPC mode.

---

## 1. Installation & Updates

### Linux, macOS, and Termux (Android)

```bash
curl -fsSL https://raw.githubusercontent.com/JINROO1/Jin-Agent/main/install.sh | bash
```

On Termux, the installer detects Android automatically and downloads the static `aarch64-unknown-linux-musl` binary.

### Windows (PowerShell)

```powershell
irm https://raw.githubusercontent.com/JINROO1/Jin-Agent/main/install.ps1 | iex
```

### Cargo

```bash
cargo install --git https://github.com/JINROO1/Jin-Agent.git --locked jin-cli
```

### Self-Update

```bash
jin self-update --check
jin self-update
```

### Jin Desktop (Pure Rust Installers)

Native installers for **Jin Desktop** (`jin-desktop`) share `~/.jin/agent/` with the terminal binary (`config.toml`, `sessions/`, `secrets.json`, `extensions_trust.toml`, `skills/`, and functional `[[tools]]`/`[[providers]]`):

- **Linux**: `.rpm` (`rpm -i jin-desktop-*.rpm`), `.deb` (`dpkg -i`), or portable `.AppImage` (built from source via `npm run build:desktop && cargo build --release -p jin-desktop`)
- **macOS**: Universal `.dmg` / `.app`
- **Windows**: `.msi` / NSIS `.exe`

See [`docs/DESKTOP_DESIGN.md`](DESKTOP_DESIGN.md) and [`docs/ARCHITECTURE.md`](ARCHITECTURE.md).

---

## 2. Quick Start & Built-in Self-Docs

```bash
jin --version
jin doctor --fix       # Verify directories, config, keyring, API keys, and Termux
jin providers          # List built-in, custom, and trusted extension providers
jin tools              # List all active tools (incl. self_docs, WASM, MCP, subagents)
jin docs --list        # List documentation compiled directly into the binary
jin docs extension     # Print the Extension Guide straight from the binary
jin login anthropic    # Store an API key securely
jin                    # Launch the TUI
```

Try Jin **without an API key**:

```bash
jin -p "hello jin" --provider local-echo --model jin-echo-v1 --no-session

# Or install and run built-in jin-bansos (free OpenCode Zen + KiloCode)
jin bansos install
jin --provider bansos --model kilo-auto/free
```

### Asking Jin to Extend Itself

Jin embeds `README.md`, `docs/ARCHITECTURE.md`, `docs/DESKTOP_DESIGN.md`, `docs/USER_GUIDE.md`, `docs/EXTENSION_GUIDE.md`, and `docs/TUI_DESIGN.md` inside its binary and exposes them through the **`self_docs`** tool (`list`, `read`, `search`). Run **`/create extension <prompt>`** in the TUI (or ask directly) and Jin automatically reads its own exact manifest schema, target isolation rules (`tui` vs `desktop`), UI layout slots, modal keys, and WASM ABI offline before generating extension files under `~/.jin/agent/extensions/<slug>/` (TUI) or `~/.jin/agent/desktop-extensions/<slug>/` (Desktop).

### Built-in Engineering Workflow (`senior-workflow` v2)

Jin ships with structured engineering guardrails directly in its core loop:
- **Workspace grounding:** Injects a lightweight single-level workspace snapshot once per session (ecosystem, detected check/lint/test commands, instruction files, top-level layout).
- **Progressive skill discovery:** Keeps only a compact one-line index of inactive `SKILL.md` packages in the prompt so Jin loads domain guides on demand via `manage_skill`.
- **Parallel read-only execution:** Runs contiguous read-only tool calls (`read`, `grep`, `ast_grep`, `find`, `ls`, `symbol_outline`, `git_status`, `git_diff`, `self_docs`, `recall`) concurrently even inside mixed batches.
- **Bounded verification loop:** When `auto_verify = true`, runs project checks (and `npm run lint` when configured) up to 3 retry cycles after edits, preserving both head and tail diagnostic lines.
- **Engineering-state compaction:** Preserves user goals, modified file paths, verification status, and unresolved errors across long-session compaction.

---

## 3. Providers, API Keys & Live `/models`

- **44+ preconfigured presets** (Anthropic, OpenAI, Gemini, DeepSeek, Groq, Mistral, Ollama, etc.).
- Inside **`/provider`**, pressing **`Enter`** on a provider without a configured API key automatically opens **`/login`**, saves the key securely, and unlocks live **`/models`** discovery.
- Press **`Ctrl+N`** (or run **`/provider add`**) to configure any external OpenAI/Anthropic-compatible endpoint in `[[custom_providers]]` inside `~/.jin/agent/config.toml`.
- Trusted extensions declaring **`[[providers]]`** in `extension.toml` are automatically exposed in `jin providers` and `/provider`.
- Inside **`/model`**, press **`Tab`** to switch between the active provider and global catalog, and **`Ctrl+R`** to refresh models from the remote API.

---

## 4. Custom Agents & Linked Subagents (`/agent`)

- `/agent` — Open the manager of custom primary agents and linked subagents (also `c` from `/agents`).
- `/agent new` — Create a primary agent profile with a **multiline system prompt box** (type freely, `Ctrl+Y` copy, `Ctrl+V` paste / bracketed paste, `Ctrl+S` save).
- `/agent sub [agent-id]` — Create a specialized subagent linked to `agent-id` (or the active primary agent) with its own allowed tools.
- `/agent use <id|default>` — Activate a custom primary agent or revert to default.
- `/agent list` — List all configured agents and linked subagents in the transcript.

Example `config.toml` entry:

```toml
[[custom_agents]]
id = "architect"
name = "Architect"
description = "Plans changes and delegates audits/tests"
system_prompt = """
You are a senior Rust architect.
Read self_docs before scaffolding new Jin extensions.
Delegate diff reviews to reviewer and unit checks to tester.
"""

[[custom_agents.subagents]]
id = "reviewer"
name = "Reviewer"
description = "Read-only code & diff auditor"
allowed_tools = ["read", "grep", "find", "git_diff"]
system_prompt = "Audit diffs for correctness, safety, and minimal scope."
```

---

## 5. Extensions, Sandboxed WASM, Full UI Customization, Themes & Panels

See [`docs/EXTENSION_GUIDE.md`](EXTENSION_GUIDE.md) for the complete manifest schema (`[ui]`, `[[widgets]]`, `[[commands]]`, `[[touch_buttons]]`, `[[keybindings]]`, `[[themes]]`, `[[panels]]`, `[[tools]]`, `[[providers]]`) and WASM ABI.

```bash
jin extensions install ./my-ext --sha256 <hex>
jin extensions ack my-ext
jin extensions trust my-ext
jin extensions kill my-ext
```

Trusted extensions can customize every TUI surface safely:
- **Chrome & Layout (`[ui]`)** — Brand title, welcome subtitle, prompt placeholder, ready status, header position (`top`/`bottom`/`hidden`), sidebar side (`right`/`left`), prompt input position (`bottom`/`top`), and titles/footer banners on all **23 native modals**.
- **Widgets (`[[widgets]]`)** — Dynamic status/metric blocks in `header`, `sidebar`, `welcome`, `footer`, or `status_bar` using `{provider}`, `{model}`, `{branch}`, `{tokens}`, `{workdir}`, `{theme}`, and `{lang}` placeholders, shell commands, or WASM exports.
- **Commands, Touch Bar & Shortcuts** — Register custom `/` slash commands (`[[commands]]` with `note|toast|panel|prompt` output modes), colored touch-bar buttons (`[[touch_buttons]]`), and global shortcuts (`[[keybindings]]`).

Inside the TUI:
- `/create extension <prompt>` — Have Jin consult all relevant embedded docs (`self_docs`) and generate a compliant extension under `~/.jin/agent/extensions/<slug>/` (for terminal UI) or `~/.jin/agent/desktop-extensions/<slug>/` (for Jin Desktop).
- `/ext` — Manage discovered extensions, trust/kill state (auto-reloads UI live), tools, and MCP servers.
- `/ext refresh` — Hot-reload all trusted extension UI overrides, widgets, commands, touch buttons, and keybindings without restarting.
- `/ext panel <id>` — Open a trusted extension UI modal backed by a shell command or sandboxed `.wasm` module.
- `/theme <name>` — Apply any of the 29 built-in themes, 7 AMOLED `#000000` palettes, or a trusted extension `[[themes]]` entry.

> **Jin Desktop (Pure Rust):** Installable desktop builds share the exact same Rust core, sessions, API keys, and functional `[[tools]]`/`[[providers]]` extensions, while keeping desktop UI extensions (`[desktop]`, `target = "desktop"`) isolated in `~/.jin/agent/desktop-extensions/`. See [`docs/ARCHITECTURE.md`](ARCHITECTURE.md) and [`docs/DESKTOP_DESIGN.md`](DESKTOP_DESIGN.md).

---

## 6. Language, Themes & Key TUI Commands

| Command | Action |
| :--- | :--- |
| `/lang en` / `/lang es` | Switch the full TUI and all 23 modals live between English and Spanish |
| `/theme [name]` | Live preview across built-in, AMOLED, and extension themes |
| `/provider` / `/provider add` | Pick presets, unlock API keys via `/login`, or add custom endpoints |
| `/model` | Pick models with live remote `/models` discovery |
| `/agent` | Manage custom agents, linked subagents, and multiline prompts |
| `/create extension <prompt>` | Consult embedded `self_docs` and scaffold/create a new Jin extension |
| `/ext` / `/ext refresh` / `/ext panel <id>` | Manage extensions, hot-reload full UI overrides, or open a custom extension modal |
| `/mcp` | Inspect MCP servers and exposure modes |
| `/diff` | Colored unified Git diff viewer |
| `/tree` | Session branch/hierarchy navigator |
| `/doctor` | Check workspace, keyring, config, API keys, and Termux |
| `Ctrl+K` / `Ctrl+P` | Fuzzy command palette (includes extension `[[commands]]`) |
| `Ctrl+R` | Reverse prompt history search |
| `Ctrl+I` | Toggle Inspector sidebar |
| `Esc` | Cancel active generation or close modal |

---

## 7. CLI Utilities, MCP & RPC

```bash
# Pipes, profiles & structured JSON output
git diff | jin -p "Summarize the risks in this diff"
jin --profile local -p "Explain src/main.rs"
jin --mode json --output-schema schema.json -p "Return JSON summary"

# Git & maintenance
jin commit                    # Suggest Conventional Commit for staged diff
jin review                    # Audit secrets, merge conflicts, unwrap()
jin repo-map                  # Generate compact project map
jin watch                     # Watch for new TODO: / FIXME:
jin sessions prune --days 30 --max 100
jin stats                     # Local usage stats

# MCP & Remote
jin mcp list
jin mcp add local http://localhost:9000/mcp
jin mcp test local
jin mcp serve                 # Expose Jin tools as an MCP stdio server
jin remote user@host "cargo test"
jin completions bash > ~/.local/share/bash-completion/completions/jin

# Built-in free jin-bansos engine
jin bansos install --refresh
jin bansos status
jin bansos warp setup && jin bansos warp on && jin bansos warp hop
jin bansos deploy cloudflare --token "$CF_TOKEN"
```

---

## 8. Termux (Android) Notes

- Auto-detects Termux and uses `aarch64-unknown-linux-musl` static builds.
- Dirty-flag rendering keeps CPU and battery usage minimal.
- Compact layout adapts automatically below `60` columns; optional touch bar gives one-tap actions.
- 7 pure `#000000` AMOLED themes reduce power draw on OLED screens.
- `termux_api` tool and clipboard/notification/wake-lock helpers integrate natively when Termux:API is installed.
