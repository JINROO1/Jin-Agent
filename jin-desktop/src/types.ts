export type ThemeId = 'obsidian' | 'paper' | 'graphite' | 'amoled';

export type NavView =
  | 'workbench'
  | 'files'
  | 'docs'
  | 'desktop-ext'
  | 'terminal-ext'
  | 'architecture';

export type PreviewMode = 'split' | 'expanded' | 'hidden';
export type PreviewDevice = 'desktop' | 'tablet' | 'mobile';
export type PreviewSourceKind = 'template' | 'url' | 'custom';

export interface WorkspaceFileEntry {
  path: string;
  bytes: number;
}

export interface CrateSummary {
  name: string;
  files: number;
  rsFiles: number;
  bytes: number;
}

export interface WorkspaceSummary {
  name: string;
  version: string;
  root?: string;
  crates: CrateSummary[];
  totalFiles: number;
  rustFiles: number;
  files: WorkspaceFileEntry[];
}

export interface FileContentResponse {
  path: string;
  bytes: number;
  content: string;
}

export interface DocMeta {
  path: string;
  alias: string;
  title: string;
  bytes: number;
}

export interface ExtensionSummary {
  name: string;
  version: string;
  description: string;
  target: 'tui' | 'desktop' | 'both';
  trustState: string;
  capabilities: string[];
  toolsCount: number;
  providersCount: number;
  hasDesktopUi: boolean;
  hasTuiUi: boolean;
  sourceDir: string;
}

export interface SeparatedExtensionsReport {
  desktopDir: string;
  terminalDir: string;
  desktopExtensions: ExtensionSummary[];
  terminalExtensions: ExtensionSummary[];
  sharedFunctional: ExtensionSummary[];
}

export interface DiffLine {
  kind: 'ctx' | 'add' | 'del' | 'hdr';
  text: string;
}

export interface AgentTurn {
  id: string;
  role: 'user' | 'assistant';
  text: string;
  timestamp: string;
  meta?: string;
  diffTitle?: string;
  diff?: string;
  filesTouched?: string[];
  previewTemplateId?: string;
}

export interface PreviewTemplate {
  id: string;
  label: string;
  summary: string;
  fileHint: string;
  html: string;
}

export interface ProviderSummary {
  id: string;
  displayName: string;
  protocol: string;
  defaultModel: string;
  baseUrl: string;
}
