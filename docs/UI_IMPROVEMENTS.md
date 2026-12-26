# Mejoras pendientes de la interfaz (TUI `jin-tui`)

Lista viva de mejoras UX/UI para **Jin Agent** en PC y **Termux (Android)**. Marca cada casilla (`[x]`) al completarla y verificarla.

## 1. Comodidad al escribir y controlar el flujo

- [ ] **Edición real del input con cursor visible**: soportar `Left`, `Right`, `Home`, `End`, `Ctrl+A`, `Ctrl+E`, `Ctrl+W`, `Ctrl+U` y borrado en la posición del cursor (con manejo UTF-8 seguro para tildes, `ñ` y emojis).
- [ ] **Input multilínea autoajustable**: permitir saltos de línea (`Shift+Enter` / `Alt+Enter`) y ampliar dinámicamente la altura de la caja de entrada al escribir prompts largos.
- [ ] **Cola de mensajes cuando el agente está ocupado**: evitar descartar lo que escribe el usuario mientras responde; encolar automáticamente el siguiente prompt y mostrar cuántos están en espera.
- [ ] **Cancelar turno sin salir del programa**: usar `Esc` o `Ctrl+C` durante streaming para abortar solo la respuesta actual, reservando doble `Ctrl+C` o `/quit` para salir.
- [ ] **Autocompletado navegable y contextual**: permitir moverse con `↑/↓` en el menú de comandos `/`, completar argumentos (`/theme <Tab>`, `/model <Tab>`) y sugerir archivos con `@ruta`.

## 2. Lectura, scroll y adaptación móvil (Termux)

- [ ] **Scroll exacto considerando *line wrap***: calcular la altura real tras envolver el texto para que el desplazamiento sea preciso en terminales estrechas.
- [ ] **Soporte de rueda de ratón y gestos táctiles**: habilitar `EnableMouseCapture` (con restauración segura en `TerminalGuard`) para desplazarse cómodamente en PC y Termux.
- [ ] **Cabecera e input adaptables a `< 60` columnas**: crear un modo compacto limpio para móvil vertical que evite truncar o amontonar el nombre de sesión, modelo y atajos.
- [ ] **Markdown enriquecido**: además de bloques ```` ``` ````, renderizar código inline (`` `code` ``), **negritas**, *cursivas*, encabezados (`#`), listas y separadores horizontales.
- [ ] **Tarjetas de herramientas con contexto y diff**: mostrar argumentos clave (archivo o comando ejecutado), duración y resaltado verde/rojo tipo *diff* para `edit` y `hashline_edit`.
- [ ] **Copia selectiva de bloques y respuestas**: permitir elegir qué bloque de código copiar o copiar la última respuesta completa (`Ctrl+Y`).

## 3. Control interactivo sin salir de la TUI

- [ ] **Acciones reales en `/tree`**: cargar, hacer fork, renombrar o eliminar la sesión seleccionada al pulsar `Enter` / atajos dentro del modal.
- [ ] **Selectores interactivos `/model` y `/provider`**: cambiar de proveedor y modelo desde un modal buscable sin reiniciar la app.
- [ ] **Inicio de sesión `/login` integrado**: guardar o actualizar claves API desde la TUI con campo enmascarado.
- [ ] **Pantalla de bienvenida informativa**: mostrar directorio actual, proveedor/modelo activo, aviso si falta la API key (con atajo a `/login`) y comandos rápidos.
- [ ] **Persistencia de preferencias en caliente**: guardar el tema (`Ctrl+T`) y el nivel de `thinking` en `~/.jin/agent/config.toml`.
- [ ] **Idioma configurable (ES / EN)**: permitir elegir el idioma de los textos, menús, ayuda y notificaciones de la TUI desde `config.toml`.

## 4. Correcciones reales detectadas en `jin-tui`

- [ ] **Aplicar de verdad `keybindings.toml`**: leer y respetar los atajos configurables en `runner.rs` en lugar de mantener las teclas fijas (`'b'`, `'t'`, `'f'`, `'o'`, `'y'`, `'c'`).
- [ ] **Límite de contexto real por modelo**: usar `max_context_tokens` del modelo activo (Gemini 1M, Claude 200k, Ollama 64k, etc.) en lugar del valor fijo `128_000`.
- [ ] **Corregir contraste en resaltado de búsquedas**: ajustar el color de texto/fondo de coincidencias en los temas `high-contrast` y `light` para mantener legibilidad total.

## 5. Comodidad y rendimiento (PC y Termux)

- [ ] **Pegado seguro (`EnableBracketedPaste`)**: evitar que al pegar código multilínea cada salto de línea se envíe como un mensaje separado.
- [ ] **Redibujado solo cuando hay cambios (*dirty flag*)**: evitar redibujar cada 120 ms cuando la TUI está inactiva para ahorrar CPU y batería en móvil/Termux.
- [ ] **Paleta de comandos rápida (`Ctrl+K` / `Ctrl+P`)**: modal unificado con buscador difuso para lanzar comandos, cambiar tema/modelo o abrir sesiones sin memorizar atajos.
- [ ] **Auto-scroll inteligente**: no arrastrar hacia abajo si el usuario está leyendo mensajes anteriores durante streaming; mostrar un aviso discreto de *"↓ nuevos mensajes"*.

