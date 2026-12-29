import type {
  AgentUndoResponse,
  ApprovalDecision,
  BansosActionResponse,
  BansosStatusResponse,
  CheckpointSummary,
  CreateExtensionPromptResponse,
  CustomAgentProfile,
  CustomProviderRequest,
  CustomTemplateDto,
  DesktopConfigPatch,
  DesktopConfigView,
  DocMeta,
  DoctorReport,
  ExtensionCreateRequest,
  ExtensionCreateResponse,
  ExtensionSummary,
  ExtensionTrustAction,
  FileContentResponse,
  GitCommitResponse,
  GitDiffResponse,
  GitReviewResponse,
  GitStatusResponse,
  HostEventEnvelope,
  ImageAttachmentPayload,
  LogLine,
  McpServerEntry,
  McpTestResult,
  MemoryEntry,
  PreviewDetectionReport,
  PreviewMode,
  PreviewServerStatus,
  ProviderSummary,
  SeparatedExtensionsReport,
  SessionDetail,
  SessionPinResponse,
  SessionSummary,
  ShellRunResponse,
  StatsResponse,
  SubagentSummary,
  SubagentsResponse,
  ThinkingLevel,
  ToolSummary,
  WorkspaceAttachmentResponse,
  WorkspaceSummary,
} from '../types';

async function apiJson<T>(
  path: string,
  init?: RequestInit,
): Promise<T> {
  const method = init?.method || 'GET';
  const headers: Record<string, string> = {
    'X-Jin-Client': 'desktop',
  };
  if (init?.body) {
    headers['Content-Type'] = 'application/json';
  }
  const r = await fetch(path, {
    credentials: 'same-origin',
    ...init,
    method,
    headers: {
      ...headers,
      ...(init?.headers as Record<string, string> | undefined),
    },
  });
  const text = await r.text();
  let data: unknown = {};
  if (text) {
    try {
      data = JSON.parse(text);
    } catch {
      data = { error: text };
    }
  }
  if (!r.ok) {
    const errMsg =
      typeof data === 'object' && data && 'error' in data
        ? String((data as { error: unknown }).error)
        : `Request failed (${r.status})`;
    throw new Error(errMsg);
  }
  return data as T;
}

function mapWorkspace(res: Record<string, unknown>): WorkspaceSummary {
  const crates = Array.isArray(res.crates) ? res.crates : [];
  const files = Array.isArray(res.files) ? res.files : [];
  return {
    name: String(res.name ?? 'Jin Workspace'),
    version: String(res.version ?? '1.0.2'),
    root: typeof res.root === 'string' ? res.root : undefined,
    totalFiles: Number(res.total_files ?? res.totalFiles ?? files.length),
    rustFiles: Number(res.rust_files ?? res.rustFiles ?? 0),
    files: files.map((f) => {
      const rec = f as Record<string, unknown>;
      return { path: String(rec.path ?? ''), bytes: Number(rec.bytes ?? 0) };
    }),
    crates: crates.map((c) => {
      const rec = c as Record<string, unknown>;
      return {
        name: String(rec.name ?? ''),
        files: Number(rec.files ?? 0),
        rsFiles: Number(rec.rs_files ?? rec.rsFiles ?? 0),
        bytes: Number(rec.bytes ?? 0),
      };
    }),
  };
}

function mapExt(e: Record<string, unknown>): ExtensionSummary {
  return {
    name: String(e.name ?? ''),
    version: String(e.version ?? ''),
    description: String(e.description ?? ''),
    target: (e.target as 'tui' | 'desktop' | 'both') ?? 'both',
    trustState: String(e.trust_state ?? e.trustState ?? 'pending'),
    capabilities: Array.isArray(e.capabilities) ? e.capabilities.map(String) : [],
    toolsCount: Number(e.tools_count ?? e.toolsCount ?? 0),
    providersCount: Number(e.providers_count ?? e.providersCount ?? 0),
    hasDesktopUi: Boolean(e.has_desktop_ui ?? e.hasDesktopUi),
    hasTuiUi: Boolean(e.has_tui_ui ?? e.hasTuiUi),
    sourceDir: String(e.source_dir ?? e.sourceDir ?? ''),
  };
}

