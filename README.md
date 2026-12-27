# Jin Agent v0.91.x (Pure Rust Workspace & Neo-Terminal TUI)

**Jin Agent** es un agente de programación autónomo escrito en **Rust puro** (workspace de 8 crates), compilado en un único binario (`jin`) de arranque instantáneo, con interfaz **Neo-Terminal Minimalista** (`ratatui` + `crossterm`), soporte nativo para **PC y Termux (Android)**, 44 proveedores LLM, 30 herramientas integradas, subagentes en paralelo, servidor/cliente **MCP**, extensiones con firma SHA-256 y modo RPC.

---

## Instalación rápida

Repositorio oficial: **<https://github.com/JINROO1/Jin-Agent>**

### Linux, macOS y Termux (Android)

```bash
curl -fsSL https://raw.githubusercontent.com/JINROO1/Jin-Agent/main/install.sh | bash
```

En **Termux (Android)** el instalador detecta el entorno automáticamente y descarga el binario estático **`aarch64-unknown-linux-musl`**.

### Windows (PowerShell)

```powershell
irm https://raw.githubusercontent.com/JINROO1/Jin-Agent/main/install.ps1 | iex
```

### Cargo directo desde GitHub

```bash
cargo install --git https://github.com/JINROO1/Jin-Agent.git --locked jin-cli
```

### Gestores de paquetes (`packaging/`)

El repositorio incluye definiciones listas para:
- **Homebrew** (`packaging/homebrew/jin.rb`)
- **Scoop** (`packaging/scoop/jin.json`)
- **AUR** (`packaging/aur/PKGBUILD`)
- **Nix Flake** (`packaging/nix/flake.nix`)
- **Termux helper** (`packaging/termux/build.sh`)

### Comprobar actualizaciones

```bash
jin self-update --check
jin self-update
```

---

## Primeros pasos y verificación

```bash
jin --version
jin doctor --fix     # Comprueba carpetas, config, keyring, API keys y entorno Termux
jin providers        # Lista los 44 proveedores LLM integrados
jin tools            # Lista las 30 herramientas activas (incl. codemode y subagentes)
jin login anthropic  # Guarda la API key (o usa /login dentro de la TUI)
jin                  # Inicia la TUI Neo-Terminal Minimalista
```

Prueba rápida sin API key usando el proveedor offline o la extensión gratuita `jin-bansos`:

```bash
jin -p "hola jin" --provider local-echo --model jin-echo-v1 --no-session

# O instala jin-bansos (gratis sin API key: OpenCode Zen + KiloCode)
jin bansos install
jin --provider bansos --model kilo-auto/free
```

---

## Arquitectura del Workspace (8 Crates)

| Crate | Responsabilidad |
| --- | --- |
| `jin-security` | `CapabilityGate` de dos etapas, `CommandMediator`, ciclo de vida de extensiones (`pending` → `acknowledged` → `trusted` → `killed`), **redacción automática de secretos** (`SecretRedactor`), **permisos granulares** por ruta/comando (`PermissionRules`), **pinning SHA-256** (`ExtensionHashPin`), **presupuestos diarios/mensuales** (`BudgetLedger`) y **keyring del SO** con vault local `0600` (`KeyringStore`). |
| `jin-subagent` | Orquestador asíncrono `SubagentManager` (`spawn`, `status`, `steer`, `reply`, `stop`, `resume`, `wait`, workflows secuenciales/paralelos), **presupuestos por subagente** (`SubagentBudget`), **perfiles especializados** (`explorer`, `reviewer`, `tester`, `docs`) y persistencia atómica en disco. |
| `jin-core` | Bucle streaming SSE con **ejecución paralela de herramientas de solo lectura**, **detección de bucles** (`LoopDetector`), **reparación de JSON malformado** (`repair_tool_call_json`), **checkpoints y rollback real de archivos** (`CheckpointManager`), **transacciones multi-archivo atómicas** (`FileTransaction`), **escritura atómica** (`atomic_write_file`), reglas jerárquicas **`JIN.md` / `AGENTS.md`**, detector de verificador y `repo-map`, utilidades Git (`worktree`, `commit`, `review`, conflictos), lectores CSV/gzip/PDF/SQLite, **rate limiter**, **smart router**, **hooks de ciclo de vida**, **JSON Schema subset**, **stats locales**, **poda de sesiones**, proxy **OpenAI-compatible `jin-bansos`** (OpenCode Zen + KiloCode + relays Cloudflare/Vercel + WARP `/64`) y helpers nativos de **Termux**. |
| `jin-ext` | Descubrimiento de `extension.toml`, extensión integrada **`jin-bansos`**, skills `SKILL.md`, intérprete JS sandboxed (`codemode`), cliente MCP (`stdio` + HTTP), **servidor MCP stdio** (`jin mcp serve`), **instalador de extensiones con SHA-256** (`install_extension_source`) y validador de manifiestos/binarios **WASM**. |
| `jin-rpc` | Protocolo JSON-lines sobre stdin/stdout (`--mode rpc`) y servidor/cliente HTTP/1.1 (`jin server` / `jin client`) autenticado con `JIN_SERVER_AUTH_TOKEN`. |
| `jin-sdk` | SDK embebible en Rust (`AgentBuilder`, `run_once`, sesión, seguridad y subagentes). |
| `jin-tui` | Interfaz Elm (`ratatui` + `crossterm`) con **8 temas** (incluyendo fondo transparente y fallback 256 colores/ASCII), edición UTF-8 multilínea, cola de prompts, cancelación con `Esc`, *mouse* + *bracketed paste*, *dirty-flag* para Termux, modo compacto `< 60` cols, Markdown enriquecido, *diffs* en color, `n`/`N`, **18 modales** (`Ctrl+K` paleta, `Ctrl+R` historial, `/model`, `/provider`, `/login`, `/tree`, `/diff`, `/agents`, `/ext`, `/mcp`, `/templates`, `/copy`, `/pins`, `/doctor`, `ask`, `submit_plan`, confirmación), comando **`/bansos`**, **i18n ES/EN** y barra táctil opcional. |
| `jin-cli` | Binario único `jin` con subcomandos: `bansos`, `server`, `client`, `sessions [prune]`, `tools`, `providers`, `extensions [ack\|trust\|kill\|install]`, `skills`, `login`, `auth`, `doctor [--fix]`, `stats [--reset]`, `commit [--apply]`, `review`, `mcp <list\|add\|remove\|test\|serve>`, `watch`, `repo-map`, `remote <host> <cmd>`, `self-update [--check]` y `completions <shell>`. |

