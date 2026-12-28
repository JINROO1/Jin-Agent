# Neo-Terminal TUI Design (`jin-tui`)

> This guide covers the **terminal UI (`jin-tui`)** only. For the **Jin Desktop (Tauri v2)** workbench, expandable Live Preview, and desktop-only extensions, see [`docs/DESKTOP_DESIGN.md`](./DESKTOP_DESIGN.md) and [`docs/ARCHITECTURE.md`](./ARCHITECTURE.md).

![Animated Jin Terminal TUI mockup showing monospace diffs, Inspector sidebar, and Termux touch bar](assets/mockups/terminal-tui.svg)

![Jin Terminal TUI mockup showing monospace diffs and Inspector sidebar](assets/mockups/terminal-tui-mockup.jpg)

`jin-tui` implements an Elm-architecture terminal UI built on `ratatui 0.29` and `crossterm 0.28`, featuring a dedicated input thread, `tokio::sync::mpsc` event channels, **dirty-flag rendering** (low CPU/battery usage on Termux/mobile), and an RAII `TerminalGuard` that restores raw mode, alternate screen, mouse capture, and bracketed paste cleanly on exit.

## Module Architecture

- `themes.rs` — **29 built-in themes** (`neo-terminal`, `dark`, `light`, `high-contrast`, `neon`, `tokyo-night`, `catppuccin`, `gruvbox`, `dracula`, `nord`, `solarized-dark`, `solarized-light`, `monokai-pro`, `one-dark`, `rose-pine`, `rose-pine-dawn`, `kanagawa`, `everforest`, `ayu-dark`, `synthwave-84`, `oxocarbon`, `github-dark`, and **7 pure `#000000` AMOLED palettes**), **plus custom `[[themes]]` overrides contributed by trusted extensions**, transparent background mode (`Color::Reset`), contrast-safe search highlights, and 256-color fallback.
- `keybindings.rs` — Configurable shortcut parser/matcher loaded from `~/.jin/agent/keybindings.toml`.
- `i18n.rs` — Complete live localization in **English (`en`, default)** and **Spanish (`es`)** via `/lang en | es`, covering the header, welcome screen, Inspector sidebar, suggestions, touch bar, and all **23 modals**.
- `input_buf.rs` — UTF-8 safe multiline editor (`Left`/`Right`/`Home`/`End`/`Ctrl+A`/`Ctrl+E`/`Ctrl+W`/`Ctrl+U`, `Shift+Enter`/`Alt+Enter`, `@file` autocomplete, copy/paste, and selection).
- `highlight.rs` — Rich Markdown rendering, syntax highlighting (Rust, Python, JS/TS, Bash, JSON, TOML/YAML), line numbers for long code blocks, and colored unified diffs.
- `helpers.rs` — Attachments, `todo`/`submit_plan` parsers, templates, persistent history, model context limits, USD cost estimates, Git snapshots, `/doctor` checks, extensions/MCP loaders, and risk detection.
- `state.rs` — Central `AppState`, `ActiveModal` (23 modals including `ExtensionPanel`), `AgentEditorState`, `AddProviderFormState`, slash command catalog (**58 built-in commands incl. `/create` + dynamic extension `[[commands]]`**), extension UI overrides (`ExtUiOverrides`, `ExtWidgetItem`, `ExtCommandItem`, `ExtTouchButtonItem`, `ExtKeybindingItem`), and theme/provider/model filters.
- `ui.rs` — Stateless rendering layer with wide, narrow, and compact (`< 60` cols) Termux layouts, **dynamic `VSlot` arrangement** (`header_position`, `sidebar_position`, `input_position`), extension `[[widgets]]` rendering in `header`/`sidebar`/`welcome`/`footer`/`status_bar`, custom `[[touch_buttons]]`, and `modal_popup_block()` applying `modal_title_overrides` and `modal_footer_banner` across all **23 native modals**.
- `runner.rs` — Event loop, mouse handling, async streaming bridge, `/provider` + `/login` + live `/models`, `/agent` multiline editor, `/create extension <prompt>` (`self_docs`-guided authoring), `/ext` + `/ext refresh` + `/ext panel <id>`, live trust/kill-switch UI hot-reload, extension `[[commands]]` output routing (`note|toast|panel|prompt`), global `[[keybindings]]`, and `/theme` live preview.

