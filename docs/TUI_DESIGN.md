# Diseño de la TUI Neo-Terminal Minimalista (`jin-tui`)

`jin-tui` implementa una interfaz de terminal basada en la arquitectura Elm sobre `ratatui 0.29` y `crossterm 0.28`, con hilo dedicado de entrada, canales `tokio::sync::mpsc`, **dirty-flag rendering** (ahorro de batería y CPU en Termux/móvil) y `TerminalGuard` RAII que restaura *raw mode*, pantalla alternativa, captura de ratón y *bracketed paste*.

## Arquitectura de módulos

- `themes.rs` — 8 temas (`neo-terminal`, `dark`, `light`, `high-contrast`, `neon`, `tokyo-night`, `catppuccin`, `gruvbox`), fondo transparente (`Color::Reset`), contraste corregido para búsquedas (`highlight_fg`) y fallback automático a **256 colores**.
- `keybindings.rs` — parser y matcher real de atajos configurables desde `~/.jin/agent/keybindings.toml`.
- `i18n.rs` — textos de la interfaz en **español (`es`)** e **inglés (`en`)**.
- `input_buf.rs` — editor multilínea seguro con UTF-8 (`Left`/`Right`/`Home`/`End`/`Ctrl+A`/`Ctrl+E`/`Ctrl+W`/`Ctrl+U`, `Shift+Enter`/`Alt+Enter`, autocompletado `@archivo`).
- `highlight.rs` — Markdown enriquecido (encabezados, negritas, cursivas, código inline, citas, reglas horizontales), resaltado por lenguaje (Rust, Python, JS/TS, Bash, JSON, TOML/YAML), líneas de código en bloques largos y *diffs* verde/rojo.
- `helpers.rs` — adjuntos, parser de `todo` y `submit_plan`, plantillas, historial persistente, límites de contexto reales por modelo, estimación de coste en USD, snapshot de Git, diagnóstico `/doctor`, sugerencias `@archivo`, extensiones/MCP y detección de comandos riesgosos.
- `state.rs` — `AppState`, **18 modales** (`ActiveModal`), cola de prompts, `unseen_while_scrolled`, métricas `tok/s`, *pins* y reducer puro `update()`.
- `ui.rs` — renderizado adaptable (`>= 90` cols con *Inspector* lateral configurable, `60..89` cols sin sidebar, `< 60` cols modo compacto Termux vertical), barra táctil opcional (`[Menu]`/`[Stop]`, `[Tools]`, `[Copy]`, `[Theme]`, `[v]`) y cálculo exacto `compute_transcript_max_scroll()`.
- `runner.rs` — loop asíncrono con cancelación por `Esc`, doble `Ctrl+C` para salir, `TuiAskHandler` interactivo, persistencia en caliente de preferencias en `config.toml`, rollback real de archivos en `/undo`, acciones `k`/`s` en `/agents` y todos los comandos `/`.

## Comandos Slash principales

`/help`, `/theme`, `/model`, `/provider`, `/login`, `/tree`, `/rename`, `/compact`, `/search`, `/latest`, `/focus`, `/sidebar`, `/tools [manage]`, `/thinking`, `/lang [en|es]`, `/copy`, `/retry`, `/undo`, `/export [md|json]`, `/diff`, `/templates`, `/agents`, `/ext`, `/mcp`, `/attach <ruta>`, `/pin`, `/pins`, `/doctor`, `/density`, `/bell`, `/touchbar`, `/transparent`, `/ascii`, `/clear`, `/quit`.

## Atajos configurables (`~/.jin/agent/keybindings.toml`)

```toml
quit = "ctrl+c"
cancel = "esc"
toggle_sidebar = "ctrl+b"
cycle_theme = "ctrl+t"
toggle_focus = "ctrl+f"
toggle_tools = "ctrl+o"
copy_code = "ctrl+y"
palette = "ctrl+k"
reverse_search = "ctrl+r"
diff = "ctrl+d"
help = "f1"
tree = "ctrl+g"
density = "alt+d"
jump_latest = "end"
```
