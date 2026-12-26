# Jin Agent v0.91.x (Pure Rust Workspace & Neo-Terminal TUI)

**Jin Agent** es una reescritura completa en **Rust puro** organizada en un workspace de 8 crates, compilada en un único binario (`jin`) de inicio instantáneo (`< 100 ms`), con interfaz **Neo-Terminal Minimalista** construida con `ratatui` + `crossterm`.

---

## Instalación rápida

> Sustituye `<TU_USUARIO>/<TU_REPO>` por tu usuario y repositorio de GitHub (por ejemplo `miusuario/jin-agent`).

### 1. Instalación directa desde tu GitHub

#### Opción A — Instalador automático desde GitHub Releases (Linux / macOS)

Descarga el binario precompilado correspondiente a tu sistema operativo y arquitectura (`x86_64`/`arm64`), verifica `SHA256SUMS.txt` y lo instala en `~/.local/bin/jin`:

```bash
curl -fsSL https://raw.githubusercontent.com/<TU_USUARIO>/<TU_REPO>/main/install.sh \
  | JIN_REPO="<TU_USUARIO>/<TU_REPO>" bash
```

Para instalar una versión específica o elegir otra ruta:

```bash
curl -fsSL https://raw.githubusercontent.com/<TU_USUARIO>/<TU_REPO>/main/install.sh \
  | JIN_REPO="<TU_USUARIO>/<TU_REPO>" JIN_VERSION="v0.91.0" JIN_INSTALL_DIR="/usr/local/bin" bash
```

#### Opción B — Instalador automático desde GitHub Releases (Windows PowerShell)

```powershell
$env:JIN_REPO="<TU_USUARIO>/<TU_REPO>"
irm https://raw.githubusercontent.com/<TU_USUARIO>/<TU_REPO>/main/install.ps1 | iex
```

#### Opción C — Directo con `cargo install --git` (requiere Rust 1.80+)

Compila e instala el binario `jin` directamente desde tu repositorio en GitHub sin clonar manualmente:

```bash
cargo install --git https://github.com/<TU_USUARIO>/<TU_REPO>.git --locked jin-cli
```

Para instalar desde una rama o tag concreto:

```bash
cargo install --git https://github.com/<TU_USUARIO>/<TU_REPO>.git --tag v0.91.0 --locked jin-cli
```

#### Opción D — Descarga manual desde GitHub Releases

1. Abre la pestaña **Releases** de tu repositorio en GitHub.
2. Descarga el paquete para tu plataforma:
   - Linux `x86_64` (estático musl): `jin-v0.91.0-x86_64-unknown-linux-musl.tar.gz`
   - Linux `x86_64` (glibc): `jin-v0.91.0-x86_64-unknown-linux-gnu.tar.gz`
   - Linux `aarch64`: `jin-v0.91.0-aarch64-unknown-linux-gnu.tar.gz`
   - macOS Apple Silicon (`arm64`): `jin-v0.91.0-aarch64-apple-darwin.tar.gz`
   - macOS Intel (`x86_64`): `jin-v0.91.0-x86_64-apple-darwin.tar.gz`
   - Windows `x86_64`: `jin-v0.91.0-x86_64-pc-windows-msvc.zip`
3. Verifica la integridad y extrae:

```bash
sha256sum -c SHA256SUMS.txt --ignore-missing
tar -xzf jin-v0.91.0-x86_64-unknown-linux-musl.tar.gz
chmod +x jin
mkdir -p ~/.local/bin && mv jin ~/.local/bin/
```

---

### 2. Compilación local desde el código fuente

```bash
git clone https://github.com/<TU_USUARIO>/<TU_REPO>.git
cd <TU_REPO>
cargo build --release --locked -p jin-cli
```

El binario quedará en `target/release/jin`. Para instalarlo localmente con Cargo:

```bash
cargo install --path jin-cli --locked
```

---

## Verificación de instalación y primeros pasos

```bash
jin --version
jin --help
jin providers        # Lista los 44 proveedores LLM integrados
jin tools            # Lista las 30 herramientas activas (incl. codemode y subagentes)
jin login anthropic  # Guarda la API key de forma interactiva en ~/.jin/agent/config.toml
jin                  # Inicia la TUI Neo-Terminal Minimalista
```

Prueba rápida sin API key usando el proveedor offline integrado:

```bash
jin -p "hola jin" --provider local-echo --model jin-echo-v1 --no-session
```

---

## Arquitectura del Workspace (8 Crates)

