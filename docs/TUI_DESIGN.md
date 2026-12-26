# Diseño de la TUI Neo-Terminal Minimalista (`jin-tui`)

`jin-tui` implementa una interfaz de terminal basada en la arquitectura Elm sobre `ratatui 0.29` y `crossterm 0.28`, desacoplada en un hilo dedicado de entrada y canales asíncronos `tokio::sync::mpsc`.

## Arquitectura del bucle de eventos

```text
Hilo crossterm (KeyEvent) ────(mpsc::Sender)───┐
Bucle Agent tokio (AgentEvent) (mpsc::Sender)──┼──► AppState + update() ──► draw(frame, &AppState)
Subagent wakeups (SubagentEvent) (mpsc) ───────┤
Ticker de animación (120 ms) ──────────────────┘
```

- **Estado (`jin-tui/src/state.rs`)**: Transcripción completa de la sesión, buffers de streaming en tiempo real (texto y bloques de razonamiento), tarjeta de herramienta activa, tema activo, atajos cargados, modales (`Help` / `Tree`), cola de notificaciones toast, historial de entrada, scroll y estado de subagentes.
- **Reducer (`update`)**: Función pura de transición de estado para eventos de teclado, chunks de streaming, herramientas, compactación de contexto, notificaciones de subagentes, búsqueda, cambio de tema y salida segura.
- **Renderizado (`jin-tui/src/ui.rs`)**: Función pura `draw(frame, &AppState)` con bordes redondeados, layout adaptable, resaltado de sintaxis en bloques Markdown, medidor de tokens de contexto, tarjetas colapsables, barra de autocompletado slash, modales y toasts flotantes.
- **Runner (`jin-tui/src/runner.rs`)**: Gestiona `TerminalGuard` RAII (restaura el modo normal de terminal al salir o ante errores), el sondeo de eventos, el despacho de comandos slash y la copia al portapapeles vía OSC 52.

## Diseño adaptable (Desktop / Móvil vertical y horizontal)

- **Ancho amplio (`width >= 90` columnas)**: Encabezado de estado + Transcripción principal + Panel lateral Inspector (`28` columnas con modelo, nivel de thinking, herramientas activas, mensajes, uso de tokens y subagentes) + Barra inferior de entrada.
- **Ancho compacto (`width < 90` columnas)**: El panel lateral se colapsa automáticamente para que pantallas pequeñas o terminales móviles en vertical/horizontal mantengan el máximo espacio legible en la transcripción.
- **Modo Enfoque (`Ctrl+F`)**: Oculta encabezado y barra lateral para dedicar toda la pantalla al diálogo y al código.

## Temas integrados (`Ctrl+T` o `/theme <nombre>`)

1. `neo-terminal` (por defecto) — fondo oscuro profundo con acentos verde menta y cyan.
2. `dark` — paleta oscura neutra de bajo contraste fatigante.
3. `light` — tema claro de alta legibilidad.
4. `high-contrast` — contraste máximo negro/blanco para accesibilidad.
5. `neon` — acentos cyan y magenta de alto contraste.

## Atajos de teclado por defecto

| Atajo | Acción |
| --- | --- |
| `Ctrl+C` | Salir limpiamente de Jin Agent (restaura el terminal) |
| `Ctrl+B` | Mostrar u ocultar el panel lateral Inspector |
| `Ctrl+T` | Rotar al siguiente tema visual en caliente |
| `Ctrl+F` | Activar o desactivar Modo Enfoque |
| `Ctrl+O` | Expandir o colapsar tarjetas de herramientas y bloques thinking |
| `Ctrl+Y` | Copiar el último bloque de código al portapapeles (OSC 52) |
| `End` | Saltar al último mensaje (*Jump to latest*) |
| `PgUp` / `PgDn` | Desplazar la transcripción arriba / abajo |
| `Up` / `Down` | Navegar el historial de prompts (o el modal `/tree`) |
| `Tab` | Autocompletar comando slash activo |

## Comandos Slash en la TUI

| Comando | Descripción |
| --- | --- |
| `/help` | Abre o cierra el panel de ayuda |
| `/theme <nombre>` | Cambia el tema (`neo-terminal`, `dark`, `light`, `high-contrast`, `neon`) |
| `/tree` | Abre la vista en árbol de sesiones guardadas |
| `/compact` | Ejecuta compactación `context-projection` manualmente |
| `/search <texto>` | Resalta coincidencias dentro de la transcripción |
| `/latest` | Salta al final de la transcripción |
| `/focus` | Alterna el Modo Enfoque |
| `/sidebar` | Alterna el panel lateral Inspector |
| `/tools` | Expande o colapsa tarjetas de herramientas |
| `/thinking` | Rota el nivel de razonamiento (`off` → `low` → `medium` → `high`) |
| `/clear` | Limpia la barra de entrada y el filtro de búsqueda |
| `/quit` | Sale de Jin Agent |

## Personalización de atajos (`~/.jin/agent/keybindings.toml`)

```toml
quit = "ctrl+c"
toggle_sidebar = "ctrl+b"
cycle_theme = "ctrl+t"
toggle_focus = "ctrl+f"
toggle_tools = "ctrl+o"
copy_code = "ctrl+y"
jump_latest = "end"
```