function mapExtensionsReport(res: Record<string, unknown>): SeparatedExtensionsReport {
  const ui = (res.desktop_ui ?? res.desktopUi ?? {}) as Record<string, unknown>;
  const panels = Array.isArray(ui.dock_panels ?? ui.dockPanels)
    ? ((ui.dock_panels ?? ui.dockPanels) as Record<string, unknown>[])
    : [];
  const actions = Array.isArray(ui.toolbar_actions ?? ui.toolbarActions)
    ? ((ui.toolbar_actions ?? ui.toolbarActions) as Record<string, unknown>[])
    : [];
  const rawVars = (ui.css_vars ?? ui.cssVars ?? {}) as Record<string, unknown>;
  const cssVars: Record<string, string> = {};
  for (const [k, v] of Object.entries(rawVars)) {
    if (typeof v === 'string') cssVars[k] = v;
  }
  const layout = (ui.preview_layout ?? ui.previewLayout) as string | null | undefined;
  const previewLayout: PreviewMode | null =
    layout === 'split' || layout === 'expanded' || layout === 'hidden' ? layout : null;

  return {
    desktopDir: String(res.desktop_dir ?? res.desktopDir ?? ''),
    terminalDir: String(res.terminal_dir ?? res.terminalDir ?? ''),
    desktopExtensions: Array.isArray(res.desktop_extensions ?? res.desktopExtensions)
      ? ((res.desktop_extensions ?? res.desktopExtensions) as Record<string, unknown>[]).map(mapExt)
      : [],
    terminalExtensions: Array.isArray(res.terminal_extensions ?? res.terminalExtensions)
      ? ((res.terminal_extensions ?? res.terminalExtensions) as Record<string, unknown>[]).map(mapExt)
      : [],
    sharedFunctional: Array.isArray(res.shared_functional ?? res.sharedFunctional)
      ? ((res.shared_functional ?? res.sharedFunctional) as Record<string, unknown>[]).map(mapExt)
      : [],
    desktopUi: {
      accentColor: typeof (ui.accent_color ?? ui.accentColor) === 'string'
        ? String(ui.accent_color ?? ui.accentColor)
        : null,
      previewLayout,
      cssVars,
      dockPanels: panels.map((p) => ({
        extensionName: String(p.extension_name ?? p.extensionName ?? ''),
        id: String(p.id ?? ''),
        title: String(p.title ?? ''),
        zone: String(p.zone ?? 'inspector'),
        description: String(p.description ?? ''),
        entryPath: typeof (p.entry_path ?? p.entryPath) === 'string'
          ? String(p.entry_path ?? p.entryPath)
          : null,
        htmlContent: typeof (p.html_content ?? p.htmlContent) === 'string'
          ? String(p.html_content ?? p.htmlContent)
          : null,
      })),
      toolbarActions: actions.map((a) => ({
        extensionName: String(a.extension_name ?? a.extensionName ?? ''),
        label: String(a.label ?? ''),
        action: String(a.action ?? ''),
        tooltip: String(a.tooltip ?? ''),
      })),
    },
  };
}

function mapProvider(p: Record<string, unknown>): ProviderSummary {
  return {
    id: String(p.id ?? ''),
    displayName: String(p.display_name ?? p.displayName ?? p.id ?? ''),
    protocol: String(p.protocol ?? ''),
    defaultModel: String(p.default_model ?? p.defaultModel ?? ''),
    baseUrl: String(p.base_url ?? p.baseUrl ?? ''),
    apiKeyEnv: String(p.api_key_env ?? p.apiKeyEnv ?? ''),
    hasKey: Boolean(p.has_key ?? p.hasKey),
    keySource: String(p.key_source ?? p.keySource ?? 'none'),
    cachedModels: Array.isArray(p.cached_models ?? p.cachedModels)
      ? ((p.cached_models ?? p.cachedModels) as unknown[]).map(String)
      : [],
  };
}

function mapConfig(c: Record<string, unknown>): DesktopConfigView {
  const tl = String(c.thinking_level ?? c.thinkingLevel ?? 'medium') as ThinkingLevel;
  const activeAgentRaw = c.active_agent ?? c.activeAgent;
  return {
    defaultProvider: String(c.default_provider ?? c.defaultProvider ?? 'local-echo'),
    defaultModel: String(c.default_model ?? c.defaultModel ?? 'jin-echo-v1'),
    maxToolIterations: Number(c.max_tool_iterations ?? c.maxToolIterations ?? 0),
    temperature: Number(c.temperature ?? 0.4),
    thinkingLevel: tl === 'off' || tl === 'low' || tl === 'medium' || tl === 'high' ? tl : 'medium',
    systemPrompt: String(c.system_prompt ?? c.systemPrompt ?? ''),
    autoVerify: Boolean(c.auto_verify ?? c.autoVerify),
    theme: typeof c.theme === 'string' ? c.theme : undefined,
    language: typeof c.language === 'string' ? c.language : undefined,
    bellEnabled:
      typeof (c.bell_enabled ?? c.bellEnabled) === 'boolean'
        ? Boolean(c.bell_enabled ?? c.bellEnabled)
        : undefined,
    compactMode:
      typeof (c.compact_mode ?? c.compactMode) === 'boolean'
        ? Boolean(c.compact_mode ?? c.compactMode)
        : undefined,
    activeAgent: typeof activeAgentRaw === 'string' && activeAgentRaw.trim() ? activeAgentRaw : null,
    workdir: String(c.workdir ?? '.'),
    activeSessionId: String(c.active_session_id ?? c.activeSessionId ?? ''),
    activeSessionName: String(c.active_session_name ?? c.activeSessionName ?? 'new'),
    checkpointCount: Number(c.checkpoint_count ?? c.checkpointCount ?? 0),
    contextTokens: Number(c.context_tokens ?? c.contextTokens ?? 0),
    compactionThreshold: Number(c.compaction_threshold ?? c.compactionThreshold ?? 100000),
  };
}

function mapSessionSummary(s: Record<string, unknown>): SessionSummary {
  return {
    id: String(s.id ?? ''),
    name: String(s.name ?? 'new'),
    workdir: String(s.workdir ?? ''),
    messageCount: Number(s.message_count ?? s.messageCount ?? 0),
    tokenCount: Number(s.token_count ?? s.tokenCount ?? 0),
    parentId: typeof (s.parent_id ?? s.parentId) === 'string'
      ? String(s.parent_id ?? s.parentId)
      : null,
    createdAt: String(s.created_at ?? s.createdAt ?? ''),
    updatedAt: String(s.updated_at ?? s.updatedAt ?? ''),
  };
}

function mapSessionDetail(s: Record<string, unknown>): SessionDetail {
  return {
    ...mapSessionSummary(s),
    messages: Array.isArray(s.messages) ? (s.messages as SessionDetail['messages']) : [],
  };
}

