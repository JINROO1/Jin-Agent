# Hoja de ruta técnica y mejoras de plataforma (Jin Agent)

Lista viva de evolución técnica para **Jin Agent** (`jin-core`, `jin-subagent`, `jin-security`, `jin-ext`, `jin-rpc`, `jin-cli`, `jin-desktop-host`, `jin-desktop` y Termux/Android). Marca cada casilla (`[x]`) al completarla y verificarla.

> Para mejoras visuales y de experiencia de usuario en la TUI, consulta [`docs/UI_IMPROVEMENTS.md`](./UI_IMPROVEMENTS.md). Para la arquitectura dual-host y diseño de escritorio, consulta [`docs/ARCHITECTURE.md`](./ARCHITECTURE.md) y [`docs/DESKTOP_DESIGN.md`](./DESKTOP_DESIGN.md).

## 1. Motor del agente y fiabilidad

- [x] **Checkpoints y *rollback* real por turno**: *snapshots* de archivos modificados antes de cada turno para deshacer cambios reales de código con `/undo` y desde Jin Desktop.
- [x] **Auto-verificación tras editar**: detección de proyecto (`Cargo.toml`, `package.json`, `pyproject.toml`) con bucle acotado de comprobación/tests tras ediciones (`auto_verify`).
- [x] **Ejecución paralela de herramientas seguras**: lecturas contiguas en paralelo (`read`, `grep`, `find`, `ast_grep`, `self_docs`, `git_status`, `git_diff`) manteniendo secuenciales las escrituras.
- [x] **Fallback y reintentos inteligentes de proveedor**: reintentos con *backoff*, DNS/IPv4/no-proxy fallback y soporte de proveedores configurados.
- [x] **Prompt caching y compresión selectiva**: preservación de estado de ingeniería en compactación y compresión selectiva de historial.

## 2. Contexto, código y memoria

- [x] **Reglas jerárquicas por proyecto (`JIN.md` / `AGENTS.md`)**: carga automática de instrucciones globales y locales del proyecto.
- [ ] **Indexado AST / LSP real**: integrar `tree-sitter` completo o diagnósticos en vivo de Language Servers (`rust-analyzer`, `tsserver`, `pyright`). *(Actualmente incluye `ast_grep` y `symbol_outline` nativos.)*
- [x] **Memoria persistente más inteligente**: banco de memoria por proyecto (`recall` / `memory`) persistido en `~/.jin/agent/memory/`.
- [x] **Resúmenes automáticos de repositorio**: `jin repo-map` y snapshot inicial del proyecto inyectado en el contexto.

## 3. Seguridad y control (`jin-security`)

- [x] **Redacción automática de secretos**: enmascaramiento de API keys, tokens JWT y valores sensibles antes de enviar/persistir/exportar.
- [x] **Permisos granulares por capacidad y ruta**: `CapabilityGate` de dos etapas y `CommandMediator` con reglas allow/deny.
- [ ] **Sandbox real de comandos con aislamiento OS (`bubblewrap`)**: añadir perfiles `bwrap`/seccomp opcionales sobre los límites actuales de tiempo, entorno y ruta.
- [x] **Integridad criptográfica de extensiones**: fijado SHA-256 al aprobar (`trusted`), ciclo `pending -> acknowledged -> trusted -> killed` y *kill-switch* en vivo.

## 4. Subagentes y automatización (`jin-subagent`, `jin-rpc`)

- [x] **Presupuesto por subagente**: límites máximos de tokens, iteraciones y coste con ejecución asíncrona (`SubagentManager`).
- [x] **Perfiles especializados predefinidos**: subagentes configurables y personalizados (`/agent`) con herramientas acotadas.
- [x] **Reanudación tras cortes de red o reinicio**: persistencia atómica de sesiones y estado en disco.
- [x] **Modo CI / GitHub Action oficial**: `.github/workflows/jin-review.yml` y `--mode json` para revisar PRs.

## 5. Distribución, Desktop, CLI y Termux/Android

- [x] **`jin self-update`**: verificación contra GitHub Releases + SHA-256 y reemplazo automático del binario.
- [x] **Autocompletado de shell**: subcomando `jin completions bash|zsh|fish|powershell`.
- [x] **Integración nativa con Termux**: `termux_api`, portapapeles, notificaciones, `aarch64-unknown-linux-musl` y modo compacto.
- [x] **Gestión de MCP desde CLI**: subcomandos `jin mcp add|remove|test|list|serve`.
- [x] **Perfiles de configuración**: `jin --profile ...` para alternar rápido entre APIs y modelos locales (`ollama`, `local-echo`, `jin-bansos`).
- [x] **Versión de escritorio multiplataforma (Rust puro `jin-desktop` + `jin-desktop-host`)**: workbench instalable (`.rpm`, `.deb`, `.AppImage`, `.dmg`, `.msi`, `-setup.exe`) con Live Preview acoplado y ampliable, compartiendo motor/sesiones y aislando extensiones de UI (`target = "desktop"` vs `"tui"`).

## 6. Observabilidad local y pruebas

- [x] **Replay y *benchmarks* locales**: `fixtures/api/` y proveedor `local-echo` para validar SSE, JSON y herramientas sin gastar tokens.
- [x] **Informe local de uso (`jin stats`)**: resumen 100% local de sesiones, tokens y coste estimado.
- [x] **Doctor extendido (`jin doctor --fix`)**: diagnóstico y reparación de directorios, keyring, claves API y Termux.

