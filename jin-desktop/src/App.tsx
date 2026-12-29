import { useCallback, useEffect, useRef, useState } from 'react';
import { Menu } from 'lucide-react';
import { AgentProfileEditorModal } from './components/AgentProfileEditorModal';
import { AgentWorkbench } from './components/AgentWorkbench';
import { ArchitectureView } from './components/ArchitectureView';
import { AskModal } from './components/AskModal';
import { BansosModal } from './components/BansosModal';
import { CheckpointsModal } from './components/CheckpointsModal';
import { CommandPaletteModal } from './components/CommandPaletteModal';
import { ContextModal } from './components/ContextModal';
import { CopyPickerModal } from './components/CopyPickerModal';
import { DesktopPanelModal } from './components/DesktopPanelModal';
import { DiffModal } from './components/DiffModal';
import { DocsView } from './components/DocsView';
import { DoctorModal } from './components/DoctorModal';
import { ExpandedPromptModal } from './components/ExpandedPromptModal';
import { ExtensionsView } from './components/ExtensionsView';
import { FilesView } from './components/FilesView';
import { GitReviewCommitModal } from './components/GitReviewCommitModal';
import { InspectorPanel } from './components/InspectorPanel';
import { LivePreviewPane } from './components/LivePreviewPane';
import { LogsModal } from './components/LogsModal';
import { McpManagerModal } from './components/McpManagerModal';
import { MemoriesModal } from './components/MemoriesModal';
import { PlanApprovalModal } from './components/PlanApprovalModal';
import { ProvidersView } from './components/ProvidersView';
import { ReverseSearchModal } from './components/ReverseSearchModal';
import { Sidebar } from './components/Sidebar';
import { StatsModal } from './components/StatsModal';
import { SubagentManagerModal } from './components/SubagentManagerModal';
import { TemplatesModal } from './components/TemplatesModal';
import { ThemeGalleryModal } from './components/ThemeGalleryModal';
import { PREVIEW_TEMPLATES } from './data/previewTemplates';
import type {
  AgentTurn,
  ApprovalDecision,
  ApprovalPrompt,
  AskPrompt,
  BansosStatusResponse,
  CustomAgentProfile,
  DesktopConfigView,
  DesktopPanelRuntime,
  DesktopToolbarActionRuntime,
  DesktopUiRuntimeConfig,
  GitStatusResponse,
  HostEventEnvelope,
  ImageAttachmentPayload,
  LogLine,
  NavView,
  PlanApprovalPrompt,
  PreviewDevice,
  PreviewMode,
  PreviewSourceKind,
  PromptMode,
  SeparatedExtensionsReport,
  SessionSummary,
  ThemeId,
  ThinkingLevel,
  WorkspaceSummary,
} from './types';
import {
  buildCreateExtensionPrompt,
  cancelAgentTurn,
  checkBridgeHealth,
  compactActiveSession,
  createSession,
  deleteSession,
  exportSessionJson,
  exportSessionMarkdown,
  fetchActiveSession,
  fetchAgentProfiles,
  fetchBansosStatus,
  fetchConfig,
  fetchGitStatus,
  fetchSeparatedExtensions,
  fetchSessions,
  fetchWorkspaceSummary,
  forkSession,
  openSession,
  postPromptHistory,
  renameSession,
  resolveApprovalRequest,
  resolveAskRequest,
  rollbackCheckpoints,
  runBansosAction,
  runShellCommand,
  sendAgentPrompt,
  setWorkspaceRoot,
  subscribeHostEvents,
  toggleSessionPin,
  undoLastTurnBackend,
  updateConfig,
} from './utils/bridge';
import { getStrings, normalizeLanguage, type Language } from './utils/i18n';
import {
  formatPromptWithMode,
  isPromptMode,
  parseAgentSlashArgs,
  parseAskArgs,
  parseBansosSlashArgs,
  parseModelProviderSwitch,
  parseProviderViewArgs,
  parseSubmitPlanArgs,
} from './utils/parity';
import { getThemeDefinition, isValidThemeId } from './utils/themes';
import {
  extractPinnedTurnIds,
  filterSafeDesktopCssVars,
  formatShortTime,
  hydrateSessionTurns,
} from './utils/workbench';

const PINS_STORAGE_KEY = 'jin-desktop-pinned-turns';

