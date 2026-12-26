# Guía completa de usuario — Jin Agent

**Jin Agent** (`jin`) es un agente de programación autónomo escrito en **Rust puro** (binario único estático para Linux, macOS, Windows y **Termux/Android**). Incluye interfaz de terminal *Neo-Terminal Minimalista* (`jin-tui`), más de 40 proveedores LLM, 30 herramientas integradas, subagentes en paralelo, extensión vía MCP y modo RPC.

---

## 1. Instalación y actualización

### Linux, macOS y Termux (Android)
```bash
curl -fsSL https://raw.githubusercontent.com/JINROO1/Jin-Agent/main/install.sh | bash
```
- En **Termux (Android)** el instalador detecta el entorno automáticamente y descarga el binario estático **`aarch64-unknown-linux-musl`** compatible con Bionic libc.
- En **Windows (PowerShell)**:
  ```powershell
  irm https://raw.githubusercontent.com/JINROO1/Jin-Agent/main/install.ps1 | iex
  ```
- Con **Cargo** desde GitHub:
  ```bash
  cargo install --git https://github.com/JINROO1/Jin-Agent.git --locked jin-cli
  ```
- **Gestores de paquetes incluidos en `packaging/`**: Homebrew (`packaging/homebrew/jin.rb`), Scoop (`packaging/scoop/jin.json`), AUR (`packaging/aur/PKGBUILD`), Nix Flake (`packaging/nix/flake.nix`) y helper Termux (`packaging/termux/build.sh`).

### Comprobar actualizaciones
```bash
jin self-update --check
jin self-update
```

---

## 2. Primeros pasos y configuración

Todos los datos se guardan en `~/.jin/agent/`:
- `config.toml` — configuración principal (esquema `schema_version = 2`).
- `keybindings.toml` — atajos de teclado personalizables de la TUI.
- `sessions/` — historial persistente en JSON con guardado atómico.
- `memory/` — memoria persistente local (o backend CASS opcional).
- `extensions/` y `extensions_trust.toml` — extensiones y registro de confianza.
- `skills/` — paquetes `SKILL.md`.
- `mcp.json` — servidores MCP externos.
- `templates.toml` — plantillas reutilizables para `/templates`.
- `history` — historial persistente de prompts entre sesiones.
- `stats.json` — estadísticas locales de uso (100% offline).

### Diagnóstico inicial
```bash
jin doctor
jin doctor --fix
```

### Configurar API keys
```bash
jin login anthropic
jin login openai
jin login gemini
jin login deepseek
jin auth
```
También puedes configurar o actualizar la API key sin salir de la TUI usando **`/login`**.

---

## 3. Reglas por proyecto (`JIN.md` / `AGENTS.md`)

Coloca un archivo `JIN.md` o `AGENTS.md` en la raíz del repositorio (o en subcarpetas). Jin Agent los detecta jerárquicamente y los inyecta en el *system prompt* de forma automática.

---

## 4. Comandos CLI principales

| Comando | Descripción |
| :--- | :--- |
| `jin` | Inicia la TUI interactiva |
| `jin -p "prompt"` | Ejecución directa en consola (detecta *pipes* por `stdin`) |
| `git diff \| jin -p "resume"` | Lee `stdin` automáticamente junto al prompt |
| `jin --mode json -p "..."` | Salida estructurada JSON para CI/scripts |
| `jin --mode rpc` | Servidor RPC JSON por stdio |
| `jin --profile <nombre>` | Aplica un perfil de `[profiles.<nombre>]` |
| `jin --output-schema schema.json -p "..."` | Valida la salida JSON contra un JSON Schema |
| `jin providers` | Lista los 44 proveedores integrados |
| `jin tools` | Lista todas las herramientas activas |
| `jin sessions` | Lista las sesiones guardadas |
| `jin sessions prune --days 30 --max 100` | Limpia sesiones antiguas |
| `jin extensions` | Lista extensiones descubiertas y su estado |
| `jin extensions ack\|trust\|kill <nombre>` | Gestiona ciclo de confianza |
| `jin extensions install <ruta-o-url> [--sha256 <hex>]` | Instala extensión con verificación SHA-256 |
| `jin skills` | Lista *skills* `SKILL.md` |
| `jin doctor [--fix]` | Diagnóstico y reparación de entorno |
| `jin stats [--reset]` | Informe local de tokens, coste y herramientas |
| `jin commit [--apply]` | Sugiere (o aplica) mensaje *Conventional Commit* |
| `jin review` | Audita el *diff* buscando secretos, conflictos y `unwrap()` |
| `jin repo-map [--max 120]` | Mapa compacto del repositorio respetando `.gitignore` |
| `jin watch [--interval 2]` | Vigila nuevos comentarios `TODO:` / `FIXME:` |
| `jin remote <host> "<cmd>"` | Ejecuta un comando remoto vía SSH |
| `jin mcp list\|add\|remove\|test\|serve` | Gestiona servidores MCP o expone Jin como servidor MCP |
| `jin completions bash\|zsh\|fish\|powershell` | Genera autocompletado para tu shell |
| `jin server --bind 127.0.0.1:8787` | Levanta servidor HTTP RPC (requiere `JIN_SERVER_AUTH_TOKEN`) |
| `jin client --url http://... --prompt "..."` | Consulta un servidor RPC activo |

