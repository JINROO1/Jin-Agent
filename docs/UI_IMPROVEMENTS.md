# Mejoras de la interfaz (TUI `jin-tui`)

Lista viva de evolución UX/UI para **Jin Terminal (`jin-tui`)** en PC y **Termux (Android)**. Marca cada casilla (`[x]`) al completarla y verificarla.

> Para la interfaz gráfica instalable en escritorio (**Jin Desktop**, Rust puro + Live Preview + extensiones `[desktop]`), consulta [`docs/DESKTOP_DESIGN.md`](./DESKTOP_DESIGN.md) y [`docs/ARCHITECTURE.md`](./ARCHITECTURE.md).

## 1. Comodidad al escribir y controlar el flujo

- [x] **Edición real del input con cursor visible**: soporte completo de `Left`, `Right`, `Home`, `End`, `Ctrl+A`, `Ctrl+E`, `Ctrl+W`, `Ctrl+U` y manejo UTF-8 seguro para tildes, `ñ` y emojis (`input_buf.rs`).
- [x] **Input multilínea autoajustable**: saltos de línea (`Shift+Enter` / `Alt+Enter`) y ampliación dinámica de altura en mensajes largos.
- [x] **Cola de mensajes cuando el agente está ocupado**: encolado automático del siguiente prompt indicando cuántos están en espera.
- [x] **Cancelar turno sin salir del programa**: `Esc` o `Ctrl+C` durante streaming aborta el turno activo sin cerrar la sesión.
- [x] **Autocompletado navegable y contextual**: menú de comandos `/` y `[[commands]]` de extensiones, completado con `Tab` y sugerencias de archivos con `@ruta`.

## 2. Lectura, scroll y adaptación móvil (Termux)

- [x] **Scroll exacto considerando *line wrap***: cálculo de altura real tras envolver líneas para desplazarse con precisión en terminales estrechas.
- [x] **Soporte de rueda de ratón y gestos táctiles**: `EnableMouseCapture` con restauración garantizada mediante `TerminalGuard`.
- [x] **Cabecera e input adaptables a `< 60` columnas**: modo compacto limpio para móvil vertical en Termux.
- [x] **Markdown enriquecido**: código inline, negritas, cursivas, encabezados, listas y separadores horizontales (`highlight.rs`).
- [x] **Tarjetas de herramientas con contexto y diff**: argumentos clave, duración y resaltado verde/rojo para `edit` y `hashline_edit`.
- [x] **Copia selectiva de bloques y respuestas**: modal `CopyPicker` (`/copy`) y atajo rápido (`Ctrl+Y`).

## 3. Control interactivo sin salir de la TUI

- [x] **Acciones reales en `/tree`**: cargar, hacer fork, renombrar o eliminar la sesión seleccionada dentro del modal.
- [x] **Selectores interactivos `/model` y `/provider`**: cambio en caliente con búsqueda y refresco en vivo de `/models`.
- [x] **Inicio de sesión `/login` integrado**: guardado seguro en keyring/`0600` vault desde campo enmascarado.
- [x] **Pantalla de bienvenida informativa**: directorio activo, proveedor/modelo, estado de clave y atajos rápidos (personalizable vía `[ui]`/`[[widgets]]`).
- [x] **Persistencia de preferencias en caliente**: tema, idioma y nivel de *thinking* persistidos en `~/.jin/agent/config.toml`.
- [x] **Idioma configurable (ES / EN)**: cambio completo e inmediato con `/lang en | es` en los 23 modales y barras.

## 4. Correcciones aplicadas en `jin-tui`

- [x] **Aplicar `keybindings.toml` y `[[keybindings]]` de extensión**: atajos configurables respetados globalmente en `runner.rs`.
- [x] **Límite de contexto real por modelo**: uso de `max_context_tokens` del modelo activo (Gemini, Claude, Ollama, etc.).
- [x] **Contraste verificado en resaltado de búsquedas**: colores legibles en `high-contrast`, `light` y los 7 modos AMOLED `#000000`.