function mapPreviewStatus(s: Record<string, unknown>): PreviewServerStatus {
  return {
    running: Boolean(s.running),
    url: typeof s.url === 'string' ? s.url : null,
    script: typeof s.script === 'string' ? s.script : null,
    projectDir: String(s.project_dir ?? s.projectDir ?? '.'),
    pid: typeof s.pid === 'number' ? s.pid : null,
    lastOutput: Array.isArray(s.last_output ?? s.lastOutput)
      ? ((s.last_output ?? s.lastOutput) as unknown[]).map(String)
      : [],
  };
}

function mapPreviewDetection(r: Record<string, unknown>): PreviewDetectionReport {
  const scripts = Array.isArray(r.dev_scripts ?? r.devScripts)
    ? ((r.dev_scripts ?? r.devScripts) as Record<string, unknown>[])
    : [];
  return {
    workdir: String(r.workdir ?? '.'),
    staticFiles: Array.isArray(r.static_files ?? r.staticFiles)
      ? ((r.static_files ?? r.staticFiles) as unknown[]).map(String)
      : [],
    devScripts: scripts.map((d) => ({
      label: String(d.label ?? ''),
      kind: String(d.kind ?? 'script'),
      path: String(d.path ?? '.'),
      url: typeof d.url === 'string' ? d.url : null,
      script: typeof d.script === 'string' ? d.script : null,
    })),
    activeLocalUrls: Array.isArray(r.active_local_urls ?? r.activeLocalUrls)
      ? ((r.active_local_urls ?? r.activeLocalUrls) as unknown[]).map(String)
      : [],
    serverStatus: mapPreviewStatus((r.server_status ?? r.serverStatus ?? {}) as Record<string, unknown>),
  };
}

export async function fetchWorkspaceSummary(): Promise<WorkspaceSummary> {
  const raw = await apiJson<Record<string, unknown>>('/api/workspace');
  return mapWorkspace(raw);
}

export async function setWorkspaceRoot(path: string): Promise<string> {
  const res = await apiJson<{ root: string }>('/api/workspace/root', {
    method: 'POST',
    body: JSON.stringify({ path }),
  });
  return res.root;
}

export async function fetchWorkspaceFile(path: string): Promise<FileContentResponse> {
  return apiJson<FileContentResponse>(`/api/file?path=${encodeURIComponent(path)}`);
}

export async function fetchWorkspaceAttachment(path: string): Promise<WorkspaceAttachmentResponse> {
  return apiJson<WorkspaceAttachmentResponse>(
    `/api/file/attachment?path=${encodeURIComponent(path)}`,
  );
}

export async function fetchDocsList(): Promise<DocMeta[]> {
  return apiJson<DocMeta[]>('/api/docs');
}

export async function fetchDocContent(key: string): Promise<string> {
  const data = await apiJson<{ content: string }>(`/api/doc?key=${encodeURIComponent(key)}`);
  return data.content || '';
}

export async function fetchConfig(): Promise<DesktopConfigView> {
  const raw = await apiJson<Record<string, unknown>>('/api/config');
  return mapConfig(raw);
}

export async function updateConfig(patch: DesktopConfigPatch): Promise<DesktopConfigView> {
  const snakePatch = {
    default_provider: patch.defaultProvider,
    default_model: patch.defaultModel,
    max_tool_iterations: patch.maxToolIterations,
    temperature: patch.temperature,
    thinking_level: patch.thinkingLevel,
    system_prompt: patch.systemPrompt,
    auto_verify: patch.autoVerify,
    theme: patch.theme,
    language: patch.language,
    bell_enabled: patch.bellEnabled,
    compact_mode: patch.compactMode,
    active_agent: patch.activeAgent,
  };
  const raw = await apiJson<Record<string, unknown>>('/api/config', {
    method: 'PUT',
    body: JSON.stringify(snakePatch),
  });
  return mapConfig(raw);
}

export async function fetchProviders(): Promise<ProviderSummary[]> {
  const raw = await apiJson<Record<string, unknown>[]>('/api/providers');
  return raw.map(mapProvider);
}

export async function saveProviderApiKey(
  providerId: string,
  apiKey: string,
): Promise<ProviderSummary> {
  const raw = await apiJson<Record<string, unknown>>('/api/providers/key', {
    method: 'POST',
    body: JSON.stringify({ providerId, apiKey }),
  });
  return mapProvider(raw);
}

export async function deleteProviderApiKey(providerId: string): Promise<ProviderSummary> {
  const raw = await apiJson<Record<string, unknown>>(
    `/api/providers/key?providerId=${encodeURIComponent(providerId)}`,
    { method: 'DELETE' },
  );
  return mapProvider(raw);
}

export async function discoverProviderModels(
  providerId: string,
  apiKey?: string,
): Promise<string[]> {
  const raw = await apiJson<{ models: string[] }>('/api/providers/models', {
    method: 'POST',
    body: JSON.stringify({ providerId, apiKey: apiKey || undefined }),
  });
  return Array.isArray(raw.models) ? raw.models : [];
}

export async function fetchSessions(): Promise<SessionSummary[]> {
  const raw = await apiJson<Record<string, unknown>[]>('/api/sessions');
  return raw.map(mapSessionSummary);
}

export async function fetchActiveSession(): Promise<SessionDetail> {
  const raw = await apiJson<Record<string, unknown>>('/api/sessions/active');
  return mapSessionDetail(raw);
}

export async function createSession(name?: string): Promise<SessionDetail> {
  const raw = await apiJson<Record<string, unknown>>('/api/sessions', {
    method: 'POST',
    body: JSON.stringify({ name }),
  });
  return mapSessionDetail(raw);
}

export async function openSession(id: string): Promise<SessionDetail> {
  const raw = await apiJson<Record<string, unknown>>('/api/sessions/open', {
    method: 'POST',
    body: JSON.stringify({ id }),
  });
  return mapSessionDetail(raw);
}

