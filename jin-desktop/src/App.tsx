import { useCallback, useEffect, useRef, useState } from 'react';
import { Menu } from 'lucide-react';
import { AgentWorkbench } from './components/AgentWorkbench';
import { ArchitectureView } from './components/ArchitectureView';
import { DesktopPanelModal } from './components/DesktopPanelModal';
import { DocsView } from './components/DocsView';
import { ExtensionsView } from './components/ExtensionsView';
import { FilesView } from './components/FilesView';
import { LivePreviewPane } from './components/LivePreviewPane';
import { ProvidersView } from './components/ProvidersView';
import { Sidebar } from './components/Sidebar';
import { PREVIEW_TEMPLATES } from './data/previewTemplates';
import type {
  AgentTurn,
  ApprovalDecision,
  ApprovalPrompt,
  DesktopConfigView,
  DesktopPanelRuntime,
  DesktopToolbarActionRuntime,
  DesktopUiRuntimeConfig,
  HostEventEnvelope,
  NavView,
  PreviewDevice,
  PreviewMode,
  PreviewSourceKind,
  SeparatedExtensionsReport,
  SessionSummary,
  ThemeId,
  WorkspaceSummary,
} from './types';
import {
  cancelAgentTurn,
  compactActiveSession,
  createSession,
  deleteSession,
  exportSessionMarkdown,
  fetchActiveSession,
  fetchConfig,
  fetchSeparatedExtensions,
  fetchSessions,
  fetchWorkspaceSummary,
  forkSession,
  isTauriRuntime,
  openSession,
  renameSession,
  resolveApprovalRequest,
  rollbackLastCheckpoint,
  sendAgentPrompt,
  subscribeHostEvents,
} from './utils/bridge';
import {
  filterSafeDesktopCssVars,
  formatShortTime,
  hydrateSessionTurns,
} from './utils/workbench';

