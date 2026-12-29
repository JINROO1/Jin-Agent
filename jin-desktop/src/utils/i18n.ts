export type Language = 'en' | 'es';

export interface UiStrings {
  workbench: string;
  files: string;
  docs: string;
  providers: string;
  desktopExt: string;
  terminalExt: string;
  architecture: string;
  appearance: string;
  allThemes: string;
  sessions: string;
  inspector: string;
  preview: string;
  diff: string;
  commands: string;
  doctor: string;
  mcp: string;
  subagents: string;
  customAgents: string;
  memories: string;
  stats: string;
  logs: string;
  checkpoints: string;
  pins: string;
  searchChat: string;
  readyTitle: string;
  readyBody: string;
  promptPlaceholder: string;
  sendPrompt: string;
  queuePrompt: string;
  stopTurn: string;
  enterToSend: string;
  mobileComposerHint: string;
  offlineBridgeNotice: string;
  retry: string;
  undo: string;
  templates: string;
  configureProvider: string;
  openPalette: string;
  newExtension: string;
  noPinnedMessages: string;
  noMatches: string;
  close: string;
  copy: string;
  copied: string;
  focusMode: string;
  exitFocus: string;
  compact: string;
  comfortable: string;
  bellOn: string;
  bellOff: string;
  attach: string;
  expandEditor: string;
  copyPicker: string;
  reverseSearch: string;
  gitReview: string;
  gitCommit: string;
  contextInfo: string;
  queuedPrompts: string;
  clearQueue: string;
  toolsShown: string;
  toolsHidden: string;
  bansos: string;
  save: string;
  cancel: string;
  refresh: string;
  delete: string;
  add: string;
  newItem: string;
  offlineModalNotice: string;
  loading: string;
  askTitle: string;
  askPlaceholder: string;
  sendAnswer: string;
  planApprovalTitle: string;
  approvePlan: string;
  requestChanges: string;
  rejectPlan: string;
  planChangesPlaceholder: string;
  linkedSubagents: string;
  providerOverride: string;
  modelOverride: string;
  allowedTools: string;
  defaultAgent: string;
  active: string;
  activate: string;
  saveAgent: string;
  addSubagent: string;
  contextWindow: string;
  thinkingLevelLabel: string;
  gitStatusLabel: string;
  openDiffLabel: string;
  toolCallsLabel: string;
  sessionFileChanges: string;
  noEditedFiles: string;
  pinHint: string;
  pinnedCount: string;
  jumpToMessage: string;
  copyPickerTitle: string;
  allTab: string;
  codeTab: string;
  replyTab: string;
  noCopyableItems: string;
  contextTitle: string;
  tokenBudget: string;
  providerLabel: string;
  modelLabel: string;
  promptModeLabel: string;
  turnsToolsLabel: string;
  maxIterationsLabel: string;
  unlimited: string;
  activeProfileLabel: string;
  statsTitle: string;
  statsOfflineNote: string;
  estimatedCost: string;
  activeSessionTokens: string;
  cumulativeTokens: string;
  messagesLabel: string;
  memoriesTitle: string;
  searchMemoriesPlaceholder: string;
  searchBtn: string;
  factLabel: string;
  lessonLabel: string;
  memoryContentPlaceholder: string;
  noMemoriesMatch: string;
  logsTitle: string;
  noLogsYet: string;
  checkpointsTitle: string;
  noCheckpointsYet: string;
  rollbackBtn: string;
  reviewTab: string;
  commitTab: string;
  commitMessageLabel: string;
  stageAllLabel: string;
  createCommit: string;
  committing: string;
  expandedEditorTitle: string;
  keepInComposer: string;
  sendBtn: string;
  reverseSearchPlaceholder: string;
  noHistoryMatches: string;
  clearHistory: string;
  bridgeOfflineStatus: string;
  agentTasksLabel: string;
}