export async function renameSession(id: string, name: string): Promise<SessionSummary> {
  const raw = await apiJson<Record<string, unknown>>('/api/sessions', {
    method: 'PATCH',
    body: JSON.stringify({ id, name }),
  });
  return mapSessionSummary(raw);
}

export async function deleteSession(id: string): Promise<boolean> {
  const res = await apiJson<{ deleted: boolean }>(
    `/api/sessions?id=${encodeURIComponent(id)}`,
    { method: 'DELETE' },
  );
  return res.deleted;
}

export async function forkSession(id: string, name?: string): Promise<SessionDetail> {
  const raw = await apiJson<Record<string, unknown>>('/api/sessions/fork', {
    method: 'POST',
    body: JSON.stringify({ id, name }),
  });
  return mapSessionDetail(raw);
}

export async function exportSessionMarkdown(id: string): Promise<string> {
  const res = await apiJson<{ markdown: string }>(
    `/api/sessions/export?id=${encodeURIComponent(id)}`,
  );
  return res.markdown;
}

export async function sendAgentPrompt(
  prompt: string,
  attachments: ImageAttachmentPayload[] = [],
): Promise<void> {
  await apiJson('/api/agent/prompt', {
    method: 'POST',
    body: JSON.stringify({ prompt, attachments }),
  });
}

export async function cancelAgentTurn(): Promise<void> {
  await apiJson('/api/agent/cancel', { method: 'POST', body: '{}' });
}

export async function resolveApprovalRequest(
  id: string,
  decision: ApprovalDecision,
): Promise<boolean> {
  const res = await apiJson<{ resolved: boolean }>('/api/agent/approval', {
    method: 'POST',
    body: JSON.stringify({ id, decision }),
  });
  return res.resolved;
}

export async function resolveAskRequest(
  id: string,
  answer: string,
): Promise<boolean> {
  const res = await apiJson<{ resolved: boolean }>('/api/agent/ask', {
    method: 'POST',
    body: JSON.stringify({ id, answer }),
  });
  return res.resolved;
}

export async function compactActiveSession(): Promise<{ originalTokens: number; compactedTokens: number }> {
  return apiJson<{ originalTokens: number; compactedTokens: number }>('/api/agent/compact', {
    method: 'POST',
    body: '{}',
  });
}

export async function rollbackLastCheckpoint(): Promise<CheckpointSummary | null> {
  return apiJson<CheckpointSummary | null>('/api/checkpoints/rollback', {
    method: 'POST',
    body: '{}',
  });
}

export async function fetchSeparatedExtensions(): Promise<SeparatedExtensionsReport> {
  const raw = await apiJson<Record<string, unknown>>('/api/extensions');
  return mapExtensionsReport(raw);
}

export async function setExtensionTrust(
  name: string,
  action: ExtensionTrustAction,
): Promise<SeparatedExtensionsReport> {
  const raw = await apiJson<Record<string, unknown>>('/api/extensions/trust', {
    method: 'POST',
    body: JSON.stringify({ name, action }),
  });
  return mapExtensionsReport(raw);
}

export async function fetchPreviewDetection(): Promise<PreviewDetectionReport> {
  const raw = await apiJson<Record<string, unknown>>('/api/preview/detect');
  return mapPreviewDetection(raw);
}

export async function fetchPreviewStatus(): Promise<PreviewServerStatus> {
  const raw = await apiJson<Record<string, unknown>>('/api/preview/status');
  return mapPreviewStatus(raw);
}

export async function startPreviewServer(
  dir: string,
  script: string,
): Promise<PreviewServerStatus> {
  const raw = await apiJson<Record<string, unknown>>('/api/preview/start', {
    method: 'POST',
    body: JSON.stringify({ dir, script }),
  });
  return mapPreviewStatus(raw);
}

export async function stopPreviewServer(): Promise<PreviewServerStatus> {
  const raw = await apiJson<Record<string, unknown>>('/api/preview/stop', {
    method: 'POST',
    body: '{}',
  });
  return mapPreviewStatus(raw);
}

export function subscribeHostEvents(
  onEvent: (env: HostEventEnvelope) => void,
  onStatus?: (connected: boolean) => void,
): () => void {
  const es = new EventSource('/api/events');
  es.onopen = () => onStatus?.(true);
  es.onerror = () => onStatus?.(false);
  es.onmessage = (msg) => {
    try {
      const parsed = JSON.parse(msg.data) as HostEventEnvelope;
      if (parsed && typeof parsed.event === 'string') {
        onEvent(parsed);
      }
    } catch {
      // ignore malformed frames
    }
  };
  return () => {
    es.close();
  };
}

export async function checkBridgeHealth(): Promise<{ ok: boolean; bridge: boolean }> {
  try {
    const r = await fetch('/healthz', { credentials: 'same-origin', cache: 'no-store' });
    if (!r.ok) return { ok: false, bridge: false };
    const data = (await r.json()) as { ok?: boolean; bridge?: boolean };
    return { ok: Boolean(data.ok), bridge: Boolean(data.bridge) };
  } catch {
    return { ok: false, bridge: false };
  }
}

export async function fetchGitStatus(): Promise<GitStatusResponse> {
  const raw = await apiJson<Record<string, unknown>>('/api/git/status');
  return {
    available: Boolean(raw.available),
    branch: String(raw.branch ?? 'unknown'),
    dirtyCount: Number(raw.dirty_count ?? raw.dirtyCount ?? 0),
    stagedCount: Number(raw.staged_count ?? raw.stagedCount ?? 0),
    untrackedCount: Number(raw.untracked_count ?? raw.untrackedCount ?? 0),
    files: Array.isArray(raw.files) ? raw.files.map(String) : [],
  };
}

