<div align="center">

<img src="docs/assets/banner.svg" alt="Jin Agent — Autonomous coding agent written in pure Rust" width="100%" />

<br />

<p>
  <a href="https://github.com/JINROO1/Jin-Agent/releases"><img src="docs/assets/badges/version.svg" alt="Version v1.0.2" height="24" /></a>
  <a href="Cargo.toml"><img src="docs/assets/badges/rust.svg" alt="Pure Rust workspace (10 crates)" height="24" /></a>
  <a href="docs/RELEASE_CI.md"><img src="docs/assets/badges/platforms.svg" alt="Linux, macOS, Windows, Termux" height="24" /></a>
  <a href="Cargo.toml"><img src="docs/assets/badges/license.svg" alt="Apache-2.0 License" height="24" /></a>
  <a href="docs/EXTENSION_GUIDE.md"><img src="docs/assets/badges/ext.svg" alt="WASM and MCP Extensions" height="24" /></a>
</p>

**One shared Rust engine. Terminal TUI and Installable Desktop Workbench.**
<br />
44+ LLM providers · Custom &amp; extension providers · Custom agents &amp; subagents (`/agent`) · 41 built-in tools (incl. embedded `self_docs`) · Sandboxed WASM &amp; separated Terminal (`target="tui"`) / Desktop (`target="desktop"`) extensions · 29+ TUI themes (7 AMOLED `#000000`) &amp; 4 Desktop themes · Full EN/ES TUI (`/lang`) · MCP client &amp; server · `.rpm` / `.deb` / `.AppImage` / `.dmg` / `.msi` Desktop installers.

