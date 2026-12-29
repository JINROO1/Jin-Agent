export type ThemeId =
  | 'obsidian'
  | 'paper'
  | 'graphite'
  | 'amoled'
  | 'amoled-cyan'
  | 'amoled-crimson'
  | 'amoled-violet'
  | 'amoled-amber'
  | 'amoled-nord'
  | 'amoled-mono'
  | 'tokyo-night'
  | 'catppuccin'
  | 'gruvbox'
  | 'dracula'
  | 'nord'
  | 'solarized-dark'
  | 'monokai-pro'
  | 'one-dark'
  | 'rose-pine'
  | 'kanagawa'
  | 'everforest'
  | 'oxocarbon'
  | 'synthwave-84'
  | 'github-dark'
  | 'neo-terminal'
  | 'high-contrast'
  | 'neon'
  | 'solarized-light'
  | 'rose-pine-dawn'
  | 'ayu-dark';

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

export interface WorkspaceAttachmentResponse {
  path: string;
  kind: 'image' | 'text' | string;
  mime: string;
  bytes: number;
  content?: string | null;
  base64?: string | null;
}

export interface SessionPinResponse {
  messageId: string;
  pinned: boolean;
  pinnedIds: string[];
}

export interface CustomTemplateDto {
  id: string;
  title: string;
  description: string;
  prompt: string;
  category: 'workflow' | 'extension' | 'testing' | 'design' | string;
  custom: boolean;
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

export interface ImageAttachmentPayload {
  name: string;
  mime: string;
  base64: string;
  bytes: number;
}

export interface AgentTurn {
  id: string;
  role: 'user' | 'assistant' | 'system';
  text: string;
  thinking?: string;
  timestamp: string;
  meta?: string;
  attachments?: ImageAttachmentPayload[];
  toolCalls?: LiveToolCall[];
  fileChanges?: FileChangeRecord[];
  pinned?: boolean;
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
  theme?: string;
  language?: string;
  bellEnabled?: boolean;
  compactMode?: boolean;
  activeAgent?: string | null;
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
  theme?: string;
  language?: string;
  bellEnabled?: boolean;
  compactMode?: boolean;
  activeAgent?: string;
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
  pinned?: boolean;
  attachments?: Array<{ path: string; mime: string; base64?: string; bytes?: number }>;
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
    | 'ask_requested'
    | 'ask_resolved'
    | 'session_updated'
    | 'preview_reload'
    | 'turn_state';
  payload: Record<string, unknown>;
}

export interface GitFileDiff {
  path: string;
  additions: number;
  deletions: number;
  status: string;
  diff: string;
}

export interface GitStatusResponse {
  available: boolean;
  branch: string;
  dirtyCount: number;
  stagedCount: number;
  untrackedCount: number;
  files: string[];
}

export interface GitDiffResponse {
  available: boolean;
  branch: string;
  files: GitFileDiff[];
  conflicts?: string[];
  message?: string | null;
}

export interface McpServerEntry {
  id: string;
  transport: 'stdio' | 'http' | string;
  command: string;
  args: string[];
  url?: string | null;
  authToken?: string | null;
  exposureMode: 'ModelOnly' | 'Direct' | 'Codemode' | 'Deferred' | 'Hidden';
  enabled: boolean;
}

export interface McpTestResult {
  id: string;
  transport: string;
  ok: boolean;
  toolsCount: number;
  error?: string | null;
}

export interface ToolSummary {
  name: string;
  description: string;
  active: boolean;
  essential: boolean;
}

export interface SubagentProfile {
  id: string;
  label: string;
  description: string;
  modelHint?: string | null;
}

export interface SubagentSummary {
  id: string;
  role: string;
  task: string;
  status: string;
  createdAt: string;
  outputPreview: string;
}

export interface SubagentsResponse {
  profiles: SubagentProfile[];
  subagents: SubagentSummary[];
}

export interface DoctorCheck {
  id: string;
  label: string;
  status: 'ok' | 'warn' | 'error';
  detail: string;
}

export interface DoctorReport {
  ok: boolean;
  checkedAt: string;
  checks: DoctorCheck[];
}

export interface ExtensionCreateRequest {
  name: string;
  description: string;
  target: 'desktop' | 'tui' | 'both';
  accentColor?: string;
  panelTitle?: string;
}

export interface ExtensionCreateResponse {
  name: string;
  target: string;
  manifestPath: string;
  report: SeparatedExtensionsReport;
}

export type PromptMode = 'default' | 'chat' | 'code' | 'plan' | 'review';

export interface AttachmentItem {
  id: string;
  name: string;
  mimeType: string;
  size: number;
  textContent?: string;
  dataUrl?: string;
}

export interface ShellRunResponse {
  command: string;
  exitCode: number;
  stdout: string;
  stderr: string;
  durationMs: number;
}

export interface MemoryEntry {
  id: string;
  kind: 'fact' | 'lesson' | 'reflection' | string;
  content: string;
  tags: string[];
  importance: number;
  createdAt: string;
  updatedAt: string;
}

export interface GitReviewFinding {
  severity: 'info' | 'warn' | 'error' | string;
  file: string;
  message: string;
}

export interface GitReviewResponse {
  available: boolean;
  branch: string;
  filesReviewed: number;
  findings: GitReviewFinding[];
  summary: string;
}

export interface GitCommitResponse {
  committed: boolean;
  suggestedMessage: string;
  output: string;
}

export interface StatsResponse {
  sessionCount: number;
  totalMessages: number;
  totalTokens: number;
  activeMessages: number;
  activeTokens: number;
  estimatedCostUsd: number;
  compactionThreshold: number;
  provider: string;
  model: string;
  thinkingLevel: string;
  maxToolIterations: number;
  customAgentsCount: number;
  memoriesCount: number;
}

export interface LogLine {
  timestamp: string;
  level: 'info' | 'warn' | 'error' | string;
  source: string;
  message: string;
}

export interface LinkedSubagentProfile {
  id: string;
  name: string;
  description: string;
  systemPrompt: string;
  allowedTools: string[];
}

export interface CustomAgentProfile {
  id: string;
  name: string;
  description: string;
  systemPrompt: string;
  provider?: string | null;
  model?: string | null;
  allowedTools: string[];
  subagents?: LinkedSubagentProfile[];
}

export interface CustomProviderRequest {
  id: string;
  displayName: string;
  protocol: 'openai_compat' | 'anthropic' | 'gemini';
  baseUrl: string;
  defaultModel: string;
  apiKeyEnv?: string;
}

export interface AgentUndoResponse {
  removedPrompt: string | null;
  restoredFiles: number;
  session: SessionDetail;
}

export interface CreateExtensionPromptResponse {
  fullPrompt: string;
  extensionsDir: string;
  started: boolean;
}

export interface BansosRelayItem {
  url: string;
  label: string;
  active: boolean;
}

export interface BansosWarpStatus {
  installed: boolean;
  running: boolean;
  enabled: boolean;
  proactive: boolean;
  proxyUrl: string;
  lastIp: string | null;
  hops: number;
  burntBlocksToday: number;
  lastError: string | null;
}

export interface BansosStatusResponse {
  installed: boolean;
  relayEnabled: boolean;
  activeRelayUrl: string;
  statusBarShown: boolean;
  relays: BansosRelayItem[];
  warp: BansosWarpStatus;
  models: string[];
  summary: string;
}

export interface BansosActionResponse {
  ok: boolean;
  message: string;
  status: BansosStatusResponse;
}

export interface AskPrompt {
  id: string;
  question: string;
  options: string[];
  allowCustom: boolean;
  sync?: boolean;
}

export interface PlanApprovalPrompt {
  id: string;
  title: string;
  summary?: string;
  steps: string[];
}