function mapGitDiff(raw: Record<string, unknown>): GitDiffResponse {
  const files = Array.isArray(raw.files) ? (raw.files as Record<string, unknown>[]) : [];
  return {
    available: Boolean(raw.available),
    branch: String(raw.branch ?? 'unknown'),
    conflicts: Array.isArray(raw.conflicts) ? raw.conflicts.map(String) : [],
    message: typeof raw.message === 'string' ? raw.message : null,
    files: files.map((f) => ({
      path: String(f.path ?? ''),
      additions: Number(f.additions ?? 0),
      deletions: Number(f.deletions ?? 0),
      status: String(f.status ?? 'modified'),
      diff: String(f.diff ?? ''),
    })),
  };
}

export async function fetchGitDiff(): Promise<GitDiffResponse> {
  const raw = await apiJson<Record<string, unknown>>('/api/git/diff');
  return mapGitDiff(raw);
}

export async function revertGitFile(path: string): Promise<GitDiffResponse> {
  const raw = await apiJson<Record<string, unknown>>('/api/git/revert', {
    method: 'POST',
    body: JSON.stringify({ path }),
  });
  return mapGitDiff(raw);
}

function mapMcpEntry(raw: Record<string, unknown>): McpServerEntry {
  const mode = String(raw.exposure_mode ?? raw.exposureMode ?? 'Direct') as McpServerEntry['exposureMode'];
  return {
    id: String(raw.id ?? ''),
    transport: String(raw.transport ?? 'stdio'),
    command: String(raw.command ?? ''),
    args: Array.isArray(raw.args) ? raw.args.map(String) : [],
    url: typeof raw.url === 'string' ? raw.url : null,
    authToken:
      typeof (raw.auth_token ?? raw.authToken) === 'string'
        ? String(raw.auth_token ?? raw.authToken)
        : null,
    exposureMode: mode,
    enabled: Boolean(raw.enabled ?? true),
  };
}

export async function fetchMcpServers(): Promise<McpServerEntry[]> {
  const raw = await apiJson<Record<string, unknown>[]>('/api/mcp');
  return Array.isArray(raw) ? raw.map(mapMcpEntry) : [];
}

export async function addMcpServer(input: {
  id: string;
  transport?: 'stdio' | 'http';
  command?: string;
  args?: string[];
  url?: string;
  authToken?: string;
  exposureMode: McpServerEntry['exposureMode'];
}): Promise<McpServerEntry[]> {
  const raw = await apiJson<Record<string, unknown>[]>('/api/mcp', {
    method: 'POST',
    body: JSON.stringify({
      id: input.id,
      transport: input.transport ?? 'stdio',
      command: input.command ?? '',
      args: input.args ?? [],
      url: input.url || undefined,
      auth_token: input.authToken || undefined,
      exposure_mode: input.exposureMode,
    }),
  });
  return Array.isArray(raw) ? raw.map(mapMcpEntry) : [];
}

export async function removeMcpServer(id: string): Promise<McpServerEntry[]> {
  const raw = await apiJson<Record<string, unknown>[]>(
    `/api/mcp?id=${encodeURIComponent(id)}`,
    { method: 'DELETE' },
  );
  return Array.isArray(raw) ? raw.map(mapMcpEntry) : [];
}

export async function testMcpServers(): Promise<McpTestResult[]> {
  const raw = await apiJson<Record<string, unknown>[]>('/api/mcp/test', {
    method: 'POST',
    body: '{}',
  });
  if (!Array.isArray(raw)) return [];
  return raw.map((r) => ({
    id: String(r.id ?? ''),
    transport: String(r.transport ?? 'stdio'),
    ok: Boolean(r.ok),
    toolsCount: Number(r.tools_count ?? r.toolsCount ?? 0),
    error: typeof r.error === 'string' ? r.error : null,
  }));
}

function mapToolSummary(raw: Record<string, unknown>): ToolSummary {
  return {
    name: String(raw.name ?? ''),
    description: String(raw.description ?? ''),
    active: Boolean(raw.active),
    essential: Boolean(raw.essential),
  };
}

export async function fetchTools(): Promise<ToolSummary[]> {
  const raw = await apiJson<Record<string, unknown>[]>('/api/tools');
  return Array.isArray(raw) ? raw.map(mapToolSummary) : [];
}

export async function toggleTool(name: string, active?: boolean): Promise<ToolSummary[]> {
  const raw = await apiJson<Record<string, unknown>[]>('/api/tools/toggle', {
    method: 'POST',
    body: JSON.stringify({ name, active }),
  });
  return Array.isArray(raw) ? raw.map(mapToolSummary) : [];
}

function mapSubagentSummary(raw: Record<string, unknown>): SubagentSummary {
  return {
    id: String(raw.id ?? ''),
    role: String(raw.role ?? 'coder'),
    task: String(raw.task ?? ''),
    status: String(raw.status ?? 'queued'),
    createdAt: String(raw.created_at ?? raw.createdAt ?? ''),
    outputPreview: String(raw.output_preview ?? raw.outputPreview ?? ''),
  };
}

