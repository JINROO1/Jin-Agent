export type ThemeId = 'obsidian' | 'paper' | 'graphite' | 'amoled';

export type NavView =
  | 'workbench'
  | 'files'
  | 'docs'
  | 'providers'
  | 'desktop-ext'
  | 'terminal-ext'
  | 'architecture';

export type PreviewMode = 'split' | 'expanded' | 'hidden';
export type PreviewDevice = 'desktop' | 'tablet' | 'mobile';
export type PreviewSourceKind = 'project' | 'url' | 'custom' | 'template';
export type ThinkingLevel = 'off' | 'low' | 'medium' | 'high';
export type ExtensionTrustAction = 'acknowledge' | 'trust' | 'kill';
export type ApprovalDecision = 'allow_once' | 'allow_session' | 'always_allow_rule' | 'deny';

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

export interface DesktopPanelRuntime {
  extensionName: string;
  id: string;
  title: string;
  zone: string;
  description: string;
  entryPath: string | null;
  htmlContent: string | null;
}

export interface DesktopToolbarActionRuntime {
  extensionName: string;
  label: string;
  action: string;
  tooltip: string;
}

export interface DesktopUiRuntimeConfig {
  accentColor: string | null;
  previewLayout: PreviewMode | null;
  cssVars: Record<string, string>;
  dockPanels: DesktopPanelRuntime[];
  toolbarActions: DesktopToolbarActionRuntime[];
}

export interface SeparatedExtensionsReport {
  desktopDir: string;
  terminalDir: string;
  desktopExtensions: ExtensionSummary[];
  terminalExtensions: ExtensionSummary[];
  sharedFunctional: ExtensionSummary[];
  desktopUi: DesktopUiRuntimeConfig;
}

export interface DiffLine {
  kind: 'ctx' | 'add' | 'del' | 'hdr';
  text: string;
}

export interface LiveToolCall {
  callId: string;
  tool: string;
  args: string;
  status: 'running' | 'ok' | 'error';
  output: string;
  progressLines: string[];
}

export interface FileChangeSummary {
  path: string;
  tool?: string;
  additions: number;
  deletions: number;
  diff: string;
}

export interface FileChangeRecord extends FileChangeSummary {
  tool: string;
}

export interface AgentTurn {
  id: string;
  role: 'user' | 'assistant' | 'system';
  text: string;
  thinking?: string;
  timestamp: string;
  meta?: string;
  toolCalls?: LiveToolCall[];
  fileChanges?: FileChangeRecord[];
  streaming?: boolean;
  error?: boolean;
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
  apiKeyEnv: string;
  hasKey: boolean;
  keySource: string;
  cachedModels: string[];
}

export interface DesktopConfigView {
  defaultProvider: string;
  defaultModel: string;
  maxToolIterations: number;
  temperature: number;
  thinkingLevel: ThinkingLevel;
  systemPrompt: string;
  autoVerify: boolean;
  workdir: string;
  activeSessionId: string;
  activeSessionName: string;
  checkpointCount: number;
  contextTokens: number;
  compactionThreshold: number;
}

export interface DesktopConfigPatch {
  defaultProvider?: string;
  defaultModel?: string;
  maxToolIterations?: number;
  temperature?: number;
  thinkingLevel?: ThinkingLevel;
  systemPrompt?: string;
  autoVerify?: boolean;
}

export interface SessionSummary {
  id: string;
  name: string;
  workdir: string;
  messageCount: number;
  tokenCount: number;
  parentId: string | null;
  createdAt: string;
  updatedAt: string;
}

export interface RawSessionMessage {
  id: string;
  role: 'user' | 'assistant' | 'tool' | 'system';
  content: string;
  thinking?: string;
  tool_calls?: Array<{ id: string; name: string; arguments: string }>;
  tool_name?: string;
  tool_call_id?: string;
  tool_success?: boolean;
  timestamp: string;
}

export interface SessionDetail extends SessionSummary {
  messages: RawSessionMessage[];
}

export interface ApprovalPrompt {
  id: string;
  tool: string;
  summary: string;
  detail: string;
}

export interface PreviewServerStatus {
  running: boolean;
  url: string | null;
  script: string | null;
  projectDir: string;
  pid: number | null;
  lastOutput: string[];
}

export interface PreviewProjectCandidate {
  label: string;
  kind: string;
  path: string;
  url: string | null;
  script: string | null;
}

export interface PreviewDetectionReport {
  workdir: string;
  staticFiles: string[];
  devScripts: PreviewProjectCandidate[];
  activeLocalUrls: string[];
  serverStatus: PreviewServerStatus;
}

export interface CheckpointSummary {
  label: string;
  files: string[];
}

export interface HostEventEnvelope {
  event:
    | 'agent'
    | 'approval_requested'
    | 'approval_resolved'
    | 'session_updated'
    | 'preview_reload'
    | 'turn_state';
  payload: Record<string, unknown>;
}
