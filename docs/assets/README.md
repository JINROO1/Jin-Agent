# Recursos visuales (`docs/assets/`)

Actualmente esta carpeta contiene **gráficos vectoriales ilustrativos** basados en la paleta real `neo-terminal` (`jin-tui/src/themes.rs`) y en la distribución real de `jin-tui/src/ui.rs`:

- `banner.svg` — Banner principal del repositorio.
- `tui-preview.svg` — **Mockup ilustrativo** del workspace `jin-tui` y del editor multilínea `/agent` (no es una captura tomada de un binario compilado).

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
   - Toma capturas reales de `/provider`, `/model`, `/agent` (con el recuadro multilínea) y del modo compacto en Termux (`< 60` cols).
   - Guárdalas aquí (`docs/assets/provider.png`, `docs/assets/agent-editor.png`, `docs/assets/termux.png`) y actualiza la sección **Galería visual** de `README.md`.
