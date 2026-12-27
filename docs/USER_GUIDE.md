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
| `jin extensions install <ruta-o-url\|jin-bansos> [--sha256 <hex>]` | Instala extensión externa o integrada con verificación SHA-256 |
| `jin bansos <subcomando>` | Gestiona el proxy gratuito `jin-bansos` (OpenCode + KiloCode), relays y WARP `/64` |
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
`/help`, `/theme`, `/model`, `/provider`, `/login`, `/tree`, `/rename`, `/compact`, `/search`, `/latest`, `/focus`, `/sidebar`, `/tools [manage]`, `/thinking`, `/lang [en|es]`, `/copy`, `/retry`, `/undo`, `/export [md|json]`, `/diff`, `/templates`, `/agents`, `/ext`, `/mcp`, `/attach <ruta>`, `/pin`, `/pins`, `/doctor`, `/bansos`, `/density`, `/bell`, `/touchbar`, `/transparent`, `/ascii`, `/clear`, `/quit`.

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

---

## 8. Extensión gratuita integrada `jin-bansos` (reemplazo nativo de `pi-bansos`)

`jin-bansos` es la reescritura completa en Rust puro de `pi-bansos` e incluye todo su motor directamente dentro del binario `jin` (sin Node.js ni dependencias externas).

### Instalación en un comando
```bash
jin bansos install            # Instala en ~/.jin/agent/extensions/jin-bansos, confía y registra 'bansos'
# o también:
jin extensions install jin-bansos
```
Y dentro de la TUI interactiva también puedes ejecutar `/bansos install`.

### ¿Qué ofrece?
- **Modelos gratuitos sin API key**: OpenCode Zen / Inference (`big-pickle`, `gpt-5-nano`, `nemotron-3-super-free`, `minimax-m2.5-free`, `mimo-v2-*-free`, `muse-spark-*`) y KiloCode (`kilo-auto/free`, `qwen/qwen3.6-plus:free`, `deepseek/deepseek-r1:free`, etc.).
- **Fallback automático a KiloCode**: cuando OpenCode alcanza el límite diario gratuito (`429 FreeUsageLimitError`), el proxy reenvía automáticamente hacia `kilo-auto/free` durante 5 minutos, reescribiendo el modelo y marcando `X-Bansos-Fallback`.
- **Relays en la nube (`Cloudflare Workers` / `Vercel Edge`)**: pool con rotación automática por salud y despliegue en 1 comando con secreto `x-relay-auth` generado localmente.
- **Rotación WARP `/64` IPv6 (`wgcf` + `wireproxy`)**: descarga binarios oficiales con verificación **SHA-256**, normaliza el túnel WireGuard para IPv6, registra bloques `/64` gastados (`burnt-blocks.json`), rota reactivamente ante `429`/`403` y proactivamente con `ProactiveHopPolicy`.
- **Compatibilidad OpenCode v3**: cabeceras y *User-Agent* actualizados desde npm, pool de sesiones `ses_...`/`msg_...` por cliente, aliasing bidireccional de herramientas (`run_command`, `file_read`, `file_edit`, `*_pi`), inyección `<env>` y soporte `Responses API` para Muse.
- **Modo proxy independiente (`jin bansos proxy`)**: expone `http://127.0.0.1:18080/v1` para que otros editores/IDEs usen los modelos gratuitos locales.

### Referencia CLI y TUI de `jin-bansos`
- `jin bansos status` / `/bansos status` — Ver proxy, relays, WARP `/64`, catálogo activo e indicador.
- `jin bansos models [--refresh]` / `/bansos refresh-models` — Listar y actualizar modelos activos.
- `jin bansos on | off` / `/bansos on | off` — Activar o desactivar envío por relay.
- `jin bansos url <URL>` / `jin bansos use <URL>` / `jin bansos remove <URL>` / `jin bansos list` — Gestionar pool de relays guardados.
- `jin bansos deploy [cloudflare|vercel] [--token <T>] [--name <N>]` — Desplegar relay propio en Cloudflare Workers o Vercel Edge.
- `jin bansos warp setup | on | off | hop | status | proactive <on|off>` — Configurar y rotar WARP `/64`.
- `jin bansos show | hide` — Mostrar/ocultar el indicador (`relay: ON`, `warp: ON`) en la cabecera de la TUI.
- `jin bansos proxy [--port 18080]` — Ejecutar solo el proxy HTTP OpenAI-compatible en primer plano.
- `jin bansos uninstall` — Desinstalar archivos, *skill* y proveedor `bansos`.
