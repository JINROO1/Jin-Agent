import type {
  ApprovalDecision,
  CheckpointSummary,
  DesktopConfigPatch,
  DesktopConfigView,
  DocMeta,
  ExtensionSummary,
  ExtensionTrustAction,
  FileContentResponse,
  HostEventEnvelope,
  PreviewDetectionReport,
  PreviewMode,
  PreviewServerStatus,
  ProviderSummary,
  SeparatedExtensionsReport,
  SessionDetail,
  SessionSummary,
  ThinkingLevel,
  WorkspaceSummary,
} from '../types';

declare global {
  interface Window {
    __TAURI_INTERNALS__?: {
      invoke?: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
    };
    __TAURI__?: {
      event?: {
        listen?: <T>(event: string, handler: (ev: { payload: T }) => void) => Promise<() => void>;
      };
    };
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && typeof window.__TAURI_INTERNALS__?.invoke === 'function';
}

async function tauriInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const fn = window.__TAURI_INTERNALS__?.invoke;
  if (!fn) throw new Error('Tauri runtime not available');
  return (await fn(cmd, args)) as T;
}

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
  return {
    defaultProvider: String(c.default_provider ?? c.defaultProvider ?? 'local-echo'),
    defaultModel: String(c.default_model ?? c.defaultModel ?? 'jin-echo-v1'),
    maxToolIterations: Number(c.max_tool_iterations ?? c.maxToolIterations ?? 0),
    temperature: Number(c.temperature ?? 0.4),
    thinkingLevel: tl === 'off' || tl === 'low' || tl === 'medium' || tl === 'high' ? tl : 'medium',
    systemPrompt: String(c.system_prompt ?? c.systemPrompt ?? ''),
    autoVerify: Boolean(c.auto_verify ?? c.autoVerify),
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
  const raw = isTauriRuntime()
    ? await tauriInvoke<Record<string, unknown>>('get_workspace_summary')
    : await apiJson<Record<string, unknown>>('/api/workspace');
  return mapWorkspace(raw);
}

export async function setWorkspaceRoot(path: string): Promise<string> {
  if (isTauriRuntime()) {
    return tauriInvoke<string>('set_workspace_root', { path });
  }
  const res = await apiJson<{ root: string }>('/api/workspace/root', {
    method: 'POST',
    body: JSON.stringify({ path }),
  });
  return res.root;
}

export async function fetchWorkspaceFile(path: string): Promise<FileContentResponse> {
  if (isTauriRuntime()) {
    return tauriInvoke<FileContentResponse>('read_workspace_file', { path });
  }
  return apiJson<FileContentResponse>(`/api/file?path=${encodeURIComponent(path)}`);
}

export async function fetchDocsList(): Promise<DocMeta[]> {
  if (isTauriRuntime()) {
    return tauriInvoke<DocMeta[]>('list_docs');
  }
  return apiJson<DocMeta[]>('/api/docs');
}

export async function fetchDocContent(key: string): Promise<string> {
  if (isTauriRuntime()) {
    return tauriInvoke<string>('read_doc', { key });
  }
  const data = await apiJson<{ content: string }>(`/api/doc?key=${encodeURIComponent(key)}`);
  return data.content || '';
}

export async function fetchConfig(): Promise<DesktopConfigView> {
  const raw = isTauriRuntime()
    ? await tauriInvoke<Record<string, unknown>>('get_config')
    : await apiJson<Record<string, unknown>>('/api/config');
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
  };
  const raw = isTauriRuntime()
    ? await tauriInvoke<Record<string, unknown>>('update_config', { patch: snakePatch })
    : await apiJson<Record<string, unknown>>('/api/config', {
        method: 'PUT',
        body: JSON.stringify(snakePatch),
      });
  return mapConfig(raw);
}

export async function fetchProviders(): Promise<ProviderSummary[]> {
  const raw = isTauriRuntime()
    ? await tauriInvoke<Record<string, unknown>[]>('list_providers')
    : await apiJson<Record<string, unknown>[]>('/api/providers');
  return raw.map(mapProvider);
}

export async function saveProviderApiKey(
  providerId: string,
  apiKey: string,
): Promise<ProviderSummary> {
  const raw = isTauriRuntime()
    ? await tauriInvoke<Record<string, unknown>>('set_provider_api_key', {
        providerId,
        apiKey,
      })
    : await apiJson<Record<string, unknown>>('/api/providers/key', {
        method: 'POST',
        body: JSON.stringify({ providerId, apiKey }),
      });
  return mapProvider(raw);
}

