# Visual Assets (`docs/assets/`)

All assets in this folder are **100% animated vector SVGs** (zero static `.jpg`/`.png` mockups and zero external badge/CDN requests, rendering reliably offline, on mobile, and inside GitHub READMEs). **Jin Terminal (`jin-tui`)** and **Jin Desktop (`jin-desktop`)** mockups are strictly separated.

## Shared & Overview SVGs
- `badges/` — Local SVG badges (`version.svg`, `rust.svg` `10 crates`, `platforms.svg`, `license.svg`, `ext.svg`).
- `banner.svg` — Animated dual-host hero banner with real v1.0.2 metrics (`10` Pure-Rust crates, `44+` providers, `41` tools, `29+4` themes, `.rpm`/`.deb`/`.AppImage`/`.dmg`/`.msi`).
- `demo-main.svg` — Animated Neo-Terminal workspace showcase showing live SSE streaming, embedded `self_docs`, subagent progress, `target = "tui"` isolation, colored diffs, and the Inspector sidebar.
- `demo-providers-agents.svg` — Animated showcase of 44+ provider presets, OS keyring / `secrets.json`, Ollama + `local-echo`, live `/models` sync across TUI + Desktop, and `/agent` subagent orchestration.
- `demo-themes.svg` — Animated gallery clearly separated into Jin Desktop's 4 appearance presets (`Obsidian`, `Paper`, `Graphite`, `AMOLED`) and Jin TUI's 29 palettes (7 pure `#000000` AMOLED + custom extension `[[themes]]`).

## Separated Host Mockups (`docs/assets/mockups/`)

### Jin Desktop (`jin-desktop`, Pure Rust)
- `mockups/desktop-workbench.svg` — Animated vector mockup faithful to `Sidebar` (`244px`, Obsidian/Paper/Graphite/AMOLED), `AgentWorkbench` (`Sessions`, `Tokens`, diffs), `ApprovalBanner` (`Allow once` / `Allow session` / `Always allow` / `Deny`), and docked auto-reloading `LivePreviewPane`.
- `mockups/desktop-preview-expanded.svg` — Animated vector mockup faithful to Expanded Live Preview (`Ctrl+Shift+P`), showing the `244px` sidebar, `310px` compact `Session Context` rail, `PreviewProcessSupervisor`, and responsive `Fluid` / `768px` / `390px` viewport cycling.

### Jin Terminal (`jin-tui`, Neo-Terminal)
- `mockups/terminal-tui.svg` — Animated vector mockup faithful to `ratatui 0.29` / `crossterm 0.28` rounded borders, status header (`● READY` ↔ `⠋ working`), `Transcript` with right scrollbar thumb and colored diffs, `Inspector` column (`Theme`/`Git`/`Context Gauge`/`Changed files`/`Tasks`/`Subagents`), `Prompt` quick buttons (`[↵] [📋] [➤]`), and Termux touch bar.

## Capturing Live Terminal GIFs

After building `jin` locally:

```bash
cargo build --release -p jin-cli
export PATH="$PWD/target/release:$PATH"
vhs docs/assets/capture.tape
```