## 5. Comodidad y rendimiento (PC y Termux)

- [x] **Pegado seguro (`EnableBracketedPaste`)**: inserción multilínea intacta sin envío accidental línea a línea.
- [x] **Redibujado por bandera (*dirty flag*)**: cero consumo de CPU/batería en reposo.
- [x] **Paleta de comandos rápida (`Ctrl+K` / `Ctrl+P`)**: búsqueda difusa incluyendo comandos de extensiones confiables.
- [x] **Auto-scroll inteligente**: respeta la posición de lectura manual durante streaming con aviso discreto de nuevos mensajes.

## 6. Productividad y estética

- [x] **Indicador de velocidad y tiempo**: `tok/s` y segundos transcurridos durante streaming.
- [x] **Reintentar y deshacer turno (`/retry`, `/undo`)**: regeneración y reversión real de checkpoints.
- [x] **Exportar conversación (`/export`)**: guardado limpio a Markdown o JSON.
- [x] **Confirmación visual para acciones sensibles**: modal de aprobación para comandos y escrituras riesgosas.
- [x] **29 temas integrados + AMOLED + fondo transparente + `[[themes]]` de extensión**: previsualización en vivo con `/theme`.

## 7. Navegación y ergonomía visual

- [x] **Salto entre coincidencias de búsqueda (`n` / `N`)**: contador y salto directo en `/search`.
- [x] **Panel lateral configurable y dinámico (`sidebar_position`)**: configurable a izquierda o derecha y extensible con `[[widgets]]`.
- [x] **Separación visual de turnos con timestamp sutil**: distinción clara entre turnos y marcas de tiempo compactas.
- [x] **Resaltado de sintaxis por lenguaje real**: reglas para Rust, Python, JS/TS, Bash, JSON, TOML y YAML con números de línea.

## 8. Transparencia del agente, costes y extensiones

- [x] **Estimación de coste por sesión y turno**: cálculo aproximado en USD en tiempo real.
- [x] **Inspector de subagentes en tiempo real (`/agents`)**: estado, iteración y control de subagentes.
- [x] **Gestor visual de herramientas, extensiones y MCP (`/ext`, `/mcp`)**: activación/recarga en vivo (`/ext refresh`), paneles (`/ext panel`) y *kill-switch*.

## 9. Termux / móvil y flujo diario

- [x] **Barra de acciones táctiles / rápidas**: botones táctiles y personalizados vía `[[touch_buttons]]`.
- [x] **Persistencia del historial de prompts entre sesiones**: historial guardado en `~/.jin/agent/history`.
- [x] **Indicador de Git y comando `/diff` integrado**: rama actual y vista unificada en colores.

## 10. Experiencia de uso y flujos guiados

- [x] **Plantillas / snippets de prompts (`/templates`)**: gestión directa desde modal y paleta.
- [x] **Búsqueda inversa en el historial (`Ctrl+R`)**: buscador incremental estilo shell.
- [x] **Asistente visual para `ask` y `submit_plan`**: diálogos interactivos estructurados.
- [x] **Vista de tareas en vivo (`todo`) en el *Inspector***: progreso y estado en tiempo real.

## 11. Lectura, adjuntos y accesibilidad

- [x] **Adjuntar archivos e imágenes con vista previa compacta**: chips sobre el editor con opción de quitar.
- [x] **Densidad de lectura (cómodo vs. compacto)**: adaptación automática `< 60` cols y alternancia de densidad.
- [x] **Avisos sonoros opcionales**: campana de terminal configurable al completar turnos largos.
- [x] **Fallback de colores 256 / ASCII limpio**: detección de capacidad del terminal.

## 12. Organización y diagnóstico

- [x] **Marcadores de mensajes (`/pin` y `/pins`)**: salto directo a mensajes fijados.
- [x] **Diagnóstico rápido integrado (`/doctor`)**: comprobación visual de entorno, claves y configuración.
