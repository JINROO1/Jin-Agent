# Visual Assets (`docs/assets/`)

All vector assets in this folder are **100% local SVGs** with embedded CSS/SMIL animations (zero external badge/CDN requests, rendering reliably offline, on mobile, and inside GitHub READMEs). Terminal TUI (`jin-tui`) and Desktop (`jin-desktop`) mockups are strictly separated.

## Shared & Overview SVGs
- `badges/` — Local SVG badges (`version.svg`, `rust.svg`, `platforms.svg`, `license.svg`, `ext.svg`).
- `banner.svg` — Animated dual-host hero banner with real v1.0.2 metrics (`9+1` crates, `44+` providers, `41` tools, `29+4` themes, `.rpm`/`.deb`/`.dmg`).
- `demo-main.svg` — Animated Neo-Terminal workspace mockup showing live SSE streaming, embedded `self_docs`, subagent progress, `target = "tui"` isolation, colored diffs, and the Inspector sidebar.
- `demo-providers-agents.svg` — Animated showcase of 44+ provider presets, OS keyring / `secrets.json`, Ollama + `local-echo`, live `/models` sync across TUI + Desktop, and `/agent` subagent orchestration.
- `demo-themes.svg` — Animated gallery combining Jin Desktop's 4 appearance presets (`Obsidian`, `Paper`, `Graphite`, `AMOLED`) and Jin TUI's 29 palettes (7 pure `#000000` AMOLED + custom extension `[[themes]]`).

## Separated Host Mockups (`docs/assets/mockups/`)

### Jin Desktop (`jin-desktop`, Tauri v2)
- `mockups/desktop-workbench.svg` — Animated split workbench mockup showing live `jin-desktop-host` SSE streaming, `read_file` / `edit_file` unified diff, `CapabilityGate` approval banner, and auto-reloading docked Live Preview.
- `mockups/desktop-preview-expanded.svg` — Animated Expanded Live Preview (`Ctrl+Shift+P`) mockup showing the `310px` session rail, `PreviewProcessSupervisor`, and responsive `Desktop` / `768px` / `390px` viewport cycling.
- `mockups/desktop-workbench.jpg` — Live headless-Chromium runtime capture of the Jin Desktop split workbench (`http://localhost:3000`).
- `mockups/desktop-preview-expanded.jpg` — Live headless-Chromium runtime capture of the Jin Desktop expanded Live Preview mode.

### Jin Terminal (`jin-tui`, Neo-Terminal)
- `mockups/terminal-tui.svg` — Animated `ratatui 0.29` / `crossterm 0.28` mockup with dirty-flag render indicator, `target = "tui"` isolation badge, colored unified diff, Inspector column, and Termux touch bar.
- `mockups/terminal-tui-mockup.jpg` — Standalone Neo-Terminal TUI visual capture.

## Capturing Live Terminal GIFs

After building `jin` locally:

```bash
cargo build --release -p jin-cli
export PATH="$PWD/target/release:$PATH"
vhs docs/assets/capture.tape
```
