# Hoja de ruta técnica y mejoras de plataforma (Jin Agent)

Lista viva de mejoras fuera de la interfaz visual para **Jin Agent** (`jin-core`, `jin-subagent`, `jin-security`, `jin-ext`, `jin-rpc`, `jin-cli` y Termux/Android). Marca cada casilla (`[x]`) al completarla y verificarla.

> Para mejoras visuales y de experiencia de usuario en la TUI, consulta [`docs/UI_IMPROVEMENTS.md`](./UI_IMPROVEMENTS.md).

## 1. Motor del agente y fiabilidad

- [ ] **Checkpoints y *rollback* real por turno**: crear un *snapshot* ligero (árbol Git oculto o copia de archivos modificados) antes de cada turno para poder deshacer cambios reales de código con `/undo`, no solo mensajes del chat.
- [ ] **Auto-verificación tras editar**: detectar el tipo de proyecto (`Cargo.toml`, `package.json`, `pyproject.toml`) y lanzar opcionalmente `check`/tests tras las ediciones, corrigiendo fallos automáticamente.
- [ ] **Ejecución paralela de herramientas seguras**: lanzar en paralelo lecturas (`read`, `grep`, `find`, `web_search`) manteniendo secuenciales las escrituras (`edit`, `write`, `bash`).
- [ ] **Fallback y reintentos inteligentes de proveedor**: ante errores `429`, *timeouts* o falta de cuota, reintentar con *backoff* exponencial o cambiar automáticamente a un modelo/proveedor de respaldo configurado.
- [ ] **Prompt caching y compresión selectiva**: aprovechar cabeceras de caché de Anthropic/OpenAI/Gemini y podar salidas repetidas de herramientas para reducir latencia y costes.

## 2. Contexto, código y memoria

- [ ] **Reglas jerárquicas por proyecto (`JIN.md` / `AGENTS.md`)**: cargar instrucciones globales y por carpeta automáticamente según los archivos que toque el agente.
- [ ] **Indexado AST / LSP real**: integrar `tree-sitter` o diagnósticos de Language Servers (`rust-analyzer`, `tsserver`, `pyright`) para búsquedas precisas de símbolos, referencias y errores sin leer archivos completos.
- [ ] **Memoria persistente más inteligente**: caducidad y puntuación de relevancia, etiquetado por proyecto y detección de duplicados/contradicciones antes de inyectar recuerdos.
- [ ] **Resúmenes automáticos de repositorio**: generar y cachear un mapa compacto del proyecto (arquitectura, módulos clave, comandos de build/test) al abrir un directorio nuevo.

## 3. Seguridad y control (`jin-security`)

- [ ] **Redacción automática de secretos**: enmascarar API keys, tokens JWT y valores de `.env` antes de enviarlos al LLM, guardarlos en sesiones o exportarlos.
- [ ] **Permisos granulares por capacidad y ruta**: reglas en `config.toml` tipo *allowlist/denylist* (por ejemplo, permitir `cargo test` sin confirmar y bloquear lectura de `~/.ssh` o escritura fuera del repo).
- [ ] **Sandbox real de comandos**: límites de CPU, RAM y tiempo con aislamiento opcional (`bubblewrap` en Linux, restricciones de entorno y `cwd` en Termux).
- [ ] **Integridad criptográfica de extensiones**: fijar *hash* SHA-256 del manifiesto y código al marcar una extensión como `trusted`, invalidando la confianza si se modifica.

## 4. Subagentes y automatización (`jin-subagent`, `jin-rpc`)

- [ ] **Presupuesto por subagente**: límite máximo de tokens, iteraciones, coste y tiempo para evitar bucles costosos en tareas en segundo plano.
- [ ] **Perfiles especializados predefinidos**: subagentes listos para usar (`explorer` solo lectura, `reviewer`, `tester`, `docs`) con modelo propio (por ejemplo, modelo ligero para explorar y potente para implementar).
- [ ] **Reanudación tras cortes de red o reinicio**: persistir el estado de subagentes y turnos pendientes en disco para continuar sin perder progreso (clave en Termux/móvil).
- [ ] **Modo CI / GitHub Action oficial**: comando o plantilla lista para revisar PRs, explicar fallos de build o proponer fixes en modo `--mode json`.