const EN: UiStrings = {
  workbench: 'Workbench',
  files: 'Files',
  docs: 'Docs',
  providers: 'Providers',
  desktopExt: 'Desktop Extensions',
  terminalExt: 'Terminal Extensions',
  architecture: 'Architecture',
  appearance: 'Appearance',
  allThemes: 'All themes',
  sessions: 'Sessions',
  inspector: 'Inspector',
  preview: 'Preview',
  diff: 'Diff',
  commands: 'Commands',
  doctor: 'Doctor',
  mcp: 'MCP',
  subagents: 'Subagents',
  customAgents: 'Agents',
  memories: 'Memories',
  stats: 'Stats',
  logs: 'Logs',
  checkpoints: 'Checkpoints',
  pins: 'Pins',
  searchChat: 'Search messages...',
  readyTitle: 'Ready to build',
  readyBody:
    'Run coding tasks, shell commands (!cmd), Git reviews, custom agents, and live previews side by side.',
  promptPlaceholder: 'Ask Jin anything... (/ commands, @ files, ! shell)',
  sendPrompt: 'Send prompt',
  queuePrompt: 'Queue prompt',
  stopTurn: 'Stop running turn',
  enterToSend: 'Enter send · / commands · ! shell · Ctrl+R history · Ctrl+G editor',
  mobileComposerHint: 'Enter send · / cmd · ! sh',
  offlineBridgeNotice: 'Rust bridge daemon offline — start jin-desktop-bridge for live tools, Git & shell.',
  retry: 'Retry',
  undo: 'Undo',
  templates: 'Prompt templates',
  configureProvider: 'Configure provider',
  openPalette: 'Command palette',
  newExtension: 'New extension',
  noPinnedMessages: 'No pinned messages yet. Click the pin icon on any message.',
  noMatches: 'No matching messages',
  close: 'Close',
  copy: 'Copy',
  copied: 'Copied',
  focusMode: 'Focus',
  exitFocus: 'Exit focus',
  compact: 'Compact',
  comfortable: 'Comfort',
  bellOn: 'Bell on',
  bellOff: 'Bell off',
  attach: 'Attach',
  expandEditor: 'Expand editor',
  copyPicker: 'Copy picker',
  reverseSearch: 'History search',
  gitReview: 'Review',
  gitCommit: 'Commit',
  contextInfo: 'Context',
  queuedPrompts: 'Queued prompts',
  clearQueue: 'Clear queue',
  toolsShown: 'Tools on',
  toolsHidden: 'Tools off',
  bansos: 'Bansos',
  save: 'Save',
  cancel: 'Cancel',
  refresh: 'Refresh',
  delete: 'Delete',
  add: 'Add',
  newItem: 'New',
  offlineModalNotice: 'Start jin-desktop-bridge to manage live backend state.',
  loading: 'Loading…',
  askTitle: 'Agent Question',
  askPlaceholder: 'Type your custom answer…',
  sendAnswer: 'Send answer',
  planApprovalTitle: 'Plan Approval',
  approvePlan: 'Approve plan',
  requestChanges: 'Request changes',
  rejectPlan: 'Reject',
  planChangesPlaceholder: 'Optional feedback or edits to request…',
  linkedSubagents: 'Linked Subagents',
  providerOverride: 'Provider override (optional)',
  modelOverride: 'Model override (optional)',
  allowedTools: 'Allowed tools (comma-separated, empty = all)',
  defaultAgent: 'Default Jin Agent',
  active: 'Active',
  activate: 'Activate',
  saveAgent: 'Save Agent',
  addSubagent: 'Add subagent',
  contextWindow: 'Context Window',
  thinkingLevelLabel: 'Thinking Level',
  gitStatusLabel: 'Git Status',
  openDiffLabel: 'Open diff',
  toolCallsLabel: 'Tool Calls',
  sessionFileChanges: 'Session File Changes',
  noEditedFiles: 'No edited files in this session yet.',
  pinHint: 'Pin important responses from the transcript.',
  pinnedCount: 'Pinned',
  jumpToMessage: 'Jump to message',
  copyPickerTitle: 'Copy Picker (/copy)',
  allTab: 'all',
  codeTab: 'code',
  replyTab: 'reply',
  noCopyableItems: 'No assistant replies or code blocks in this session yet.',
  contextTitle: 'Active Context (/context)',
  tokenBudget: 'Token Budget',
  providerLabel: 'Provider',
  modelLabel: 'Model',
  promptModeLabel: 'Prompt Mode',
  turnsToolsLabel: 'Turns / Tool Calls',
  maxIterationsLabel: 'Max Iterations',
  unlimited: 'Unlimited (0)',
  activeProfileLabel: 'Active Agent Profile',
  statsTitle: 'Usage & Cost Stats (/stats)',
  statsOfflineNote: 'Showing local browser session estimates (bridge daemon offline).',
  estimatedCost: 'Estimated Cost',
  activeSessionTokens: 'Active Session Tokens',
  cumulativeTokens: 'Cumulative Tokens',
  messagesLabel: 'messages',
  memoriesTitle: 'Memory Bank (/memories)',
  searchMemoriesPlaceholder: 'Search facts, lessons, or tags...',
  searchBtn: 'Search',
  factLabel: 'Fact',
  lessonLabel: 'Lesson',
  memoryContentPlaceholder: 'Save a persistent fact or lesson...',
  noMemoriesMatch: 'No saved memories match this query.',
  logsTitle: 'Diagnostic Logs (/logs)',
  noLogsYet: 'No log lines recorded yet.',
  checkpointsTitle: 'Checkpoints (/checkpoints)',
  noCheckpointsYet: 'No file checkpoints captured in this session yet.',
  rollbackBtn: 'Rollback',
  reviewTab: 'Review',
  commitTab: 'Commit',
  commitMessageLabel: 'Conventional Commit message',
  stageAllLabel: 'Stage all changes (`git add -A`) before committing',
  createCommit: 'Create Commit',
  committing: 'Committing…',
  expandedEditorTitle: 'Expanded Prompt Editor (Ctrl+G)',
  keepInComposer: 'Keep in composer',
  sendBtn: 'Send',
  reverseSearchPlaceholder: 'Reverse search prompt history (Ctrl+R)...',
  noHistoryMatches: 'No matching prompts in history.',
  clearHistory: 'Clear history',
  bridgeOfflineStatus: 'Bridge offline',
  agentTasksLabel: 'Agent Tasks (todo)',
};