export async function fetchSubagents(): Promise<SubagentsResponse> {
  const raw = await apiJson<Record<string, unknown>>('/api/subagents');
  const profiles = Array.isArray(raw.profiles) ? (raw.profiles as Record<string, unknown>[]) : [];
  const subs = Array.isArray(raw.subagents) ? (raw.subagents as Record<string, unknown>[]) : [];
  return {
    profiles: profiles.map((p) => ({
      id: String(p.id ?? ''),
      label: String(p.label ?? ''),
      description: String(p.description ?? ''),
      modelHint: typeof (p.model_hint ?? p.modelHint) === 'string'
        ? String(p.model_hint ?? p.modelHint)
        : null,
    })),
    subagents: subs.map(mapSubagentSummary),
  };
}

export async function spawnSubagent(role: string, task: string): Promise<SubagentSummary[]> {
  const raw = await apiJson<Record<string, unknown>[]>('/api/subagents', {
    method: 'POST',
    body: JSON.stringify({ role, task }),
  });
  return Array.isArray(raw) ? raw.map(mapSubagentSummary) : [];
}

export async function stopSubagent(id: string): Promise<SubagentSummary[]> {
  const raw = await apiJson<Record<string, unknown>[]>('/api/subagents/stop', {
    method: 'POST',
    body: JSON.stringify({ id }),
  });
  return Array.isArray(raw) ? raw.map(mapSubagentSummary) : [];
}

export async function steerSubagent(id: string, instruction: string): Promise<SubagentSummary[]> {
  const raw = await apiJson<Record<string, unknown>[]>('/api/subagents/steer', {
    method: 'POST',
    body: JSON.stringify({ id, instruction }),
  });
  return Array.isArray(raw) ? raw.map(mapSubagentSummary) : [];
}

export async function fetchDoctorReport(): Promise<DoctorReport> {
  const raw = await apiJson<Record<string, unknown>>('/api/doctor');
  const checks = Array.isArray(raw.checks) ? (raw.checks as Record<string, unknown>[]) : [];
  return {
    ok: Boolean(raw.ok),
    checkedAt: String(raw.checked_at ?? raw.checkedAt ?? ''),
    checks: checks.map((c) => ({
      id: String(c.id ?? ''),
      label: String(c.label ?? ''),
      status: (c.status === 'ok' || c.status === 'warn' || c.status === 'error' ? c.status : 'warn'),
      detail: String(c.detail ?? ''),
    })),
  };
}

export async function createExtensionScaffold(
  req: ExtensionCreateRequest,
): Promise<ExtensionCreateResponse> {
  const raw = await apiJson<Record<string, unknown>>('/api/extensions/create', {
    method: 'POST',
    body: JSON.stringify({
      name: req.name,
      description: req.description,
      target: req.target,
      accent_color: req.accentColor,
      panel_title: req.panelTitle,
    }),
  });
  return {
    name: String(raw.name ?? req.name),
    target: String(raw.target ?? req.target),
    manifestPath: String(raw.manifest_path ?? raw.manifestPath ?? ''),
    report: mapExtensionsReport((raw.report ?? {}) as Record<string, unknown>),
  };
}

export async function exportSessionJson(id: string): Promise<string> {
  const res = await apiJson<{ json: string }>(
    `/api/sessions/export?id=${encodeURIComponent(id)}&format=json`,
  );
  return res.json;
}

export async function fetchCheckpoints(): Promise<CheckpointSummary[]> {
  const raw = await apiJson<CheckpointSummary[]>('/api/checkpoints');
  return Array.isArray(raw) ? raw : [];
}

export async function rollbackCheckpoints(steps = 1): Promise<CheckpointSummary[]> {
  const n = Math.max(1, Math.min(20, Math.floor(steps)));
  const raw = await apiJson<CheckpointSummary | CheckpointSummary[] | null>(
    `/api/checkpoints/rollback?steps=${n}`,
    { method: 'POST', body: '{}' },
  );
  if (!raw) return [];
  return Array.isArray(raw) ? raw : [raw];
}

export async function runShellCommand(command: string): Promise<ShellRunResponse> {
  const raw = await apiJson<Record<string, unknown>>('/api/shell/run', {
    method: 'POST',
    body: JSON.stringify({ command }),
  });
  return {
    command: String(raw.command ?? command),
    exitCode: Number(raw.exit_code ?? raw.exitCode ?? -1),
    stdout: String(raw.stdout ?? ''),
    stderr: String(raw.stderr ?? ''),
    durationMs: Number(raw.duration_ms ?? raw.durationMs ?? 0),
  };
}

function mapMemoryEntry(raw: Record<string, unknown>): MemoryEntry {
  return {
    id: String(raw.id ?? ''),
    kind: String(raw.kind ?? 'fact'),
    content: String(raw.content ?? ''),
    tags: Array.isArray(raw.tags) ? raw.tags.map(String) : [],
    importance: Number(raw.importance ?? 5),
    createdAt: String(raw.created_at ?? raw.createdAt ?? ''),
    updatedAt: String(raw.updated_at ?? raw.updatedAt ?? ''),
  };
}

export async function fetchMemories(query?: string): Promise<MemoryEntry[]> {
  const suffix = query && query.trim() ? `?q=${encodeURIComponent(query.trim())}` : '';
  const raw = await apiJson<Record<string, unknown>[]>(`/api/memories${suffix}`);
  return Array.isArray(raw) ? raw.map(mapMemoryEntry) : [];
}

export async function addMemory(input: {
  kind: 'fact' | 'lesson';
  content: string;
  tags?: string[];
  importance?: number;
}): Promise<MemoryEntry> {
  const raw = await apiJson<Record<string, unknown>>('/api/memories', {
    method: 'POST',
    body: JSON.stringify(input),
  });
  return mapMemoryEntry(raw);
}

export async function deleteMemory(id: string): Promise<boolean> {
  const res = await apiJson<{ deleted: boolean }>(
    `/api/memories?id=${encodeURIComponent(id)}`,
    { method: 'DELETE' },
  );
  return Boolean(res.deleted);
}