## 5. Distribución, CLI y Termux/Android

- [ ] **`jin self-update`**: comprobar la última *release* de GitHub, verificar SHA-256 y reemplazar el binario en caliente sin volver a ejecutar `install.sh`.
- [ ] **Autocompletado de shell**: subcomando `jin completions bash|zsh|fish|powershell` con `clap_complete`.
- [ ] **Integración nativa con Termux**: usar automáticamente `termux-clipboard-set` / `termux-clipboard-get`, `termux-notification` al terminar turnos largos y detección de batería baja / red móvil.
- [ ] **Gestión de MCP desde CLI**: subcomandos `jin mcp add|remove|test|list` en lugar de editar `mcp.json` manualmente.
- [ ] **Perfiles de configuración**: `jin --profile trabajo|barato|local` para alternar rápido entre APIs en la nube y modelos locales (Ollama / llama.cpp).

## 6. Observabilidad local y pruebas

- [ ] **Replay y *benchmarks* locales**: grabar sesiones con respuestas mock para probar prompts, regresiones de herramientas y cambios en `jin-core` sin gastar tokens.
- [ ] **Informe local de uso (`jin stats`)**: resumen 100% local de tokens, coste estimado, herramientas más usadas y tasa de error por modelo y proyecto.
- [ ] **Doctor extendido (`jin doctor --fix`)**: detectar y reparar permisos, carpetas faltantes, `config.toml` desactualizado o servidores MCP caídos.

## 7. Git y flujo de trabajo

- [ ] **Aislamiento con `git worktree` por subagente**: ejecutar subagentes que editan archivos en *worktrees* temporales separados para trabajar en paralelo sin pisarse cambios.
- [ ] **Comandos `jin commit` y `jin review`**: analizar el *diff* actual para redactar mensajes *Conventional Commits* o detectar bugs y fugas antes de subir cambios.
- [ ] **Resolución asistida de conflictos de *merge***: detectar marcadores `<<<<<<<` y proponer fusiones coherentes considerando ambos lados.

## 8. Seguridad, credenciales y conectividad

- [ ] **Almacenamiento en *keyring* del sistema**: guardar API keys en macOS Keychain, GNOME Keyring o Windows Credential Manager en lugar de texto plano en `config.toml` (con fallback cifrado en Termux).
- [ ] **OAuth / *device code* con renovación automática**: iniciar sesión sin copiar claves manualmente en proveedores compatibles.
- [ ] **Sincronización cifrada (E2EE) PC ↔ Termux**: continuar sesiones, plantillas y memoria entre escritorio y móvil mediante carpeta sincronizada o servidor propio.
- [ ] **Tope de presupuesto global y por proyecto**: límite diario/mensual de gasto en `config.toml` que frene o pida confirmación antes de superar el presupuesto.

## 9. Motor LLM y herramientas avanzadas

- [ ] **Enrutador automático de modelos (*smart router*)**: usar modelos baratos/rápidos para búsquedas y tareas triviales, y escalar a modelos potentes solo para cambios complejos.
- [ ] **Reparación de *tool calls* malformadas**: corregir JSON truncado, comillas o nombres casi exactos que suelen emitir modelos locales pequeños (Ollama) antes de devolver error.
- [ ] **Descubrimiento dinámico de modelos y precios**: consultar el endpoint `/models` de cada proveedor para actualizar límites de contexto, capacidades (visión/thinking) y costes sin hardcodearlos.
- [ ] **Mejor integración con *pipes* de Unix**: detectar `stdin` automáticamente (`git diff | jin -p "resume"`) y devolver códigos de salida coherentes para scripts.
- [ ] **Herramienta *headless* de navegador (opcional)**: comprobar errores de consola/red y capturar apps web locales desde la CLI.

## 10. Interoperabilidad y móvil

