# Guía completa de usuario — Jin Agent

**Jin Agent** (`jin`) es un agente de programación autónomo escrito en **Rust puro** (binario único estático para Linux, macOS, Windows y **Termux/Android**). Incluye interfaz de terminal *Neo-Terminal Minimalista* (`jin-tui`), 44 proveedores LLM preconfigurados (+ personalizados), 40 herramientas integradas, subagentes en paralelo, agentes personalizados con editor multilínea (`/agent`), 29 temas (incl. 7 AMOLED), extensión vía MCP y modo RPC.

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
- `config.toml` — configuración principal (esquema `schema_version = 3`).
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
También puedes configurar o actualizar la API key sin salir de la TUI usando **`/login`**, o presionando **`Enter`** directamente sobre cualquier proveedor sin API key en **`/provider`** para desbloquear y consultar su catálogo de modelos en vivo.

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
- `Ctrl+T` — Cambiar tema (29 temas incluidos, con 7 AMOLED `#000000`).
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
`/help`, `/theme`, `/model`, `/provider [add]`, `/login`, `/tree`, `/rename`, `/compact`, `/search`, `/latest`, `/focus`, `/sidebar`, `/tools [manage]`, `/thinking`, `/lang [en|es]`, `/copy`, `/retry`, `/undo`, `/export [md|json]`, `/diff`, `/templates`, `/agent [new|sub <id>|use <id|default>|list]`, `/agents`, `/ext`, `/mcp`, `/attach <ruta>`, `/pin`, `/pins`, `/doctor`, `/bansos`, `/density`, `/bell`, `/touchbar`, `/transparent`, `/ascii`, `/clear`, `/quit`.

### Temas disponibles (29 en total)
`neo-terminal`, `dark`, `light`, `high-contrast`, `neon`, `tokyo-night`, `catppuccin`, `gruvbox`, `dracula`, `nord`, `solarized-dark`, `solarized-light`, `monokai-pro`, `one-dark`, `rose-pine`, `rose-pine-dawn`, `kanagawa`, `everforest`, `ayu-dark`, `synthwave-84`, `oxocarbon`, `github-dark`, y los 7 AMOLED (`amoled-cyan`, `amoled-emerald`, `amoled-crimson`, `amoled-violet`, `amoled-amber`, `amoled-nord`, `amoled-mono`).

---

## 6. Ejemplo de `config.toml` avanzado

