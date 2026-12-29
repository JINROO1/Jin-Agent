export interface SlashCommand {
  id: string;
  name: string;
  description: string;
  category: 'workspace' | 'agent' | 'session' | 'system';
  shortcut?: string;
  usage?: string;
}

export const SLASH_COMMANDS: SlashCommand[] = [
  {
    id: 'diff',
    name: '/diff',
    description: 'Inspect workspace Git working tree changes and unified diffs',
    category: 'workspace',
    shortcut: 'Ctrl+D',
    usage: '/diff',
  },
  {
    id: 'doctor',
    name: '/doctor',
    description: 'Run environment, bridge daemon, preview port, and key diagnostics',
    category: 'system',
    shortcut: 'Ctrl+Shift+D',
    usage: '/doctor',
  },
  {
    id: 'templates',
    name: '/templates',
    description: 'Browse proven prompt templates (refactor, audit, tests, UI)',
    category: 'agent',
    shortcut: 'Ctrl+T',
    usage: '/templates',
  },
  {
    id: 'agents',
    name: '/agents',
    description: 'Inspect active subagents hierarchy (architect, reviewer, tester)',
    category: 'agent',
    usage: '/agents',
  },
  {
    id: 'agent',
    name: '/agent',
    description: 'Edit agent profile, thinking budget, and system prompt',
    category: 'agent',
    usage: '/agent [edit]',
  },
  {
    id: 'tokens',
    name: '/tokens',
    description: 'Toggle Inspector drawer with context gauge, cost, and task list',
    category: 'workspace',
    shortcut: 'Ctrl+I',
    usage: '/tokens',
  },
  {
    id: 'clear',
    name: '/clear',
    description: 'Clear current conversation turns from the workbench view',
    category: 'session',
    shortcut: 'Ctrl+L',
    usage: '/clear',
  },
  {
    id: 'compact',
    name: '/compact',
    description: 'Trigger smart context compaction to reduce token usage',
    category: 'session',
    usage: '/compact',
  },
  {
    id: 'rollback',
    name: '/rollback',
    description: 'Rollback file changes to the last agent checkpoint',
    category: 'workspace',
    usage: '/rollback',
  },
  {
    id: 'export',
    name: '/export',
    description: 'Export active conversation history as a Markdown file',
    category: 'session',
    usage: '/export',
  },
  {
    id: 'tree',
    name: '/tree',
    description: 'Open session switcher drawer to create, rename, or fork sessions',
    category: 'session',
    shortcut: 'Ctrl+S',
    usage: '/tree',
  },
  {
    id: 'models',
    name: '/models',
    description: 'Switch active model or explore live discovered models',
    category: 'agent',
    usage: '/models',
  },
  {
    id: 'provider',
    name: '/provider',
    description: 'Configure LLM provider endpoints and API keys in secure vault',
    category: 'system',
    usage: '/provider',
  },
  {
    id: 'preview',
    name: '/preview',
    description: 'Toggle or expand the live sandboxed preview pane',
    category: 'workspace',
    shortcut: 'Ctrl+Shift+P',
    usage: '/preview [expand|split|hide]',
  },
  {
    id: 'theme',
    name: '/theme',
    description: 'Switch color theme: Obsidian, Paper, Graphite, AMOLED',
    category: 'system',
    usage: '/theme [obsidian|paper|graphite|amoled]',
  },
  {
    id: 'files',
    name: '/files',
    description: 'Browse workspace crates and view project source code',
    category: 'workspace',
    usage: '/files',
  },
  {
    id: 'docs',
    name: '/docs',
    description: 'View embedded Jin guides (Architecture, Extensions, TUI, CLI)',
    category: 'system',
    usage: '/docs',
  },
  {
    id: 'ext',
    name: '/ext',
    description: 'Manage desktop and terminal extensions with live trust/kill-switch',
    category: 'system',
    usage: '/ext [refresh]',
  },
  {
    id: 'help',
    name: '/help',
    description: 'Open the Command Palette and keyboard shortcuts reference',
    category: 'system',
    shortcut: 'Ctrl+K',
    usage: '/help',
  },
];
