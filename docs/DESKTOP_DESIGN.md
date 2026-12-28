# Jin Desktop Design Guide (Tauri v2)

This document is **embedded inside the Jin Agent binary** via `self_docs` (`alias: desktop`). It describes the visual system, layout hierarchy, expandable Live Preview contract, and desktop-only extension model for **Jin Desktop**.

> For the terminal interface (`ratatui` / `crossterm`), see [`docs/TUI_DESIGN.md`](./TUI_DESIGN.md). Desktop and Terminal visual mockups and UI extensions are intentionally kept separate.

## 1. Visual Mockups (Desktop Only)

### Split Workbench (Docked Mini Preview)
![Jin Desktop split workbench with agent conversation and docked mini Live Preview](assets/mockups/desktop-workbench.jpg)

### Expanded Live Preview Mode
![Jin Desktop expanded full-canvas Live Preview with responsive viewport controls](assets/mockups/desktop-preview-expanded.jpg)

*(The Terminal TUI mockup lives separately in [`docs/TUI_DESIGN.md`](./TUI_DESIGN.md) and [`README.md`](../README.md).)*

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
| **Left Navigation Rail** | `244px` fixed (`lg+`), slide-over drawer on narrow widths | Navigation across `Workbench`, `Files`, `Docs`, `Desktop Extensions`, `Terminal Extensions`, and `Architecture`, plus Appearance switcher and runtime version (`Tauri v2` / `Web Preview`). |
| **Workbench (Center)** | Flexible (`min-w-0 flex-1`), collapses to `310px` rail when Live Preview is expanded | Agent transcript, crisp unified diffs, file lists, `"Preview"` / `"Open full canvas"` triggers, and bottom prompt composer. |
| **Live Preview (Right)** | `400px–460px` docked in `split` mode; expands to full main canvas in `expanded` mode; toggleable via `hidden` mode or `Ctrl+Shift+P` | Renders generated project UIs, editable live HTML source, or validated `localhost` dev servers with `Desktop (Fluid)`, `Tablet (768px)`, and `Mobile (390px)` presets. |

## 4. Expandable Live Preview Contract

- **Modes**: `split` (mini docked pane), `expanded` (dominant preview canvas with slim session rail), `hidden`.
- **Keyboard Shortcut**: `Ctrl+Shift+P` / `Cmd+Shift+P` toggles `split` ↔ `expanded`.
- **Sources**:
  - Generated HTML project templates (sandboxed `srcDoc`).
  - Live inline HTML buffer editor (`Code2` / `Eye` toggle).
  - Local dev server URL (`http://localhost:*` or `http://127.0.0.1:*` by default; explicit opt-in checkbox for remote `https://`).
- **Reload**: Clean iframe remount preserving active viewport width.

## 5. Desktop Extensions (`~/.jin/agent/desktop-extensions/`)

Desktop extensions use `target = "desktop"` and the `[desktop]` section in `extension.toml`:

```toml
name = "design-tokens"
version = "0.1.0"
target = "desktop"
description = "Inspect active CSS variables beside the preview"

[desktop]
accent_color = "#2dd4bf"
preview_layout = "split"

[desktop.css_vars]
--jin-accent = "#2dd4bf"

[[desktop.dock_panels]]
id = "tokens"
title = "Design Tokens"
zone = "inspector"
description = "Inspect active palette variables"

[[desktop.toolbar_actions]]
label = "Audit"
action = "tokens"
tooltip = "Open Design Tokens panel"
```

Terminal UI extensions (`[ui]`, `[[widgets]]`, `[[touch_buttons]]`, `[[commands]]`, `[[keybindings]]`, `[[themes]]`, `[[panels]]`) are never loaded into Jin Desktop. Shared functional extensions (`[[tools]]`, `[[providers]]`) work on both hosts.

## 6. Local Development & Verification

```bash
# Run unit tests for decoupled frontend logic
npm run test:desktop

# Type-check & build the React + Tailwind v4 bundle
npm run lint
npm run build

# Run native Tauri v2 desktop dev/build (requires GTK + WebKit2GTK on Linux)
cd jin-desktop && npx @tauri-apps/cli dev
cd jin-desktop && npx @tauri-apps/cli build
```
