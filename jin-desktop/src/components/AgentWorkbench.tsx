import { useEffect, useMemo, useRef, useState } from 'react';
import {
  ArrowUp,
  Check,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  Command,
  Copy,
  GitCompare,
  History,
  ListPlus,
  Loader2,
  Maximize2,
  PanelRightOpen,
  Paperclip,
  Pin,
  RotateCcw,
  Search,
  SlidersHorizontal,
  Sparkles,
  Square,
  Undo2,
  X,
  XCircle,
} from 'lucide-react';
import { getCommandDescription, SLASH_COMMANDS } from '../data/commands';
import type {
  AgentTurn,
  ApprovalDecision,
  ApprovalPrompt,
  AttachmentItem,
  BansosStatusResponse,
  CustomAgentProfile,
  DesktopConfigView,
  DesktopToolbarActionRuntime,
  ImageAttachmentPayload,
  PreviewMode,
  PromptMode,
  SessionSummary,
  WorkspaceFileEntry,
} from '../types';
import {
  fetchPromptHistory,
  fetchWorkspaceAttachment,
  postPromptHistory,
} from '../utils/bridge';
import { getStrings, type Language } from '../utils/i18n';
import {
  mapWorkspaceAttachmentToItem,
  parseAttachPathArg,
  parseDataUrlToImageAttachment,
  PROMPT_MODES,
  suggestSlashArguments,
} from '../utils/parity';
import { THEME_REGISTRY } from '../utils/themes';
import {
  filterFileMentions,
  filterSlashCommands,
  parseComposerSpecialInput,
  parseUnifiedDiff,
} from '../utils/workbench';
import { ApprovalBanner } from './ApprovalBanner';
import { MarkdownContent } from './MarkdownContent';
import { SessionsDrawer } from './SessionsDrawer';

interface AgentWorkbenchProps {
  turns: AgentTurn[];
  config: DesktopConfigView | null;
  sessions: SessionSummary[];
  workspaceFiles: WorkspaceFileEntry[];
  turnRunning: boolean;
  connected: boolean;
  approval: ApprovalPrompt | null;
  toolbarActions: DesktopToolbarActionRuntime[];
  language: Language;
  pinnedTurnIds: string[];
  inspectorOpen: boolean;
  searchOpen: boolean;
  searchQuery?: string;
  onChangeSearchQuery?: (q: string) => void;
  onToggleSearch: (open: boolean) => void;
  onToggleInspector: () => void;
  onTogglePin: (turnId: string) => void;
  onToolbarAction: (action: DesktopToolbarActionRuntime) => void;
  onSubmitPrompt: (prompt: string, attachments?: ImageAttachmentPayload[]) => void;
  onRunSlashCommand: (cmdId: string, args: string) => void;
  onCancelTurn: () => void;
  onResolveApproval: (id: string, decision: ApprovalDecision) => void;
  onCreateSession: (name?: string) => void;
  onOpenSession: (id: string) => void;
  onRenameSession: (id: string, name: string) => void;
  onForkSession: (id: string) => void;
  onDeleteSession: (id: string) => void;
  onExportSession: (id: string) => void;
  onCompactSession: () => void;
  onRollbackCheckpoint: () => void;
  previewMode: PreviewMode;
  onChangePreviewMode: (mode: PreviewMode) => void;
  onOpenProviders: () => void;
  onOpenCommandPalette: () => void;
  onOpenTemplates: () => void;
  onOpenDiff: (filePath?: string) => void;
  onRetryConnection: () => void;
  errorBanner: string | null;
  compact: boolean;
  promptMode: PromptMode;
  onChangePromptMode: (mode: PromptMode) => void;
  activeAgent: CustomAgentProfile | null;
  showToolCards: boolean;
  queuedPrompts: Array<{ prompt: string; attachments?: ImageAttachmentPayload[] }>;
  onEnqueuePrompt: (prompt: string, attachments?: ImageAttachmentPayload[]) => void;
  onRemoveQueuedPrompt: (idx: number) => void;
  onClearQueue: () => void;
  onRunShell: (cmd: string) => void;
  onUndoLastTurn: () => void;
  onRetryLastTurn: () => void;
  onOpenCopyPicker: () => void;
  onOpenReverseSearch: (history: string[]) => void;
  onOpenExpandedEditor: (draft: string) => void;
  externalDraft: string | null;
  onConsumeExternalDraft: () => void;
  scrollToTurnId?: string | null;
  scrollToLatestSignal?: number;
  onConsumeScrollTarget?: () => void;
  bansosStatus?: BansosStatusResponse | null;
  onOpenBansos?: () => void;
  openSessionsSignal?: number;
  historyResetSignal?: number;
  onNotice?: (msg: string) => void;
}

const DRAFT_STORAGE_PREFIX = 'jin-desktop-draft:';
const HISTORY_STORAGE_KEY = 'jin-desktop-prompt-history';
const KNOWN_LOCAL_COMMANDS = new Set(SLASH_COMMANDS.map((c) => c.id));