## Extension-Driven UI Customization Architecture

Trusted extensions (`ExtensionTrustState::Trusted` via `jin-ext`) can customize every visible element of `jin-tui` cleanly without forking the binary:

- **Layout Rearrangement (`compute_main_layout` & `compute_touch_regions`)**: `[ui]` supports `header_position` (`top|bottom|hidden`), `sidebar_position` (`right|left`), `input_position` (`bottom|top`), and `hide_default_welcome`. Mouse hit-testing derives directly from the same layout calculation so sidebar, transcript, and touch-bar clicks remain exact in any arrangement.
- **Chrome & Text Overrides**: `[ui]` lets trusted extensions customize `brand_title`, `welcome_subtitle`, `input_placeholder`, and idle `status_ready`.
- **Template & Command Widgets (`[[widgets]]`)**: Render custom styled text or command/WASM output inside `header`, `sidebar`, `welcome`, and `footer`/`status_bar` slots with live `{provider}`, `{model}`, `{branch}`, `{tokens}`, `{workdir}`, `{theme}`, and `{lang}` interpolation.
- **Commands, Touch Bar & Global Keys**: `[[commands]]` integrates into `/` autocomplete, Command Palette, and `/help`; `[[touch_buttons]]` injects custom hex-colored buttons into the touch bar (`TouchAction::Custom(usize)`); `[[keybindings]]` binds global key chords and auto-registers them in `/help`.
- **All 23 Native Modals**: `modal_popup_block()` maps every `ActiveModal` variant to its canonical `modal_key()` so `[ui.modal_title_overrides]` and `[ui.modal_footer_banner]` customize any native dialog consistently.
- **Hot-Reload & Kill-Switch**: `/ext refresh` (or toggling trust/kill inside `/ext`) immediately invokes `reload_extension_ui_state()`, stripping killed or untrusted extension overrides at runtime.

## All 23 Modals

1. `Help` — Shortcuts and slash-command reference (`Ctrl+?` / `/help`)
2. `Tree` — Session tree navigator (`/tree`)
3. `CommandPalette` — Fuzzy command palette (`Ctrl+K` / `Ctrl+P`)
4. `ReverseSearch` — Reverse prompt history search (`Ctrl+R`)
5. `ProviderPicker` — Searchable presets + custom + trusted extension providers (`/provider`)
6. `ModelPicker` — Searchable model picker with live remote `/models` discovery (`/model`)
7. `ThemePicker` — Unified live-preview theme picker for the 29 built-in themes + trusted extension `[[themes]]` (`29 + N` total, swatches, `[ext]` badge, `Enter` apply & persist, `Esc` revert) (`/theme`)
8. `Login` — Masked API key entry (`/login`)
9. `AddProvider` — Custom provider wizard (`Ctrl+N` / `/provider add`)
10. `Diff` — Unified Git diff viewer (`/diff`)
11. `Agents` — Active subagent inspector (`/agents`)
12. `AgentProfiles` — Custom agents & linked subagents manager (`/agent`)
13. `AgentEditor` — Multiline system prompt editor (`Ctrl+Y`/`Ctrl+V`/`Ctrl+S`)
14. `ToolsExt` — Tools, Extensions, and MCP manager (`/tools manage`, `/ext`, `/mcp`)
15. `ExtensionPanel` — Interactive scrollable modal rendered by a trusted extension `[[panels]]` entry (`/ext panel <id>`)
16. `Templates` — Reusable prompt templates (`/templates`)
17. `CopyPicker` — Selective code-block / reply copy picker (`/copy`)
18. `Doctor` — Environment diagnostics (`/doctor`)
19. `Pins` — Pinned message jump list (`/pins`)
20. `Ask` — Interactive agent question prompt
21. `PlanApproval` — Plan review and approval dialog
22. `Approval` — Sensitive tool/command approval dialog
23. `Confirm` — General confirmation dialog
