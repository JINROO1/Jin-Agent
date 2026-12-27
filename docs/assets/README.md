# Visual Assets (`docs/assets/`)

All visual assets in this folder are **100% local SVGs** (zero external badge/CDN requests, so they render reliably on mobile, VPNs, private repos, and offline).

- `badges/` — Local SVG badges (`version.svg`, `rust.svg`, `platforms.svg`, `license.svg`, `ext.svg`).
- `banner.svg` — Animated Neo-Terminal hero banner with workspace metrics.
- `demo-main.svg` — Animated workspace mockup showing live SSE streaming, embedded `self_docs`, subagent progress, colored diffs, and the Inspector sidebar.
- `demo-providers-agents.svg` — Dual animated showcase of `/provider` (`/login` + live `/models` + custom/extension providers) and `/agent` (multiline prompt editor + linked subagents).
- `demo-themes.svg` — Animated gallery of built-in themes, pure `#000000` AMOLED palettes, and custom extension `[[themes]]`.

> **Note:** the SVGs above are animated vector mockups based on `jin-tui/src/themes.rs` and `jin-tui/src/ui.rs`, not OS-captured terminal screenshots.

## Capturing Live Terminal GIFs

After building `jin` locally:

```bash
cargo build --release -p jin-cli
export PATH="$PWD/target/release:$PATH"
vhs docs/assets/capture.tape
```
