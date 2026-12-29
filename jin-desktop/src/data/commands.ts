import type { Language } from '../utils/i18n';

export interface SlashCommand {
  id: string;
  name: string;
  description: string;
  descriptionEs?: string;
  category: 'workspace' | 'agent' | 'session' | 'system';
  shortcut?: string;
  usage?: string;
}

export const SLASH_COMMANDS: SlashCommand[] = [
  // Workspace & Git
  { id: 'diff', name: '/diff', description: 'Inspect uncommitted Git diff & workspace changes', descriptionEs: 'Ver cambios sin confirmar y diffs de Git', category: 'workspace', shortcut: 'Ctrl+D', usage: '/diff' },
  { id: 'review', name: '/review', description: 'Run local heuristic code review on Git diff', descriptionEs: 'Revisión local de código sobre el diff de Git', category: 'workspace', usage: '/review' },
  { id: 'commit', name: '/commit', description: 'Suggest Conventional Commit or commit staged diff', descriptionEs: 'Sugerir Conventional Commit o confirmar cambios', category: 'workspace', usage: '/commit [message]' },
  { id: 'run', name: '/run', description: 'Run shell command directly (or !<cmd>)', descriptionEs: 'Ejecutar comando de shell directo (o !<cmd>)', category: 'workspace', usage: '/run <cmd>' },
  { id: 'cd', name: '/cd', description: 'Switch active working directory', descriptionEs: 'Cambiar directorio de trabajo activo', category: 'workspace', usage: '/cd <path>' },
  { id: 'checkpoints', name: '/checkpoints', description: 'List turn file checkpoints for rollback', descriptionEs: 'Listar puntos de restauración de archivos', category: 'workspace', usage: '/checkpoints' },
  { id: 'rollback', name: '/rollback', description: 'Restore recent checkpoint(s)', descriptionEs: 'Restaurar checkpoint(s) recientes', category: 'workspace', usage: '/rollback [n]' },
  { id: 'files', name: '/files', description: 'Browse workspace crates and source files', descriptionEs: 'Explorar archivos y crates del proyecto', category: 'workspace', usage: '/files' },
  { id: 'preview', name: '/preview', description: 'Toggle or expand the live preview pane', descriptionEs: 'Alternar o expandir la vista previa', category: 'workspace', shortcut: 'Ctrl+Shift+P', usage: '/preview [expand|split|hide]' },
  { id: 'context', name: '/context', description: 'Show active context, tokens, rules & mode', descriptionEs: 'Mostrar contexto activo, tokens, reglas y modo', category: 'workspace', usage: '/context' },
  { id: 'tokens', name: '/tokens', description: 'Toggle Inspector drawer (alias /sidebar)', descriptionEs: 'Alternar panel Inspector (alias /sidebar)', category: 'workspace', shortcut: 'Ctrl+I', usage: '/tokens' },
  { id: 'sidebar', name: '/sidebar', description: 'Toggle Inspector drawer', descriptionEs: 'Mostrar u ocultar el panel Inspector', category: 'workspace', shortcut: 'Ctrl+I', usage: '/sidebar' },

  // Agent & Models
  { id: 'mode', name: '/mode', description: 'Switch prompt mode: default|chat|code|plan|review', descriptionEs: 'Cambiar modo: default|chat|code|plan|review', category: 'agent', usage: '/mode <mode>' },
  { id: 'thinking', name: '/thinking', description: 'Set thinking effort (off|low|medium|high)', descriptionEs: 'Cambiar esfuerzo de pensamiento (off|low|medium|high)', category: 'agent', usage: '/thinking [level]' },
  { id: 'templates', name: '/templates', description: 'Open reusable prompt templates', descriptionEs: 'Abrir plantillas de prompts reutilizables', category: 'agent', shortcut: 'Ctrl+T', usage: '/templates' },
  { id: 'agent', name: '/agent', description: 'Create/edit custom agents & system prompts', descriptionEs: 'Crear/editar agentes personalizados y prompts', category: 'agent', usage: '/agent' },
  { id: 'agents', name: '/agents', description: 'Inspect and steer background subagents', descriptionEs: 'Inspeccionar y dirigir subagentes', category: 'agent', usage: '/agents' },
  { id: 'memories', name: '/memories', description: 'Search, add, or delete long-term memories', descriptionEs: 'Buscar, añadir o borrar memoria a largo plazo', category: 'agent', usage: '/memories [query]' },
  { id: 'models', name: '/models', description: 'Switch active model or discover live models', descriptionEs: 'Cambiar modelo activo o descubrir modelos', category: 'agent', usage: '/models' },
  { id: 'model', name: '/model', description: 'Alias for /models (model & provider selector)', descriptionEs: 'Alias de /models (selector de modelo y proveedor)', category: 'agent', usage: '/model' },
  { id: 'provider', name: '/provider', description: 'Configure providers, endpoints & custom APIs', descriptionEs: 'Configurar proveedores y endpoints personalizados', category: 'agent', usage: '/provider' },
  { id: 'login', name: '/login', description: 'Configure provider API key in vault', descriptionEs: 'Configurar API key del proveedor', category: 'agent', usage: '/login' },
  { id: 'attach', name: '/attach', description: 'Attach a file or image to the next prompt', descriptionEs: 'Adjuntar archivo o imagen al próximo prompt', category: 'agent', usage: '/attach' },
  { id: 'edit-prompt', name: '/edit-prompt', description: 'Open expanded multiline prompt editor', descriptionEs: 'Abrir editor ampliado de prompt multilínea', category: 'agent', shortcut: 'Ctrl+G', usage: '/edit-prompt' },
  { id: 'retry', name: '/retry', description: 'Regenerate the last assistant turn', descriptionEs: 'Regenerar el último turno del asistente', category: 'agent', usage: '/retry' },
  { id: 'undo', name: '/undo', description: 'Remove the last user/assistant turn', descriptionEs: 'Deshacer el último turno usuario/asistente', category: 'agent', usage: '/undo' },
  { id: 'queue', name: '/queue', description: 'View or clear queued prompts', descriptionEs: 'Ver o limpiar prompts en cola', category: 'agent', usage: '/queue [clear]' },
  { id: 'tools', name: '/tools', description: 'Toggle tool execution cards visibility', descriptionEs: 'Mostrar u ocultar tarjetas de herramientas', category: 'agent', usage: '/tools [manage]' },

  // Sessions & Transcript
  { id: 'tree', name: '/tree', description: 'Open session tree drawer', descriptionEs: 'Abrir árbol de sesiones', category: 'session', shortcut: 'Ctrl+S', usage: '/tree' },
  { id: 'sessions', name: '/sessions', description: 'Open and manage saved sessions', descriptionEs: 'Gestionar sesiones guardadas', category: 'session', usage: '/sessions' },
  { id: 'new', name: '/new', description: 'Start a new session', descriptionEs: 'Iniciar nueva sesión', category: 'session', usage: '/new [name]' },
  { id: 'resume', name: '/resume', description: 'Resume session by id or latest', descriptionEs: 'Reanudar sesión por id o última', category: 'session', usage: '/resume [id]' },
  { id: 'fork', name: '/fork', description: 'Fork the active session', descriptionEs: 'Bifurcar la sesión activa', category: 'session', usage: '/fork [name]' },
  { id: 'rename', name: '/rename', description: 'Rename the active session', descriptionEs: 'Renombrar la sesión activa', category: 'session', usage: '/rename <name>' },
  { id: 'delete', name: '/delete', description: 'Delete a saved session by id', descriptionEs: 'Eliminar una sesión guardada por id', category: 'session', usage: '/delete <id>' },
  { id: 'save', name: '/save', description: 'Confirm active session state saved', descriptionEs: 'Confirmar guardado de la sesión activa', category: 'session', usage: '/save' },
  { id: 'compact', name: '/compact', description: 'Run smart context compaction', descriptionEs: 'Ejecutar compactación inteligente de contexto', category: 'session', usage: '/compact' },
  { id: 'export', name: '/export', description: 'Export active session as Markdown or JSON', descriptionEs: 'Exportar sesión activa en Markdown o JSON', category: 'session', usage: '/export [md|json]' },
  { id: 'search', name: '/search', description: 'Search inside the current transcript', descriptionEs: 'Buscar en la transcripción actual', category: 'session', shortcut: 'Ctrl+F', usage: '/search [query]' },
  { id: 'history', name: '/history', description: 'Reverse-search prompt history', descriptionEs: 'Búsqueda inversa en el historial de prompts', category: 'session', shortcut: 'Ctrl+R', usage: '/history' },
  { id: 'copy', name: '/copy', description: 'Open selective code/reply copy picker', descriptionEs: 'Abrir selector para copiar bloques o respuestas', category: 'session', usage: '/copy' },
  { id: 'pin', name: '/pin', description: 'Pin/unpin the last assistant reply', descriptionEs: 'Fijar o desfijar la última respuesta', category: 'session', usage: '/pin' },
  { id: 'pins', name: '/pins', description: 'View pinned messages in Inspector', descriptionEs: 'Ver mensajes fijados en el Inspector', category: 'session', usage: '/pins' },
  { id: 'latest', name: '/latest', description: 'Jump to the latest message', descriptionEs: 'Ir al último mensaje', category: 'session', usage: '/latest' },
  { id: 'clear', name: '/clear', description: 'Clear visible conversation turns', descriptionEs: 'Limpiar turnos visibles del chat', category: 'session', shortcut: 'Ctrl+L', usage: '/clear' },

  // System & UI
  { id: 'theme', name: '/theme', description: 'Open Theme Gallery (30 themes, all 29 TUI palettes)', descriptionEs: 'Abrir galería de temas (30 temas, todos los de terminal)', category: 'system', usage: '/theme [name]' },
  { id: 'focus', name: '/focus', description: 'Toggle distraction-free focus mode', descriptionEs: 'Alternar modo enfoque sin distracciones', category: 'system', shortcut: 'Ctrl+Shift+F', usage: '/focus' },
  { id: 'density', name: '/density', description: 'Toggle comfortable / compact density', descriptionEs: 'Alternar densidad cómoda / compacta', category: 'system', usage: '/density' },
  { id: 'bell', name: '/bell', description: 'Toggle completion sound/notification bell', descriptionEs: 'Alternar aviso sonoro al terminar turnos', category: 'system', usage: '/bell' },
  { id: 'lang', name: '/lang', description: 'Switch UI language (en|es)', descriptionEs: 'Cambiar idioma de la interfaz (en|es)', category: 'system', usage: '/lang [en|es]' },
  { id: 'stats', name: '/stats', description: 'Show session & global usage/cost statistics', descriptionEs: 'Ver estadísticas de uso y coste', category: 'system', usage: '/stats' },
  { id: 'cost', name: '/cost', description: 'Alias for /stats', descriptionEs: 'Alias de /stats', category: 'system', usage: '/cost' },
  { id: 'logs', name: '/logs', description: 'Inspect recent diagnostic logs', descriptionEs: 'Inspeccionar registros de diagnóstico', category: 'system', usage: '/logs [n]' },
  { id: 'doctor', name: '/doctor', description: 'Run environment & bridge diagnostics', descriptionEs: 'Ejecutar diagnóstico del entorno y puente', category: 'system', shortcut: 'Ctrl+Shift+D', usage: '/doctor' },
  { id: 'mcp', name: '/mcp', description: 'Manage MCP stdio servers', descriptionEs: 'Gestionar servidores MCP', category: 'system', usage: '/mcp' },
  { id: 'bansos', name: '/bansos', description: 'Manage free proxy relays, WARP & OpenCode/KiloCode models', descriptionEs: 'Gestionar relays gratuitos, WARP y modelos OpenCode/KiloCode', category: 'system', usage: '/bansos [status|install|on|off|warp]' },
  { id: 'ext', name: '/ext', description: 'Manage desktop and terminal extensions', descriptionEs: 'Gestionar extensiones de escritorio y terminal', category: 'system', usage: '/ext' },
  { id: 'create', name: '/create', description: 'Create a new extension scaffold or run /create extension <prompt>', descriptionEs: 'Crear nueva extensión o ejecutar /create extension <prompt>', category: 'system', usage: '/create [extension <prompt>]' },
  { id: 'docs', name: '/docs', description: 'View embedded Jin guides', descriptionEs: 'Ver documentación integrada de Jin', category: 'system', usage: '/docs' },
  { id: 'help', name: '/help', description: 'Open Command Palette & shortcuts', descriptionEs: 'Abrir paleta de comandos y atajos', category: 'system', shortcut: 'Ctrl+K', usage: '/help' },
  { id: 'quit', name: '/quit', description: 'Exit application (close tab/window in Desktop)', descriptionEs: 'Salir de la aplicación (cerrar pestaña/ventana)', category: 'system', usage: '/quit' },
  { id: 'exit', name: '/exit', description: 'Alias for /quit', descriptionEs: 'Alias de /quit', category: 'system', usage: '/exit' },
];

export function getCommandDescription(cmd: SlashCommand, language: Language): string {
  return language === 'es' && cmd.descriptionEs ? cmd.descriptionEs : cmd.description;
}