export async function deleteProviderApiKey(providerId: string): Promise<ProviderSummary> {
  const raw = isTauriRuntime()
    ? await tauriInvoke<Record<string, unknown>>('remove_provider_api_key', { providerId })
    : await apiJson<Record<string, unknown>>(
        `/api/providers/key?providerId=${encodeURIComponent(providerId)}`,
        { method: 'DELETE' },
      );
  return mapProvider(raw);
}

export async function discoverProviderModels(
  providerId: string,
  apiKey?: string,
): Promise<string[]> {
  const raw = isTauriRuntime()
    ? await tauriInvoke<{ models: string[] }>('discover_provider_models', {
        providerId,
        apiKey: apiKey || null,
      })
    : await apiJson<{ models: string[] }>('/api/providers/models', {
        method: 'POST',
        body: JSON.stringify({ providerId, apiKey: apiKey || undefined }),
      });
  return Array.isArray(raw.models) ? raw.models : [];
}

export async function fetchSessions(): Promise<SessionSummary[]> {
  const raw = isTauriRuntime()
    ? await tauriInvoke<Record<string, unknown>[]>('list_sessions')
    : await apiJson<Record<string, unknown>[]>('/api/sessions');
  return raw.map(mapSessionSummary);
}

export async function fetchActiveSession(): Promise<SessionDetail> {
  const raw = isTauriRuntime()
    ? await tauriInvoke<Record<string, unknown>>('active_session')
    : await apiJson<Record<string, unknown>>('/api/sessions/active');
  return mapSessionDetail(raw);
}

export async function createSession(name?: string): Promise<SessionDetail> {
  const raw = isTauriRuntime()
    ? await tauriInvoke<Record<string, unknown>>('create_session', { name: name || null })
    : await apiJson<Record<string, unknown>>('/api/sessions', {
        method: 'POST',
        body: JSON.stringify({ name }),
      });
  return mapSessionDetail(raw);
}

export async function openSession(id: string): Promise<SessionDetail> {
  const raw = isTauriRuntime()
    ? await tauriInvoke<Record<string, unknown>>('open_session', { id })
    : await apiJson<Record<string, unknown>>('/api/sessions/open', {
        method: 'POST',
        body: JSON.stringify({ id }),
      });
  return mapSessionDetail(raw);
}

export async function renameSession(id: string, name: string): Promise<SessionSummary> {
  const raw = isTauriRuntime()
    ? await tauriInvoke<Record<string, unknown>>('rename_session', { id, name })
    : await apiJson<Record<string, unknown>>('/api/sessions', {
        method: 'PATCH',
        body: JSON.stringify({ id, name }),
      });
  return mapSessionSummary(raw);
}

export async function deleteSession(id: string): Promise<boolean> {
  if (isTauriRuntime()) {
    return tauriInvoke<boolean>('delete_session', { id });
  }
  const res = await apiJson<{ deleted: boolean }>(
    `/api/sessions?id=${encodeURIComponent(id)}`,
    { method: 'DELETE' },
  );
  return res.deleted;
}

export async function forkSession(id: string, name?: string): Promise<SessionDetail> {
  const raw = isTauriRuntime()
    ? await tauriInvoke<Record<string, unknown>>('fork_session', { id, name: name || null })
    : await apiJson<Record<string, unknown>>('/api/sessions/fork', {
        method: 'POST',
        body: JSON.stringify({ id, name }),
      });
  return mapSessionDetail(raw);
}

export async function exportSessionMarkdown(id: string): Promise<string> {
  if (isTauriRuntime()) {
    return tauriInvoke<string>('export_session_markdown', { id });
  }
  const res = await apiJson<{ markdown: string }>(
    `/api/sessions/export?id=${encodeURIComponent(id)}`,
  );
  return res.markdown;
}

export async function sendAgentPrompt(prompt: string): Promise<void> {
  if (isTauriRuntime()) {
    await tauriInvoke('send_prompt', { prompt });
    return;
  }
  await apiJson('/api/agent/prompt', {
    method: 'POST',
    body: JSON.stringify({ prompt }),
  });
}