## 6. Productividad y estética

- [ ] **Indicador de velocidad y tiempo**: mostrar `tok/s` y segundos transcurridos durante el streaming.
- [ ] **Reintentar y deshacer turno (`/retry`, `/undo`)**: volver a generar la última respuesta o revertir el último intercambio con un comando.
- [ ] **Exportar conversación (`/export`)**: guardar la sesión actual como Markdown limpio o JSON.
- [ ] **Confirmación visual para acciones sensibles**: diálogo rápido (`S / N`) dentro de la TUI antes de ejecutar comandos riesgosos (`bash` / `write`).
- [ ] **Más temas y fondo transparente**: añadir `tokyo-night`, `catppuccin` y `gruvbox`, más opción de fondo transparente (`Color::Reset`) para heredar el estilo de la terminal.

## 7. Navegación y ergonomía visual

- [ ] **Salto entre coincidencias de búsqueda (`n` / `N`)**: mostrar contador `2/7 coincidencias` al usar `/search` y saltar entre ellas directamente.
- [ ] **Panel lateral configurable y redimensionable**: elegir qué secciones mostrar en el *Inspector* (herramientas, subagentes, costo, rama Git) y ajustar su ancho.
- [ ] **Separación visual de turnos con timestamp sutil**: diferenciar mensajes de usuario y asistente con fondo/separador discreto y hora compacta (`14:32`).
- [ ] **Resaltado de sintaxis por lenguaje real**: reglas específicas en `highlight.rs` para Rust, Python, JS/TS, Bash, JSON, TOML y YAML, con números de línea opcionales en bloques largos.

## 8. Transparencia del agente, costes y extensiones

- [ ] **Estimación de coste por sesión y turno**: calcular y mostrar de forma discreta el gasto aproximado en USD según el modelo y los tokens consumidos.
- [ ] **Inspector de subagentes en tiempo real (`/agents`)**: ver transcripción, estado e iteración actual de cada subagente, con opciones para detenerlo o enviarle *steer*.
- [ ] **Gestor visual de herramientas, extensiones y MCP (`/ext`, `/mcp`)**: activar/desactivar herramientas en caliente y cambiar estados (`ack` / `trust` / `kill`) sin salir de la TUI.

## 9. Termux / móvil y flujo diario

- [ ] **Barra de acciones táctiles / rápidas opcional**: fila inferior minimalista con botones tocables/clicables (`[Stop]`, `[Tools]`, `[Copy]`, `[Theme]`, `[↓]`) para Termux y pantallas táctiles.
- [ ] **Persistencia del historial de prompts entre sesiones**: guardar los últimos prompts en `~/.jin/agent/history` para recuperarlos con `↑` tras reiniciar `jin`.
- [ ] **Indicador de Git y comando `/diff` integrado**: mostrar rama actual y archivos modificados en la cabecera o *Inspector*, con vista rápida `/diff`.

## 10. Experiencia de uso y flujos guiados

- [ ] **Plantillas / snippets de prompts (`/templates`)**: guardar y lanzar prompts reutilizables (revisar PR, depurar error, documentar función) desde comando o paleta.
- [ ] **Búsqueda inversa en el historial (`Ctrl+R`)**: buscar prompts anteriores escribiendo parte del texto, estilo Bash/Zsh.
- [ ] **Asistente visual para `ask` y `submit_plan`**: renderizar preguntas estructuradas con opciones seleccionables y planes como tarjeta interactiva (*Aprobar / Editar / Rechazar*).
- [ ] **Vista de tareas en vivo (`todo`) en el *Inspector***: mostrar progreso `[2/5]` y estado de cada tarea (`pendiente` / `en curso` / `hecha`).

## 11. Lectura, adjuntos y accesibilidad

- [ ] **Adjuntar archivos e imágenes con vista previa compacta**: mostrar chips discretos (`📎 archivo · lín`, `🖼 captura.png`) sobre el input con opción de quitarlos.
- [ ] **Densidad de lectura (cómodo vs. compacto)**: alternar entre espaciado amplio para escritorio y densidad compacta para pantallas pequeñas como Termux horizontal.
- [ ] **Avisos sonoros / vibración opcional**: emitir bell de terminal (`\x07`) configurable al terminar turnos largos o subagentes en segundo plano.
- [ ] **Fallback de colores 256 / ASCII limpio**: detectar terminales sin *truecolor* o Unicode avanzado y ofrecer bordes/iconos compatibles.

## 12. Organización y diagnóstico

- [ ] **Marcadores de mensajes (`/pin`)**: fijar respuestas importantes dentro de una sesión para volver a ellas al instante.
- [ ] **Diagnóstico rápido integrado (`/doctor`)**: verificar API keys, estado de `~/.jin/agent/`, versión instalada, conectividad y configuración actual.