- [ ] **Exponer Jin como servidor MCP (`jin mcp serve`)**: permitir que otros editores o agentes (VS Code, Zed, etc.) usen las herramientas y memoria de Jin.
- [ ] **Modo *daemon* con `termux-wake-lock`**: evitar que Android mate procesos largos cuando la pantalla se apaga o se cierra la sesión SSH.

## 11. Fiabilidad y distribución

- [ ] **Escritura atómica y migraciones versionadas**: guardar sesiones y `config.toml` mediante archivo temporal + `rename` (evita corrupción si se corta la batería/energía) e incluir versión de esquema para actualizar sin romper datos antiguos.
- [ ] **Pruebas de estrés / *property tests***: probar intensivamente `hashline_edit`, parches de diff, compactación de contexto y recuperación tras errores de red.
- [ ] **Distribución en gestores de paquetes**: Homebrew, Scoop, AUR, Nix flake y paquete `pkg` para Termux además de `install.sh`.

## 12. Red, streaming y resiliencia

- [ ] **Soporte de proxy (`HTTP_PROXY` / SOCKS5) y *connection pooling***: clave para redes corporativas, VPNs o conexiones móviles inestables.
- [ ] **Reconexión de *streaming* SSE interrumpido**: reintentar y reanudar respuestas largas cuando cambia la red (por ejemplo, Wi-Fi ↔ 4G/5G en Termux).
- [ ] **Limitador de tasa (*rate limiter*) local por proveedor**: encolar peticiones respetando límites RPM/TPM para no provocar bloqueos `429`.

## 13. Extensibilidad, *hooks* y SDK (`jin-ext`, `jin-sdk`)

- [ ] ***Hooks* de ciclo de vida configurables**: ejecutar scripts propios en `pre_prompt`, `pre_tool`, `post_tool` o `on_finish` (p. ej. formatear código con `rustfmt`/`prettier` al terminar una edición).
- [ ] **Plugins en WebAssembly (WASM)**: cargar herramientas de terceros en un *sandbox* seguro y multiplataforma (incluido Termux) sin permisos nativos del sistema.
- [ ] **Instalador de *skills* y extensiones (`jin ext install`)**: instalar y actualizar paquetes desde un repositorio Git o URL con verificación de integridad.
- [ ] **Salidas estructuradas (`--output-schema`)**: validar la respuesta del modelo contra un JSON Schema para automatizaciones y scripts fiables.

## 14. Edición atómica y control del agente

- [ ] **Transacciones *multi-archivo***: aplicar ediciones en varios archivos como una sola operación atómica (si falla el archivo 3 de 5, revierte automáticamente los anteriores).
- [ ] **Detección de bucles del agente**: frenar o cambiar de enfoque automáticamente cuando el modelo repite la misma llamada/error varias veces seguidas.
- [ ] **Modo *watch* (`jin watch`)**: vigilar archivos o comentarios `TODO:`/`FIXME:` del proyecto y disparar tareas o verificaciones al guardar.

## 15. Datos, archivos y ejecución remota

- [ ] **Lectura nativa de más formatos**: extraer texto/tablas de PDF, CSV, bases SQLite y logs comprimidos (`.gz`/`.tar`) sin depender de herramientas externas.
- [ ] **Ejecución remota por SSH / Docker**: usar `jin` desde Termux o un portátil ligero mientras las herramientas (`bash`, compilación, tests) corren en un servidor remoto o *dev container*.
- [ ] **Limpieza automática de sesiones (`jin sessions prune`)**: política de retención por antigüedad o tamaño máximo para no llenar el almacenamiento (muy útil en móvil).

## 16. Confianza en *releases* y mantenimiento

- [ ] **Binarios firmados y SBOM**: añadir firmas (`cosign`/attestations) y *Software Bill of Materials* en GitHub Releases para verificar el origen de cada binario descargado.
- [ ] **Entorno de pruebas de red grabada**: *fixtures* de respuestas reales de APIs (OpenAI, Anthropic, Gemini, Ollama) para validar compatibilidad SSE y *tool calling* en CI.
