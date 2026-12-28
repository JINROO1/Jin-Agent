# Jin Desktop Design Guide (Tauri v2)

This document is **embedded inside the Jin Agent binary** via `self_docs` (`alias: desktop`). It describes the visual system, layout hierarchy, expandable Live Preview contract, and desktop-only extension model for **Jin Desktop**.

> For the terminal interface (`ratatui` / `crossterm`), see [`docs/TUI_DESIGN.md`](./TUI_DESIGN.md). Desktop and Terminal visual mockups and UI extensions are intentionally kept separate.

## 1. Visual Mockups (Desktop Only — Animated SVG)

All Jin Desktop mockups are **animated vector SVGs** strictly separated from Terminal TUI (`jin-tui`) visuals:

### Split Workbench (Docked Mini Preview)
![Animated Jin Desktop split workbench mockup with streaming agent, ApprovalBanner capability gate, and auto-reloading docked Live Preview](assets/mockups/desktop-workbench.svg)

### Expanded Live Preview Mode (`Ctrl+Shift+P`)
![Animated Jin Desktop expanded Live Preview mockup with 310px Session Context rail and animated Desktop/768px/390px viewport switcher](assets/mockups/desktop-preview-expanded.svg)

*(Terminal TUI mockups live separately in [`docs/TUI_DESIGN.md`](./TUI_DESIGN.md) and [`README.md`](../README.md).)*

## 2. Design Principles

1. **Flat Single-Elevation Hierarchy**: Surfaces use subtle `1px` hairline borders and restrained tonal delta (no nested card sandwiches, no thick left accent bars, no decorative pulsing dots).
2. **Typography**:
   - UI & prose: `Plus Jakarta Sans`
   - Code, diffs, paths, and tabular metrics: `JetBrains Mono` (`tabular-nums`)
3. **60–30–10 Color Discipline**: Neutral canvas (`60%`), structural panels and dividers (`30%`), and a single high-intent accent (`10%`) reserved for active navigation, focus, and primary actions.
4. **Built-in Semantic Themes** (synced with `:root` / `html[data-theme]` + `@custom-variant dark`):
   - `obsidian` (default dark, `#0B0F14` canvas, `#2DD4BF` teal accent)
   - `paper` (daylight light, `#F6F7F9` canvas, `#0D9488` teal accent)
   - `graphite` (neutral slate dark, `#111113` canvas, `#38BDF8` sky accent)
   - `amoled` (pure OLED `#000000` canvas, `#34D399` emerald accent)

## 3. Workspace Layout

| Zone | Width / Behavior | Purpose |
| --- | --- | --- |
| **Left Navigation Rail** | `244px` fixed (`lg+`), slide-over drawer on narrow widths | Navigation across `Workbench`, `Files`, `Docs`, `Providers`, `Desktop Extensions`, `Terminal Extensions`, and `Architecture`, plus Appearance switcher and runtime label (`Tauri v2` / `Web Preview`). |
| **Workbench (Center)** | Flexible (`min-w-0 flex-1`), collapses to `310px` rail when Live Preview is expanded | Real streaming `jin-core` transcript, collapsible reasoning & tool execution cards, compact unified diffs, interactive permission approval banner (`Allow once` / `Allow session` / `Always allow` / `Deny`), persistent **Sessions** drawer (new, open, rename, fork, delete, Markdown export, compact, checkpoint undo), trusted extension toolbar actions, and prompt composer with live Stop/Cancel. |
| **Live Preview (Right)** | `400px–460px` docked in `split` mode; expands to full main canvas in `expanded` mode; toggleable via `hidden` mode or `Ctrl+Shift+P` | Renders workspace HTML files (via confined `/preview-fs/`), supervised local dev servers (`npm run dev|preview|start|serve`), editable live HTML buffer, or optional sandbox samples across `Desktop (Fluid)`, `Tablet (768px)`, and `Mobile (390px)` presets. Automatically reloads when the agent emits `FileChanged`. |

## 4. Expandable Live Preview Contract

- **Modes**: `split` (mini docked pane), `expanded` (dominant preview canvas with slim session rail), `hidden`.
- **Keyboard Shortcut**: `Ctrl+Shift+P` / `Cmd+Shift+P` toggles `split` ↔ `expanded`.
- **Sources**:
  - Detected workspace `.html` files served safely through `DesktopHost::read_preview_asset`.
  - Supervised allowlisted local dev server scripts (`dev`, `preview`, `start`, `serve`) or discovered localhost ports (`http://localhost:*` / `http://127.0.0.1:*` by default; explicit opt-in checkbox for remote `https://`).
  - Live inline HTML buffer editor (`Code2` / `Eye` toggle) and optional sandbox sample previews.
- **Auto-Reload**: Subscribes to `HostEvent::PreviewReload` emitted by `jin-desktop-host` whenever an agent tool writes, edits, or rolls back a file.

## 5. Desktop Extensions (`~/.jin/agent/desktop-extensions/`)

Desktop extensions use `target = "desktop"` and the `[desktop]` section in `extension.toml`. Once trusted in **Desktop Extensions** (persisted in `~/.jin/agent/extensions_trust.toml`), `jin-desktop-host` safely loads:

- Validated `accent_color` hex tokens and allowlisted `--jin-*` CSS custom properties (`url(...)`, braces, and semicolons are blocked).
- Toolbar action buttons (`panel:<id>`, `preview:expand`, `preview:split`).
- Confined HTML dock panels (`entry = "panel.html"`) rendered inside a sandboxed iframe modal.

Terminal UI extensions (`[ui]`, `[[widgets]]`, `[[touch_buttons]]`, `[[commands]]`, `[[keybindings]]`, `[[themes]]`, `[[panels]]`) are never loaded into Jin Desktop. Shared functional extensions (`[[tools]]`, `[[providers]]`) work on both hosts.

## 6. Cross-Platform Icons, Packaging & Verification

App icons live in `jin-desktop/src-tauri/icons/` (`app-icon.svg`, `32x32.png`, `64x64.png`, `128x128.png`, `128x128@2x.png`, `icon.png`, `icon.icns`, `icon.ico`, Microsoft Store logos, `ios/`, and `android/`), wired in `jin-desktop/src-tauri/tauri.conf.json` for `.rpm`, `.deb`, `.AppImage`, `.dmg`, and `.msi`/NSIS installers.

```bash
# Run pure-Rust desktop host unit tests (real Agent loop, approvals, sessions, extensions, preview)
cargo test -p jin-desktop-host --lib

# Build the loopback Rust bridge daemon used by the browser workbench
npm run build:bridge

# Run unit tests for decoupled frontend logic
npm run test:desktop

# Type-check & build the React + Tailwind v4 bundle
npm run lint
npm run build

# Run native Tauri v2 desktop dev/build (requires GTK3, WebKit2GTK 4.1, and rpm/dpkg on Linux)
cd jin-desktop && npx @tauri-apps/cli dev
cd jin-desktop && npx @tauri-apps/cli build --bundles deb,rpm
```
