# Recursos visuales (`docs/assets/`)

Esta carpeta contiene **mockups vectoriales animados** (SVG puro con CSS `@keyframes` y SMIL, sin JavaScript, compatibles directamente con README de GitHub) basados en los colores reales de `jin-tui/src/themes.rs` y la estructura de `jin-tui/src/ui.rs`:

- `banner.svg` — Hero banner animado con el logotipo `◆ Jin Agent`, cursor parpadeante, halos suaves y métricas reales del workspace.
- `demo-main.svg` — Mockup animado del espacio de trabajo Neo-Terminal: cabecera en vivo, bloque de pensamiento, ejecución de herramientas y subagente, diff en color e inspector lateral en español (`/lang es`).
- `demo-providers-agents.svg` — Showcase dual animado de **`/provider`** (`Enter` → `/login` + descubrimiento `/models` en vivo + `Ctrl+N` custom) y **`/agent`** (flujo animado hacia subagentes vinculados + recuadro multilínea con `Ctrl+Y`/`Ctrl+V`/`Ctrl+S`).
- `demo-themes.svg` — Galería animada de 8 temas reales (incluyendo `amoled-cyan`, `amoled-emerald` y `amoled-violet` `#000000`).

> **Nota:** estos SVGs son mockups vectoriales ilustrativos, no capturas tomadas de una terminal real.

## Cómo añadir capturas reales del agente

Cuando compiles `jin` en tu equipo o en Termux:

1. **GIF animado automático con [VHS](https://github.com/charmbracelet/vhs)**:
   ```bash
   cargo build --release -p jin-cli
   export PATH="$PWD/target/release:$PATH"
   vhs docs/assets/capture.tape
   ```
   Esto genera `docs/assets/jin-demo.gif`.

2. **Grabación de terminal con `asciinema`**:
   ```bash
   asciinema rec docs/assets/jin-demo.cast
   ```

3. **Capturas PNG estáticas**:
   - Toma capturas reales de `/provider`, `/model`, `/agent` (con el recuadro multilínea), `/lang es` y del modo compacto en Termux (`< 60` cols).
   - Guárdalas aquí (`docs/assets/provider.png`, `docs/assets/agent-editor.png`, `docs/assets/termux.png`) y actualiza la sección **Vistas animadas** de `README.md`.