export async function cancelAgentTurn(): Promise<void> {
  if (isTauriRuntime()) {
    await tauriInvoke('cancel_turn');
    return;
  }
  await apiJson('/api/agent/cancel', { method: 'POST', body: '{}' });
}

export async function resolveApprovalRequest(
  id: string,
  decision: ApprovalDecision,
): Promise<boolean> {
  if (isTauriRuntime()) {
    return tauriInvoke<boolean>('resolve_approval', { id, decision });
  }
  const res = await apiJson<{ resolved: boolean }>('/api/agent/approval', {
    method: 'POST',
    body: JSON.stringify({ id, decision }),
  });
  return res.resolved;
}

export async function compactActiveSession(): Promise<{ originalTokens: number; compactedTokens: number }> {
  if (isTauriRuntime()) {
    const [originalTokens, compactedTokens] = await tauriInvoke<[number, number]>('compact_session');
    return { originalTokens, compactedTokens };
  }
  return apiJson<{ originalTokens: number; compactedTokens: number }>('/api/agent/compact', {
    method: 'POST',
    body: '{}',
  });
}

export async function rollbackLastCheckpoint(): Promise<CheckpointSummary | null> {
  if (isTauriRuntime()) {
    return tauriInvoke<CheckpointSummary | null>('rollback_last_checkpoint');
  }
  return apiJson<CheckpointSummary | null>('/api/checkpoints/rollback', {
    method: 'POST',
    body: '{}',
  });
}

export async function fetchSeparatedExtensions(): Promise<SeparatedExtensionsReport> {
  const raw = isTauriRuntime()
    ? await tauriInvoke<Record<string, unknown>>('list_extensions_separated')
    : await apiJson<Record<string, unknown>>('/api/extensions');
  return mapExtensionsReport(raw);
}

export async function setExtensionTrust(
  name: string,
  action: ExtensionTrustAction,
): Promise<SeparatedExtensionsReport> {
  const raw = isTauriRuntime()
    ? await tauriInvoke<Record<string, unknown>>('set_extension_trust', { name, action })
    : await apiJson<Record<string, unknown>>('/api/extensions/trust', {
        method: 'POST',
        body: JSON.stringify({ name, action }),
      });
  return mapExtensionsReport(raw);
}

export async function fetchPreviewDetection(): Promise<PreviewDetectionReport> {
  const raw = isTauriRuntime()
    ? await tauriInvoke<Record<string, unknown>>('detect_preview_targets')
    : await apiJson<Record<string, unknown>>('/api/preview/detect');
  return mapPreviewDetection(raw);
}

export async function fetchPreviewStatus(): Promise<PreviewServerStatus> {
  const raw = isTauriRuntime()
    ? await tauriInvoke<Record<string, unknown>>('preview_status')
    : await apiJson<Record<string, unknown>>('/api/preview/status');
  return mapPreviewStatus(raw);
}

export async function startPreviewServer(
  dir: string,
  script: string,
): Promise<PreviewServerStatus> {
  const raw = isTauriRuntime()
    ? await tauriInvoke<Record<string, unknown>>('start_preview_server', { dir, script })
    : await apiJson<Record<string, unknown>>('/api/preview/start', {
        method: 'POST',
        body: JSON.stringify({ dir, script }),
      });
  return mapPreviewStatus(raw);
}

export async function stopPreviewServer(): Promise<PreviewServerStatus> {
  const raw = isTauriRuntime()
    ? await tauriInvoke<Record<string, unknown>>('stop_preview_server')
    : await apiJson<Record<string, unknown>>('/api/preview/stop', {
        method: 'POST',
        body: '{}',
      });
  return mapPreviewStatus(raw);
}

export function subscribeHostEvents(
  onEvent: (env: HostEventEnvelope) => void,
  onStatus?: (connected: boolean) => void,
): () => void {
  if (isTauriRuntime() && window.__TAURI__?.event?.listen) {
    let unlisten: (() => void) | null = null;
    window.__TAURI__.event
      .listen<HostEventEnvelope>('jin://host-event', (ev) => {
        if (ev?.payload) onEvent(ev.payload);
      })
      .then((fn) => {
        unlisten = fn;
        onStatus?.(true);
      })
      .catch(() => onStatus?.(false));
    return () => {
      if (unlisten) unlisten();
    };
  }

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
