<div align="center">

<img src="docs/assets/banner.svg" alt="Jin Agent — Agente de programación autónomo en Rust puro" width="100%" />

<br />

[![Version](https://img.shields.io/badge/version-v0.91.0-38d39f?style=flat-square&labelColor=10161e)](https://github.com/JINROO1/Jin-Agent/releases)
[![Rust](https://img.shields.io/badge/rust-pure%20workspace%20(8%20crates)-f08a4b?style=flat-square&labelColor=10161e)](Cargo.toml)
[![Platforms](https://img.shields.io/badge/platforms-Linux%20%7C%20macOS%20%7C%20Windows%20%7C%20Termux-56b6f5?style=flat-square&labelColor=10161e)](docs/RELEASE_CI.md)
[![License](https://img.shields.io/badge/license-Apache--2.0-af91eb?style=flat-square&labelColor=10161e)](Cargo.toml)
[![CI](https://img.shields.io/github/actions/workflow/status/JINROO1/Jin-Agent/ci.yml?branch=main&style=flat-square&labelColor=10161e&label=CI)](.github/workflows/ci.yml)

**Un solo binario nativo. Streaming en tiempo real. PC y Termux (Android).**
<br />
44+ proveedores LLM · Proveedores personalizados · Agentes y subagentes con editor multilínea (`/agent`) · 40 herramientas · 29 temas (7 AMOLED `#000000`) · Interfaz ES/EN (`/lang`) · MCP · `jin-bansos` integrado.

[Instalación rápida](#-instalación-rápida) · [Vistas animadas](#-vistas-animadas-de-la-interfaz) · [Proveedores y agentes](#-proveedores-y-agentes-personalizados) · [Temas](#-29-temas-y-modo-amoled) · [Guía de usuario](docs/USER_GUIDE.md)

</div>

---

## ✨ Vistas animadas de la interfaz

> **Nota transparente:** los gráficos inferiores son **mockups vectoriales animados** (SVG puro con CSS/SMIL, reproducibles directo en GitHub) construidos con los colores reales de `jin-tui/src/themes.rs` y la estructura real de `jin-tui/src/ui.rs`. Para grabar GIFs reales desde un binario compilado usa `vhs docs/assets/capture.tape` (ver [`docs/assets/README.md`](docs/assets/README.md)).

<p align="center">
  <img src="docs/assets/demo-main.svg" alt="Demo animada de Jin Agent con streaming SSE, subagentes, diffs en color e inspector lateral en español" width="100%" />
</p>

---

## 🔌 Proveedores y agentes personalizados

Configura cualquier API key con **`Enter`** dentro de **`/provider`**, descubre modelos en vivo mediante `/models`, añade tus propios endpoints (`Ctrl+N` / `/provider add`), y crea **agentes principales con subagentes vinculados** usando el recuadro multilínea de **`/agent`** (`Ctrl+Y` copiar, `Ctrl+V` pegar, `Ctrl+S` guardar).

<p align="center">
  <img src="docs/assets/demo-providers-agents.svg" alt="Showcase animado de /provider, descubrimiento /models, proveedores custom y editor multilínea /agent con subagentes" width="100%" />
</p>

```mermaid
flowchart LR
    U[Usuario en TUI / CLI] -->|/provider + Enter| P[API key en /login]
    P --> M[Descubrimiento /models en vivo]
    U -->|/provider add / Ctrl+N| C["[[custom_providers]]"]
    U -->|/agent| A["Agente principal activo<br/>(prompt multilínea)"]
    A -->|Inyecta catálogo automático| S1["Subagente: reviewer<br/>(read, grep, find)"]
    A -->|Inyecta catálogo automático| S2["Subagente: tester<br/>(read, bash, grep)"]
    M --> A
    C --> A
```

---

## 🎨 29 temas y modo AMOLED

Incluye paletas clásicas (`neo-terminal`, `tokyo-night`, `catppuccin`, `gruvbox`, `dracula`, `nord`), **7 temas AMOLED puro `#000000`** pensados para ahorrar batería en **Termux (Android)**, fondo transparente y fallback de 256 colores/ASCII. Cambia al instante con **`/theme`** o el idioma completo de la TUI con **`/lang es`** / **`/lang en`**.

<p align="center">
  <img src="docs/assets/demo-themes.svg" alt="Galería animada de temas de Jin Agent incluyendo paletas AMOLED puro #000000" width="100%" />
</p>

---

## 🚀 Por qué Jin Agent

| Capacidad | Qué incluye |
| :--- | :--- |
| **Rust puro y portable** | Workspace de **8 crates** compilado en un único binario estático (incluyendo `aarch64-unknown-linux-musl` nativo para **Termux/Android**). |
| **44+ proveedores + custom** | Presets listos para Anthropic, OpenAI, Gemini, DeepSeek, Ollama y más. Desde **`/provider`**, `Enter` abre **`/login`** si falta la API key y desbloquea su catálogo `/models` en vivo. Con **`Ctrl+N`** o **`/provider add`** añades cualquier proveedor externo en `[[custom_providers]]`. |
| **Agentes y subagentes (`/agent`)** | Crea perfiles de agentes principales y vincúlales subagentes especializados desde la TUI (o `config.toml`), con **recuadro multilínea** para escribir, copiar (`Ctrl+Y`), pegar (`Ctrl+V` / *bracketed paste*) y guardar (`Ctrl+S`) su `system_prompt`. |
| **Interfaz ES/EN en vivo** | **`/lang es`** y **`/lang en`** traducen la cabecera, pantalla de bienvenida, inspector lateral, barra de comandos, atajos táctiles, sugerencias `/` y los **22 modales** en tiempo real. |
| **40 herramientas integradas** | Lectura/edición atómica, `hashline_edit`, `multi_edit`, `ast_grep`, `symbol_outline`, `run_tests`, Git (`status`/`diff`/`log`/`commit`), memoria persistente, `termux_api` y 9 herramientas de orquestación `subagent*`. |
| **Seguridad e interoperabilidad** | `CapabilityGate`, redacción automática de secretos, pinning SHA-256 para extensiones, keyring del SO, cliente y **servidor MCP stdio** (`jin mcp serve`) y modo RPC HTTP/JSON-lines. |
| **Extensión gratuita `jin-bansos`** | Motor OpenAI-compatible integrado en el binario para OpenCode Zen + KiloCode sin API key, con relays Cloudflare/Vercel y rotación WARP `/64`. |

---

## ⚡ Instalación rápida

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

<details>
<summary><b>Gestores de paquetes incluidos (<code>packaging/</code>) y auto-actualización</b></summary>

- **Homebrew**: `packaging/homebrew/jin.rb`
- **Scoop**: `packaging/scoop/jin.json`
- **AUR**: `packaging/aur/PKGBUILD`
- **Nix Flake**: `packaging/nix/flake.nix`
- **Termux helper**: `packaging/termux/build.sh`

```bash
jin self-update --check
jin self-update
```

</details>

---

## 🏁 Primeros pasos

```bash
jin --version
jin doctor --fix     # Comprueba carpetas, config, keyring, API keys y entorno Termux
jin providers        # Lista los 44+ proveedores LLM preconfigurados
jin tools            # Lista las 40 herramientas activas (incl. subagentes y git/termux)
jin login anthropic  # Guarda la API key (o usa /login / /provider dentro de la TUI)
jin                  # Inicia la TUI Neo-Terminal Minimalista
```

Prueba rápida **sin API key**:

```bash
jin -p "hola jin" --provider local-echo --model jin-echo-v1 --no-session

# O activa jin-bansos (gratis sin API key: OpenCode Zen + KiloCode)
jin bansos install
jin --provider bansos --model kilo-auto/free
```

---

## 🎛 Comandos clave dentro de la TUI

```text
# Idioma y tema en tiempo real
/lang es                   Traduce toda la interfaz TUI y los 22 modales al español (/lang en para inglés)
/theme                     Selector en vivo entre 29 temas (incl. 7 AMOLED puro #000000)

# Proveedores preconfigurados, catálogo /models y proveedores personalizados
/provider                  Enter sobre proveedor sin key abre /login y consulta /models en vivo
/provider add              (o Ctrl+N en /provider) crea un proveedor custom en [[custom_providers]]
/model                     Tab alterna proveedor/global · Ctrl+R refresca catálogo remoto

# Agentes y subagentes personalizados con recuadro multilínea de prompt
/agent                     Gestor de agentes y subagentes (también tecla 'c' desde /agents)
/agent new                 Crea un agente principal (escribir / copiar Ctrl+Y / pegar Ctrl+V)
/agent sub [agent-id]      Añade un subagente vinculado al agente indicado o al activo
/agent use <id|default>    Activa un agente personalizado o vuelve al perfil por defecto
/agent list                Lista agentes y subagentes configurados en el chat
```

---

## 🏗 Arquitectura del Workspace (8 Crates)

| Crate | Responsabilidad |
| --- | --- |
| `jin-security` | `CapabilityGate` de dos etapas, `CommandMediator`, ciclo de vida de extensiones (`pending` → `acknowledged` → `trusted` → `killed`), **redacción automática de secretos**, **permisos granulares**, **pinning SHA-256**, **presupuestos** y **keyring del SO** con vault local `0600`. |
| `jin-subagent` | Orquestador asíncrono `SubagentManager` (`spawn`, `status`, `steer`, `reply`, `stop`, `resume`, `wait`, workflows secuenciales/paralelos), **presupuestos por subagente**, perfiles especializados y persistencia atómica. |
| `jin-core` | Bucle streaming SSE con ejecución paralela de lecturas, `LoopDetector`, `repair_tool_call_json`, checkpoints/rollback real, transacciones multi-archivo atómicas, reglas **`JIN.md` / `AGENTS.md`**, utilidades Git, lectores CSV/gzip/PDF/SQLite, *rate limiter*, *smart router*, hooks, descubrimiento dinámico `/models`, soporte `[[custom_agents]]`, proxy **`jin-bansos`** y helpers de **Termux**. |
| `jin-ext` | Descubrimiento de `extension.toml`, extensión integrada **`jin-bansos`**, skills `SKILL.md`, intérprete JS sandboxed (`codemode`), cliente MCP (`stdio` + HTTP), **servidor MCP stdio** (`jin mcp serve`), instalador SHA-256 y validador **WASM**. |
| `jin-rpc` | Protocolo JSON-lines sobre stdin/stdout (`--mode rpc`) y servidor/cliente HTTP/1.1 (`jin server` / `jin client`) autenticado con `JIN_SERVER_AUTH_TOKEN`. |
| `jin-sdk` | SDK embebible en Rust (`AgentBuilder`, `run_once`, sesión, seguridad y subagentes). |
| `jin-tui` | Interfaz Elm (`ratatui` + `crossterm`) con **29 temas** (incluyendo 7 AMOLED `#000000`, fondo transparente y fallback 256 colores/ASCII), edición UTF-8 multilínea, cola de prompts, cancelación con `Esc`, *mouse* + *bracketed paste*, *dirty-flag* para Termux, modo compacto `< 60` cols, Markdown enriquecido, *diffs* en color, `n`/`N`, **22 modales**, **57 comandos `/`** (`Ctrl+K`, `Ctrl+R`, `/provider`, `/model`, `/agent`, `/agents`, `/bansos`, etc.), **i18n ES/EN completo** y barra táctil opcional. |
| `jin-cli` | Binario único `jin`: `bansos`, `server`, `client`, `sessions [prune]`, `tools`, `providers`, `extensions [ack\|trust\|kill\|install]`, `skills`, `login`, `auth`, `doctor [--fix]`, `stats [--reset]`, `commit [--apply]`, `review`, `mcp <list\|add\|remove\|test\|serve>`, `watch`, `repo-map`, `remote <host> <cmd>`, `self-update [--check]` y `completions <shell>`. |

---

## 🛠 Ejemplos rápidos de CLI

```bash
# Pipes de Unix, perfiles y salida estructurada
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

# Interoperabilidad, remoto y Termux
jin mcp add local http://localhost:9000/mcp
jin mcp serve           # Expone herramientas de Jin como servidor MCP stdio
jin remote user@server "cargo test"
jin completions bash > ~/.local/share/bash-completion/completions/jin

# Extensión gratuita jin-bansos
jin bansos install --refresh
jin bansos status
jin bansos warp setup && jin bansos warp on && jin bansos warp hop
jin bansos deploy cloudflare --token "$CF_TOKEN"
jin --provider bansos -p "Hola"
```

---

## 📚 Documentación completa

- [`docs/USER_GUIDE.md`](docs/USER_GUIDE.md) — Guía detallada de comandos CLI, `config.toml` (`[[custom_providers]]`, `[[custom_agents]]`), `/provider`, `/agent`, `/lang`, `JIN.md`, hooks, MCP y Termux.
- [`docs/TUI_DESIGN.md`](docs/TUI_DESIGN.md) — Arquitectura de `jin-tui`, 29 temas, 22 modales, atajos y 57 comandos `/`.
- [`docs/assets/README.md`](docs/assets/README.md) — Mockups SVG animados y cómo capturar GIFs reales con VHS o `asciinema`.
- [`docs/UI_IMPROVEMENTS.md`](docs/UI_IMPROVEMENTS.md) — Checklist de mejoras UX/UI de la TUI.
- [`docs/ROADMAP.md`](docs/ROADMAP.md) — Checklist técnica de plataforma.
- [`docs/RELEASE_CI.md`](docs/RELEASE_CI.md) — CI multiplataforma, Releases automáticos, SBOM SPDX y PR review workflow.

---

## 🔒 CI/CD, Releases y Seguridad

En `.github/workflows/`:
- **`ci.yml`**: `cargo check`, `clippy`, `cargo test --workspace --locked` y smoke tests en Linux, macOS y Windows.
- **`release.yml`**: binarios `--release` para 6 plataformas (incluyendo `aarch64-unknown-linux-musl` para Termux), `SHA256SUMS.txt` y **`sbom-spdx.json`**.
- **`jin-review.yml`**: plantilla lista para auditar Pull Requests automáticamente con `jin review`.
- **`fixtures/api/`**: *fixtures* SSE/JSON grabados para pruebas de compatibilidad OpenAI, Anthropic, Gemini y Ollama.