export function App() {
  const [activeView, setActiveView] = useState<NavView>('workbench');
  const [theme, setTheme] = useState<ThemeId>(() => {
    try {
      const saved = window.localStorage.getItem('jin-desktop-theme');
      if (saved === 'obsidian' || saved === 'paper' || saved === 'graphite' || saved === 'amoled') {
        return saved;
      }
    } catch {
      // ignore storage failure
    }
    return 'obsidian';
  });
  const [previewMode, setPreviewMode] = useState<PreviewMode>('split');
  const [previewDevice, setPreviewDevice] = useState<PreviewDevice>('desktop');
  const [sourceKind, setSourceKind] = useState<PreviewSourceKind>('template');
  const [activeTemplateId, setActiveTemplateId] = useState(PREVIEW_TEMPLATES[0].id);
  const [customHtml, setCustomHtml] = useState(PREVIEW_TEMPLATES[0].html);
  const [reloadSignal, setReloadSignal] = useState(0);
  const [mobileMenuOpen, setMobileMenuOpen] = useState(false);

  const [workspace, setWorkspace] = useState<WorkspaceSummary | null>(null);
  const [wsLoading, setWsLoading] = useState(true);
  const [wsError, setWsError] = useState<string | null>(null);

  const [config, setConfig] = useState<DesktopConfigView | null>(null);
  const [sessions, setSessions] = useState<SessionSummary[]>([]);
  const [turns, setTurns] = useState<AgentTurn[]>([]);
  const [turnRunning, setTurnRunning] = useState(false);
  const [connected, setConnected] = useState(false);
  const [approval, setApproval] = useState<ApprovalPrompt | null>(null);
  const [errorBanner, setErrorBanner] = useState<string | null>(null);

  const [desktopUi, setDesktopUi] = useState<DesktopUiRuntimeConfig>({
    accentColor: null,
    previewLayout: null,
    cssVars: {},
    dockPanels: [],
    toolbarActions: [],
  });
  const [openPanel, setOpenPanel] = useState<DesktopPanelRuntime | null>(null);
  const appliedCssKeysRef = useRef<string[]>([]);
  const streamingTurnIdRef = useRef<string | null>(null);

  const tauri = isTauriRuntime();

  useEffect(() => {
    const html = document.documentElement;
    html.setAttribute('data-theme', theme);
    if (theme === 'paper') {
      html.classList.remove('dark');
    } else {
      html.classList.add('dark');
    }
    try {
      window.localStorage.setItem('jin-desktop-theme', theme);
    } catch {
      // ignore storage failure
    }
  }, [theme]);

  // Apply sanitized [desktop] CSS overrides from trusted desktop extensions.
  useEffect(() => {
    const style = document.documentElement.style;
    for (const prev of appliedCssKeysRef.current) {
      style.removeProperty(prev);
    }
    const safe = filterSafeDesktopCssVars(desktopUi.cssVars);
    const nextKeys: string[] = [];
    for (const [k, v] of Object.entries(safe)) {
      style.setProperty(k, v);
      nextKeys.push(k);
    }
    if (desktopUi.accentColor && /^#[0-9a-fA-F]{3,8}$/.test(desktopUi.accentColor) && !safe['--jin-accent']) {
      style.setProperty('--jin-accent', desktopUi.accentColor);
      nextKeys.push('--jin-accent');
    }
    appliedCssKeysRef.current = nextKeys;
  }, [desktopUi]);

  const refreshSessionsAndConfig = useCallback(async () => {
    try {
      const [cfg, list] = await Promise.all([fetchConfig(), fetchSessions()]);
      setConfig(cfg);
      setSessions(list);
    } catch {
      // keep existing state intact
    }
  }, []);

  const handleExtensionReport = useCallback((report: SeparatedExtensionsReport) => {
    setDesktopUi(report.desktopUi);
  }, []);

  useEffect(() => {
    let cancelled = false;
    Promise.all([
      fetchWorkspaceSummary().catch((err) => {
        if (!cancelled) setWsError(String(err));
        return null;
      }),
      fetchConfig().catch(() => null),
      fetchSessions().catch(() => []),
      fetchActiveSession().catch(() => null),
      fetchSeparatedExtensions().catch(() => null),
    ])
      .then(([ws, cfg, sessList, activeSess, extReport]) => {
        if (cancelled) return;
        if (ws) setWorkspace(ws);
        if (cfg) setConfig(cfg);
        setSessions(sessList);
        if (activeSess) {
          setTurns(hydrateSessionTurns(activeSess.messages));
        }
        if (extReport) {
          setDesktopUi(extReport.desktopUi);
        }
      })
      .finally(() => {
        if (!cancelled) setWsLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const handleHostEvent = useCallback(
    (env: HostEventEnvelope) => {
      switch (env.event) {
        case 'turn_state': {
          const running = Boolean(env.payload.running);
          setTurnRunning(running);
          if (!running) {
            const sid = streamingTurnIdRef.current;
            if (sid) {
              setTurns((prev) =>
                prev.map((t) => (t.id === sid ? { ...t, streaming: false } : t)),
              );
              streamingTurnIdRef.current = null;
            }
            void refreshSessionsAndConfig();
          }
          break;
        }
        case 'approval_requested': {
          setApproval({
            id: String(env.payload.id ?? ''),
            tool: String(env.payload.tool ?? 'tool'),
            summary: String(env.payload.summary ?? ''),
            detail: String(env.payload.detail ?? ''),
          });
          break;
        }
        case 'approval_resolved': {
          setApproval((prev) =>
            prev && prev.id === String(env.payload.id ?? '') ? null : prev,
          );
          break;
        }
        case 'preview_reload': {
          setReloadSignal((n) => n + 1);
          break;
        }
        case 'session_updated': {
          void refreshSessionsAndConfig();
          break;
        }
        case 'agent': {
          const ev = env.payload;
          const kind = String(ev.type ?? '');
          const ensureAssistantTurn = (prev: AgentTurn[]): [AgentTurn[], string] => {
            const existingId = streamingTurnIdRef.current;
            if (existingId && prev.some((t) => t.id === existingId)) {
              return [prev, existingId];
            }
            const newId = `stream-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;
            streamingTurnIdRef.current = newId;
            return [
              [
                ...prev,
                {
                  id: newId,
                  role: 'assistant',
                  text: '',
                  timestamp: formatShortTime(new Date().toISOString()),
                  toolCalls: [],
                  fileChanges: [],
                  streaming: true,
                },
              ],
              newId,
            ];
          };

          if (kind === 'token_chunk') {
            const delta = String(ev.text ?? '');
            setTurns((prev) => {
              const [next, id] = ensureAssistantTurn(prev);
              return next.map((t) => (t.id === id ? { ...t, text: t.text + delta } : t));
            });
          } else if (kind === 'thinking_chunk') {
            const delta = String(ev.text ?? '');
            setTurns((prev) => {
              const [next, id] = ensureAssistantTurn(prev);
              return next.map((t) =>
                t.id === id ? { ...t, thinking: (t.thinking || '') + delta } : t,
              );
            });
          } else if (kind === 'tool_execution_started') {
            const callId = String(ev.call_id ?? '');
            const tool = String(ev.tool ?? '');
            const args = String(ev.args ?? '');
            setTurns((prev) => {
              const [next, id] = ensureAssistantTurn(prev);
              return next.map((t) =>
                t.id === id
                  ? {
                      ...t,
                      toolCalls: [
                        ...(t.toolCalls || []),
                        { callId, tool, args, status: 'running', output: '', progressLines: [] },
                      ],
                    }
                  : t,
              );
            });
          } else if (kind === 'tool_progress') {
            const callId = String(ev.call_id ?? '');
            const line = String(ev.line ?? '');
            setTurns((prev) => {
              const [next, id] = ensureAssistantTurn(prev);
              return next.map((t) =>
                t.id === id
                  ? {
                      ...t,
                      toolCalls: (t.toolCalls || []).map((tc) =>
                        tc.callId === callId
                          ? { ...tc, progressLines: [...tc.progressLines.slice(-40), line] }
                          : tc,
                      ),
                    }
                  : t,
              );
            });
          } else if (kind === 'tool_execution_finished') {
            const callId = String(ev.call_id ?? '');
            const result = String(ev.result ?? '');
            const success = Boolean(ev.success);
            setTurns((prev) => {
              const [next, id] = ensureAssistantTurn(prev);
              return next.map((t) =>
                t.id === id
                  ? {
                      ...t,
                      toolCalls: (t.toolCalls || []).map((tc) =>
                        tc.callId === callId
                          ? { ...tc, status: success ? 'ok' : 'error', output: result }
                          : tc,
                      ),
                    }
                  : t,
              );
            });
          } else if (kind === 'file_changed') {
            const record = {
              path: String(ev.path ?? ''),
              tool: String(ev.tool ?? 'edit'),
              additions: Number(ev.additions ?? 0),
              deletions: Number(ev.deletions ?? 0),
              diff: String(ev.diff ?? ''),
            };
            setTurns((prev) => {
              const [next, id] = ensureAssistantTurn(prev);
              return next.map((t) =>
                t.id === id
                  ? { ...t, fileChanges: [...(t.fileChanges || []), record] }
                  : t,
              );
            });
          } else if (kind === 'finished') {
            const response = String(ev.response ?? '');
            const totalTokens = Number(ev.total_tokens ?? 0);
            setTurns((prev) => {
              const [next, id] = ensureAssistantTurn(prev);
              return next.map((t) =>
                t.id === id
                  ? { ...t, text: t.text || response, streaming: false }
                  : t,
              );
            });
            setConfig((prev) => (prev ? { ...prev, contextTokens: totalTokens } : prev));
            streamingTurnIdRef.current = null;
          } else if (kind === 'error') {
            const message = String(ev.message ?? 'Agent turn failed.');
            setTurns((prev) => {
              const [next, id] = ensureAssistantTurn(prev);
              return next.map((t) =>
                t.id === id
                  ? { ...t, text: t.text || message, error: true, streaming: false }
                  : t,
              );
            });
            streamingTurnIdRef.current = null;
          }
          break;
        }
      }
    },
    [refreshSessionsAndConfig],
  );

  useEffect(() => {
    const unsub = subscribeHostEvents(handleHostEvent, setConnected);
    return unsub;
  }, [handleHostEvent]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === 'p') {
        e.preventDefault();
        setActiveView('workbench');
        setPreviewMode((m) => (m === 'expanded' ? 'split' : 'expanded'));
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  const handleSubmitPrompt = async (prompt: string) => {
    setErrorBanner(null);
    const now = formatShortTime(new Date().toISOString());
    const pendingAssistantId = `stream-${Date.now()}`;
    streamingTurnIdRef.current = pendingAssistantId;
    setTurns((prev) => [
      ...prev,
      { id: `u-${Date.now()}`, role: 'user', timestamp: now, text: prompt },
      {
        id: pendingAssistantId,
        role: 'assistant',
        timestamp: now,
        text: '',
        toolCalls: [],
        fileChanges: [],
        streaming: true,
      },
    ]);
    try {
      await sendAgentPrompt(prompt);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setErrorBanner(msg);
      setTurns((prev) =>
        prev.map((t) =>
          t.id === pendingAssistantId ? { ...t, text: msg, error: true, streaming: false } : t,
        ),
      );
      streamingTurnIdRef.current = null;
    }
  };

  const handleCancelTurn = async () => {
    try {
      await cancelAgentTurn();
    } catch (err) {
      setErrorBanner(String(err));
    }
  };

  const handleResolveApproval = async (id: string, decision: ApprovalDecision) => {
    try {
      await resolveApprovalRequest(id, decision);
    } catch (err) {
      setErrorBanner(String(err));
    } finally {
      setApproval(null);
    }
  };

  const handleCreateSession = async (name?: string) => {
    try {
      const sess = await createSession(name);
      setTurns(hydrateSessionTurns(sess.messages));
      await refreshSessionsAndConfig();
    } catch (err) {
      setErrorBanner(String(err));
    }
  };

  const handleOpenSession = async (id: string) => {
    try {
      const sess = await openSession(id);
      setTurns(hydrateSessionTurns(sess.messages));
      await refreshSessionsAndConfig();
    } catch (err) {
      setErrorBanner(String(err));
    }
  };

  const handleRenameSession = async (id: string, name: string) => {
    try {
      await renameSession(id, name);
      await refreshSessionsAndConfig();
    } catch (err) {
      setErrorBanner(String(err));
    }
  };

  const handleForkSession = async (id: string) => {
    try {
      const forked = await forkSession(id);
      setTurns(hydrateSessionTurns(forked.messages));
      await refreshSessionsAndConfig();
    } catch (err) {
      setErrorBanner(String(err));
    }
  };

  const handleDeleteSession = async (id: string) => {
    try {
      await deleteSession(id);
      const active = await fetchActiveSession();
      setTurns(hydrateSessionTurns(active.messages));
      await refreshSessionsAndConfig();
    } catch (err) {
      setErrorBanner(String(err));
    }
  };

  const handleExportSession = async (id: string) => {
    try {
      const md = await exportSessionMarkdown(id);
      const blob = new Blob([md], { type: 'text/markdown;charset=utf-8' });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `jin-session-${id.slice(0, 8)}.md`;
      a.click();
      URL.revokeObjectURL(url);
    } catch (err) {
      setErrorBanner(String(err));
    }
  };

  const handleCompactSession = async () => {
    try {
      const res = await compactActiveSession();
      const active = await fetchActiveSession();
      setTurns(hydrateSessionTurns(active.messages));
      setErrorBanner(null);
      setConfig((prev) => (prev ? { ...prev, contextTokens: res.compactedTokens } : prev));
    } catch (err) {
      setErrorBanner(String(err));
    }
  };

  const handleRollbackCheckpoint = async () => {
    try {
      await rollbackLastCheckpoint();
      await refreshSessionsAndConfig();
      setReloadSignal((n) => n + 1);
    } catch (err) {
      setErrorBanner(String(err));
    }
  };

  const handleToolbarAction = (act: DesktopToolbarActionRuntime) => {
    if (act.action.startsWith('panel:')) {
      const targetId = act.action.slice('panel:'.length);
      const found = desktopUi.dockPanels.find(
        (p) => p.id === targetId && p.extensionName === act.extensionName,
      );
      if (found) setOpenPanel(found);
    } else if (act.action === 'preview:expand') {
      setPreviewMode('expanded');
    } else if (act.action === 'preview:split') {
      setPreviewMode('split');
    }
  };

  return (
    <div
      className="flex h-screen w-full overflow-hidden"
      style={{ backgroundColor: 'var(--jin-bg)', color: 'var(--jin-fg)' }}
    >
      <Sidebar
        activeView={activeView}
        onSelectView={setActiveView}
        theme={theme}
        onChangeTheme={setTheme}
        version={workspace?.version || '1.0.2'}
        isTauri={tauri}
        mobileOpen={mobileMenuOpen}
        onCloseMobile={() => setMobileMenuOpen(false)}
      />

      <div className="flex min-w-0 flex-1 flex-col">
        {/* Compact mobile top bar */}
        <div
          className="flex h-12 shrink-0 items-center justify-between border-b px-4 lg:hidden"
          style={{
            backgroundColor: 'var(--jin-surface)',
            borderColor: 'var(--jin-border)',
          }}
        >
          <button
            type="button"
            onClick={() => setMobileMenuOpen(true)}
            aria-label="Open navigation menu"
            className="flex items-center gap-2 text-[13px] font-medium"
            style={{ color: 'var(--jin-fg)' }}
          >
            <Menu className="h-4 w-4" />
            <span>Jin Desktop</span>
          </button>
        </div>

        <main className="flex min-h-0 flex-1 flex-col overflow-y-auto lg:flex-row lg:overflow-hidden">
          {activeView === 'workbench' && (
            <div className="flex min-h-0 min-w-0 flex-1 flex-col lg:flex-row">
              {previewMode !== 'expanded' ? (
                <AgentWorkbench
                  turns={turns}
                  config={config}
                  sessions={sessions}
                  turnRunning={turnRunning}
                  connected={connected}
                  approval={approval}
                  toolbarActions={desktopUi.toolbarActions}
                  onToolbarAction={handleToolbarAction}
                  onSubmitPrompt={handleSubmitPrompt}
                  onCancelTurn={handleCancelTurn}
                  onResolveApproval={handleResolveApproval}
                  onCreateSession={handleCreateSession}
                  onOpenSession={handleOpenSession}
                  onRenameSession={handleRenameSession}
                  onForkSession={handleForkSession}
                  onDeleteSession={handleDeleteSession}
                  onExportSession={handleExportSession}
                  onCompactSession={handleCompactSession}
                  onRollbackCheckpoint={handleRollbackCheckpoint}
                  previewMode={previewMode}
                  onChangePreviewMode={setPreviewMode}
                  onOpenProviders={() => setActiveView('providers')}
                  errorBanner={errorBanner}
                  compact={false}
                />
              ) : (
                <div className="hidden min-h-0 lg:flex">
                  <AgentWorkbench
                    turns={turns}
                    config={config}
                    sessions={sessions}
                    turnRunning={turnRunning}
                    connected={connected}
                    approval={approval}
                    toolbarActions={desktopUi.toolbarActions}
                    onToolbarAction={handleToolbarAction}
                    onSubmitPrompt={handleSubmitPrompt}
                    onCancelTurn={handleCancelTurn}
                    onResolveApproval={handleResolveApproval}
                    onCreateSession={handleCreateSession}
                    onOpenSession={handleOpenSession}
                    onRenameSession={handleRenameSession}
                    onForkSession={handleForkSession}
                    onDeleteSession={handleDeleteSession}
                    onExportSession={handleExportSession}
                    onCompactSession={handleCompactSession}
                    onRollbackCheckpoint={handleRollbackCheckpoint}
                    previewMode={previewMode}
                    onChangePreviewMode={setPreviewMode}
                    onOpenProviders={() => setActiveView('providers')}
                    errorBanner={errorBanner}
                    compact={true}
                  />
                </div>
              )}

              {previewMode !== 'hidden' && (
                <LivePreviewPane
                  mode={previewMode}
                  onChangeMode={setPreviewMode}
                  device={previewDevice}
                  onChangeDevice={setPreviewDevice}
                  templates={PREVIEW_TEMPLATES}
                  activeTemplateId={activeTemplateId}
                  onSelectTemplate={setActiveTemplateId}
                  customHtml={customHtml}
                  onChangeCustomHtml={setCustomHtml}
                  sourceKind={sourceKind}
                  onChangeSourceKind={setSourceKind}
                  reloadSignal={reloadSignal}
                />
              )}
            </div>
          )}

          {activeView === 'files' && (
            <FilesView workspace={workspace} loading={wsLoading} error={wsError} />
          )}

          {activeView === 'docs' && <DocsView />}

          {activeView === 'providers' && (
            <ProvidersView onConfigUpdated={(updated) => setConfig(updated)} />
          )}

          {activeView === 'desktop-ext' && (
            <ExtensionsView
              mode="desktop"
              onReportUpdated={handleExtensionReport}
              onOpenPanel={(p) => setOpenPanel(p)}
            />
          )}

          {activeView === 'terminal-ext' && (
            <ExtensionsView mode="terminal" onReportUpdated={handleExtensionReport} />
          )}

          {activeView === 'architecture' && <ArchitectureView />}
        </main>
      </div>

      {openPanel && <DesktopPanelModal panel={openPanel} onClose={() => setOpenPanel(null)} />}
    </div>
  );
}