const ES: UiStrings = {
  workbench: 'Espacio de trabajo',
  files: 'Archivos',
  docs: 'Docs',
  providers: 'Proveedores',
  desktopExt: 'Ext. de escritorio',
  terminalExt: 'Ext. de terminal',
  architecture: 'Arquitectura',
  appearance: 'Apariencia',
  allThemes: 'Todos los temas',
  sessions: 'Sesiones',
  inspector: 'Inspector',
  preview: 'Vista previa',
  diff: 'Diff',
  commands: 'Comandos',
  doctor: 'Doctor',
  mcp: 'MCP',
  subagents: 'Subagentes',
  customAgents: 'Agentes',
  memories: 'Memorias',
  stats: 'Estadísticas',
  logs: 'Registros',
  checkpoints: 'Checkpoints',
  pins: 'Fijados',
  searchChat: 'Buscar mensajes...',
  readyTitle: 'Listo para construir',
  readyBody:
    'Ejecuta tareas de código, comandos (!cmd), revisiones Git, agentes propios y vista previa en vivo.',
  promptPlaceholder: 'Pide a Jin lo que necesites... (/ comandos, @ archivos, ! shell)',
  sendPrompt: 'Enviar prompt',
  queuePrompt: 'Poner en cola',
  stopTurn: 'Detener turno',
  enterToSend: 'Enter enviar · / comandos · ! shell · Ctrl+R historial · Ctrl+G editor',
  mobileComposerHint: 'Enter enviar · / cmd · ! sh',
  offlineBridgeNotice: 'Demonio Rust sin conexión — inicia jin-desktop-bridge para herramientas, Git y shell reales.',
  retry: 'Reintentar',
  undo: 'Deshacer',
  templates: 'Plantillas de prompt',
  configureProvider: 'Configurar proveedor',
  openPalette: 'Paleta de comandos',
  newExtension: 'Nueva extensión',
  noPinnedMessages: 'Aún no hay mensajes fijados. Pulsa el icono de fijar en cualquier mensaje.',
  noMatches: 'Sin mensajes coincidentes',
  close: 'Cerrar',
  copy: 'Copiar',
  copied: 'Copiado',
  focusMode: 'Enfoque',
  exitFocus: 'Salir enfoque',
  compact: 'Compacto',
  comfortable: 'Cómodo',
  bellOn: 'Aviso sí',
  bellOff: 'Aviso no',
  attach: 'Adjuntar',
  expandEditor: 'Editor ampliado',
  copyPicker: 'Copiar bloque',
  reverseSearch: 'Buscar historial',
  gitReview: 'Revisar',
  gitCommit: 'Commit',
  contextInfo: 'Contexto',
  queuedPrompts: 'Prompts en cola',
  clearQueue: 'Vaciar cola',
  toolsShown: 'Herramientas sí',
  toolsHidden: 'Herramientas no',
  bansos: 'Bansos',
  save: 'Guardar',
  cancel: 'Cancelar',
  refresh: 'Actualizar',
  delete: 'Eliminar',
  add: 'Añadir',
  newItem: 'Nuevo',
  offlineModalNotice: 'Inicia jin-desktop-bridge para gestionar el estado real del backend.',
  loading: 'Cargando…',
  askTitle: 'Pregunta del agente',
  askPlaceholder: 'Escribe tu respuesta personalizada…',
  sendAnswer: 'Enviar respuesta',
  planApprovalTitle: 'Aprobación del plan',
  approvePlan: 'Aprobar plan',
  requestChanges: 'Pedir cambios',
  rejectPlan: 'Rechazar',
  planChangesPlaceholder: 'Comentarios o cambios opcionales…',
  linkedSubagents: 'Subagentes vinculados',
  providerOverride: 'Proveedor propio (opcional)',
  modelOverride: 'Modelo propio (opcional)',
  allowedTools: 'Herramientas permitidas (separadas por coma, vacío = todas)',
  defaultAgent: 'Agente Jin por defecto',
  active: 'Activo',
  activate: 'Activar',
  saveAgent: 'Guardar agente',
  addSubagent: 'Añadir subagente',
  contextWindow: 'Ventana de contexto',
  thinkingLevelLabel: 'Nivel de pensamiento',
  gitStatusLabel: 'Estado de Git',
  openDiffLabel: 'Abrir diff',
  toolCallsLabel: 'Llamadas a herramientas',
  sessionFileChanges: 'Cambios en la sesión',
  noEditedFiles: 'Aún no hay archivos editados en esta sesión.',
  pinHint: 'Fija respuestas importantes desde la transcripción.',
  pinnedCount: 'Fijados',
  jumpToMessage: 'Ir al mensaje',
  copyPickerTitle: 'Selector de copia (/copy)',
  allTab: 'todo',
  codeTab: 'código',
  replyTab: 'respuesta',
  noCopyableItems: 'Aún no hay respuestas o bloques de código en esta sesión.',
  contextTitle: 'Contexto activo (/context)',
  tokenBudget: 'Presupuesto de tokens',
  providerLabel: 'Proveedor',
  modelLabel: 'Modelo',
  promptModeLabel: 'Modo de prompt',
  turnsToolsLabel: 'Turnos / Herramientas',
  maxIterationsLabel: 'Máx. iteraciones',
  unlimited: 'Ilimitado (0)',
  activeProfileLabel: 'Perfil de agente activo',
  statsTitle: 'Estadísticas y coste (/stats)',
  statsOfflineNote: 'Mostrando estimaciones locales del navegador (puente sin conexión).',
  estimatedCost: 'Coste estimado',
  activeSessionTokens: 'Tokens de sesión activa',
  cumulativeTokens: 'Tokens acumulados',
  messagesLabel: 'mensajes',
  memoriesTitle: 'Banco de memorias (/memories)',
  searchMemoriesPlaceholder: 'Buscar hechos, lecciones o etiquetas...',
  searchBtn: 'Buscar',
  factLabel: 'Hecho',
  lessonLabel: 'Lección',
  memoryContentPlaceholder: 'Guardar un hecho o lección persistente...',
  noMemoriesMatch: 'No hay memorias guardadas que coincidan.',
  logsTitle: 'Registros de diagnóstico (/logs)',
  noLogsYet: 'Aún no hay líneas de registro.',
  checkpointsTitle: 'Puntos de restauración (/checkpoints)',
  noCheckpointsYet: 'Aún no hay checkpoints capturados en esta sesión.',
  rollbackBtn: 'Restaurar',
  reviewTab: 'Revisión',
  commitTab: 'Commit',
  commitMessageLabel: 'Mensaje Conventional Commit',
  stageAllLabel: 'Preparar todos los cambios (`git add -A`) antes de confirmar',
  createCommit: 'Crear commit',
  committing: 'Confirmando…',
  expandedEditorTitle: 'Editor ampliado de prompt (Ctrl+G)',
  keepInComposer: 'Mantener en compositor',
  sendBtn: 'Enviar',
  reverseSearchPlaceholder: 'Buscar en el historial de prompts (Ctrl+R)...',
  noHistoryMatches: 'Sin prompts coincidentes en el historial.',
  clearHistory: 'Limpiar historial',
  bridgeOfflineStatus: 'Puente sin conexión',
  agentTasksLabel: 'Tareas del agente (todo)',
};

export function getStrings(lang: Language): UiStrings {
  return lang === 'es' ? ES : EN;
}

export function normalizeLanguage(raw: unknown): Language {
  return raw === 'es' ? 'es' : 'en';
}