---

## 5. Atajos y comandos dentro de la TUI

### Atajos globales (configurables en `~/.jin/agent/keybindings.toml`)
- `Ctrl+K` / `Ctrl+P` — Paleta de comandos difusa.
- `Ctrl+R` — Búsqueda inversa en el historial.
- `Ctrl+B` — Mostrar/ocultar *Inspector* lateral.
- `Ctrl+T` — Cambiar tema (8 temas incluidos).
- `Ctrl+F` — Modo concentración (*focus*).
- `Ctrl+O` — Expandir/contraer tarjetas de herramientas y *thinking*.
- `Ctrl+Y` — Abrir selector de copia (bloques de código o última respuesta vía OSC 52).
- `Esc` — Cancelar el turno actual sin cerrar Jin.
- `Ctrl+C` (doble toque si está ocupado) — Cancelar / salir.
- `Shift+Enter` / `Alt+Enter` — Salto de línea en el input multilínea.
- `n` / `N` — Siguiente / anterior coincidencia de búsqueda (`/search`).
- `Tab` — Autocompletar comandos `/` y rutas `@archivo`.
- `PgUp` / `PgDn` / rueda del ratón — Desplazar conversación.

### Comandos `/`
`/help`, `/theme`, `/model`, `/provider`, `/login`, `/tree`, `/rename`, `/compact`, `/search`, `/latest`, `/focus`, `/sidebar`, `/tools [manage]`, `/thinking`, `/lang [en|es]`, `/copy`, `/retry`, `/undo`, `/export [md|json]`, `/diff`, `/templates`, `/agents`, `/ext`, `/mcp`, `/attach <ruta>`, `/pin`, `/pins`, `/doctor`, `/density`, `/bell`, `/touchbar`, `/transparent`, `/ascii`, `/clear`, `/quit`.

### Temas disponibles
`neo-terminal`, `dark`, `light`, `high-contrast`, `neon`, `tokyo-night`, `catppuccin`, `gruvbox`.

---

## 6. Ejemplo de `config.toml` avanzado

```toml
schema_version = 2
default_provider = "anthropic"
default_model = "claude-sonnet-4-20250514"
language = "es"
theme = "tokyo-night"
thinking_level = "medium"
bell_enabled = true
compact_mode = false
show_touch_bar = true
transparent_bg = false
ascii_mode = false

fallback_providers = ["openai", "gemini", "ollama"]
fast_model = "claude-3-5-haiku-latest"
strong_model = "claude-sonnet-4-20250514"
auto_verify = false
daily_budget_usd = 5.0
monthly_budget_usd = 50.0
max_rpm = 60
proxy_url = ""
session_retention_days = 30

permission_allow = ["cargo test", "cargo check", "git status", "git diff"]
permission_deny = ["rm -rf /", "mkfs"]

[profiles.local]
provider = "ollama"
model = "llama3.2"
thinking_level = "low"

[[hooks]]
event = "post_tool"
tool = "edit"
command = "rustfmt --check . || true"
```

---

## 7. Uso en Termux (Android)

- El modo compacto se activa automáticamente en terminales de `< 60` columnas.
- Activa `/touchbar` para tener botones táctiles (`[Menu]`/`[Stop]`, `[Tools]`, `[Copy]`, `[Theme]`, `[v]`).
- Usa `/density` para alternar entre espaciado cómodo y compacto.
- Si usas `termux-api`, Jin aprovecha portapapeles nativo (`termux-clipboard-set`), notificaciones (`termux-notification`) y `termux-wake-lock` en el servidor MCP.
- Usa `jin sessions prune --days 14` para liberar espacio en el teléfono.
- Usa `jin remote usuario@servidor "cargo test"` para delegar compilaciones pesadas a un PC/VPS desde el móvil.