| Crate | Responsabilidad |
| --- | --- |
| `jin-security` | `CapabilityGate` de dos etapas, `CommandMediator` (bloqueo de comandos peligrosos), ciclo de vida de confianza de extensiones (`pending` → `acknowledged` → `trusted` → `killed`) con kill-switch y auditoría, y `ResourceQuota`. |
| `jin-subagent` | Orquestador asíncrono `SubagentManager` (`spawn`, `list`, `status`, `steer`, `reply`, `stop`, `resume`, `wait`, flujos secuenciales/paralelos, wakeup al padre y 9 herramientas). |
| `jin-core` | Bucle de agente con streaming SSE, 44 presets de proveedores, 20 herramientas integradas + 9 puente de subagentes, `ast_grep` estructural puro en Rust (`ast_match.rs`), `MemoryBank` (local JSON + HTTP CASS), `AgentSubagentRunner` respaldado por LLM real, `SessionManager` y compactación `context-projection`. |
| `jin-ext` | Descubrimiento de `extension.toml` con `extensions_trust.toml` persistente, cargador de skills `SKILL.md`, intérprete JS sandboxed en Rust puro (`js_engine.rs`) para `codemode`, y cliente MCP (`stdio` + HTTP streamable) con los 5 modos de exposición. |
| `jin-rpc` | Protocolo JSON-lines sobre stdin/stdout (`--mode rpc`) y servidor/cliente HTTP/1.1 (`jin server` / `jin client`) autenticado con `JIN_SERVER_AUTH_TOKEN`. |
| `jin-sdk` | SDK embebible para Rust (`AgentBuilder`, `run_once`, sesión, seguridad y subagentes). |
| `jin-tui` | Interfaz arquitectura Elm (`ratatui` + `crossterm`) con 5 temas, resaltado de sintaxis, tarjetas colapsables, autocompletado slash, modal `/tree`, notificaciones toast, breakpoint responsive (`< 90` cols), `keybindings.toml` y copia OSC 52. |
| `jin-cli` | Binario único `jin` con salida segura ante `BrokenPipe`, subcomandos `extensions [ack|trust|kill]`, inyección dinámica de MCP/extensiones/codemode y despertar en vivo de subagentes. |

---

## Modos de ejecución y ejemplos

### Modo interactivo (TUI)

```bash
jin
jin --theme neon --thinking high
jin --continue                       # Retoma la última sesión del directorio actual
jin --session <id_o_ruta>            # Abre una sesión específica
jin --fork <id_o_ruta> --name feat   # Hace fork de una sesión hacia el directorio actual
```

### Modo Print (`-p`) y salida JSON

```bash
jin -p "Resume el archivo Cargo.toml"
jin -p "Lista los archivos Rust" --mode json --no-session
jin -p "Analiza src/" --tools read,grep,ast_grep,ls
```

### Modo RPC (stdin/stdout JSON-lines)

```bash
printf '{"id":"1","type":"ping"}\n{"id":"2","type":"get_state"}\n' \
  | jin --mode rpc --provider local-echo --model jin-echo-v1 --no-session
```

### Modo Servidor / Cliente HTTP autenticado

```bash
export JIN_SERVER_AUTH_TOKEN="mi-token-secreto"
jin server --bind 127.0.0.1:8787
```

En otra terminal:

```bash
export JIN_SERVER_AUTH_TOKEN="mi-token-secreto"
jin client --url http://127.0.0.1:8787 --prompt "Estado del proyecto"
jin client --url http://127.0.0.1:8787 --clear-queue
```

### Extensiones, Skills y MCP

```bash
jin extensions                  # Lista extensiones descubiertas y su estado
jin extensions ack mi-ext       # Reconoce la extensión (pending -> acknowledged)
jin extensions trust mi-ext     # Marca como confiable para ejecutar sus herramientas
jin extensions kill mi-ext      # Activa kill-switch inmediato
jin skills                      # Lista skills cargados desde ~/.jin/agent/skills
```

---

## Directorio de configuración y datos (`~/.jin/agent/`)

| Ruta | Propósito |
| --- | --- |
| `~/.jin/agent/config.toml` | Proveedor/modelo por defecto, claves API (`/login`), flags de compatibilidad y `cass_endpoint`. |
| `~/.jin/agent/keybindings.toml` | Atajos de teclado personalizados para la TUI. |
| `~/.jin/agent/sessions/` | Sesiones persistidas automáticamente por directorio de trabajo. |
| `~/.jin/agent/memory/` | Banco de memoria local (`retain`, `recall`, `reflect`, `memory_edit`, `learn`). |
| `~/.jin/agent/extensions/` | Extensiones (`extension.toml`). |
| `~/.jin/agent/extensions_trust.toml` | Estado persistente del ciclo de vida de confianza de extensiones. |
| `~/.jin/agent/skills/` | Paquetes de conocimiento (`SKILL.md`). |
| `~/.jin/agent/mcp.json` | Servidores MCP (`stdio` / HTTP) y modos de exposición (`direct`, `model_only`, `codemode`, `deferred`, `hidden`). |

---

## CI/CD y Releases en GitHub

Este repositorio incluye dos workflows listos en `.github/workflows/`:

1. **`ci.yml`**: En cada `push` o `pull_request` a `main`/`master`, ejecuta `cargo check`, `cargo clippy`, toda la suite `cargo test --workspace --locked` en **Linux, macOS y Windows**, y pruebas de humo sobre el binario `jin`.
2. **`release.yml`**: Al hacer push de un tag `v*` (o ejecutarlo manualmente con `workflow_dispatch`), compila binarios `--release` para 6 plataformas (`linux-musl`, `linux-gnu`, `linux-aarch64`, `macos-x86_64`, `macos-arm64`, `windows-x86_64`), genera `SHA256SUMS.txt` y crea automáticamente el **GitHub Release**.

Consulta la guía detallada en [`docs/RELEASE_CI.md`](docs/RELEASE_CI.md) y la arquitectura visual en [`docs/TUI_DESIGN.md`](docs/TUI_DESIGN.md).

---

## Pruebas locales del workspace

```bash
cargo test --workspace --locked
cargo build --release --locked -p jin-cli
```