## 7. Git y flujo de trabajo

- [ ] **Aislamiento con `git worktree` por subagente**: ejecutar subagentes en *worktrees* temporales separados en paralelo.
- [x] **Comandos `jin commit` y `jin review`**: generación asistida de *Conventional Commits* y auditoría de *diffs*.
- [ ] **Resolución asistida de conflictos de *merge***: asistente interactivo dedicado para marcadores `<<<<<<<`.

## 8. Seguridad, credenciales y conectividad

- [x] **Almacenamiento en *keyring* del sistema**: guardado en Keychain/GNOME Keyring/Credential Manager con fallback `secrets.json` (`0600`).
- [ ] **OAuth / *device code* con renovación automática**: flujo completo de autorización para proveedores externos sin copiar claves.
- [ ] **Sincronización cifrada (E2EE) PC ↔ Termux**: sincronización automática entre dispositivos con cifrado de extremo a extremo.
- [x] **Tope de presupuesto global y por proyecto**: control de límites en `config.toml` y contadores por sesión.

## 9. Motor LLM y herramientas avanzadas

- [x] **Enrutador y presets multi-proveedor**: 44+ proveedores preconfigurados + `[[custom_providers]]` + `[[providers]]` por extensión.
- [x] **Reparación de *tool calls* malformadas**: `repair_tool_call_json` en `jin-core` para modelos locales.
- [x] **Descubrimiento dinámico de modelos**: consulta en vivo a `/models` sincronizada entre TUI y Desktop.
- [x] **Integración con *pipes* de Unix**: soporte de `stdin` (`git diff | jin -p "..."`).
- [x] **Live Preview & supervisión web en Jin Desktop**: vista previa ampliable (`split`/`expanded`), validación SSRF y lector confinado + supervisión de servidores locales.

## 10. Interoperabilidad y móvil

- [x] **Exponer Jin como servidor MCP (`jin mcp serve`)**: interoperabilidad JSON-RPC 2.0 sobre `stdio`.
- [x] **Soporte de `termux-wake-lock` y ahorro OLED**: integración móvil junto con 7 paletas AMOLED `#000000`.

## 11. Fiabilidad y distribución

- [x] **Escritura atómica y migraciones versionadas**: almacenamiento seguro de `config.toml`, sesiones y confianza de extensiones.
- [x] **Pruebas de herramientas y seguridad**: cobertura unitaria en `jin-core`, `jin-security`, `jin-ext`, `jin-desktop-host` y `jin-desktop`.
- [x] **Distribución en gestores de paquetes**: Homebrew, Scoop, AUR, Nix flake, Termux helper y paquetes `.rpm`/`.deb` de escritorio.

## 12. Red, streaming y resiliencia

- [x] **Soporte de proxy y fallback de red**: resolución DNS/IPv4/no-proxy y conexión SSE robusta.
- [x] **Reconocimiento y manejo de reintentos SSE**: recuperación ante errores transitorios y cuotas `429`.
- [x] **Control de flujo en cliente**: cola/cancelación limpia de turnos desde TUI y Desktop.

## 13. Extensibilidad, *hooks* y SDK (`jin-ext`, `jin-sdk`)

- [x] ***Hooks* de ciclo de vida configurables**: ejecución en puntos del ciclo del agente.
- [x] **Plugins en WebAssembly (WASM)**: intérprete MVP puro en Rust (`wasm_runtime.rs`) con memoria limitada a 4 MiB y cuota de combustible.
- [x] **Instalador de *skills* y extensiones (`jin extensions install`)**: instalación local/Git con fijado SHA-256 y documentación embebida (`self_docs`).
- [x] **Salidas estructuradas (`--output-schema`)**: validación contra esquema JSON desde CLI.

## 14. Edición atómica y control del agente

- [x] **Transacciones *multi-archivo***: `multi_edit`, `hashline_edit` y guardado atómico con rollback.
- [x] **Detección de bucles del agente**: `LoopDetector` integrado en `jin-core`.
- [x] **Modo *watch* (`jin watch`)**: vigilancia continua de marcadores `TODO:`/`FIXME:`.

## 15. Datos, archivos y ejecución remota

- [x] **Lectura nativa de más formatos**: soporte integrado de PDF, CSV, bases SQLite y archivos comprimidos `.gz`/`.tar`.
- [x] **Ejecución remota (`jin remote` / `jin server`)**: ejecución sobre SSH y servidor HTTP/RPC autenticado.
- [x] **Limpieza automática de sesiones (`jin sessions prune`)**: retención por días y límite máximo.

## 16. Confianza en *releases* y mantenimiento

- [x] **SBOM SPDX y checksums en CI secuencial por paquete**: cadena estrictamente secuencial (`ci.yml` → `pkg-cli-*.yml` → `pkg-desktop-*.yml` → `release-publish.yml`) generando `.rpm`/`.deb`/`.AppImage`/`.dmg`/`.msi`, `SHA256SUMS.txt` y `sbom-spdx.json`.
- [ ] **Firmas criptográficas `cosign` / *attestations***: añadir firma keyless Sigstore/cosign en los workflows de release.
- [x] **Entorno de pruebas de red grabada**: *fixtures* reales (`fixtures/api/`) para OpenAI, Anthropic, Gemini y Ollama.
