# Jin Agent Dual-Host Architecture

This document is **embedded inside the Jin Agent binary** via `self_docs` (`alias: architecture`). It defines the boundary between the shared pure-Rust agent engine and its two independent user interfaces: **Jin Terminal (`jin-tui`)** and **Jin Desktop (`jin-desktop`, Tauri v2)**.

## 1. Core Principle

One shared engine. Two purpose-built interfaces. **Never mix UI extensions across hosts.**

```mermaid
flowchart TB
    subgraph Shared["Shared Rust Engine (identical across platforms)"]
        SEC["jin-security<br/>CapabilityGate · CommandMediator · Redaction · Trust"]
        SUB["jin-subagent<br/>Async Subagents · Budgets · Profiles"]
        CORE["jin-core<br/>Agent Loop · 44+ Providers · Tools · Memory · self_docs"]
        EXT["jin-ext<br/>ExtensionManager · WASM · MCP · Skills · Codemode"]
        RPC["jin-rpc / jin-sdk<br/>Stdio JSON-lines · HTTP Server · Embeddable SDK"]
    end

    subgraph TerminalHost["Terminal Host (jin-tui + jin-cli)"]
        TUI["ratatui + crossterm<br/>Single static binary · Desktop & Termux"]
        TUI_EXT["~/.jin/agent/extensions/<br/>target = \"tui\"<br/>[ui], [[widgets]], [[commands]], [[themes]], [[panels]]"]
    end

    subgraph DesktopHost["Desktop Host (jin-desktop, Tauri v2)"]
        DESK["React + Vite + TypeScript + Tailwind v4<br/>Windows · macOS · Linux installers"]
        PREV["Expandable Live Project Preview<br/>Split ↔ Full Canvas · 1440 / 768 / 390 · Sandboxed iframe"]
        DESK_EXT["~/.jin/agent/desktop-extensions/<br/>target = \"desktop\"<br/>[desktop], CSS vars, dock_panels, toolbar_actions"]
    end

    CORE --> TUI
    EXT --> TUI_EXT
    TUI_EXT --> TUI

    CORE --> DESK
    CORE --> PREV
    EXT --> DESK_EXT
    DESK_EXT --> DESK
```

## 2. Crate & Directory Ownership

| Component | Path | Responsibility |
| --- | --- | --- |
| `jin-security` | `jin-security/` | Two-stage capability gates, command validation, secret redaction, SHA-256 pinning, OS keyring / `0600` vault. |
| `jin-subagent` | `jin-subagent/` | Isolated subagent execution, budgets, steering, parallel/sequential orchestration. |
| `jin-core` | `jin-core/` | Streaming agent loop, provider registry, live `/models` discovery with DNS/IPv4/no-proxy fallback, checkpoints, compaction, and embedded `self_docs`. |
| `jin-ext` | `jin-ext/` | Extension discovery, `ExtensionTarget` (`tui` \| `desktop` \| `both`), pure-Rust WASM MVP runtime, MCP client/server, `SKILL.md` loader, JS codemode. |
| `jin-rpc` | `jin-rpc/` | JSON-lines stdio RPC and authenticated HTTP API for automation and remote clients. |
| `jin-sdk` | `jin-sdk/` | Embeddable Rust SDK for external integrations. |
| `jin-tui` | `jin-tui/` | Terminal UI built with `ratatui` + `crossterm`, 29+ themes, AMOLED mode, Termux compact layout, EN/ES i18n. |
| `jin-cli` | `jin-cli/` | Single CLI binary (`jin`) for headless prompts, diagnostics, MCP serving, and launching `jin-tui`. |
| `jin-desktop-host` | `jin-desktop-host/` | Pure-Rust desktop runtime engine (`DesktopHost`) with zero GTK/WebKit dependency: wraps `jin-core::Agent` streaming, `ApprovalBroker`, `SessionManager`, `JinConfig` / keyring vault, live `/models` discovery, `ExtensionTrustStore` + sanitized `[desktop]` UI loader, and `PreviewProcessSupervisor`. Also ships the loopback `jin-desktop-bridge` HTTP/SSE daemon. |
| `jin-desktop` | `jin-desktop/` | Standalone Tauri v2 desktop app (React frontend + thin `src-tauri/` adapter delegating every IPC command to `jin-desktop-host`) for Windows, macOS, and Linux installers. |