export function App() {
  const [activeView, setActiveView] = useState<NavView>('workbench');
  const [theme, setTheme] = useState<ThemeId>(() => {
    try {
      const saved = window.localStorage.getItem('jin-desktop-theme');
      if (isValidThemeId(saved)) return saved;
    } catch {
      // ignore storage failure
    }
    return 'obsidian';
  });
  const [language, setLanguage] = useState<Language>(() => {
    try {
      return normalizeLanguage(window.localStorage.getItem('jin-desktop-lang'));
    } catch {
      return 'en';
    }
  });
  const [previewMode, setPreviewMode] = useState<PreviewMode>('split');
  const [previewDevice, setPreviewDevice] = useState<PreviewDevice>('desktop');
  const [sourceKind, setSourceKind] = useState<PreviewSourceKind>('template');
  const [activeTemplateId, setActiveTemplateId] = useState(PREVIEW_TEMPLATES[0].id);
  const [customHtml, setCustomHtml] = useState(PREVIEW_TEMPLATES[0].html);
  const [reloadSignal, setReloadSignal] = useState(0);
  const [mobileMenuOpen, setMobileMenuOpen] = useState(false);

  // Modal & drawer state
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [themeGalleryOpen, setThemeGalleryOpen] = useState(false);
  const [diffOpen, setDiffOpen] = useState(false);
  const [diffInitialFile, setDiffInitialFile] = useState<string | null>(null);
  const [mcpOpen, setMcpOpen] = useState(false);
  const [subagentsOpen, setSubagentsOpen] = useState(false);
  const [doctorOpen, setDoctorOpen] = useState(false);
  const [templatesOpen, setTemplatesOpen] = useState(false);
  const [inspectorOpen, setInspectorOpen] = useState(false);
  const [searchOpen, setSearchOpen] = useState(false);
  const [searchQuery, setSearchQuery] = useState('');
  const [copyPickerOpen, setCopyPickerOpen] = useState(false);
  const [reverseSearchOpen, setReverseSearchOpen] = useState(false);
  const [reverseSearchHistory, setReverseSearchHistory] = useState<string[]>([]);
  const [historyResetSignal, setHistoryResetSignal] = useState(0);
  const [expandedEditorOpen, setExpandedEditorOpen] = useState(false);
  const [expandedEditorInitial, setExpandedEditorInitial] = useState('');
  const [externalDraft, setExternalDraft] = useState<string | null>(null);
  const [contextOpen, setContextOpen] = useState(false);
  const [statsOpen, setStatsOpen] = useState(false);
  const [memoriesOpen, setMemoriesOpen] = useState(false);
  const [memoriesQuery, setMemoriesQuery] = useState('');
  const [logsOpen, setLogsOpen] = useState(false);
  const [logsLimit, setLogsLimit] = useState(120);
  const [checkpointsOpen, setCheckpointsOpen] = useState(false);
  const [reviewCommitOpen, setReviewCommitOpen] = useState(false);
  const [reviewCommitTab, setReviewCommitTab] = useState<'review' | 'commit'>('review');
  const [agentEditorOpen, setAgentEditorOpen] = useState(false);
  const [bansosOpen, setBansosOpen] = useState(false);
  const [bansosStatus, setBansosStatus] = useState<BansosStatusResponse | null>(null);
  const [askPrompt, setAskPrompt] = useState<AskPrompt | null>(null);
  const [planPrompt, setPlanPrompt] = useState<PlanApprovalPrompt | null>(null);
  const [scrollToTurnId, setScrollToTurnId] = useState<string | null>(null);
  const [scrollToLatestSignal, setScrollToLatestSignal] = useState(0);
  const [openSessionsSignal, setOpenSessionsSignal] = useState(0);
  const [mcpAutoTestSignal, setMcpAutoTestSignal] = useState(0);
  const [focusToolsSignal, setFocusToolsSignal] = useState(0);
  const [providerTargetId, setProviderTargetId] = useState<string | null>(null);
  const [openCustomProviderSignal, setOpenCustomProviderSignal] = useState(0);
  const [activeAgent, setActiveAgent] = useState<CustomAgentProfile | null>(null);
  const [promptMode, setPromptMode] = useState<PromptMode>('default');
  const [showToolCards, setShowToolCards] = useState(true);
  const [focusMode, setFocusMode] = useState(false);
  const [denseMode, setDenseMode] = useState(() => {
    try {
      return window.localStorage.getItem('jin-desktop-density') === 'compact';
    } catch {
      return false;
    }
  });
  const [bellEnabled, setBellEnabled] = useState(() => {
    try {
      return window.localStorage.getItem('jin-desktop-bell') === 'true';
    } catch {
      return false;
    }
  });
  const [queuedPrompts, setQueuedPrompts] = useState<
    Array<{ prompt: string; attachments?: ImageAttachmentPayload[] }>
  >([]);
  const [clientLogs, setClientLogs] = useState<LogLine[]>([]);

  const [pinnedTurnIds, setPinnedTurnIds] = useState<string[]>(() => {
    try {
      const raw = window.localStorage.getItem(PINS_STORAGE_KEY);
      if (raw) {
        const parsed = JSON.parse(raw);
        if (Array.isArray(parsed)) return parsed.filter((x) => typeof x === 'string');
      }
    } catch {
      // ignore
    }
    return [];
  });

  const [workspace, setWorkspace] = useState<WorkspaceSummary | null>(null);
  const [wsLoading, setWsLoading] = useState(false);
  const [wsError, setWsError] = useState<string | null>(null);
  const [gitStatus, setGitStatus] = useState<GitStatusResponse | null>(null);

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
  const sseCleanupRef = useRef<(() => void) | null>(null);

  const themeDef = getThemeDefinition(theme);

  useEffect(() => {
    const html = document.documentElement;
    html.setAttribute('data-theme', theme);
    if (themeDef.isDark) {
      html.classList.add('dark');
    } else {
      html.classList.remove('dark');
    }
    try {
      window.localStorage.setItem('jin-desktop-theme', theme);
    } catch {
      // ignore
    }
  }, [theme, themeDef.isDark]);

  useEffect(() => {
    try {
      window.localStorage.setItem('jin-desktop-lang', language);
    } catch {
      // ignore
    }
  }, [language]);

  useEffect(() => {
    document.documentElement.setAttribute('data-density', denseMode ? 'compact' : 'comfortable');
    try {
      window.localStorage.setItem('jin-desktop-density', denseMode ? 'compact' : 'comfortable');
    } catch {
      // ignore
    }
  }, [denseMode]);

  useEffect(() => {
    try {
      window.localStorage.setItem('jin-desktop-bell', bellEnabled ? 'true' : 'false');
    } catch {
      // ignore
    }
  }, [bellEnabled]);

  const appendClientLog = useCallback((level: 'info' | 'warn' | 'error', message: string) => {
    setClientLogs((prev) => [
      ...prev.slice(-99),
      { timestamp: new Date().toISOString(), level, source: 'desktop-ui', message },
    ]);
  }, []);

  useEffect(() => {
    try {
      window.localStorage.setItem(PINS_STORAGE_KEY, JSON.stringify(pinnedTurnIds));
    } catch {
      // ignore
    }
  }, [pinnedTurnIds]);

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
    if (
      desktopUi.accentColor &&
      /^#[0-9a-fA-F]{3,8}$/.test(desktopUi.accentColor) &&
      !safe['--jin-accent']
    ) {
      style.setProperty('--jin-accent', desktopUi.accentColor);
      nextKeys.push('--jin-accent');
    }
    appliedCssKeysRef.current = nextKeys;
  }, [desktopUi]);

  const refreshSessionsAndConfig = useCallback(async () => {
    try {
      const shouldHydrateSession = !streamingTurnIdRef.current;
      const [cfg, list, gs, activeSess] = await Promise.all([
        fetchConfig(),
        fetchSessions(),
        fetchGitStatus().catch(() => null),
        shouldHydrateSession ? fetchActiveSession().catch(() => null) : Promise.resolve(null),
      ]);
      setConfig(cfg);
      setSessions(list);
      if (gs) setGitStatus(gs);
      if (activeSess && !streamingTurnIdRef.current) {
        const hydrated = hydrateSessionTurns(activeSess.messages);
        setTurns(hydrated);
        setPinnedTurnIds(extractPinnedTurnIds(hydrated));
      }
    } catch {
      // keep existing state intact
    }
  }, []);

  const handleExtensionReport = useCallback((report: SeparatedExtensionsReport) => {
    setDesktopUi(report.desktopUi);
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
            if (bellEnabled) {
              try {
                const ctx = new AudioContext();
                const osc = ctx.createOscillator();
                const gain = ctx.createGain();
                osc.connect(gain);
                gain.connect(ctx.destination);
                osc.frequency.value = 660;
                gain.gain.value = 0.06;
                osc.start();
                osc.stop(ctx.currentTime + 0.14);
              } catch {
                // audio blocked
              }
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
        case 'ask_requested': {
          const choices = Array.isArray(env.payload.choices)
            ? env.payload.choices.map(String)
            : [];
          setAskPrompt({
            id: String(env.payload.id ?? `ask-${Date.now()}`),
            question: String(env.payload.question ?? ''),
            options: choices,
            allowCustom: true,
            sync: true,
          });
          break;
        }
        case 'ask_resolved': {
          const targetId = String(env.payload.id ?? '');
          setAskPrompt((prev) => (prev && prev.id === targetId ? null : prev));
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
            if (tool === 'submit_plan') {
              const parsed = parseSubmitPlanArgs(args);
              if (parsed) {
                setPlanPrompt({ id: callId || `plan-${Date.now()}`, ...parsed });
              }
            } else if (tool === 'ask') {
              const parsed = parseAskArgs(args);
              if (parsed) {
                setAskPrompt((prev) =>
                  prev?.sync ? prev : { id: callId || `ask-${Date.now()}`, ...parsed, sync: false },
                );
              }
            }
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
                t.id === id ? { ...t, text: t.text || response, streaming: false } : t,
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

  // Check /healthz first so offline preview avoids spamming 503 console errors,
  // while booting 100% of live Rust API + SSE streams immediately when bridge is running.
  const bootstrapBridge = useCallback(async () => {
    const health = await checkBridgeHealth();
    if (!health.bridge) {
      setConnected(false);
      setWsLoading(false);
      if (sseCleanupRef.current) {
        sseCleanupRef.current();
        sseCleanupRef.current = null;
      }
      return;
    }
    setConnected(true);
    setWsLoading(true);
    setWsError(null);

    if (sseCleanupRef.current) {
      sseCleanupRef.current();
    }
    sseCleanupRef.current = subscribeHostEvents(handleHostEvent, setConnected);

    try {
      const [ws, cfg, sessList, activeSess, extReport, gs, bansos, profiles] = await Promise.all([
        fetchWorkspaceSummary().catch((err) => {
          setWsError(String(err));
          return null;
        }),
        fetchConfig().catch(() => null),
        fetchSessions().catch(() => []),
        fetchActiveSession().catch(() => null),
        fetchSeparatedExtensions().catch(() => null),
        fetchGitStatus().catch(() => null),
        fetchBansosStatus().catch(() => null),
        fetchAgentProfiles().catch(() => []),
      ]);
      if (ws) setWorkspace(ws);
      if (cfg) {
        setConfig(cfg);
        if (cfg.theme && isValidThemeId(cfg.theme)) {
          setTheme(cfg.theme);
        }
        if (cfg.language === 'es' || cfg.language === 'en') {
          setLanguage(cfg.language);
        }
        if (typeof cfg.bellEnabled === 'boolean') {
          setBellEnabled(cfg.bellEnabled);
        }
        if (typeof cfg.compactMode === 'boolean') {
          setDenseMode(cfg.compactMode);
        }
        if (cfg.activeAgent) {
          const matched = profiles.find((p) => p.id === cfg.activeAgent);
          if (matched) setActiveAgent(matched);
        }
      }
      setSessions(sessList);
      if (activeSess) {
        const hydrated = hydrateSessionTurns(activeSess.messages);
        setTurns(hydrated);
        setPinnedTurnIds(extractPinnedTurnIds(hydrated));
      }
      if (extReport) setDesktopUi(extReport.desktopUi);
      if (gs) setGitStatus(gs);
      setBansosStatus(bansos);
    } finally {
      setWsLoading(false);
    }
  }, [handleHostEvent]);

  useEffect(() => {
    void bootstrapBridge();
    return () => {
      if (sseCleanupRef.current) {
        sseCleanupRef.current();
        sseCleanupRef.current = null;
      }
    };
  }, [bootstrapBridge]);

  const openDiffModal = useCallback((filePath?: string) => {
    setDiffInitialFile(filePath ?? null);
    setDiffOpen(true);
  }, []);

  const handleChangeTheme = useCallback(
    (nextTheme: ThemeId) => {
      setTheme(nextTheme);
      if (connected) {
        void updateConfig({ theme: nextTheme })
          .then((updated) => setConfig(updated))
          .catch(() => undefined);
      }
    },
    [connected],
  );

  const handleSetLanguage = useCallback(
    (nextLang: Language) => {
      setLanguage(nextLang);
      if (connected) {
        void updateConfig({ language: nextLang })
          .then((updated) => setConfig(updated))
          .catch(() => undefined);
      }
    },
    [connected],
  );

  const handleToggleLanguage = useCallback(() => {
    handleSetLanguage(language === 'en' ? 'es' : 'en');
  }, [handleSetLanguage, language]);

  const handleToggleDensity = useCallback(() => {
    const next = !denseMode;
    setDenseMode(next);
    if (connected) {
      void updateConfig({ compactMode: next })
        .then((updated) => setConfig(updated))
        .catch(() => undefined);
    }
  }, [connected, denseMode]);

  const handleToggleBell = useCallback(() => {
    const next = !bellEnabled;
    setBellEnabled(next);
    if (connected) {
      void updateConfig({ bellEnabled: next })
        .then((updated) => setConfig(updated))
        .catch(() => undefined);
    }
  }, [connected, bellEnabled]);

  const handleSelectAgent = useCallback(
    (profile: CustomAgentProfile | null) => {
      setActiveAgent(profile);
      if (connected) {
        void updateConfig({ activeAgent: profile ? profile.id : '' })
          .then((updated) => setConfig(updated))
          .catch((err) => setErrorBanner(err instanceof Error ? err.message : String(err)));
      }
    },
    [connected],
  );

  const handleTogglePin = useCallback(
    (turnId: string) => {
      setPinnedTurnIds((prev) =>
        prev.includes(turnId) ? prev.filter((id) => id !== turnId) : [...prev, turnId],
      );
      if (connected) {
        void toggleSessionPin(turnId)
          .then((res) => {
            setPinnedTurnIds(res.pinnedIds);
          })
          .catch((err) => setErrorBanner(err instanceof Error ? err.message : String(err)));
      }
    },
    [connected],
  );

  const handleChangeThinking = useCallback(async (level: ThinkingLevel) => {
    try {
      const updated = await updateConfig({ thinkingLevel: level });
      setConfig(updated);
    } catch (err) {
      setErrorBanner(err instanceof Error ? err.message : String(err));
    }
  }, []);

  const handleSubmitPrompt = async (
    prompt: string,
    attachments: ImageAttachmentPayload[] = [],
  ) => {
    setErrorBanner(null);
    if (!connected) {
      setErrorBanner(
        language === 'es'
          ? 'El demonio puente Rust está desconectado. Inicia jin-desktop-bridge para ejecutar prompts con jin-core.'
          : 'Rust bridge daemon is offline. Start jin-desktop-bridge to run prompts against jin-core.',
      );
      return;
    }
    const now = formatShortTime(new Date().toISOString());
    const pendingAssistantId = `stream-${Date.now()}`;
    streamingTurnIdRef.current = pendingAssistantId;
    setTurns((prev) => [
      ...prev,
      {
        id: `u-${Date.now()}`,
        role: 'user',
        timestamp: now,
        text: prompt,
        attachments: attachments.length > 0 ? attachments : undefined,
      },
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
    const formattedPrompt = formatPromptWithMode(prompt, promptMode);
    const wirePrompt = activeAgent
      ? `[agent:${activeAgent.id}]\n${formattedPrompt}`
      : formattedPrompt;
    try {
      await sendAgentPrompt(wirePrompt, attachments);
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      setErrorBanner(msg);
      appendClientLog('error', msg);
      setTurns((prev) =>
        prev.map((t) =>
          t.id === pendingAssistantId ? { ...t, text: msg, error: true, streaming: false } : t,
        ),
      );
      streamingTurnIdRef.current = null;
    }
  };

  // Auto-dispatch queued prompt once active turn finishes
  useEffect(() => {
    if (!turnRunning && queuedPrompts.length > 0 && connected) {
      const [next, ...rest] = queuedPrompts;
      setQueuedPrompts(rest);
      void handleSubmitPrompt(next.prompt, next.attachments ?? []);
    }
  }, [turnRunning, queuedPrompts, connected]);

  const handleRunShell = async (cmd: string) => {
    const clean = cmd.trim();
    if (!clean) return;
    const now = formatShortTime(new Date().toISOString());
    if (!connected) {
      setTurns((prev) => [
        ...prev,
        {
          id: `sh-${Date.now()}`,
          role: 'system',
          timestamp: now,
          text:
            language === 'es'
              ? `$ ${clean}\nDemonio puente Rust desconectado — inicia jin-desktop-bridge para ejecutar comandos de shell.`
              : `$ ${clean}\nRust bridge daemon offline — start jin-desktop-bridge to execute shell commands.`,
          error: true,
        },
      ]);
      return;
    }
    appendClientLog('info', `shell: ${clean}`);
    try {
      const res = await runShellCommand(clean);
      const body = [res.stdout.trim(), res.stderr.trim()].filter(Boolean).join('\n');
      setTurns((prev) => [
        ...prev,
        {
          id: `sh-${Date.now()}`,
          role: 'system',
          timestamp: now,
          text: `$ ${res.command}  (exit ${res.exitCode}, ${res.durationMs}ms)\n${body || '(no output)'}`,
          error: res.exitCode !== 0,
        },
      ]);
    } catch (err) {
      setErrorBanner(err instanceof Error ? err.message : String(err));
    }
  };

  const handleUndoLastTurn = async () => {
    if (connected) {
      try {
        const res = await undoLastTurnBackend();
        const hydrated = hydrateSessionTurns(res.session.messages);
        setTurns(hydrated);
        setPinnedTurnIds(extractPinnedTurnIds(hydrated));
        await refreshSessionsAndConfig();
        if (res.restoredFiles > 0) {
          setErrorBanner(
            language === 'es'
              ? `Turno deshecho y ${res.restoredFiles} archivo(s) restaurado(s).`
              : `Undid last turn and restored ${res.restoredFiles} file(s).`,
          );
          setReloadSignal((n) => n + 1);
        }
        return;
      } catch (err) {
        setErrorBanner(err instanceof Error ? err.message : String(err));
        return;
      }
    }
    setTurns((prev) => {
      if (prev.length === 0) return prev;
      const last = prev[prev.length - 1];
      if (last.role === 'assistant' && prev.length >= 2 && prev[prev.length - 2].role === 'user') {
        return prev.slice(0, -2);
      }
      return prev.slice(0, -1);
    });
    setErrorBanner(
      language === 'es'
        ? 'Turno quitado solo localmente (puente sin conexión).'
        : 'Removed turn locally only (bridge offline).',
    );
  };

  const handleRetryLastTurn = async () => {
    const lastUser = [...turns].reverse().find((t) => t.role === 'user');
    if (!lastUser) return;
    await handleUndoLastTurn();
    void handleSubmitPrompt(lastUser.text, lastUser.attachments ?? []);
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
      const hydrated = hydrateSessionTurns(sess.messages);
      setTurns(hydrated);
      setPinnedTurnIds(extractPinnedTurnIds(hydrated));
      await refreshSessionsAndConfig();
    } catch (err) {
      setErrorBanner(String(err));
    }
  };

  const handleOpenSession = async (id: string) => {
    try {
      const sess = await openSession(id);
      const hydrated = hydrateSessionTurns(sess.messages);
      setTurns(hydrated);
      setPinnedTurnIds(extractPinnedTurnIds(hydrated));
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

  const handleForkSession = async (id: string, name?: string) => {
    try {
      const forked = await forkSession(id, name);
      const hydrated = hydrateSessionTurns(forked.messages);
      setTurns(hydrated);
      setPinnedTurnIds(extractPinnedTurnIds(hydrated));
      await refreshSessionsAndConfig();
    } catch (err) {
      setErrorBanner(String(err));
    }
  };

  const handleDeleteSession = async (id: string) => {
    try {
      await deleteSession(id);
      const active = await fetchActiveSession();
      const hydrated = hydrateSessionTurns(active.messages);
      setTurns(hydrated);
      setPinnedTurnIds(extractPinnedTurnIds(hydrated));
      await refreshSessionsAndConfig();
    } catch (err) {
      setErrorBanner(String(err));
    }
  };

  const handleExportSession = async (id: string, format: 'md' | 'json' = 'md') => {
    try {
      const payload =
        format === 'json' ? await exportSessionJson(id) : await exportSessionMarkdown(id);
      const mime = format === 'json' ? 'application/json;charset=utf-8' : 'text/markdown;charset=utf-8';
      const blob = new Blob([payload], { type: mime });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = `jin-session-${id.slice(0, 8)}.${format}`;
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
      const hydrated = hydrateSessionTurns(active.messages);
      setTurns(hydrated);
      setPinnedTurnIds(extractPinnedTurnIds(hydrated));
      setErrorBanner(
        language === 'es'
          ? `Contexto compactado: ${res.originalTokens} -> ${res.compactedTokens} tokens.`
          : `Compacted context: ${res.originalTokens} -> ${res.compactedTokens} tokens.`,
      );
      setConfig((prev) => (prev ? { ...prev, contextTokens: res.compactedTokens } : prev));
    } catch (err) {
      setErrorBanner(String(err));
    }
  };

  const handleRollbackCheckpoint = async (steps = 1) => {
    try {
      const rolled = await rollbackCheckpoints(steps);
      await refreshSessionsAndConfig();
      setReloadSignal((n) => n + 1);
      setErrorBanner(
        rolled.length > 0
          ? language === 'es'
            ? `Se revirtieron ${rolled.length} punto(s) de control.`
            : `Rolled back ${rolled.length} checkpoint(s).`
          : language === 'es'
            ? 'No había puntos de control para revertir.'
            : 'No checkpoints available to roll back.',
      );
    } catch (err) {
      setErrorBanner(String(err));
    }
  };

  const handleRunSlashCommand = useCallback(
    (cmdId: string, args: string) => {
      switch (cmdId) {
        case 'diff':
          openDiffModal();
          break;
        case 'review':
          setReviewCommitTab('review');
          setReviewCommitOpen(true);
          break;
        case 'commit':
          setReviewCommitTab('commit');
          setReviewCommitOpen(true);
          break;
        case 'run':
          if (args.trim()) void handleRunShell(args.trim());
          else
            setErrorBanner(
              language === 'es'
                ? 'Uso: /run <comando de shell>  (o !<comando>)'
                : 'Usage: /run <shell command>  (or !<cmd>)',
            );
          break;
        case 'cd':
          if (args.trim() && connected) {
            void setWorkspaceRoot(args.trim())
              .then(() => refreshSessionsAndConfig())
              .catch((e) => setErrorBanner(String(e)));
          } else {
            setErrorBanner(
              language === 'es'
                ? 'Uso: /cd <ruta> (requiere puente activo)'
                : 'Usage: /cd <path> (requires active bridge)',
            );
          }
          break;
        case 'checkpoints':
          setCheckpointsOpen(true);
          break;
        case 'context':
          setContextOpen(true);
          break;
        case 'mode':
          if (isPromptMode(args.trim().toLowerCase())) {
            setPromptMode(args.trim().toLowerCase() as PromptMode);
          } else {
            setErrorBanner(
              language === 'es'
                ? 'Uso: /mode default|chat|code|plan|review'
                : 'Usage: /mode default|chat|code|plan|review',
            );
          }
          break;
        case 'thinking': {
          const lv = args.trim().toLowerCase();
          if (lv === 'off' || lv === 'low' || lv === 'medium' || lv === 'high') {
            void handleChangeThinking(lv);
          } else {
            const order: ThinkingLevel[] = ['off', 'low', 'medium', 'high'];
            const next = order[(order.indexOf(config?.thinkingLevel ?? 'medium') + 1) % order.length];
            void handleChangeThinking(next);
          }
          break;
        }
        case 'memories':
          setMemoriesQuery(args.trim());
          setMemoriesOpen(true);
          break;
        case 'stats':
        case 'cost':
          setStatsOpen(true);
          break;
        case 'logs': {
          const parsedLimit = Number.parseInt(args.trim(), 10);
          setLogsLimit(Number.isFinite(parsedLimit) && parsedLimit > 0 ? Math.min(parsedLimit, 500) : 120);
          setLogsOpen(true);
          break;
        }
        case 'queue':
          if (args.trim().toLowerCase() === 'clear') setQueuedPrompts([]);
          else
            setErrorBanner(
              language === 'es'
                ? `${queuedPrompts.length} prompt(s) en cola. Usa /queue clear para vaciar.`
                : `${queuedPrompts.length} prompt(s) queued. Use /queue clear to empty.`,
            );
          break;
        case 'tools':
          if (args.trim().toLowerCase() === 'manage') {
            setActiveView('desktop-ext');
            setFocusToolsSignal((n) => n + 1);
          } else {
            setShowToolCards((v) => !v);
          }
          break;
        case 'undo':
          void handleUndoLastTurn();
          break;
        case 'retry':
          void handleRetryLastTurn();
          break;
        case 'copy':
          setCopyPickerOpen(true);
          break;
        case 'edit-prompt':
          setExpandedEditorInitial('');
          setExpandedEditorOpen(true);
          break;
        case 'pin': {
          if (connected) {
            void toggleSessionPin(undefined)
              .then((res) => {
                setPinnedTurnIds(res.pinnedIds);
                setErrorBanner(
                  res.pinned
                    ? language === 'es'
                      ? 'Último mensaje fijado en la sesión.'
                      : 'Pinned last assistant reply.'
                    : language === 'es'
                      ? 'Mensaje desfijado.'
                      : 'Unpinned message.',
                );
              })
              .catch((err) => setErrorBanner(err instanceof Error ? err.message : String(err)));
          } else {
            const lastAsst = [...turns].reverse().find((t) => t.role === 'assistant');
            if (lastAsst) handleTogglePin(lastAsst.id);
          }
          break;
        }
        case 'latest':
          setSearchOpen(false);
          setActiveView('workbench');
          setScrollToLatestSignal((n) => n + 1);
          break;
        case 'focus':
          setFocusMode((v) => !v);
          break;
        case 'density':
          handleToggleDensity();
          break;
        case 'bell':
          handleToggleBell();
          break;
        case 'doctor':
          setDoctorOpen(true);
          break;
        case 'templates':
          setTemplatesOpen(true);
          break;
        case 'agents':
          setSubagentsOpen(true);
          break;
        case 'agent': {
          const parsedAgent = parseAgentSlashArgs(args);
          if (parsedAgent.action === 'new' || parsedAgent.action === 'open') {
            setAgentEditorOpen(true);
            break;
          }
          const loadProfiles = async (): Promise<CustomAgentProfile[]> => {
            if (connected) {
              try {
                return await fetchAgentProfiles();
              } catch {
                // fallback to localStorage
              }
            }
            try {
              const raw = window.localStorage.getItem('jin-desktop-custom-agents');
              if (raw) {
                const parsed = JSON.parse(raw);
                if (Array.isArray(parsed)) return parsed;
              }
            } catch {
              // ignore
            }
            return [];
          };
          if (parsedAgent.action === 'list') {
            void loadProfiles().then((profiles) => {
              const now = formatShortTime(new Date().toISOString());
              const text =
                profiles.length === 0
                  ? language === 'es'
                    ? 'No hay perfiles de agente personalizados guardados. Usa `/agent new` para crear uno.'
                    : 'No custom agent profiles saved. Use `/agent new` to create one.'
                  : profiles
                      .map(
                        (p) =>
                          `- \`${p.id}\` (${p.name})${activeAgent?.id === p.id ? ' [active]' : ''}${p.description ? ` — ${p.description}` : ''}`,
                      )
                      .join('\n');
              setActiveView('workbench');
              setTurns((prev) => [
                ...prev,
                { id: `agent-list-${Date.now()}`, role: 'system', timestamp: now, text },
              ]);
            });
            break;
          }
          if (parsedAgent.action === 'use') {
            if (!parsedAgent.agentId) {
              handleSelectAgent(null);
              setErrorBanner(
                language === 'es'
                  ? 'Agente cambiado al perfil por defecto.'
                  : 'Switched back to default agent.',
              );
            } else {
              const targetId = parsedAgent.agentId.toLowerCase();
              void loadProfiles().then((profiles) => {
                const match = profiles.find(
                  (p) => p.id.toLowerCase() === targetId || p.name.toLowerCase() === targetId,
                );
                if (!match) {
                  setErrorBanner(
                    language === 'es'
                      ? `Perfil de agente no encontrado: ${parsedAgent.agentId}`
                      : `Agent profile not found: ${parsedAgent.agentId}`,
                  );
                  return;
                }
                handleSelectAgent(match);
                setErrorBanner(
                  language === 'es' ? `Agente activo: ${match.name}` : `Active agent: ${match.name}`,
                );
              });
            }
          }
          break;
        }
        case 'mcp':
          if (args.trim().toLowerCase() === 'test') {
            setMcpAutoTestSignal((n) => n + 1);
          }
          setMcpOpen(true);
          break;
        case 'tokens':
        case 'sidebar':
          setInspectorOpen((v) => !v);
          break;
        case 'pins':
          setActiveView('workbench');
          setInspectorOpen(true);
          break;
        case 'search':
          setActiveView('workbench');
          setSearchQuery(args.trim());
          setSearchOpen(true);
          break;
        case 'clear':
          setTurns([]);
          break;
        case 'compact':
          void handleCompactSession();
          break;
        case 'rollback': {
          const n = Math.max(1, parseInt(args.trim(), 10) || 1);
          void handleRollbackCheckpoint(n);
          break;
        }
        case 'export':
          if (config?.activeSessionId) {
            const fmt = args.trim().toLowerCase() === 'json' ? 'json' : 'md';
            void handleExportSession(config.activeSessionId, fmt);
          }
          break;
        case 'new':
          void handleCreateSession(args.trim() || undefined);
          break;
        case 'resume':
          if (args.trim()) {
            void handleOpenSession(args.trim());
          } else {
            const target = sessions.find((s) => s.id !== config?.activeSessionId) ?? sessions[0];
            if (target) {
              void handleOpenSession(target.id);
            } else {
              setActiveView('workbench');
              setOpenSessionsSignal((n) => n + 1);
            }
          }
          break;
        case 'fork':
          if (config?.activeSessionId) {
            void handleForkSession(config.activeSessionId, args.trim() || undefined);
          }
          break;
        case 'rename':
          if (config?.activeSessionId && args.trim()) void handleRenameSession(config.activeSessionId, args.trim());
          break;
        case 'delete':
          if (args.trim()) void handleDeleteSession(args.trim());
          break;
        case 'save':
          setErrorBanner(
            language === 'es'
              ? 'La sesión activa se guarda automáticamente en disco.'
              : 'Active session is automatically persisted on disk.',
          );
          break;
        case 'tree':
        case 'sessions':
          if (cmdId === 'sessions' && args.trim()) {
            void handleOpenSession(args.trim());
          } else {
            setActiveView('workbench');
            setPreviewMode((m) => (m === 'expanded' ? 'split' : m));
            setOpenSessionsSignal((n) => n + 1);
          }
          break;
        case 'model':
        case 'provider': {
          const pv = parseProviderViewArgs(cmdId, args);
          if (pv.openCustom) {
            setProviderTargetId(null);
            setOpenCustomProviderSignal((n) => n + 1);
            setActiveView('providers');
            break;
          }
          const parsed = parseModelProviderSwitch(cmdId, args);
          if (!parsed) {
            setProviderTargetId(null);
            setActiveView('providers');
            break;
          }
          if (!connected) {
            setErrorBanner(
              language === 'es'
                ? 'Inicia jin-desktop-bridge para cambiar modelo o proveedor directamente.'
                : 'Start jin-desktop-bridge to switch model or provider directly.',
            );
            setProviderTargetId(parsed.kind === 'provider' ? parsed.value : null);
            setActiveView('providers');
            break;
          }
          void updateConfig(parsed.patch)
            .then((updated) => {
              setConfig(updated);
              setErrorBanner(
                parsed.kind === 'model'
                  ? language === 'es'
                    ? `Modelo actualizado a ${updated.defaultModel}.`
                    : `Switched model to ${updated.defaultModel}.`
                  : language === 'es'
                    ? `Proveedor actualizado a ${updated.defaultProvider}.`
                    : `Switched provider to ${updated.defaultProvider}.`,
              );
            })
            .catch((err) => setErrorBanner(err instanceof Error ? err.message : String(err)));
          break;
        }
        case 'models':
        case 'login': {
          const pv = parseProviderViewArgs(cmdId, args);
          setProviderTargetId(pv.providerId ?? null);
          setActiveView('providers');
          break;
        }
        case 'bansos': {
          const bansosCmd = parseBansosSlashArgs(args);
          if (!bansosCmd) {
            setBansosOpen(true);
            break;
          }
          if (!connected) {
            setErrorBanner(
              language === 'es'
                ? 'Inicia jin-desktop-bridge para ejecutar subcomandos de /bansos.'
                : 'Start jin-desktop-bridge to execute /bansos subcommands.',
            );
            setBansosOpen(true);
            break;
          }
          void runBansosAction(bansosCmd)
            .then((res) => {
              setBansosStatus(res.status);
              setErrorBanner(res.message);
            })
            .catch((err) => setErrorBanner(err instanceof Error ? err.message : String(err)));
          break;
        }
        case 'preview':
          setActiveView('workbench');
          if (args === 'expand') setPreviewMode('expanded');
          else if (args === 'hide') setPreviewMode('hidden');
          else if (args === 'split') setPreviewMode('split');
          else setPreviewMode((m) => (m === 'expanded' ? 'split' : 'expanded'));
          break;
        case 'theme':
          if (args && isValidThemeId(args.trim())) {
            handleChangeTheme(args.trim() as ThemeId);
          } else {
            setThemeGalleryOpen(true);
          }
          break;
        case 'lang':
          if (args === 'es' || args === 'en') handleSetLanguage(args);
          else handleToggleLanguage();
          break;
        case 'files':
          setActiveView('files');
          break;
        case 'docs':
          setActiveView('docs');
          break;
        case 'ext': {
          const trimmedExt = args.trim();
          const lowerExt = trimmedExt.toLowerCase();
          if (lowerExt === 'refresh' || lowerExt === 'reload') {
            if (connected) {
              void fetchSeparatedExtensions()
                .then((rep) => {
                  setDesktopUi(rep.desktopUi);
                  setErrorBanner(
                    language === 'es'
                      ? 'Extensiones recargadas correctamente.'
                      : 'Reloaded desktop and terminal extensions.',
                  );
                })
                .catch((err) => setErrorBanner(err instanceof Error ? err.message : String(err)));
            } else {
              setActiveView('desktop-ext');
            }
          } else if (lowerExt.startsWith('panel ')) {
            const target = trimmedExt.slice('panel '.length).trim().toLowerCase();
            const found = desktopUi.dockPanels.find(
              (p) => p.id.toLowerCase() === target || p.title.toLowerCase() === target,
            );
            if (found) setOpenPanel(found);
            else setActiveView('desktop-ext');
          } else {
            setActiveView('desktop-ext');
          }
          break;
        }
        case 'create': {
          const trimmed = args.trim();
          if (trimmed.toLowerCase().startsWith('extension ')) {
            const extPrompt = trimmed.slice('extension '.length).trim();
            if (!extPrompt) {
              setActiveView('desktop-ext');
              break;
            }
            if (!connected) {
              setErrorBanner(
                language === 'es'
                  ? 'Inicia jin-desktop-bridge para ejecutar /create extension.'
                  : 'Start jin-desktop-bridge to run /create extension.',
              );
              break;
            }
            void buildCreateExtensionPrompt(extPrompt, !turnRunning)
              .then((res) => {
                setActiveView('workbench');
                if (turnRunning) {
                  setQueuedPrompts((prev) => [...prev, { prompt: res.fullPrompt }]);
                  setErrorBanner(
                    language === 'es'
                      ? 'Prompt de creación de extensión añadido a la cola.'
                      : 'Extension creation prompt queued.',
                  );
                } else {
                  const now = formatShortTime(new Date().toISOString());
                  setTurns((prev) => [
                    ...prev,
                    { id: `u-ext-${Date.now()}`, role: 'user', timestamp: now, text: `/create extension ${extPrompt}` },
                  ]);
                  setErrorBanner(null);
                  appendClientLog('info', `create extension in ${res.extensionsDir}`);
                }
              })
              .catch((err) => setErrorBanner(err instanceof Error ? err.message : String(err)));
          } else {
            setActiveView('desktop-ext');
          }
          break;
        }
        case 'help':
          setPaletteOpen(true);
          break;
        case 'quit':
        case 'exit':
          setErrorBanner(
            language === 'es'
              ? 'Jin Desktop se ejecuta en ventana/navegador. Para salir, cierra la pestaña o la ventana.'
              : 'Jin Desktop is running in a window/browser. To exit, close this tab or window.',
          );
          break;
        case 'touchbar':
        case 'transparent':
        case 'ascii':
          setErrorBanner(
            language === 'es'
              ? `/${cmdId} es una opción exclusiva de terminal (TTY). En escritorio puedes personalizar /theme y /density.`
              : `/${cmdId} is a terminal-only (TTY) display setting. Use /theme and /density in Desktop.`,
          );
          break;
        default: {
          const panelHit = desktopUi.dockPanels.find(
            (p) => p.id.toLowerCase() === cmdId || p.title.toLowerCase() === cmdId,
          );
          if (panelHit) {
            setOpenPanel(panelHit);
            break;
          }
          setErrorBanner(
            language === 'es'
              ? `Comando desconocido: /${cmdId}. Usa /help para ver la lista de comandos disponibles.`
              : `Unknown command: /${cmdId}. Use /help to see available commands.`,
          );
          break;
        }
      }
    },
    [
      openDiffModal,
      config?.activeSessionId,
      config?.thinkingLevel,
      sessions,
      desktopUi.dockPanels,
      handleChangeTheme,
      handleSetLanguage,
      handleToggleLanguage,
      handleToggleDensity,
      handleToggleBell,
      handleSelectAgent,
      handleChangeThinking,
      activeAgent?.id,
      connected,
      language,
      turnRunning,
      appendClientLog,
      turns,
      queuedPrompts.length,
      handleTogglePin,
      refreshSessionsAndConfig,
    ],
  );

  // Global keyboard shortcuts
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const mod = e.ctrlKey || e.metaKey;
      const key = e.key.toLowerCase();

      if (mod && e.shiftKey && key === 'p') {
        e.preventDefault();
        setActiveView('workbench');
        setPreviewMode((m) => (m === 'expanded' ? 'split' : 'expanded'));
      } else if (mod && e.shiftKey && key === 'd') {
        e.preventDefault();
        setDoctorOpen((v) => !v);
      } else if (mod && e.shiftKey && key === 'f') {
        e.preventDefault();
        setFocusMode((v) => !v);
      } else if (mod && (key === 'k' || (key === 'p' && !e.shiftKey))) {
        e.preventDefault();
        setPaletteOpen((v) => !v);
      } else if (mod && key === 'd') {
        e.preventDefault();
        setDiffOpen((v) => !v);
      } else if (mod && key === 'i') {
        e.preventDefault();
        setActiveView('workbench');
        setInspectorOpen((v) => !v);
      } else if (mod && key === 'f' && activeView === 'workbench') {
        e.preventDefault();
        setSearchOpen(true);
      } else if (mod && key === 't') {
        e.preventDefault();
        setTemplatesOpen((v) => !v);
      } else if (mod && key === 's') {
        e.preventDefault();
        setActiveView('workbench');
        setPreviewMode((m) => (m === 'expanded' ? 'split' : m));
        setOpenSessionsSignal((n) => n + 1);
      } else if (mod && key === 'l') {
        e.preventDefault();
        if (!turnRunning) setTurns([]);
      } else if (e.key === 'Escape') {
        setPaletteOpen(false);
        setThemeGalleryOpen(false);
        setDiffOpen(false);
        setMcpOpen(false);
        setSubagentsOpen(false);
        setDoctorOpen(false);
        setTemplatesOpen(false);
        setSearchOpen(false);
        setCopyPickerOpen(false);
        setReverseSearchOpen(false);
        setExpandedEditorOpen(false);
        setContextOpen(false);
        setStatsOpen(false);
        setMemoriesOpen(false);
        setLogsOpen(false);
        setCheckpointsOpen(false);
        setReviewCommitOpen(false);
        setAgentEditorOpen(false);
        setBansosOpen(false);
        setAskPrompt(null);
        setPlanPrompt(null);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [activeView, turnRunning]);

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
      {!focusMode && (
        <Sidebar
          activeView={activeView}
          onSelectView={setActiveView}
          theme={theme}
          onChangeTheme={handleChangeTheme}
          language={language}
          onToggleLanguage={handleToggleLanguage}
          version={workspace?.version || '1.0.2'}
          mobileOpen={mobileMenuOpen}
          onCloseMobile={() => setMobileMenuOpen(false)}
          onOpenThemeGallery={() => setThemeGalleryOpen(true)}
          onOpenCommandPalette={() => setPaletteOpen(true)}
          onOpenMcp={() => setMcpOpen(true)}
          onOpenSubagents={() => setSubagentsOpen(true)}
          onOpenAgentEditor={() => setAgentEditorOpen(true)}
          onOpenMemories={() => {
            setMemoriesQuery('');
            setMemoriesOpen(true);
          }}
          onOpenStats={() => setStatsOpen(true)}
          onOpenLogs={() => setLogsOpen(true)}
          onOpenCheckpoints={() => setCheckpointsOpen(true)}
          onOpenDoctor={() => setDoctorOpen(true)}
          onOpenBansos={() => setBansosOpen(true)}
          focusMode={focusMode}
          onToggleFocus={() => setFocusMode((v) => !v)}
          denseMode={denseMode}
          onToggleDensity={handleToggleDensity}
          bellEnabled={bellEnabled}
          onToggleBell={handleToggleBell}
        />
      )}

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
            aria-label={language === 'es' ? 'Abrir menú de navegación' : 'Open navigation menu'}
            className="flex items-center gap-2 text-[13px] font-medium"
            style={{ color: 'var(--jin-fg)' }}
          >
            <Menu className="h-4 w-4" />
            <span>Jin Desktop</span>
          </button>
          <button
            type="button"
            onClick={() => setPaletteOpen(true)}
            aria-label={language === 'es' ? 'Abrir paleta de comandos' : 'Open command palette'}
            className="rounded-md border px-2 py-1 font-mono text-[11px]"
            style={{ borderColor: 'var(--jin-border)', color: 'var(--jin-muted)' }}
          >
            Ctrl+K
          </button>
        </div>

        <main className="flex min-h-0 flex-1 flex-col overflow-y-auto lg:flex-row lg:overflow-hidden">
          {activeView === 'workbench' && (
            <div className="flex min-w-0 flex-1 flex-col lg:min-h-0 lg:flex-row">
              {previewMode !== 'expanded' ? (
                <AgentWorkbench
                  turns={turns}
                  config={config}
                  sessions={sessions}
                  workspaceFiles={workspace?.files || []}
                  turnRunning={turnRunning}
                  connected={connected}
                  approval={approval}
                  toolbarActions={desktopUi.toolbarActions}
                  language={language}
                  pinnedTurnIds={pinnedTurnIds}
                  inspectorOpen={inspectorOpen}
                  searchOpen={searchOpen}
                  searchQuery={searchQuery}
                  onChangeSearchQuery={setSearchQuery}
                  onToggleSearch={setSearchOpen}
                  onToggleInspector={() => setInspectorOpen((v) => !v)}
                  onTogglePin={handleTogglePin}
                  onToolbarAction={handleToolbarAction}
                  onSubmitPrompt={handleSubmitPrompt}
                  onRunSlashCommand={handleRunSlashCommand}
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
                  onOpenCommandPalette={() => setPaletteOpen(true)}
                  onOpenTemplates={() => setTemplatesOpen(true)}
                  onOpenDiff={openDiffModal}
                  onRetryConnection={() => void bootstrapBridge()}
                  errorBanner={errorBanner}
                  compact={false}
                  promptMode={promptMode}
                  onChangePromptMode={setPromptMode}
                  activeAgent={activeAgent}
                  showToolCards={showToolCards}
                  queuedPrompts={queuedPrompts}
                  onEnqueuePrompt={(p, att) =>
                    setQueuedPrompts((prev) => [...prev, { prompt: p, attachments: att }])
                  }
                  onRemoveQueuedPrompt={(idx) => setQueuedPrompts((prev) => prev.filter((_, i) => i !== idx))}
                  onClearQueue={() => setQueuedPrompts([])}
                  onRunShell={(cmd) => void handleRunShell(cmd)}
                  onUndoLastTurn={handleUndoLastTurn}
                  onRetryLastTurn={handleRetryLastTurn}
                  onOpenCopyPicker={() => setCopyPickerOpen(true)}
                  onOpenReverseSearch={(hist) => {
                    setReverseSearchHistory(hist);
                    setReverseSearchOpen(true);
                  }}
                  onOpenExpandedEditor={(d) => {
                    setExpandedEditorInitial(d);
                    setExpandedEditorOpen(true);
                  }}
                  externalDraft={externalDraft}
                  onConsumeExternalDraft={() => setExternalDraft(null)}
                  scrollToTurnId={scrollToTurnId}
                  scrollToLatestSignal={scrollToLatestSignal}
                  onConsumeScrollTarget={() => setScrollToTurnId(null)}
                  bansosStatus={bansosStatus}
                  onOpenBansos={() => setBansosOpen(true)}
                  openSessionsSignal={openSessionsSignal}
                  historyResetSignal={historyResetSignal}
                  onNotice={(msg) => setErrorBanner(msg)}
                />
              ) : (
                <div className="hidden min-h-0 lg:flex">
                  <AgentWorkbench
                    turns={turns}
                    config={config}
                    sessions={sessions}
                    workspaceFiles={workspace?.files || []}
                    turnRunning={turnRunning}
                    connected={connected}
                    approval={approval}
                    toolbarActions={desktopUi.toolbarActions}
                    language={language}
                    pinnedTurnIds={pinnedTurnIds}
                    inspectorOpen={inspectorOpen}
                    searchOpen={searchOpen}
                    searchQuery={searchQuery}
                    onChangeSearchQuery={setSearchQuery}
                    onToggleSearch={setSearchOpen}
                    onToggleInspector={() => setInspectorOpen((v) => !v)}
                    onTogglePin={handleTogglePin}
                    onToolbarAction={handleToolbarAction}
                    onSubmitPrompt={handleSubmitPrompt}
                    onRunSlashCommand={handleRunSlashCommand}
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
                    onOpenCommandPalette={() => setPaletteOpen(true)}
                    onOpenTemplates={() => setTemplatesOpen(true)}
                    onOpenDiff={openDiffModal}
                    onRetryConnection={() => void bootstrapBridge()}
                    errorBanner={errorBanner}
                    compact={true}
                    promptMode={promptMode}
                    onChangePromptMode={setPromptMode}
                    activeAgent={activeAgent}
                    showToolCards={showToolCards}
                    queuedPrompts={queuedPrompts}
                    onEnqueuePrompt={(p, att) =>
                    setQueuedPrompts((prev) => [...prev, { prompt: p, attachments: att }])
                  }
                    onRemoveQueuedPrompt={(idx) => setQueuedPrompts((prev) => prev.filter((_, i) => i !== idx))}
                    onClearQueue={() => setQueuedPrompts([])}
                    onRunShell={(cmd) => void handleRunShell(cmd)}
                    onUndoLastTurn={handleUndoLastTurn}
                    onRetryLastTurn={handleRetryLastTurn}
                    onOpenCopyPicker={() => setCopyPickerOpen(true)}
                    onOpenReverseSearch={(hist) => {
                      setReverseSearchHistory(hist);
                      setReverseSearchOpen(true);
                    }}
                    onOpenExpandedEditor={(d) => {
                      setExpandedEditorInitial(d);
                      setExpandedEditorOpen(true);
                    }}
                    externalDraft={externalDraft}
                    onConsumeExternalDraft={() => setExternalDraft(null)}
                    scrollToTurnId={scrollToTurnId}
                    scrollToLatestSignal={scrollToLatestSignal}
                    onConsumeScrollTarget={() => setScrollToTurnId(null)}
                    bansosStatus={bansosStatus}
                    onOpenBansos={() => setBansosOpen(true)}
                    openSessionsSignal={openSessionsSignal}
                    historyResetSignal={historyResetSignal}
                    onNotice={(msg) => setErrorBanner(msg)}
                  />
                </div>
              )}

              {previewMode !== 'hidden' && !focusMode && (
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
                  isDarkTheme={themeDef.isDark}
                  themeId={theme}
                  connected={connected}
                  language={language}
                />
              )}

              <InspectorPanel
                open={inspectorOpen}
                onClose={() => setInspectorOpen(false)}
                config={config}
                turns={turns}
                gitStatus={gitStatus}
                pinnedTurnIds={pinnedTurnIds}
                language={language}
                onOpenDiff={openDiffModal}
                onChangeThinking={connected ? handleChangeThinking : undefined}
                onJumpToTurn={(id) => {
                  setSearchOpen(false);
                  setActiveView('workbench');
                  setScrollToTurnId(id);
                }}
              />
            </div>
          )}

          {activeView === 'files' && (
            <FilesView
              workspace={workspace}
              loading={wsLoading}
              error={wsError}
              language={language}
            />
          )}

          {activeView === 'docs' && <DocsView language={language} />}

          {activeView === 'providers' && (
            <ProvidersView
              onConfigUpdated={(updated) => setConfig(updated)}
              initialProviderId={providerTargetId}
              openCustomSignal={openCustomProviderSignal}
              language={language}
            />
          )}

          {activeView === 'desktop-ext' && (
            <ExtensionsView
              mode="desktop"
              connected={connected}
              focusToolsSignal={focusToolsSignal}
              language={language}
              onReportUpdated={handleExtensionReport}
              onOpenPanel={(p) => setOpenPanel(p)}
            />
          )}

          {activeView === 'terminal-ext' && (
            <ExtensionsView
              mode="terminal"
              connected={connected}
              focusToolsSignal={focusToolsSignal}
              language={language}
              onReportUpdated={handleExtensionReport}
            />
          )}

          {activeView === 'architecture' && <ArchitectureView language={language} />}
        </main>
      </div>

      {/* Modals */}
      <CommandPaletteModal
        open={paletteOpen}
        onClose={() => setPaletteOpen(false)}
        onSelectCommand={(id) => handleRunSlashCommand(id, '')}
        onNavigate={setActiveView}
        onSelectTheme={handleChangeTheme}
        onTogglePreview={() => setPreviewMode((m) => (m === 'expanded' ? 'split' : 'expanded'))}
        language={language}
        onToggleLanguage={handleToggleLanguage}
      />

      <ThemeGalleryModal
        open={themeGalleryOpen}
        onClose={() => setThemeGalleryOpen(false)}
        currentTheme={theme}
        onSelectTheme={handleChangeTheme}
        language={language}
      />

      <DiffModal
        open={diffOpen}
        onClose={() => setDiffOpen(false)}
        turns={turns}
        connected={connected}
        initialFilePath={diffInitialFile}
        onResolveConflicts={(files) => {
          setActiveView('workbench');
          void handleSubmitPrompt(`Resolve the Git merge conflicts in: ${files.join(', ')}`);
        }}
        onReverted={() => void refreshSessionsAndConfig()}
        language={language}
      />

      <McpManagerModal
        open={mcpOpen}
        onClose={() => setMcpOpen(false)}
        connected={connected}
        autoTestSignal={mcpAutoTestSignal}
        language={language}
      />

      <SubagentManagerModal
        open={subagentsOpen}
        onClose={() => setSubagentsOpen(false)}
        config={config}
        connected={connected}
        language={language}
        onSubmitPrompt={(p) => void handleSubmitPrompt(p)}
      />

      <DoctorModal
        open={doctorOpen}
        onClose={() => setDoctorOpen(false)}
        connected={connected}
        language={language}
        onRetryConnection={() => void bootstrapBridge()}
      />

      <TemplatesModal
        open={templatesOpen}
        connected={connected}
        onClose={() => setTemplatesOpen(false)}
        language={language}
        onSelectTemplate={(prompt) => {
          setActiveView('workbench');
          void handleSubmitPrompt(prompt);
        }}
      />

      <CopyPickerModal
        open={copyPickerOpen}
        turns={turns}
        language={language}
        onClose={() => setCopyPickerOpen(false)}
      />

      <ReverseSearchModal
        open={reverseSearchOpen}
        history={reverseSearchHistory}
        language={language}
        onSelect={(p) => setExternalDraft(p)}
        onClearHistory={() => {
          try {
            window.localStorage.removeItem('jin-desktop-prompt-history');
          } catch {
            // ignore
          }
          setReverseSearchHistory([]);
          setHistoryResetSignal((n) => n + 1);
          if (connected) {
            void postPromptHistory({ clear: true }).catch(() => undefined);
          }
        }}
        onClose={() => setReverseSearchOpen(false)}
      />

      <ExpandedPromptModal
        open={expandedEditorOpen}
        initialText={expandedEditorInitial}
        language={language}
        onSaveDraft={(txt) => setExternalDraft(txt)}
        onSend={(txt) => {
          setActiveView('workbench');
          void handleSubmitPrompt(txt);
        }}
        onClose={() => setExpandedEditorOpen(false)}
      />

      <ContextModal
        open={contextOpen}
        config={config}
        turns={turns}
        promptMode={promptMode}
        activeAgentName={activeAgent?.name ?? null}
        connected={connected}
        language={language}
        onClose={() => setContextOpen(false)}
      />

      <StatsModal
        open={statsOpen}
        connected={connected}
        config={config}
        sessions={sessions}
        turns={turns}
        language={language}
        onClose={() => setStatsOpen(false)}
      />

      <MemoriesModal
        open={memoriesOpen}
        connected={connected}
        initialQuery={memoriesQuery}
        language={language}
        onClose={() => setMemoriesOpen(false)}
      />

      <LogsModal
        open={logsOpen}
        connected={connected}
        clientLogs={clientLogs}
        language={language}
        limit={logsLimit}
        onClose={() => {
          setLogsOpen(false);
          setLogsLimit(120);
        }}
      />

      <CheckpointsModal
        open={checkpointsOpen}
        connected={connected}
        language={language}
        onRolledBack={(msg) => setErrorBanner(msg)}
        onClose={() => setCheckpointsOpen(false)}
      />

      <GitReviewCommitModal
        open={reviewCommitOpen}
        initialTab={reviewCommitTab}
        connected={connected}
        language={language}
        onNotice={(msg) => setErrorBanner(msg)}
        onClose={() => setReviewCommitOpen(false)}
      />

      <AgentProfileEditorModal
        open={agentEditorOpen}
        connected={connected}
        language={language}
        activeAgentId={activeAgent?.id ?? null}
        onSelectAgent={(profile) => {
          handleSelectAgent(profile);
          setAgentEditorOpen(false);
        }}
        onClose={() => setAgentEditorOpen(false)}
      />

      <BansosModal
        open={bansosOpen}
        connected={connected}
        language={language}
        onNotice={(msg) => setErrorBanner(msg)}
        onClose={() => {
          setBansosOpen(false);
          if (connected) {
            void fetchBansosStatus()
              .then((st) => setBansosStatus(st))
              .catch(() => undefined);
          }
        }}
      />

      <AskModal
        request={askPrompt}
        language={language}
        onAnswer={(answer) => {
          const current = askPrompt;
          setAskPrompt(null);
          if (current?.sync && connected) {
            void resolveAskRequest(current.id, answer).catch((err) => {
              setErrorBanner(err instanceof Error ? err.message : String(err));
            });
          } else {
            void handleSubmitPrompt(answer);
          }
        }}
        onClose={() => {
          const current = askPrompt;
          setAskPrompt(null);
          if (current?.sync && connected) {
            void resolveAskRequest(current.id, '').catch(() => undefined);
          }
        }}
      />

      <PlanApprovalModal
        plan={planPrompt}
        language={language}
        onApprove={() => {
          const title = planPrompt?.title ?? '';
          setPlanPrompt(null);
          void handleSubmitPrompt(`Approved plan "${title}". Please proceed with implementation.`);
        }}
        onRequestChanges={(feedback) => {
          const title = planPrompt?.title ?? '';
          setPlanPrompt(null);
          void handleSubmitPrompt(`Please revise plan "${title}": ${feedback}`);
        }}
        onReject={() => {
          const title = planPrompt?.title ?? '';
          setPlanPrompt(null);
          void handleSubmitPrompt(`Rejected plan "${title}". Please wait for further instructions.`);
        }}
        onClose={() => setPlanPrompt(null)}
      />

      {focusMode && (
        <button
          type="button"
          onClick={() => setFocusMode(false)}
          className="fixed right-4 bottom-4 z-40 rounded-lg border px-2.5 py-1 font-mono text-[11px] shadow-md"
          style={{
            backgroundColor: 'var(--jin-surface)',
            borderColor: 'var(--jin-border-strong)',
            color: 'var(--jin-accent)',
          }}
        >
          {getStrings(language).exitFocus} (Ctrl+Shift+F)
        </button>
      )}

      {openPanel && (
        <DesktopPanelModal
          panel={openPanel}
          language={language}
          onClose={() => setOpenPanel(null)}
        />
      )}
    </div>
  );
}