[Quick Install](#-quick-install) · [Animated Previews](#-animated-interface-previews) · [Extensions &amp; Self-Docs](#-extensions--embedded-self-docs) · [Themes](#-29-themes--amoled-mode) · [User Guide](docs/USER_GUIDE.md)

</div>

---

## ✨ Animated Interface Previews (Terminal TUI vs. Desktop)

> **Strict Separation:** Jin Agent ships two **distinct, purpose-built interfaces** sharing the same pure-Rust engine (`jin-core`, `jin-security`, `jin-subagent`, `jin-ext`). Animated vector mockups and UI extensions are **strictly separated** between **Jin Terminal (`jin-tui`)** and **Jin Desktop (`jin-desktop`, Pure Rust)**. See [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).

### 1. Jin Terminal (Neo-Terminal TUI — `jin-tui`)

Single static Rust binary (`ratatui 0.29` + `crossterm 0.28`) for Linux, macOS, Windows, and Termux (`aarch64-unknown-linux-musl`). Loads terminal UI extensions exclusively from `~/.jin/agent/extensions/` (`target = "tui"`). Read [`docs/TUI_DESIGN.md`](docs/TUI_DESIGN.md).

<p align="center">
  <img src="docs/assets/demo-main.svg" alt="Animated Neo-Terminal workspace preview with live SSE streaming, self_docs, subagents, diffs, and Inspector sidebar" width="100%" />
</p>

<p align="center">
  <img src="docs/assets/mockups/terminal-tui.svg" alt="Animated Jin Terminal TUI mockup faithful to ratatui rounded borders, Transcript, Inspector, Prompt quick buttons, and Termux touch bar" width="100%" />
</p>

### 2. Jin Desktop (Pure Rust — `jin-desktop`)

Installable native Pure-Rust desktop application (Linux `.deb` / `.rpm` / `.AppImage`, macOS Universal `.dmg`, Windows `.msi` / NSIS `.exe`) powered by `jin-desktop-host` with zero GTK/WebKit dependency and an expandable **Live Preview** (`split` ↔ `expanded` via `Ctrl+Shift+P` across `Fluid` / `768px` / `390px`). Loads desktop UI extensions exclusively from `~/.jin/agent/desktop-extensions/` (`target = "desktop"`). Read [`docs/DESKTOP_DESIGN.md`](docs/DESKTOP_DESIGN.md).

<p align="center">
  <img src="docs/assets/mockups/desktop-workbench.svg" alt="Animated Jin Desktop split workbench mockup faithful to Sidebar, AgentWorkbench, ApprovalBanner, and docked LivePreviewPane" width="49%" />
  <img src="docs/assets/mockups/desktop-preview-expanded.svg" alt="Animated Jin Desktop expanded Live Preview mockup showing compact 310px Session Context rail and Desktop/768px/390px viewport switcher" width="49%" />
</p>

---

## 🔌 Providers & Custom Agents

Configure any API key with **`Enter`** inside **`/provider`**, discover remote models live via `/models`, add your own endpoints (`Ctrl+N` / `/provider add` or trusted extension `[[providers]]`), and create **primary agents with linked subagents** using the multiline **`/agent`** prompt editor (`Ctrl+Y` copy, `Ctrl+V` paste, `Ctrl+S` save).

<p align="center">
  <img src="docs/assets/demo-providers-agents.svg" alt="Animated showcase of /provider, live /models discovery, custom providers, and /agent multiline editor with linked subagents" width="100%" />
</p>

```mermaid
flowchart LR
    U[User in TUI / CLI] -->|/provider + Enter| P[API key in /login]
    P --> M[Live /models discovery]
    U -->|/provider add / Ctrl+N| C["[[custom_providers]]"]
    U -->|/agent| A["Active Primary Agent<br/>(multiline prompt)"]
    A -->|Auto-injected catalog| S1["Subagent: reviewer<br/>(read, grep, find)"]
    A -->|Auto-injected catalog| S2["Subagent: tester<br/>(read, bash, grep)"]
    M --> A
    C --> A
```

---

## 🧩 Extensions & Embedded Self-Docs

Jin Agent ships a full, security-gated extension platform (`jin-ext`) **plus its own embedded documentation inside the binary** (`self_docs` tool & `jin docs`). Trusted extensions can customize **every single element of the TUI** (`[ui]`, `[[widgets]]`, `[[commands]]`, `[[touch_buttons]]`, `[[keybindings]]`, `[[themes]]`, `[[panels]]`) alongside tools and providers—and running **`/create extension <prompt>`** directs Jin to read all relevant embedded docs (`EXTENSION_GUIDE.md`, `TUI_DESIGN.md`, `USER_GUIDE.md`) before generating your extension.

| Extension Surface | How It Works |
| :--- | :--- |
| **Sandboxed WASM Plugins** | Pure-Rust WebAssembly MVP interpreter (`jin-ext/src/wasm_runtime.rs`) with bounded linear memory (max 4 MiB), fuel/step quota, import rejection, and JSON-over-memory ABI (`wasm_module` + `wasm_export` in `[[tools]]`, `[[panels]]`, `[[commands]]`, `[[widgets]]`). |
| **Process Tools (`[[tools]]`)** | Stdin/stdout JSON command tools guarded by `CommandMediator`, secret redaction, 30s timeout, trust lifecycle (`pending` → `acknowledged` → `trusted` → `killed`), SHA-256 pinning, and live kill-switch. |
| **Full TUI Layout & Chrome (`[ui]`)** | Customize `brand_title`, `welcome_subtitle`, `input_placeholder`, `status_ready`, `header_position` (`top\|bottom\|hidden`), `sidebar_position` (`left\|right`), `input_position` (`top\|bottom`), `hide_default_welcome`, and titles/footer banners on all **23 native modals**. |
| **Widgets, Commands, Touch & Keys** | Add `[[widgets]]` to `header`/`sidebar`/`welcome`/`footer`/`status_bar` (live `{provider}`, `{model}`, `{branch}`, `{tokens}`, `{workdir}`, `{theme}`, `{lang}` tokens), custom `/` `[[commands]]`, colored `[[touch_buttons]]`, and global `[[keybindings]]`. |
| **UI Themes (`[[themes]]`)** | Extensions can contribute full custom hex palettes (or TOML files via `theme = "file.toml"`), selectable live with `/theme <name>`. |
| **UI Panels / Modals (`[[panels]]`)** | Extensions can declare custom interactive modals backed by a command or WASM module, opened with `/ext panel <id>` (`Esc` to close, `r` to refresh). |
| **LLM Providers (`[[providers]]`)** | Trusted extensions declaring `[[providers]]` appear automatically in `jin providers` and `/provider`. |
| **MCP Client & Server** | JSON-RPC 2.0 client over `stdio` and HTTP streamable with 5 exposure modes (`Direct`, `ModelOnly`, `Codemode`, `Deferred`, `Hidden`), plus `jin mcp serve` (`stdio`). |
| **Skills & Codemode** | `SKILL.md` YAML packages (incl. built-in `senior-workflow`) and sandboxed JS `codemode` with `Promise.all` parallel tool execution and step quotas. |
| **Embedded `self_docs`** | `README.md`, `docs/USER_GUIDE.md`, `docs/EXTENSION_GUIDE.md`, and `docs/TUI_DESIGN.md` are compiled into the binary (`self_docs` tool + `jin docs [topic]`). |

Read the full authoring contract in [`docs/EXTENSION_GUIDE.md`](docs/EXTENSION_GUIDE.md).

---

## 🎨 29+ Themes & AMOLED Mode

Includes classic palettes (`neo-terminal`, `tokyo-night`, `catppuccin`, `gruvbox`, `dracula`, `nord`), **7 pure `#000000` AMOLED palettes** for OLED battery savings on **Termux (Android)**, transparent background mode, 256-color/ASCII fallback, **and custom themes contributed by trusted extensions (`[[themes]]`)**.

<p align="center">
  <img src="docs/assets/demo-themes.svg" alt="Animated theme gallery including pure #000000 AMOLED palettes and custom extension themes" width="100%" />
</p>

---

## 🚀 Why Jin Agent

| Capability | What's Included |
| :--- | :--- |
| **Pure, Portable Rust** | **10-crate** workspace compiled cleanly to native binaries across Linux, macOS, Windows, and `aarch64-unknown-linux-musl` (**Termux/Android**). |
| **44+ Providers + Custom** | Ready presets for Anthropic, OpenAI, Gemini, DeepSeek, Ollama, and more. Press `Enter` in **`/provider`** to open `/login` and fetch live `/models`, press **`Ctrl+N`** for custom providers, or ship `[[providers]]` inside extensions. |
| **Agents & Subagents (`/agent`)** | Create primary agents and link specialized subagents from the TUI or `config.toml`, with a **multiline editor** supporting typing, copy (`Ctrl+Y`), paste (`Ctrl+V` / bracketed paste), and save (`Ctrl+S`). |
| **41 Built-in Tools** | Atomic file edits, `hashline_edit`, `multi_edit`, `ast_grep`, `symbol_outline`, `run_tests`, Git tools, persistent memory, `termux_api`, embedded **`self_docs`**, and 9 `subagent*` orchestration tools. |
| **Live EN / ES Interface** | Switch the entire TUI—header, welcome screen, Inspector sidebar, suggestions, touch bar, and all **23 modals**—between English and Spanish instantly with **`/lang en`** or **`/lang es`**. |
| **Security by Default** | Two-stage `CapabilityGate`, `CommandMediator`, secret redaction, SHA-256 extension pinning, OS keyring / `0600` vault, and live kill-switch. |
| **Free `jin-bansos` Built-in** | Embedded OpenAI-compatible engine for OpenCode Zen + KiloCode without API keys, with Cloudflare/Vercel relays and WARP `/64` rotation. |

---

## ⚡ Quick Install

Official repository: **<https://github.com/JINROO1/Jin-Agent>**

### Linux, macOS, and Termux (Android)

```bash
curl -fsSL https://raw.githubusercontent.com/JINROO1/Jin-Agent/main/install.sh | bash
```

On **Termux (Android)**, the installer automatically downloads the static **`aarch64-unknown-linux-musl`** binary.

### Windows (PowerShell)

```powershell
irm https://raw.githubusercontent.com/JINROO1/Jin-Agent/main/install.ps1 | iex
```

### Install via Cargo

```bash
cargo install --git https://github.com/JINROO1/Jin-Agent.git --locked jin-cli
```

<details>
<summary><b>Package Managers (<code>packaging/</code>) &amp; Self-Update</b></summary>

- **Jin Desktop Installers**: Linux `.rpm` / `.deb` / `.AppImage`, macOS Universal `.dmg`, and Windows `.msi` / NSIS `.exe` via the sequential per-package CI workflows (`pkg-desktop-*.yml`) or local `npm run build:desktop && cargo build --release -p jin-desktop`
- **Homebrew**: `packaging/homebrew/jin.rb`
- **Scoop**: `packaging/scoop/jin.json`
- **AUR**: `packaging/aur/PKGBUILD`
- **Nix Flake**: `packaging/nix/flake.nix`
- **Termux helper**: `packaging/termux/build.sh`

```bash
jin self-update --check
jin self-update
```

</details>

---

## 🏁 Getting Started

```bash
jin --version
jin doctor --fix       # Check directories, config, keyring, API keys, and Termux
jin providers          # List built-in, custom, and trusted extension providers
jin tools              # List all registered tools (incl. self_docs, WASM, MCP)
jin docs --list        # Inspect embedded documentation built into the binary
jin login anthropic    # Store API key (or use /login / /provider inside the TUI)
jin                    # Launch the Neo-Terminal TUI
```

Try it immediately **without an API key**:

```bash
jin -p "hello jin" --provider local-echo --model jin-echo-v1 --no-session

# Or enable built-in jin-bansos (free OpenCode Zen + KiloCode)
jin bansos install
jin --provider bansos --model kilo-auto/free
```

---

## 🎛 Key TUI Commands

```text
# Language & Themes
/lang en | es              Switch the full TUI and all 23 modals live between English and Spanish
/theme [name]              Live picker across 29+ built-in, AMOLED, and extension [[themes]]

# Providers & Models
/provider                  Enter on a preset without a key opens /login and fetches live /models
/provider add              (or Ctrl+N inside /provider) add custom endpoint to [[custom_providers]]
/model                     Tab toggles provider/global · Ctrl+R refreshes remote catalog

# Custom Agents & Linked Subagents
/agent                     Manage agents & linked subagents (also 'c' from /agents)
/agent new                 Create primary agent with multiline prompt editor (Ctrl+Y / Ctrl+V / Ctrl+S)
/agent sub [agent-id]      Add a subagent linked to the target or active primary agent
/agent use <id|default>    Activate a custom agent or revert to default
/agent list                List configured agents and subagents

# Extensions, UI Customization & Panels (Terminal TUI target="tui")
/create extension <prompt> Consult embedded self_docs and build a new extension in ~/.jin/agent/extensions/
/ext                       Open Extensions/MCP/Tools manager (live trust/kill UI reload)
/ext refresh               Hot-reload extension [ui], [[widgets]], [[commands]], [[touch_buttons]], and [[keybindings]]
/ext panel <id>            Open a trusted extension UI panel/modal (command or WASM-backed)
```

---

## 🏗 Workspace Architecture (10 Crates)

| Crate | Responsibility |
| --- | --- |
| `jin-security` | Two-stage `CapabilityGate`, `CommandMediator`, extension trust lifecycle, **secret redaction**, granular permissions, **SHA-256 pinning**, budgets, and OS keyring / `0600` vault. |
| `jin-subagent` | Async `SubagentManager` (`spawn`, `status`, `steer`, `reply`, `stop`, `resume`, `wait`, sequential/parallel workflows), per-subagent budgets, and specialized profiles. |
| `jin-core` | Streaming SSE loop with parallel reads, `LoopDetector`, `repair_tool_call_json`, checkpoints/rollback, atomic multi-file transactions, `JIN.md`/`AGENTS.md`, Git helpers, CSV/gzip/PDF/SQLite readers, live `/models` discovery, `[[custom_agents]]`, **embedded `self_docs`**, **`jin-bansos`** proxy, and **Termux** helpers. |
| `jin-ext` | `extension.toml` discovery with strict `target` isolation (`tui` \| `desktop` \| `both`), **pure-Rust sandboxed WASM MVP runtime**, TUI overrides (`[ui]`, `[[widgets]]`, `[[commands]]`, `[[touch_buttons]]`, `[[keybindings]]`, `[[themes]]`, `[[panels]]`), Desktop overrides (`[desktop]`), `[[providers]]`, **`jin-bansos`**, `SKILL.md` loader, sandboxed JS **`codemode`**, MCP client (`stdio` + HTTP), and MCP server (`jin mcp serve`). |
| `jin-rpc` | JSON-lines stdio RPC (`--mode rpc`) and authenticated HTTP/1.1 server/client (`jin server` / `jin client`). |
| `jin-sdk` | Embeddable Rust SDK (`AgentBuilder`, `run_once`, sessions, security, subagents). |
| `jin-tui` | Elm-architecture UI (`ratatui` + `crossterm`) with **29+ themes** (7 AMOLED `#000000` + extension themes), dynamic layout rearrangement, extension widgets/commands/touch buttons/keybindings, `/create extension <prompt>` guided authoring, UTF-8 multiline editor, dirty-flag rendering for Termux, compact `< 60`-col mode, Markdown, colored diffs, **23 modals** (incl. `ExtensionPanel` + modal overrides), **58+ slash commands**, and **full EN/ES i18n**. |
| `jin-cli` | Single `jin` binary: `docs`, `bansos`, `server`, `client`, `sessions`, `tools`, `providers`, `extensions`, `skills`, `login`, `auth`, `doctor`, `stats`, `commit`, `review`, `mcp`, `watch`, `repo-map`, `remote`, `self-update`, and `completions`. |
| `jin-desktop-host` | Pure-Rust desktop runtime engine (`DesktopHost`) powering `jin-desktop` and the `jin-desktop-bridge` HTTP/SSE daemon: real `jin-core::Agent` streaming, `ApprovalBroker`, session management, keyring vault, live `/models`, sanitized `[desktop]` extension loader, and `PreviewProcessSupervisor`. |
| `jin-desktop` | Cross-platform **Pure-Rust** desktop application (`jin-desktop` Rust binary embedding the compiled `React 19 + TypeScript + Tailwind v4` bundle and `DesktopHost`) with expandable Live Preview and zero WebKit2GTK dependency, packaged for `.rpm`, `.deb`, `.AppImage`, `.dmg`, and `.msi`/NSIS. |

---

## 📚 Documentation (Also Embedded in Binary)

- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — Dual-host architecture separating the shared Rust engine from Terminal (`jin-tui`) and Desktop (`jin-desktop`, Pure Rust) UI layers and extension directories.
- [`docs/DESKTOP_DESIGN.md`](docs/DESKTOP_DESIGN.md) — Jin Desktop visual system, expandable Live Preview contract, separated animated Desktop SVG mockups, and `[desktop]` extensions.
- [`docs/EXTENSION_GUIDE.md`](docs/EXTENSION_GUIDE.md) — Complete guide for authoring `tui`, `desktop`, and `both` extensions, sandboxed WASM plugins, custom themes, UI panels, providers, MCP servers, `SKILL.md`, and `codemode`.
- [`docs/USER_GUIDE.md`](docs/USER_GUIDE.md) — Detailed CLI, `config.toml`, `/provider`, `/agent`, `/lang`, `/ext`, hooks, MCP, RPC, and Termux reference.
- [`docs/TUI_DESIGN.md`](docs/TUI_DESIGN.md) — `jin-tui` architecture, themes, extension UI slots, 23 modals, keybindings, animated Terminal SVG mockup, and slash commands.
- [`docs/assets/README.md`](docs/assets/README.md) — Animated vector SVG assets, separated host mockups, and VHS live GIF capture instructions.
- [`docs/RELEASE_CI.md`](docs/RELEASE_CI.md) — Strictly sequential per-package CI workflows (01→13), desktop installers (`.deb`, `.rpm`, `.AppImage`, `.dmg`, `.msi`/NSIS), SBOM SPDX, and PR review workflow.