export async function fetchGitReview(): Promise<GitReviewResponse> {
  const raw = await apiJson<Record<string, unknown>>('/api/git/review');
  const findings = Array.isArray(raw.findings) ? (raw.findings as Record<string, unknown>[]) : [];
  return {
    available: Boolean(raw.available),
    branch: String(raw.branch ?? 'unknown'),
    filesReviewed: Number(raw.files_reviewed ?? raw.filesReviewed ?? 0),
    summary: String(raw.summary ?? ''),
    findings: findings.map((f) => ({
      severity: String(f.severity ?? 'info'),
      file: String(f.file ?? ''),
      message: String(f.message ?? ''),
    })),
  };
}

export async function runGitCommit(input: {
  message?: string;
  stageAll?: boolean;
}): Promise<GitCommitResponse> {
  const raw = await apiJson<Record<string, unknown>>('/api/git/commit', {
    method: 'POST',
    body: JSON.stringify({
      message: input.message,
      stage_all: input.stageAll,
    }),
  });
  return {
    committed: Boolean(raw.committed),
    suggestedMessage: String(raw.suggested_message ?? raw.suggestedMessage ?? ''),
    output: String(raw.output ?? ''),
  };
}

export async function fetchStats(): Promise<StatsResponse> {
  const raw = await apiJson<Record<string, unknown>>('/api/stats');
  return {
    sessionCount: Number(raw.session_count ?? raw.sessionCount ?? 0),
    totalMessages: Number(raw.total_messages ?? raw.totalMessages ?? 0),
    totalTokens: Number(raw.total_tokens ?? raw.totalTokens ?? 0),
    activeMessages: Number(raw.active_messages ?? raw.activeMessages ?? 0),
    activeTokens: Number(raw.active_tokens ?? raw.activeTokens ?? 0),
    estimatedCostUsd: Number(raw.estimated_cost_usd ?? raw.estimatedCostUsd ?? 0),
    compactionThreshold: Number(raw.compaction_threshold ?? raw.compactionThreshold ?? 100000),
    provider: String(raw.provider ?? ''),
    model: String(raw.model ?? ''),
    thinkingLevel: String(raw.thinking_level ?? raw.thinkingLevel ?? 'medium'),
    maxToolIterations: Number(raw.max_tool_iterations ?? raw.maxToolIterations ?? 0),
    customAgentsCount: Number(raw.custom_agents_count ?? raw.customAgentsCount ?? 0),
    memoriesCount: Number(raw.memories_count ?? raw.memoriesCount ?? 0),
  };
}

export async function fetchLogs(limit = 100): Promise<LogLine[]> {
  const raw = await apiJson<Record<string, unknown>[]>(`/api/logs?n=${limit}`);
  if (!Array.isArray(raw)) return [];
  return raw.map((l) => ({
    timestamp: String(l.timestamp ?? ''),
    level: String(l.level ?? 'info'),
    source: String(l.source ?? 'jin'),
    message: String(l.message ?? ''),
  }));
}

function mapAgentProfile(raw: Record<string, unknown>): CustomAgentProfile {
  const rawSubs = Array.isArray(raw.subagents) ? (raw.subagents as Record<string, unknown>[]) : [];
  return {
    id: String(raw.id ?? ''),
    name: String(raw.name ?? raw.id ?? ''),
    description: String(raw.description ?? ''),
    systemPrompt: String(raw.system_prompt ?? raw.systemPrompt ?? ''),
    provider: typeof raw.provider === 'string' ? raw.provider : null,
    model: typeof raw.model === 'string' ? raw.model : null,
    allowedTools: Array.isArray(raw.allowed_tools ?? raw.allowedTools)
      ? ((raw.allowed_tools ?? raw.allowedTools) as unknown[]).map(String)
      : [],
    subagents: rawSubs.map((s) => ({
      id: String(s.id ?? ''),
      name: String(s.name ?? s.id ?? ''),
      description: String(s.description ?? ''),
      systemPrompt: String(s.system_prompt ?? s.systemPrompt ?? ''),
      allowedTools: Array.isArray(s.allowed_tools ?? s.allowedTools)
        ? ((s.allowed_tools ?? s.allowedTools) as unknown[]).map(String)
        : [],
    })),
  };
}

export async function fetchAgentProfiles(): Promise<CustomAgentProfile[]> {
  const raw = await apiJson<Record<string, unknown>[]>('/api/agents/profiles');
  return Array.isArray(raw) ? raw.map(mapAgentProfile) : [];
}

export async function saveAgentProfile(profile: CustomAgentProfile): Promise<CustomAgentProfile[]> {
  const raw = await apiJson<Record<string, unknown>[]>('/api/agents/profiles', {
    method: 'POST',
    body: JSON.stringify({
      id: profile.id,
      name: profile.name,
      description: profile.description,
      system_prompt: profile.systemPrompt,
      provider: profile.provider || null,
      model: profile.model || null,
      allowed_tools: profile.allowedTools,
      subagents: (profile.subagents ?? []).map((s) => ({
        id: s.id,
        name: s.name,
        description: s.description,
        system_prompt: s.systemPrompt,
        allowed_tools: s.allowedTools,
      })),
    }),
  });
  return Array.isArray(raw) ? raw.map(mapAgentProfile) : [];
}

export async function deleteAgentProfile(id: string): Promise<CustomAgentProfile[]> {
  const raw = await apiJson<Record<string, unknown>[]>(
    `/api/agents/profiles?id=${encodeURIComponent(id)}`,
    { method: 'DELETE' },
  );
  return Array.isArray(raw) ? raw.map(mapAgentProfile) : [];
}