> **Why `jin-desktop-host` is separate from `jin-desktop/src-tauri`:** headless Linux containers and Termux/Android environments do not ship GTK/WebKit2GTK development headers. Keeping all real desktop backend logic inside `jin-desktop-host` lets `cargo test -p jin-desktop-host`, `cargo check --workspace`, and the live browser bridge (`jin-desktop-bridge`) compile and run everywhere, while `jin-desktop/src-tauri` remains a thin native Tauri v2 wrapper packaged sequentially by `.github/workflows/pkg-desktop-*.yml`.

## 3. Extension Target Separation (`jin-ext`)

Because terminal cells/keyboard workflows and desktop windows/mouse/WebView workflows are fundamentally different, UI extensions are **strictly separated**:

| Target | Default Directory | Manifest Sections | Loaded By |
| --- | --- | --- | --- |
| `tui` | `~/.jin/agent/extensions/` | `[ui]`, `[[widgets]]`, `[[commands]]`, `[[touch_buttons]]`, `[[keybindings]]`, `[[themes]]`, `[[panels]]` | `jin-tui` only |
| `desktop` | `~/.jin/agent/desktop-extensions/` | `[desktop]` (`accent_color`, `css_vars`, `dock_panels`, `toolbar_actions`, `preview_layout`) | `jin-desktop` only |
| `both` | Either directory | Functional only: `[[tools]]`, `[[providers]]` (plus MCP servers and `SKILL.md` skills) | Both hosts |

### Automatic Default Resolution
When `target` is omitted from `extension.toml`, `ExtensionManifest::effective_target()` resolves safely:
- Any terminal UI section (`[ui]`, `[[widgets]]`, `[[themes]]`, `[[panels]]`, `[[commands]]`, `[[touch_buttons]]`, `[[keybindings]]`) → **`tui`**.
- `[desktop]` section → **`desktop`**.
- Functional-only (`[[tools]]` / `[[providers]]`) → **`both`**.

Both `jin-tui` and `jin-desktop` call `ExtensionManager::discover_dir_for_target(...)`, preventing cross-host UI leakage.

## 4. Shared User Data

Both hosts read the same local Jin home (`~/.jin/agent/`):
- `config.toml` — Providers, custom providers, discovered model cache, agents, preferences.
- `sessions/` — Persisted conversation sessions.
- `memory/` — Persistent semantic/bank memory.
- `extensions_trust.toml` — Trust state and SHA-256 pins for all extensions.
- `skills/` — Shared `SKILL.md` packages.

UI-only extensions remain isolated in `extensions/` (Terminal) vs `desktop-extensions/` (Desktop).

## 5. Desktop Preview Security Model

Jin Desktop's docked/expandable **Live Preview** enforces three safeguards:
1. **URL Validation** (`validate_preview_url` in both Rust and TypeScript): allows only `http://` and `https://`, blocks `javascript:`, `data:`, `file:`, and cloud metadata endpoints (`169.254.169.254`), and restricts origins to `localhost` / `127.0.0.1` / `[::1]` unless remote HTTPS is explicitly enabled.
2. **Sandboxed Rendering**: template and custom HTML previews execute in `<iframe sandbox="allow-scripts allow-forms">` (no `allow-same-origin` access to the host workbench).
3. **Confined File Reader**: `resolve_confined_file` rejects traversal (`..`), symlinks, hidden/generated directories (`.git`, `target`, `node_modules`, `dist`), and files larger than 512 KiB.

## 6. Cross-Platform Packaging, Icons & Bridge

- **Sequential Package CI (Steps 01→13, [`docs/RELEASE_CI.md`](./RELEASE_CI.md))**: `.github/workflows/ci.yml` runs workspace verification first, then each CLI/TUI target (`pkg-cli-*.yml`) and each **Jin Desktop** installer (`pkg-desktop-linux-deb.yml`, `pkg-desktop-linux-rpm.yml`, `pkg-desktop-linux-appimage.yml`, `pkg-desktop-macos-dmg.yml`, `pkg-desktop-windows-installer.yml`) executes sequentially (`workflow_run`), followed by `release-publish.yml` generating `SHA256SUMS.txt` and `sbom-spdx.json`.
- **Desktop Icons**: Full cross-platform icon set lives in `jin-desktop/src-tauri/icons/` (`32x32.png`, `128x128.png`, `128x128@2x.png`, `icon.icns`, `icon.ico`).
- **Web Preview Bridge (`server.mjs`)**: Serves `jin-desktop/dist/` on port `3000` and proxies `/api/*` + SSE events to `jin-desktop-bridge` (`jin-desktop-host`) over loopback.