```toml
schema_version = 3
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

# Agente personalizado activo (opcional; vacío/omitido usa el prompt por defecto)
active_agent = "architect"

[profiles.local]
provider = "ollama"
model = "llama3.2"
thinking_level = "low"

# Proveedores personalizados (también creables con /provider add o Ctrl+N en /provider)
[[custom_providers]]
id = "mi-gateway"
display_name = "Mi Gateway OpenAI"
protocol = "open-ai-compat"   # "open-ai-compat" | "anthropic" | "gemini" | "local-echo"
base_url = "https://api.mi-servidor.com/v1"
default_model = "gpt-4o-mini"
api_key_env = "MI_GATEWAY_API_KEY"

# Agentes y subagentes personalizados (también editables desde /agent)
[[custom_agents]]
id = "architect"
name = "Arquitecto Rust"
description = "Diseña cambios complejos y coordina subagentes"
system_prompt = "Eres un arquitecto Rust senior. Divide tareas grandes y delega revisiones y pruebas."
provider = "anthropic"
model = "claude-sonnet-4-20250514"
allowed_tools = [] # vacío = mantiene todas las herramientas activas

[[custom_agents.subagents]]
id = "reviewer"
name = "Revisor de código"
description = "Audita seguridad, errores lógicos y estilo"
system_prompt = "Revisa el diff con ojo crítico buscando regresiones, pánicos y vulnerabilidades."
allowed_tools = ["read", "grep", "find"]

[[custom_agents.subagents]]
id = "tester"
name = "Ingeniero QA"
description = "Propone y valida pruebas unitarias y de integración"
system_prompt = "Analiza cobertura de casos borde y redacta pruebas mínimas reproducibles."
allowed_tools = ["read", "bash", "grep"]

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

---

## 9. Proveedores preconfigurados, desbloqueo por API key y proveedores personalizados

Desde **`/provider`** en la TUI puedes configurar tanto los 44 proveedores preconfigurados como cualquier proveedor externo compatible:

- **`Enter` sobre un proveedor**:
  - Si aún no tiene API key configurada, abre automáticamente **`/login`** indicando la variable esperada (`api_key_env`).
  - Al guardar la clave, Jin Agent reconstruye el registro de proveedores en caliente, consulta el catálogo real de modelos (`/models` según protocolo: `open-ai-compat`, `anthropic`, `gemini` o `local-echo`) y abre el selector de modelos filtrado por ese proveedor.
- **`Ctrl+E` / `Ctrl+K`**: actualizar o reemplazar la API key del proveedor seleccionado.
- **`Ctrl+N`** (o comando **`/provider add`**): abre el asistente para añadir un proveedor personalizado (`id`, nombre visible, protocolo, `base_url`, modelo por defecto y variable `api_key_env`), que se guarda en `[[custom_providers]]` dentro de `config.toml`.
- **`Ctrl+D`**: eliminar un proveedor personalizado (junto con su clave almacenada y catálogo en caché).
- **En `/model`**:
  - **`Tab`** alterna entre los modelos del proveedor seleccionado y el catálogo global.
  - **`Ctrl+R`** vuelve a consultar los modelos disponibles en el endpoint remoto del proveedor.

> Los proveedores añadidos en `[[custom_providers]]` aparecen etiquetados como `[custom]` y se comportan igual que los preconfigurados para el cambio de modelo, descubrimiento `/models` y persistencia de API keys.

---

## 10. Agentes y subagentes personalizados (`/agent`)

Puedes crear perfiles de **agentes principales** y vincularles **subagentes especializados** directamente desde la TUI (o en `config.toml` bajo `[[custom_agents]]` y `[[custom_agents.subagents]]`), incluyendo un **recuadro multilínea** para escribir, copiar o pegar su prompt.

### Comandos `/`
- **`/agent`** — Abre el gestor de perfiles de agentes y subagentes (también accesible pulsando **`c`** desde **`/agents`**).
- **`/agent new`** (o `/agent add`) — Abre directamente el editor para crear un nuevo agente principal.
- **`/agent sub [agent-id]`** — Abre el editor para añadir un subagente vinculado al agente indicado (o al agente activo / primero configurado).
- **`/agent use <agent-id|default>`** — Activa un agente personalizado en la sesión actual (o vuelve al perfil por defecto con `default` / `none`).
- **`/agent list`** — Muestra en el historial los agentes configurados y sus subagentes vinculados.

### Controles en el gestor (`/agent`)
- **`n`** — Nuevo agente principal.
- **`a`** — Añadir subagente al agente seleccionado.
- **`Enter` / `e`** — Editar el agente o subagente seleccionado.
- **`u`** — Activar / desactivar el agente seleccionado en el chat principal (marcado con `★`).
- **`d` / `Delete`** — Eliminar el agente o subagente seleccionado.
- **`Esc` / `q`** — Cerrar el gestor.

### Editor y recuadro multilínea de prompt
Al crear o editar un agente o subagente se abre un modal con campos de cabecera (`id`, `name`, `description`, `provider`/`model` opcionales en agentes, `allowed_tools`) y un **recuadro multilínea con ajuste de línea y scroll** para el `system_prompt`:

- **`Tab` / `Shift+Tab`** — Moverse entre los campos del formulario y el recuadro de prompt.
- **`Enter`** (dentro del recuadro de prompt) — Insertar salto de línea.
- **Pegado directo (*bracketed paste*)** o **`Ctrl+V`** — Pegar desde el portapapeles (compatible con `termux-clipboard-get`, `wl-paste`, `xclip`, `xsel` y `pbpaste`).
- **`Ctrl+Y`** — Copiar todo el prompt al portapapeles.
- **`Ctrl+X`** — Limpiar el contenido del recuadro de prompt.
- **`Ctrl+Z`** — Deshacer la última edición en el recuadro de prompt.
- **`Ctrl+S`** — Guardar en `config.toml` y aplicar cambios en caliente si el agente está activo.
- **`Esc`** — Cancelar y volver al gestor sin guardar.

### Cómo trabaja el agente principal con sus subagentes
1. Al activar un agente (desde la TUI o al arrancar el CLI con `active_agent` configurado), `JinConfig::effective_system_prompt()` combina el `system_prompt` del agente con la lista automática de sus subagentes vinculados (ID, nombre y descripción).
2. Al mismo tiempo, las definiciones de esos subagentes se cargan en la herramienta **`subagent`**: cuando el agente principal delega una tarea a un subagente por su ID, Jin Agent antepone automáticamente las instrucciones `[Subagent Profile: ...]` y aplica su lista `allowed_tools` por defecto si no se especificaron herramientas explícitas.
3. Si el agente principal define `allowed_tools` (no vacío) o `provider`/`model` opcionales, se aplican al activarlo en la TUI y al iniciar `jin` desde CLI.