---

## Ejemplos rápidos

```bash
# Flujo diario con pipes de Unix y perfiles
git diff | jin -p "Resume los riesgos de este diff"
jin --profile local -p "Explica src/main.rs"
jin --mode json --output-schema schema.json -p "Devuelve un resumen JSON"

# Git, diagnóstico y mantenimiento
jin commit              # Sugiere Conventional Commit del diff en staging
jin review              # Audita secretos, conflictos y unwrap()
jin repo-map            # Genera mapa compacto del proyecto
jin watch               # Vigila nuevos TODO: / FIXME:
jin sessions prune --days 30 --max 100
jin stats               # Estadísticas 100% locales

# Interoperabilidad y móvil
jin mcp add local http://localhost:9000/mcp
jin mcp serve           # Expone herramientas de Jin como servidor MCP stdio
jin remote user@server "cargo test"
jin completions bash > ~/.local/share/bash-completion/completions/jin
# Extensión gratuita jin-bansos (integrada en el binario)
jin bansos install --refresh     # Instala la extensión, confía en ella y refresca modelos
jin bansos status                # Estado del proxy local, relays, WARP /64 y modelos
jin bansos warp setup            # Instala wgcf + wireproxy verificados por SHA-256
jin bansos warp on && jin bansos warp hop
jin bansos deploy cloudflare --token "$CF_TOKEN"
jin --provider bansos -p "Hola"  # Usa OpenCode Zen / KiloCode sin API key
```

---

## Documentación completa

- [`docs/USER_GUIDE.md`](docs/USER_GUIDE.md) — Guía detallada de comandos CLI, `config.toml`, `JIN.md`, hooks, MCP y Termux.
- [`docs/TUI_DESIGN.md`](docs/TUI_DESIGN.md) — Arquitectura de `jin-tui`, 8 temas, 18 modales, atajos y comandos `/`.
- [`docs/UI_IMPROVEMENTS.md`](docs/UI_IMPROVEMENTS.md) — Checklist de las 49 mejoras UX/UI de la TUI.
- [`docs/ROADMAP.md`](docs/ROADMAP.md) — Checklist de las 57 mejoras técnicas de plataforma.
- [`docs/RELEASE_CI.md`](docs/RELEASE_CI.md) — CI multiplataforma, Releases automáticos, SBOM SPDX y PR review workflow.

---

## CI/CD, Releases y Seguridad

En `.github/workflows/`:
- **`ci.yml`**: `cargo check`, `clippy`, `cargo test --workspace --locked` y smoke tests en Linux, macOS y Windows.
- **`release.yml`**: binarios `--release` para 6 plataformas (incluyendo `aarch64-unknown-linux-musl` para Termux), `SHA256SUMS.txt` y **`sbom-spdx.json`**.
- **`jin-review.yml`**: plantilla lista para auditar Pull Requests automáticamente con `jin review`.
- **`fixtures/api/`**: *fixtures* SSE/JSON grabados para pruebas de compatibilidad OpenAI, Anthropic, Gemini y Ollama.