export async function addCustomProvider(req: CustomProviderRequest): Promise<ProviderSummary[]> {
  const raw = await apiJson<Record<string, unknown>[]>('/api/providers/custom', {
    method: 'POST',
    body: JSON.stringify({
      id: req.id,
      display_name: req.displayName,
      protocol: req.protocol,
      base_url: req.baseUrl,
      default_model: req.defaultModel,
      api_key_env: req.apiKeyEnv,
    }),
  });
  return Array.isArray(raw) ? raw.map(mapProvider) : [];
}

export async function undoLastTurnBackend(): Promise<AgentUndoResponse> {
  const raw = await apiJson<Record<string, unknown>>('/api/agent/undo', {
    method: 'POST',
    body: '{}',
  });
  return {
    removedPrompt:
      typeof (raw.removed_prompt ?? raw.removedPrompt) === 'string'
        ? String(raw.removed_prompt ?? raw.removedPrompt)
        : null,
    restoredFiles: Number(raw.restored_files ?? raw.restoredFiles ?? 0),
    session: mapSessionDetail((raw.session ?? {}) as Record<string, unknown>),
  };
}

export async function buildCreateExtensionPrompt(
  prompt: string,
  run = true,
): Promise<CreateExtensionPromptResponse> {
  const raw = await apiJson<Record<string, unknown>>('/api/extensions/create-prompt', {
    method: 'POST',
    body: JSON.stringify({ prompt, run }),
  });
  return {
    fullPrompt: String(raw.full_prompt ?? raw.fullPrompt ?? ''),
    extensionsDir: String(raw.extensions_dir ?? raw.extensionsDir ?? ''),
    started: Boolean(raw.started),
  };
}

function mapBansosStatus(raw: Record<string, unknown>): BansosStatusResponse {
  const warp = (raw.warp ?? {}) as Record<string, unknown>;
  const relays = Array.isArray(raw.relays) ? (raw.relays as Record<string, unknown>[]) : [];
  return {
    installed: Boolean(raw.installed),
    relayEnabled: Boolean(raw.relay_enabled ?? raw.relayEnabled),
    activeRelayUrl: String(raw.active_relay_url ?? raw.activeRelayUrl ?? ''),
    statusBarShown: Boolean(raw.status_bar_shown ?? raw.statusBarShown),
    relays: relays.map((r) => ({
      url: String(r.url ?? ''),
      label: String(r.label ?? 'manual'),
      active: Boolean(r.active),
    })),
    warp: {
      installed: Boolean(warp.installed),
      running: Boolean(warp.running),
      enabled: Boolean(warp.enabled),
      proactive: Boolean(warp.proactive),
      proxyUrl: String(warp.proxy_url ?? warp.proxyUrl ?? ''),
      lastIp:
        typeof (warp.last_ip ?? warp.lastIp) === 'string'
          ? String(warp.last_ip ?? warp.lastIp)
          : null,
      hops: Number(warp.hops ?? 0),
      burntBlocksToday: Number(warp.burnt_blocks_today ?? warp.burntBlocksToday ?? 0),
      lastError:
        typeof (warp.last_error ?? warp.lastError) === 'string'
          ? String(warp.last_error ?? warp.lastError)
          : null,
    },
    models: Array.isArray(raw.models) ? raw.models.map(String) : [],
    summary: String(raw.summary ?? ''),
  };
}

export async function fetchBansosStatus(): Promise<BansosStatusResponse> {
  const raw = await apiJson<Record<string, unknown>>('/api/bansos/status');
  return mapBansosStatus(raw);
}

export async function runBansosAction(input: {
  action: string;
  arg?: string;
  label?: string;
  target?: 'cloudflare' | 'vercel';
}): Promise<BansosActionResponse> {
  const raw = await apiJson<Record<string, unknown>>('/api/bansos/action', {
    method: 'POST',
    body: JSON.stringify(input),
  });
  return {
    ok: Boolean(raw.ok),
    message: String(raw.message ?? ''),
    status: mapBansosStatus((raw.status ?? {}) as Record<string, unknown>),
  };
}

export async function toggleSessionPin(messageId?: string): Promise<SessionPinResponse> {
  const raw = await apiJson<Record<string, unknown>>('/api/sessions/pin', {
    method: 'POST',
    body: JSON.stringify({ message_id: messageId || undefined }),
  });
  return {
    messageId: String(raw.message_id ?? raw.messageId ?? ''),
    pinned: Boolean(raw.pinned),
    pinnedIds: Array.isArray(raw.pinned_ids ?? raw.pinnedIds)
      ? ((raw.pinned_ids ?? raw.pinnedIds) as unknown[]).map(String)
      : [],
  };
}

export async function fetchCustomTemplates(): Promise<CustomTemplateDto[]> {
  const raw = await apiJson<CustomTemplateDto[]>('/api/templates');
  return Array.isArray(raw) ? raw : [];
}

export async function fetchPromptHistory(): Promise<string[]> {
  const raw = await apiJson<string[]>('/api/history');
  return Array.isArray(raw) ? raw.filter((x) => typeof x === 'string') : [];
}

export async function postPromptHistory(input: {
  entry?: string;
  clear?: boolean;
}): Promise<string[]> {
  const raw = await apiJson<string[]>('/api/history', {
    method: 'POST',
    body: JSON.stringify({ entry: input.entry ?? '', clear: Boolean(input.clear) }),
  });
  return Array.isArray(raw) ? raw.filter((x) => typeof x === 'string') : [];
}