export function AgentWorkbench({
  turns,
  config,
  sessions,
  workspaceFiles,
  turnRunning,
  connected,
  approval,
  toolbarActions,
  language,
  pinnedTurnIds,
  inspectorOpen,
  searchOpen,
  searchQuery: controlledSearchQuery,
  onChangeSearchQuery,
  onToggleSearch,
  onToggleInspector,
  onTogglePin,
  onToolbarAction,
  onSubmitPrompt,
  onRunSlashCommand,
  onCancelTurn,
  onResolveApproval,
  onCreateSession,
  onOpenSession,
  onRenameSession,
  onForkSession,
  onDeleteSession,
  onExportSession,
  onCompactSession,
  onRollbackCheckpoint,
  previewMode,
  onChangePreviewMode,
  onOpenProviders,
  onOpenCommandPalette,
  onOpenTemplates,
  onOpenDiff,
  onRetryConnection,
  errorBanner,
  compact,
  promptMode,
  onChangePromptMode,
  activeAgent,
  showToolCards,
  queuedPrompts,
  onEnqueuePrompt,
  onRemoveQueuedPrompt,
  onClearQueue,
  onRunShell,
  onUndoLastTurn,
  onRetryLastTurn,
  onOpenCopyPicker,
  onOpenReverseSearch,
  onOpenExpandedEditor,
  externalDraft,
  onConsumeExternalDraft,
  scrollToTurnId,
  scrollToLatestSignal,
  onConsumeScrollTarget,
  bansosStatus,
  onOpenBansos,
  openSessionsSignal,
  historyResetSignal,
  onNotice,
}: AgentWorkbenchProps) {
  const s = getStrings(language);
  const es = language === 'es';
  const sessionKey = config?.activeSessionId || 'default';
  const [draft, setDraft] = useState('');
  const [attachments, setAttachments] = useState<AttachmentItem[]>([]);
  const [sessionsOpen, setSessionsOpen] = useState(false);
  const [expandedTools, setExpandedTools] = useState<Record<string, boolean>>({});
  const [expandedThinking, setExpandedThinking] = useState<Record<string, boolean>>({});
  const [copiedTurnId, setCopiedTurnId] = useState<string | null>(null);
  const [internalSearchQuery, setInternalSearchQuery] = useState('');
  const searchQuery = controlledSearchQuery ?? internalSearchQuery;
  const setSearchQuery = onChangeSearchQuery ?? setInternalSearchQuery;
  const [historyIndex, setHistoryIndex] = useState<number>(-1);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const [promptHistory, setPromptHistory] = useState<string[]>(() => {
    try {
      const raw = window.localStorage.getItem(HISTORY_STORAGE_KEY);
      if (raw) {
        const parsed = JSON.parse(raw);
        if (Array.isArray(parsed)) return parsed.filter((x) => typeof x === 'string').slice(0, 500);
      }
    } catch {
      // ignore
    }
    return [];
  });
  const [acIndex, setAcIndex] = useState(0);
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const searchInputRef = useRef<HTMLInputElement>(null);
  const transcriptEndRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!connected) return;
    let active = true;
    void fetchPromptHistory()
      .then((remote) => {
        if (!active || remote.length === 0) return;
        setPromptHistory((prev) => {
          const seen = new Set<string>();
          const merged: string[] = [];
          for (const item of [...remote, ...prev]) {
            if (typeof item === 'string' && item && !seen.has(item)) {
              seen.add(item);
              merged.push(item);
              if (merged.length >= 500) break;
            }
          }
          try {
            window.localStorage.setItem(HISTORY_STORAGE_KEY, JSON.stringify(merged));
          } catch {
            // ignore
          }
          return merged;
        });
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, [connected]);

  useEffect(() => {
    if (historyResetSignal && historyResetSignal > 0) {
      setPromptHistory([]);
      setHistoryIndex(-1);
    }
  }, [historyResetSignal]);

  // Restore draft per session
  useEffect(() => {
    try {
      const saved = window.localStorage.getItem(`${DRAFT_STORAGE_PREFIX}${sessionKey}`);
      setDraft(saved ?? '');
    } catch {
      // ignore
    }
  }, [sessionKey]);

  // Persist draft per session
  useEffect(() => {
    try {
      if (draft) {
        window.localStorage.setItem(`${DRAFT_STORAGE_PREFIX}${sessionKey}`, draft);
      } else {
        window.localStorage.removeItem(`${DRAFT_STORAGE_PREFIX}${sessionKey}`);
      }
    } catch {
      // ignore
    }
  }, [draft, sessionKey]);

  useEffect(() => {
    if (externalDraft !== null) {
      setDraft(externalDraft);
      onConsumeExternalDraft();
      setTimeout(() => textareaRef.current?.focus(), 20);
    }
  }, [externalDraft, onConsumeExternalDraft]);

  const handleFilesSelected = async (files: FileList | null) => {
    if (!files || files.length === 0) return;
    const added: AttachmentItem[] = [];
    for (const file of Array.from(files).slice(0, 6)) {
      const id = `${Date.now()}-${Math.random().toString(36).slice(2, 8)}`;
      const isText = file.type.startsWith('text/') || /\.(md|txt|rs|ts|tsx|js|jsx|json|toml|yml|yaml|css|html|py|sh)$/i.test(file.name);
      if (isText && file.size <= 128 * 1024) {
        const textContent = await file.text().catch(() => '');
        added.push({ id, name: file.name, mimeType: file.type || 'text/plain', size: file.size, textContent });
      } else if (file.type.startsWith('image/') && file.size <= 2 * 1024 * 1024) {
        const dataUrl = await new Promise<string | undefined>((resolve) => {
          const reader = new FileReader();
          reader.onload = () => resolve(typeof reader.result === 'string' ? reader.result : undefined);
          reader.onerror = () => resolve(undefined);
          reader.readAsDataURL(file);
        });
        added.push({ id, name: file.name, mimeType: file.type, size: file.size, dataUrl });
      } else {
        added.push({ id, name: file.name, mimeType: file.type || 'application/octet-stream', size: file.size });
      }
    }
    setAttachments((prev) => [...prev, ...added].slice(0, 8));
  };

  useEffect(() => {
    if (searchOpen) {
      setTimeout(() => searchInputRef.current?.focus(), 20);
    } else {
      setSearchQuery('');
    }
  }, [searchOpen]);

  useEffect(() => {
    if (turns.length > 0 && !searchQuery) {
      transcriptEndRef.current?.scrollIntoView({ behavior: 'smooth', block: 'end' });
    }
  }, [turns.length, searchQuery]);

  useEffect(() => {
    if (scrollToLatestSignal && scrollToLatestSignal > 0) {
      transcriptEndRef.current?.scrollIntoView({ behavior: 'smooth', block: 'end' });
    }
  }, [scrollToLatestSignal]);

  useEffect(() => {
    if (openSessionsSignal && openSessionsSignal > 0) {
      setSessionsOpen(true);
    }
  }, [openSessionsSignal]);

  useEffect(() => {
    if (!scrollToTurnId) return;
    const escaped = scrollToTurnId.replace(/\\/g, '\\\\').replace(/"/g, '\\"');
    const el = document.querySelector(`[data-turn-id="${escaped}"]`);
    if (el && 'scrollIntoView' in el) {
      el.scrollIntoView({ behavior: 'smooth', block: 'center' });
    }
    onConsumeScrollTarget?.();
  }, [scrollToTurnId, onConsumeScrollTarget]);

  const themeIds = useMemo(() => THEME_REGISTRY.map((t) => t.id), []);
  const special = useMemo(() => parseComposerSpecialInput(draft), [draft]);
  const slashArgMatches = useMemo(
    () => suggestSlashArguments(draft, themeIds, sessions, 8, language),
    [draft, themeIds, sessions, language],
  );
  const slashMatches = useMemo(
    () =>
      special.type === 'slash' && slashArgMatches.length === 0
        ? filterSlashCommands(special.token, 7)
        : [],
    [special, slashArgMatches.length],
  );
  const mentionMatches = useMemo(
    () => (special.type === 'mention' ? filterFileMentions(special.token, workspaceFiles, 6) : []),
    [special, workspaceFiles],
  );
  const acKind: 'slash-arg' | 'slash' | 'mention' | 'none' =
    slashArgMatches.length > 0
      ? 'slash-arg'
      : special.type === 'slash' && slashMatches.length > 0
        ? 'slash'
        : special.type === 'mention' && mentionMatches.length > 0
          ? 'mention'
          : 'none';
  const acCount =
    acKind === 'slash-arg'
      ? slashArgMatches.length
      : acKind === 'slash'
        ? slashMatches.length
        : acKind === 'mention'
          ? mentionMatches.length
          : 0;

  useEffect(() => {
    setAcIndex(0);
  }, [acKind, special.token, draft]);

  const filteredTurns = useMemo(() => {
    const q = searchQuery.trim().toLowerCase();
    if (!q) return turns;
    return turns.filter(
      (t) =>
        t.text.toLowerCase().includes(q) ||
        (t.thinking && t.thinking.toLowerCase().includes(q)) ||
        (t.toolCalls && t.toolCalls.some((tc) => tc.tool.toLowerCase().includes(q))),
    );
  }, [turns, searchQuery]);

  const recordHistory = (entry: string) => {
    if (entry.trimStart().toLowerCase().startsWith('/bansos deploy')) {
      return;
    }
    const next = [entry, ...promptHistory.filter((h) => h !== entry)].slice(0, 500);
    setPromptHistory(next);
    setHistoryIndex(-1);
    try {
      window.localStorage.setItem(HISTORY_STORAGE_KEY, JSON.stringify(next));
    } catch {
      // ignore
    }
    if (connected) {
      void postPromptHistory({ entry }).catch(() => undefined);
    }
  };

  const applyAutocomplete = (idx: number): boolean => {
    if (acKind === 'slash-arg' && slashArgMatches[idx]) {
      const argItem = slashArgMatches[idx];
      setDraft(argItem.insertText);
      setTimeout(() => textareaRef.current?.focus(), 0);
      return true;
    }
    if (acKind === 'slash' && slashMatches[idx]) {
      const cmd = slashMatches[idx];
      setDraft('');
      onRunSlashCommand(cmd.id, '');
      return true;
    }
    if (acKind === 'mention' && mentionMatches[idx]) {
      const file = mentionMatches[idx];
      const next = draft.replace(/@([a-zA-Z0-9_\-./]*)$/, `@${file.path} `);
      setDraft(next);
      return true;
    }
    return false;
  };

  const handleSend = () => {
    const clean = draft.trim();
    if (!clean && attachments.length === 0) return;
    if (clean) recordHistory(clean);

    // Direct shell command shorthand: !<cmd>
    if (clean.startsWith('!') && clean.slice(1).trim()) {
      setDraft('');
      onRunShell(clean.slice(1).trim());
      return;
    }

    if (clean.startsWith('/')) {
      const [rawCmd, ...rest] = clean.slice(1).split(/\s+/);
      const args = rest.join(' ');
      const cmdId = rawCmd.toLowerCase();
      if (cmdId === 'history') {
        setDraft('');
        onOpenReverseSearch(promptHistory);
        return;
      }
      if (cmdId === 'attach') {
        setDraft('');
        const attachPath = parseAttachPathArg(args);
        if (attachPath && connected) {
          void fetchWorkspaceAttachment(attachPath)
            .then((res) => {
              const item = mapWorkspaceAttachmentToItem(res);
              setAttachments((prev) => [...prev, item].slice(0, 8));
            })
            .catch((err) => onNotice?.(String(err instanceof Error ? err.message : err)));
        } else {
          if (attachPath && !connected) {
            onNotice?.(
              es
                ? 'Puente sin conexión: usa el selector de archivos o inicia jin-desktop-bridge para /attach <ruta>.'
                : 'Bridge offline: select a local file or start jin-desktop-bridge for /attach <path>.',
            );
          }
          fileInputRef.current?.click();
        }
        return;
      }
      setDraft('');
      onRunSlashCommand(cmdId, args);
      return;
    }

    const imagePayloads: ImageAttachmentPayload[] = [];
    const textParts: string[] = [];
    for (const a of attachments) {
      const img = parseDataUrlToImageAttachment(a.name, a.dataUrl, a.mimeType, a.size);
      if (img) {
        imagePayloads.push(img);
      } else if (a.textContent) {
        textParts.push(`\n\n[Attachment: ${a.name}]\n\`\`\`\n${a.textContent.slice(0, 8000)}\n\`\`\``);
      } else {
        textParts.push(`\n\n[Attachment: ${a.name} (${a.mimeType}, ${a.size} bytes)]`);
      }
    }

    const basePrompt = clean || (imagePayloads.length > 0 ? (es ? 'Describe las imágenes adjuntas.' : 'Describe the attached image(s).') : '');
    const finalPrompt = `${basePrompt}${textParts.join('')}`.trim();

    setDraft('');
    setAttachments([]);

    if (turnRunning) {
      onEnqueuePrompt(finalPrompt, imagePayloads);
    } else {
      onSubmitPrompt(finalPrompt, imagePayloads);
    }
  };

  const handleCopyTurn = async (turn: AgentTurn) => {
    try {
      await navigator.clipboard.writeText(turn.text);
      setCopiedTurnId(turn.id);
      setTimeout(() => setCopiedTurnId(null), 1600);
    } catch {
      // ignore
    }
  };

  const toggleTool = (id: string) =>
    setExpandedTools((prev) => ({ ...prev, [id]: !prev[id] }));

  const toggleThinking = (id: string) =>
    setExpandedThinking((prev) => ({ ...prev, [id]: !prev[id] }));

  return (
    <section
      aria-label="Agent Workbench"
      className={`flex min-h-0 flex-col ${
        compact ? 'w-[300px] shrink-0 border-r' : 'min-w-0 flex-1 shrink-0 lg:shrink'
      }`}
      style={{
        backgroundColor: 'var(--jin-bg)',
        borderColor: 'var(--jin-border)',
      }}
    >
      {/* Top workspace header */}
      <div
        className="flex h-14 shrink-0 items-center justify-between gap-2 border-b px-4 sm:px-5"
        style={{
          backgroundColor: 'var(--jin-surface)',
          borderColor: 'var(--jin-border)',
        }}
      >
        <div className="min-w-0">
          <h1 className="truncate text-[14px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
            {compact
              ? es
                ? 'Contexto de sesión'
                : 'Session Context'
              : config?.activeSessionName || 'Jin Workbench'}
          </h1>
          {!compact && (
            <div className="flex min-w-0 items-center gap-2">
              <button
                type="button"
                onClick={onOpenProviders}
                className="min-w-0 truncate font-mono text-[11px] hover:underline"
                style={{ color: 'var(--jin-muted)' }}
              >
                {activeAgent ? `${activeAgent.name} · ` : ''}
                {config
                  ? `${config.defaultProvider} / ${config.defaultModel}`
                  : connected
                    ? es
                      ? 'Conectado a Jin core'
                      : 'Connected to Jin core'
                    : es
                      ? 'Puente sin conexión — interfaz local lista'
                      : 'Bridge offline — local UI ready'}
                {promptMode !== 'default' ? ` · [${promptMode}]` : ''}
              </button>
              {connected && bansosStatus?.statusBarShown && (
                <button
                  type="button"
                  onClick={onOpenBansos}
                  className="shrink-0 whitespace-nowrap rounded border px-1.5 py-0.5 font-mono text-[10px] tabular-nums transition-opacity hover:opacity-80"
                  style={{
                    borderColor: bansosStatus.relayEnabled ? 'var(--jin-ok)' : 'var(--jin-border)',
                    backgroundColor: 'var(--jin-bg)',
                    color: bansosStatus.relayEnabled ? 'var(--jin-ok)' : 'var(--jin-muted)',
                  }}
                >
                  {es ? 'relay' : 'relay'}: {bansosStatus.relayEnabled ? 'ON' : 'OFF'}
                  {bansosStatus.warp.installed
                    ? ` · WARP ${bansosStatus.warp.enabled ? 'ON' : 'OFF'}`
                    : ''}
                </button>
              )}
            </div>
          )}
        </div>

        {!compact && (
          <div className="flex shrink-0 items-center gap-1.5">
            {toolbarActions.map((act) => (
              <button
                key={`${act.extensionName}-${act.label}`}
                type="button"
                title={act.tooltip || act.extensionName}
                onClick={() => onToolbarAction(act)}
                className="hidden rounded-md border px-2.5 py-1.5 text-[12px] font-medium whitespace-nowrap xl:inline-flex"
                style={{
                  backgroundColor: 'var(--jin-bg)',
                  borderColor: 'var(--jin-border)',
                  color: 'var(--jin-fg)',
                }}
              >
                {act.label}
              </button>
            ))}

            <button
              type="button"
              onClick={onOpenCommandPalette}
              aria-label={s.openPalette}
              className="hidden items-center gap-1.5 rounded-md border px-2.5 py-1.5 text-[12px] font-medium whitespace-nowrap sm:flex"
              style={{
                backgroundColor: 'var(--jin-bg)',
                borderColor: 'var(--jin-border)',
                color: 'var(--jin-muted)',
              }}
            >
              <Command className="h-3.5 w-3.5" />
              <span className="hidden xl:inline">{s.commands}</span>
            </button>

            <button
              type="button"
              onClick={() => onOpenDiff()}
              aria-label={s.diff}
              className="flex items-center gap-1.5 rounded-md border px-2.5 py-1.5 text-[12px] font-medium whitespace-nowrap"
              style={{
                backgroundColor: 'var(--jin-bg)',
                borderColor: 'var(--jin-border)',
                color: 'var(--jin-fg)',
              }}
            >
              <GitCompare className="h-3.5 w-3.5" />
              <span className="hidden sm:inline">{s.diff}</span>
            </button>

            <button
              type="button"
              onClick={onToggleInspector}
              aria-pressed={inspectorOpen}
              aria-label={s.inspector}
              className="flex items-center gap-1.5 rounded-md border px-2.5 py-1.5 text-[12px] font-medium whitespace-nowrap"
              style={{
                backgroundColor: inspectorOpen ? 'var(--jin-accent-soft)' : 'var(--jin-bg)',
                borderColor: inspectorOpen ? 'var(--jin-accent)' : 'var(--jin-border)',
                color: inspectorOpen ? 'var(--jin-accent)' : 'var(--jin-fg)',
              }}
            >
              <SlidersHorizontal className="h-3.5 w-3.5" />
              <span className="hidden md:inline">{s.inspector}</span>
            </button>

            <button
              type="button"
              onClick={() => setSessionsOpen((v) => !v)}
              aria-expanded={sessionsOpen}
              aria-label={s.sessions}
              className="flex items-center gap-1.5 rounded-md border px-2.5 py-1.5 text-[12px] font-medium whitespace-nowrap"
              style={{
                backgroundColor: sessionsOpen ? 'var(--jin-accent-soft)' : 'var(--jin-bg)',
                borderColor: sessionsOpen ? 'var(--jin-accent)' : 'var(--jin-border)',
                color: sessionsOpen ? 'var(--jin-accent)' : 'var(--jin-fg)',
              }}
            >
              <History className="h-3.5 w-3.5" />
              <span className="hidden md:inline">{s.sessions}</span>
            </button>

            {previewMode === 'hidden' && (
              <button
                type="button"
                onClick={() => onChangePreviewMode('split')}
                className="flex shrink-0 items-center gap-1.5 rounded-md border px-2.5 py-1.5 text-[12px] font-medium whitespace-nowrap"
                style={{
                  backgroundColor: 'var(--jin-bg)',
                  borderColor: 'var(--jin-border)',
                  color: 'var(--jin-fg)',
                }}
              >
                <PanelRightOpen className="h-3.5 w-3.5" />
                <span className="hidden sm:inline">{s.preview}</span>
              </button>
            )}
          </div>
        )}
      </div>

      {/* Transcript Search Bar */}
      {!compact && searchOpen && (
        <div
          className="flex shrink-0 items-center gap-2 border-b px-4 py-2 sm:px-5"
          style={{ backgroundColor: 'var(--jin-surface)', borderColor: 'var(--jin-border)' }}
        >
          <Search className="h-3.5 w-3.5 shrink-0" style={{ color: 'var(--jin-subtle)' }} />
          <input
            ref={searchInputRef}
            type="text"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
            placeholder={s.searchChat}
            className="min-w-0 flex-1 bg-transparent text-[13px] outline-none"
            style={{ color: 'var(--jin-fg)' }}
          />
          <span className="font-mono text-[11px]" style={{ color: 'var(--jin-subtle)' }}>
            {filteredTurns.length}/{turns.length}
          </span>
          <button
            type="button"
            onClick={() => onToggleSearch(false)}
            aria-label={s.close}
            className="rounded p-1"
            style={{ color: 'var(--jin-muted)' }}
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

      {!compact && (
        <SessionsDrawer
          open={sessionsOpen}
          onClose={() => setSessionsOpen(false)}
          sessions={sessions}
          activeSessionId={config?.activeSessionId || ''}
          checkpointCount={config?.checkpointCount || 0}
          onCreate={onCreateSession}
          onOpen={(id) => {
            onOpenSession(id);
            setSessionsOpen(false);
          }}
          onRename={onRenameSession}
          onFork={onForkSession}
          onDelete={onDeleteSession}
          onExport={onExportSession}
          onCompact={onCompactSession}
          onRollback={onRollbackCheckpoint}
          language={language}
        />
      )}

      {!compact && !connected && (
        <div
          className="flex shrink-0 items-center justify-between gap-3 border-b px-4 py-2 text-[12px] sm:px-5"
          style={{
            backgroundColor: 'var(--jin-surface)',
            borderColor: 'var(--jin-border)',
            color: 'var(--jin-muted)',
          }}
        >
          <span className="min-w-0 truncate">{s.offlineBridgeNotice}</span>
          <button
            type="button"
            onClick={onRetryConnection}
            className="shrink-0 font-medium hover:underline whitespace-nowrap"
            style={{ color: 'var(--jin-accent)' }}
          >
            {s.retry}
          </button>
        </div>
      )}

      {errorBanner && (
        <div
          role="alert"
          className="mx-4 mt-3 shrink-0 rounded-lg border px-3.5 py-2 text-[12px] sm:mx-5"
          style={{
            backgroundColor: 'var(--jin-surface)',
            borderColor: 'var(--jin-err)',
            color: 'var(--jin-err)',
          }}
        >
          {errorBanner}
        </div>
      )}

      {approval && (
        <ApprovalBanner request={approval} onDecide={onResolveApproval} language={language} />
      )}

      {/* Transcript area (scrolls cleanly on desktop & mobile without overlapping composer) */}
      <div className="min-h-0 flex-1 overflow-y-auto px-4 py-5 sm:px-5 sm:py-6 jin-scroll">
        <div className={`mx-auto space-y-6 ${compact ? 'max-w-none' : 'max-w-3xl'}`}>
          {turns.length === 0 ? (
            <div className="py-4 sm:py-10">
              <div className="mx-auto max-w-xl text-center">
                <h2 className="text-[18px] font-semibold tracking-tight" style={{ color: 'var(--jin-fg)' }}>
                  {config?.workdir && !config.workdir.endsWith('/applet')
                    ? es
                      ? `Listo en ${config.workdir.split('/').pop()}`
                      : `Ready in ${config.workdir.split('/').pop()}`
                    : s.readyTitle}
                </h2>
                <p
                  className="mx-auto mt-2 max-w-md text-[13px] leading-relaxed"
                  style={{ color: 'var(--jin-muted)' }}
                >
                  {s.readyBody}
                </p>
              </div>

              {!compact && (
                <div className="mx-auto mt-6 grid max-w-xl grid-cols-1 gap-2.5 sm:grid-cols-2">
                  <button
                    type="button"
                    onClick={onOpenTemplates}
                    className="flex items-start gap-3 rounded-lg border p-3.5 text-left transition-colors"
                    style={{ backgroundColor: 'var(--jin-surface)', borderColor: 'var(--jin-border)' }}
                  >
                    <Sparkles className="mt-0.5 h-4 w-4 shrink-0" style={{ color: 'var(--jin-accent)' }} />
                    <div className="min-w-0">
                      <div className="text-[13px] font-medium" style={{ color: 'var(--jin-fg)' }}>
                        {s.templates}
                      </div>
                      <div className="mt-0.5 text-[12px]" style={{ color: 'var(--jin-muted)' }}>
                        {es
                          ? 'Refactorización, auditoría, pruebas y UI'
                          : 'Refactor, audit, tests, and UI starters'}
                      </div>
                    </div>
                  </button>

                  <button
                    type="button"
                    onClick={onOpenCommandPalette}
                    className="flex items-start gap-3 rounded-lg border p-3.5 text-left transition-colors"
                    style={{ backgroundColor: 'var(--jin-surface)', borderColor: 'var(--jin-border)' }}
                  >
                    <Command className="mt-0.5 h-4 w-4 shrink-0" style={{ color: 'var(--jin-accent)' }} />
                    <div className="min-w-0">
                      <div className="text-[13px] font-medium" style={{ color: 'var(--jin-fg)' }}>
                        {s.openPalette}
                      </div>
                      <div className="mt-0.5 text-[12px]" style={{ color: 'var(--jin-muted)' }}>
                        {es
                          ? 'Comandos, vistas y 30 temas'
                          : 'Slash commands, views, and 30 themes'}
                      </div>
                    </div>
                  </button>

                  <button
                    type="button"
                    onClick={() => onOpenDiff()}
                    className="flex items-start gap-3 rounded-lg border p-3.5 text-left transition-colors"
                    style={{ backgroundColor: 'var(--jin-surface)', borderColor: 'var(--jin-border)' }}
                  >
                    <GitCompare className="mt-0.5 h-4 w-4 shrink-0" style={{ color: 'var(--jin-accent)' }} />
                    <div className="min-w-0">
                      <div className="text-[13px] font-medium" style={{ color: 'var(--jin-fg)' }}>
                        {es ? 'Diff del árbol de trabajo' : 'Working Tree Diff'}
                      </div>
                      <div className="mt-0.5 text-[12px]" style={{ color: 'var(--jin-muted)' }}>
                        {es
                          ? 'Inspecciona cambios reales de Git y sesión'
                          : 'Inspect real Git and session changes'}
                      </div>
                    </div>
                  </button>

                  <button
                    type="button"
                    onClick={onOpenProviders}
                    className="flex items-start gap-3 rounded-lg border p-3.5 text-left transition-colors"
                    style={{ backgroundColor: 'var(--jin-surface)', borderColor: 'var(--jin-border)' }}
                  >
                    <SlidersHorizontal className="mt-0.5 h-4 w-4 shrink-0" style={{ color: 'var(--jin-accent)' }} />
                    <div className="min-w-0">
                      <div className="text-[13px] font-medium" style={{ color: 'var(--jin-fg)' }}>
                        {s.configureProvider}
                      </div>
                      <div className="mt-0.5 text-[12px]" style={{ color: 'var(--jin-muted)' }}>
                        {es
                          ? 'Claves API, endpoints y selector de modelos'
                          : 'API keys, endpoints, and model picker'}
                      </div>
                    </div>
                  </button>
                </div>
              )}
            </div>
          ) : filteredTurns.length === 0 ? (
            <p className="py-10 text-center text-[13px]" style={{ color: 'var(--jin-muted)' }}>
              {s.noMatches}
            </p>
          ) : (
            filteredTurns.map((turn) => {
              const pinned = pinnedTurnIds.includes(turn.id);
              const copied = copiedTurnId === turn.id;
              return (
                <article key={turn.id} data-turn-id={turn.id} className="space-y-3">
                  <div className="flex items-center justify-between gap-4">
                    <span
                      className="text-[12px] font-semibold"
                      style={{
                        color:
                          turn.role === 'user'
                            ? 'var(--jin-fg)'
                            : turn.role === 'system'
                              ? 'var(--jin-muted)'
                              : turn.error
                                ? 'var(--jin-err)'
                                : 'var(--jin-accent)',
                      }}
                    >
                      {turn.role === 'user' ? 'You' : turn.role === 'system' ? 'System' : 'Jin'}
                    </span>
                    <div className="flex items-center gap-2">
                      {!compact && (
                        <>
                          <button
                            type="button"
                            onClick={() => onTogglePin(turn.id)}
                            aria-label={pinned ? 'Unpin message' : 'Pin message'}
                            aria-pressed={pinned}
                            className="rounded p-1 transition-opacity hover:opacity-80"
                            style={{ color: pinned ? 'var(--jin-accent)' : 'var(--jin-subtle)' }}
                          >
                            <Pin className="h-3.5 w-3.5" />
                          </button>
                          {turn.text && (
                            <button
                              type="button"
                              onClick={() => void handleCopyTurn(turn)}
                              aria-label="Copy message"
                              className="rounded p-1 transition-opacity hover:opacity-80"
                              style={{ color: copied ? 'var(--jin-ok)' : 'var(--jin-subtle)' }}
                            >
                              {copied ? <Check className="h-3.5 w-3.5" /> : <Copy className="h-3.5 w-3.5" />}
                            </button>
                          )}
                        </>
                      )}
                      <span className="font-mono text-[11px]" style={{ color: 'var(--jin-subtle)' }}>
                        {turn.timestamp}
                      </span>
                    </div>
                  </div>

                  {turn.thinking && !compact && (
                    <div
                      className="rounded-lg border"
                      style={{
                        backgroundColor: 'var(--jin-surface)',
                        borderColor: 'var(--jin-border)',
                      }}
                    >
                      <button
                        type="button"
                        onClick={() => toggleThinking(turn.id)}
                        className="flex w-full items-center gap-2 px-3 py-2 text-left font-mono text-[12px]"
                        style={{ color: 'var(--jin-muted)' }}
                      >
                        {expandedThinking[turn.id] ? (
                          <ChevronDown className="h-3.5 w-3.5" />
                        ) : (
                          <ChevronRight className="h-3.5 w-3.5" />
                        )}
                        <span>Reasoning</span>
                      </button>
                      {expandedThinking[turn.id] && (
                        <pre
                          className="border-t px-3 py-2 font-mono text-[12px] leading-relaxed whitespace-pre-wrap"
                          style={{
                            borderColor: 'var(--jin-border)',
                            color: 'var(--jin-muted)',
                          }}
                        >
                          {turn.thinking}
                        </pre>
                      )}
                    </div>
                  )}

                  {turn.toolCalls && turn.toolCalls.length > 0 && !showToolCards && (
                    <div className="font-mono text-[11px]" style={{ color: 'var(--jin-subtle)' }}>
                      {turn.toolCalls.length} tool call{turn.toolCalls.length === 1 ? '' : 's'} hidden (/tools)
                    </div>
                  )}

                  {turn.toolCalls && turn.toolCalls.length > 0 && showToolCards && (
                    <div className="space-y-2">
                      {turn.toolCalls.map((tc) => {
                        const open = Boolean(expandedTools[tc.callId]);
                        return (
                          <div
                            key={tc.callId}
                            className="overflow-hidden rounded-lg border"
                            style={{
                              backgroundColor: 'var(--jin-surface)',
                              borderColor: 'var(--jin-border)',
                            }}
                          >
                            <button
                              type="button"
                              onClick={() => toggleTool(tc.callId)}
                              className="flex w-full items-center justify-between gap-2 px-3 py-2 text-left"
                            >
                              <span className="flex min-w-0 items-center gap-2 font-mono text-[12px]">
                                {tc.status === 'running' ? (
                                  <Loader2 className="h-3.5 w-3.5 shrink-0 animate-spin" style={{ color: 'var(--jin-accent)' }} />
                                ) : tc.status === 'ok' ? (
                                  <CheckCircle2 className="h-3.5 w-3.5 shrink-0" style={{ color: 'var(--jin-ok)' }} />
                                ) : (
                                  <XCircle className="h-3.5 w-3.5 shrink-0" style={{ color: 'var(--jin-err)' }} />
                                )}
                                <span className="truncate font-semibold" style={{ color: 'var(--jin-fg)' }}>
                                  {tc.tool}
                                </span>
                              </span>
                              {open ? (
                                <ChevronDown className="h-3.5 w-3.5 shrink-0" style={{ color: 'var(--jin-subtle)' }} />
                              ) : (
                                <ChevronRight className="h-3.5 w-3.5 shrink-0" style={{ color: 'var(--jin-subtle)' }} />
                              )}
                            </button>

                            {open && (
                              <div
                                className="space-y-2 border-t px-3 py-2 font-mono text-[12px]"
                                style={{ borderColor: 'var(--jin-border)' }}
                              >
                                {tc.args && (
                                  <pre
                                    className="max-h-32 overflow-auto whitespace-pre-wrap jin-scroll"
                                    style={{ color: 'var(--jin-subtle)' }}
                                  >
                                    {tc.args}
                                  </pre>
                                )}
                                {(tc.output || tc.progressLines.length > 0) && (
                                  <pre
                                    className="max-h-56 overflow-auto whitespace-pre-wrap jin-scroll"
                                    style={{ color: 'var(--jin-fg)' }}
                                  >
                                    {tc.output || tc.progressLines.join('\n')}
                                  </pre>
                                )}
                              </div>
                            )}
                          </div>
                        );
                      })}
                    </div>
                  )}

                  {turn.attachments && turn.attachments.length > 0 && (
                    <div className="flex flex-wrap gap-2">
                      {turn.attachments.map((img, i) => (
                        <div
                          key={`${img.name}-${i}`}
                          className="overflow-hidden rounded-lg border"
                          style={{
                            backgroundColor: 'var(--jin-surface)',
                            borderColor: 'var(--jin-border)',
                          }}
                        >
                          <img
                            src={`data:${img.mime};base64,${img.base64}`}
                            alt={img.name}
                            className="max-h-40 max-w-[220px] object-contain"
                          />
                          <div
                            className="border-t px-2 py-1 font-mono text-[10.5px]"
                            style={{ borderColor: 'var(--jin-border)', color: 'var(--jin-muted)' }}
                          >
                            {img.name}
                          </div>
                        </div>
                      ))}
                    </div>
                  )}

                  {turn.text && (
                    turn.role === 'assistant' && !turn.error ? (
                      <div className="select-text text-[14px]" style={{ color: 'var(--jin-fg)' }}>
                        <MarkdownContent content={turn.text} />
                      </div>
                    ) : (
                      <div
                        className="select-text text-[14px] leading-relaxed whitespace-pre-wrap"
                        style={{ color: turn.error ? 'var(--jin-err)' : 'var(--jin-fg)' }}
                      >
                        {turn.text}
                      </div>
                    )
                  )}

                  {turn.streaming && !turn.text && (
                    <div className="flex items-center gap-2 font-mono text-[12px]" style={{ color: 'var(--jin-muted)' }}>
                      <Loader2 className="h-3.5 w-3.5 animate-spin" />
                      <span>Thinking...</span>
                    </div>
                  )}

                  {!compact &&
                    turn.fileChanges &&
                    turn.fileChanges.map((fc, idx) => (
                      <div
                        key={`${fc.path}-${idx}`}
                        className="overflow-hidden rounded-lg border"
                        style={{
                          backgroundColor: 'var(--jin-surface)',
                          borderColor: 'var(--jin-border)',
                        }}
                      >
                        <button
                          type="button"
                          onClick={() => onOpenDiff(fc.path)}
                          className="flex w-full items-center justify-between border-b px-3.5 py-2 font-mono text-[12px]"
                          style={{
                            borderColor: 'var(--jin-border)',
                            color: 'var(--jin-muted)',
                          }}
                        >
                          <span className="truncate">{fc.path}</span>
                          <span className="shrink-0">
                            <span style={{ color: 'var(--jin-ok)' }}>+{fc.additions}</span>{' '}
                            <span style={{ color: 'var(--jin-err)' }}>-{fc.deletions}</span>
                          </span>
                        </button>
                        {fc.diff && (
                          <pre className="overflow-x-auto py-2 font-mono text-[12px] leading-6 jin-scroll">
                            {parseUnifiedDiff(fc.diff).map((line, i) => (
                              <div
                                key={i}
                                className="px-3.5"
                                style={{
                                  backgroundColor:
                                    line.kind === 'add'
                                      ? 'var(--jin-diff-add-bg)'
                                      : line.kind === 'del'
                                        ? 'var(--jin-diff-del-bg)'
                                        : 'transparent',
                                  color:
                                    line.kind === 'add'
                                      ? 'var(--jin-ok)'
                                      : line.kind === 'del'
                                        ? 'var(--jin-err)'
                                        : line.kind === 'hdr'
                                          ? 'var(--jin-accent)'
                                          : 'var(--jin-muted)',
                                }}
                              >
                                {line.text || ' '}
                              </div>
                            ))}
                          </pre>
                        )}
                      </div>
                    ))}

                  <div className="border-b pt-2" style={{ borderColor: 'var(--jin-border)' }} />
                </article>
              );
            })
          )}
          <div ref={transcriptEndRef} />
        </div>
      </div>

      {/* Composer */}
      <div
        className="relative shrink-0 border-t p-3 sm:p-4"
        style={{
          backgroundColor: 'var(--jin-surface)',
          borderColor: 'var(--jin-border)',
        }}
      >
        {/* Slash & @file Autocomplete Popup */}
        {!compact && acCount > 0 && (
          <div
            className="mx-auto mb-2 max-w-3xl overflow-hidden rounded-lg border shadow-lg"
            style={{
              backgroundColor: 'var(--jin-surface-elevated)',
              borderColor: 'var(--jin-border-strong)',
            }}
          >
            {acKind === 'slash-arg'
              ? slashArgMatches.map((item, idx) => {
                  const active = idx === acIndex;
                  return (
                    <button
                      key={`${item.insertText}-${idx}`}
                      type="button"
                      onMouseDown={(e) => {
                        e.preventDefault();
                        applyAutocomplete(idx);
                      }}
                      className="flex w-full items-center justify-between gap-3 px-3 py-2 text-left text-[12px]"
                      style={{
                        backgroundColor: active ? 'var(--jin-accent-soft)' : 'transparent',
                        color: 'var(--jin-fg)',
                      }}
                    >
                      <span className="flex min-w-0 items-center gap-2">
                        <span className="font-mono font-semibold" style={{ color: 'var(--jin-accent)' }}>
                          {item.label}
                        </span>
                        <span className="truncate" style={{ color: 'var(--jin-muted)' }}>
                          {item.description}
                        </span>
                      </span>
                      <kbd className="shrink-0 font-mono text-[10px]" style={{ color: 'var(--jin-subtle)' }}>
                        Tab
                      </kbd>
                    </button>
                  );
                })
              : acKind === 'slash'
                ? slashMatches.map((cmd, idx) => {
                    const active = idx === acIndex;
                    return (
                      <button
                        key={cmd.id}
                        type="button"
                        onMouseDown={(e) => {
                          e.preventDefault();
                          applyAutocomplete(idx);
                        }}
                        className="flex w-full items-center justify-between gap-3 px-3 py-2 text-left text-[12px]"
                        style={{
                          backgroundColor: active ? 'var(--jin-accent-soft)' : 'transparent',
                          color: 'var(--jin-fg)',
                        }}
                      >
                        <span className="flex min-w-0 items-center gap-2">
                          <span className="font-mono font-semibold" style={{ color: 'var(--jin-accent)' }}>
                            {cmd.name}
                          </span>
                          <span className="truncate" style={{ color: 'var(--jin-muted)' }}>
                            {getCommandDescription(cmd, language)}
                          </span>
                        </span>
                        {cmd.shortcut && (
                          <kbd className="shrink-0 font-mono text-[10px]" style={{ color: 'var(--jin-subtle)' }}>
                            {cmd.shortcut}
                          </kbd>
                        )}
                      </button>
                    );
                  })
                : mentionMatches.map((file, idx) => {
                    const active = idx === acIndex;
                    const isVirtual =
                      file.path === 'diff' ||
                      file.path === 'staged' ||
                      file.path === 'errors' ||
                      file.path === 'repo';
                    const virtualHint =
                      file.path === 'diff'
                        ? es ? 'Diff de trabajo' : 'Working diff'
                        : file.path === 'staged'
                          ? es ? 'Cambios staged' : 'Staged diff'
                          : file.path === 'errors'
                            ? es ? 'Errores recientes' : 'Recent errors'
                            : es ? 'Mapa del repo' : 'Repo map';
                    return (
                      <button
                        key={file.path}
                        type="button"
                        onMouseDown={(e) => {
                          e.preventDefault();
                          applyAutocomplete(idx);
                        }}
                        className="flex w-full items-center justify-between gap-3 px-3 py-1.5 text-left font-mono text-[12px]"
                        style={{
                          backgroundColor: active ? 'var(--jin-accent-soft)' : 'transparent',
                          color: active ? 'var(--jin-accent)' : 'var(--jin-fg)',
                        }}
                      >
                        <span className="truncate">
                          {isVirtual ? `@${file.path}` : file.path}
                        </span>
                        {isVirtual && (
                          <span className="shrink-0 font-sans text-[11px]" style={{ color: 'var(--jin-muted)' }}>
                            {virtualHint}
                          </span>
                        )}
                      </button>
                    );
                  })}
          </div>
        )}

        {/* Hidden file input for /attach */}
        <input
          ref={fileInputRef}
          type="file"
          multiple
          className="hidden"
          onChange={(e) => {
            void handleFilesSelected(e.target.files);
            e.target.value = '';
          }}
        />

        {/* Queued prompts banner */}
        {!compact && queuedPrompts.length > 0 && (
          <div
            className="mx-auto mb-2 max-w-3xl rounded-lg border px-3 py-2 text-[11.5px]"
            style={{
              backgroundColor: 'var(--jin-surface-elevated)',
              borderColor: 'var(--jin-border)',
            }}
          >
            <div className="mb-1 flex items-center justify-between">
              <span className="flex items-center gap-1.5 font-medium" style={{ color: 'var(--jin-accent)' }}>
                <ListPlus className="h-3.5 w-3.5" />
                {s.queuedPrompts} ({queuedPrompts.length})
              </span>
              <button
                type="button"
                onClick={onClearQueue}
                className="text-[11px] hover:underline"
                style={{ color: 'var(--jin-muted)' }}
              >
                {s.clearQueue}
              </button>
            </div>
            <div className="space-y-1">
              {queuedPrompts.map((q, idx) => (
                <div key={`${idx}-${q.prompt.slice(0, 12)}`} className="flex items-center gap-2">
                  <span className="min-w-0 flex-1 truncate font-mono text-[11px]" style={{ color: 'var(--jin-fg)' }}>
                    {idx + 1}. {q.prompt}
                    {q.attachments && q.attachments.length > 0 ? ` [${q.attachments.length} img]` : ''}
                  </span>
                  <button
                    type="button"
                    onClick={() => onRemoveQueuedPrompt(idx)}
                    className="rounded p-0.5 hover:bg-[var(--jin-hover)]"
                    style={{ color: 'var(--jin-subtle)' }}
                  >
                    <X className="h-3 w-3" />
                  </button>
                </div>
              ))}
            </div>
          </div>
        )}

        <div
          className={`mx-auto rounded-xl border p-2.5 ${compact ? 'max-w-none' : 'max-w-3xl'}`}
          style={{
            backgroundColor: 'var(--jin-bg)',
            borderColor: 'var(--jin-border-strong)',
          }}
          onDragOver={(e) => {
            if (e.dataTransfer.types.includes('Files')) e.preventDefault();
          }}
          onDrop={(e) => {
            if (e.dataTransfer.files.length > 0) {
              e.preventDefault();
              void handleFilesSelected(e.dataTransfer.files);
            }
          }}
        >
          {attachments.length > 0 && (
            <div className="mb-1.5 flex flex-wrap gap-1.5 px-1">
              {attachments.map((att) => (
                <span
                  key={att.id}
                  className="inline-flex items-center gap-1.5 rounded border px-2 py-0.5 font-mono text-[10.5px]"
                  style={{
                    borderColor: 'var(--jin-border)',
                    backgroundColor: 'var(--jin-surface-elevated)',
                    color: 'var(--jin-fg)',
                  }}
                >
                  {att.dataUrl ? (
                    <img
                      src={att.dataUrl}
                      alt={att.name}
                      className="h-4 w-4 rounded-sm object-cover"
                    />
                  ) : (
                    <Paperclip className="h-2.5 w-2.5 text-[var(--jin-accent)]" />
                  )}
                  <span className="max-w-[140px] truncate">{att.name}</span>
                  <button
                    type="button"
                    onClick={() => setAttachments((prev) => prev.filter((a) => a.id !== att.id))}
                    className="hover:text-[var(--jin-err)]"
                  >
                    <X className="h-2.5 w-2.5" />
                  </button>
                </span>
              ))}
            </div>
          )}

          <textarea
            ref={textareaRef}
            rows={2}
            value={draft}
            onChange={(e) => {
              setDraft(e.target.value);
              setHistoryIndex(-1);
            }}
            onKeyDown={(e) => {
              if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'r') {
                e.preventDefault();
                onOpenReverseSearch(promptHistory);
                return;
              }
              if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'g') {
                e.preventDefault();
                onOpenExpandedEditor(draft);
                return;
              }
              if (acCount > 0) {
                if (e.key === 'ArrowDown') {
                  e.preventDefault();
                  setAcIndex((prev) => (prev + 1) % acCount);
                  return;
                }
                if (e.key === 'ArrowUp') {
                  e.preventDefault();
                  setAcIndex((prev) => (prev - 1 + acCount) % acCount);
                  return;
                }
                if (e.key === 'Tab' || (e.key === 'Enter' && !e.shiftKey && acKind === 'mention')) {
                  e.preventDefault();
                  applyAutocomplete(acIndex);
                  return;
                }
                if (e.key === 'Escape') {
                  e.preventDefault();
                  setAcIndex(0);
                  return;
                }
              }

              if (e.key === 'ArrowUp' && !draft && promptHistory.length > 0) {
                e.preventDefault();
                const nextIdx = Math.min(promptHistory.length - 1, historyIndex + 1);
                setHistoryIndex(nextIdx);
                setDraft(promptHistory[nextIdx]);
                return;
              }
              if (e.key === 'ArrowDown' && historyIndex >= 0) {
                e.preventDefault();
                const nextIdx = historyIndex - 1;
                setHistoryIndex(nextIdx);
                setDraft(nextIdx >= 0 ? promptHistory[nextIdx] : '');
                return;
              }

              if (e.key === 'Enter' && !e.shiftKey) {
                e.preventDefault();
                handleSend();
              }
            }}
            aria-label="Prompt Jin"
            placeholder={s.promptPlaceholder}
            className="w-full resize-none bg-transparent px-1.5 py-1 text-[13px] leading-relaxed focus:outline-none"
            style={{ color: 'var(--jin-fg)' }}
          />
          <div className="mt-1.5 flex items-center justify-between gap-2 px-1">
            <div className="flex min-w-0 items-center gap-1">
              {!compact && (
                <>
                  <select
                    value={promptMode}
                    onChange={(e) => onChangePromptMode(e.target.value as PromptMode)}
                    aria-label="Prompt mode"
                    className="rounded border px-1.5 py-0.5 font-mono text-[10.5px] focus:outline-none"
                    style={{
                      backgroundColor: 'var(--jin-surface)',
                      borderColor: promptMode !== 'default' ? 'var(--jin-accent)' : 'var(--jin-border)',
                      color: promptMode !== 'default' ? 'var(--jin-accent)' : 'var(--jin-muted)',
                    }}
                  >
                    {PROMPT_MODES.map((m) => (
                      <option key={m.id} value={m.id}>
                        {language === 'es' ? m.labelEs : m.label}
                      </option>
                    ))}
                  </select>
                  <button
                    type="button"
                    onClick={() => fileInputRef.current?.click()}
                    title={s.attach}
                    className="rounded p-1 hover:bg-[var(--jin-hover)]"
                    style={{ color: 'var(--jin-muted)' }}
                  >
                    <Paperclip className="h-3.5 w-3.5" />
                  </button>
                  <button
                    type="button"
                    onClick={() => onOpenExpandedEditor(draft)}
                    title={s.expandEditor}
                    className="hidden rounded p-1 hover:bg-[var(--jin-hover)] sm:inline-flex"
                    style={{ color: 'var(--jin-muted)' }}
                  >
                    <Maximize2 className="h-3.5 w-3.5" />
                  </button>
                  <button
                    type="button"
                    onClick={() => onOpenReverseSearch(promptHistory)}
                    title={s.reverseSearch}
                    className="hidden rounded p-1 hover:bg-[var(--jin-hover)] sm:inline-flex"
                    style={{ color: 'var(--jin-muted)' }}
                  >
                    <History className="h-3.5 w-3.5" />
                  </button>
                  <button
                    type="button"
                    onClick={onOpenCopyPicker}
                    title={s.copyPicker}
                    className="hidden rounded p-1 hover:bg-[var(--jin-hover)] sm:inline-flex"
                    style={{ color: 'var(--jin-muted)' }}
                  >
                    <Copy className="h-3.5 w-3.5" />
                  </button>
                  {turns.length > 0 && (
                    <>
                      <button
                        type="button"
                        onClick={onUndoLastTurn}
                        title={s.undo}
                        className="hidden rounded p-1 hover:bg-[var(--jin-hover)] md:inline-flex"
                        style={{ color: 'var(--jin-muted)' }}
                      >
                        <Undo2 className="h-3.5 w-3.5" />
                      </button>
                      <button
                        type="button"
                        onClick={onRetryLastTurn}
                        title={s.retry}
                        className="hidden rounded p-1 hover:bg-[var(--jin-hover)] md:inline-flex"
                        style={{ color: 'var(--jin-muted)' }}
                      >
                        <RotateCcw className="h-3.5 w-3.5" />
                      </button>
                    </>
                  )}
                </>
              )}
              <span className="ml-1 hidden min-w-0 truncate font-mono text-[10.5px] lg:inline" style={{ color: 'var(--jin-subtle)' }}>
                {turnRunning
                  ? es
                    ? 'Ejecutando… (envía para encolar)'
                    : 'Running… (send to queue)'
                  : compact
                    ? es
                      ? 'Enter para enviar'
                      : 'Enter to send'
                    : config && config.contextTokens > 0
                      ? `${config.contextTokens.toLocaleString()} tok`
                      : s.enterToSend}
              </span>
            </div>

            <div className="flex shrink-0 items-center gap-1.5">
              {turnRunning && (draft.trim() || attachments.length > 0) && (
                <button
                  type="button"
                  onClick={handleSend}
                  aria-label={s.queuePrompt}
                  title={s.queuePrompt}
                  className="flex h-8 w-8 items-center justify-center rounded-lg border"
                  style={{
                    borderColor: 'var(--jin-accent)',
                    color: 'var(--jin-accent)',
                  }}
                >
                  <ListPlus className="h-4 w-4" />
                </button>
              )}
              {turnRunning ? (
                <button
                  type="button"
                  onClick={onCancelTurn}
                  aria-label={s.stopTurn}
                  className="flex h-8 w-8 items-center justify-center rounded-lg"
                  style={{
                    backgroundColor: 'var(--jin-err)',
                    color: '#ffffff',
                  }}
                >
                  <Square className="h-3.5 w-3.5 fill-current" />
                </button>
              ) : (
                <button
                  type="button"
                  onClick={handleSend}
                  disabled={!draft.trim() && attachments.length === 0}
                  aria-label={s.sendPrompt}
                  className="flex h-8 w-8 items-center justify-center rounded-lg transition-opacity disabled:opacity-40"
                  style={{
                    backgroundColor: 'var(--jin-accent)',
                    color: 'var(--jin-accent-fg)',
                  }}
                >
                  <ArrowUp className="h-4 w-4" />
                </button>
              )}
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}
