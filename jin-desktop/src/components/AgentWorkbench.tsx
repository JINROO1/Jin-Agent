import { useState } from 'react';
import {
  ArrowUp,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  History,
  Loader2,
  PanelRightOpen,
  Square,
  XCircle,
} from 'lucide-react';
import type {
  AgentTurn,
  ApprovalDecision,
  ApprovalPrompt,
  DesktopConfigView,
  DesktopToolbarActionRuntime,
  PreviewMode,
  SessionSummary,
} from '../types';
import { parseUnifiedDiff } from '../utils/workbench';
import { ApprovalBanner } from './ApprovalBanner';
import { SessionsDrawer } from './SessionsDrawer';

interface AgentWorkbenchProps {
  turns: AgentTurn[];
  config: DesktopConfigView | null;
  sessions: SessionSummary[];
  turnRunning: boolean;
  connected: boolean;
  approval: ApprovalPrompt | null;
  toolbarActions: DesktopToolbarActionRuntime[];
  onToolbarAction: (action: DesktopToolbarActionRuntime) => void;
  onSubmitPrompt: (prompt: string) => void;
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
  errorBanner: string | null;
  compact: boolean;
}

export function AgentWorkbench({
  turns,
  config,
  sessions,
  turnRunning,
  connected,
  approval,
  toolbarActions,
  onToolbarAction,
  onSubmitPrompt,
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
  errorBanner,
  compact,
}: AgentWorkbenchProps) {
  const [draft, setDraft] = useState('');
  const [sessionsOpen, setSessionsOpen] = useState(false);
  const [expandedTools, setExpandedTools] = useState<Record<string, boolean>>({});
  const [expandedThinking, setExpandedThinking] = useState<Record<string, boolean>>({});

  const handleSend = () => {
    const clean = draft.trim();
    if (!clean || turnRunning) return;
    onSubmitPrompt(clean);
    setDraft('');
  };

  const toggleTool = (id: string) =>
    setExpandedTools((prev) => ({ ...prev, [id]: !prev[id] }));

  const toggleThinking = (id: string) =>
    setExpandedThinking((prev) => ({ ...prev, [id]: !prev[id] }));

  return (
    <section
      aria-label="Agent Workbench"
      className={`flex min-h-0 flex-col ${
        compact ? 'w-[310px] shrink-0 border-r' : 'min-h-[420px] min-w-0 flex-1 lg:min-h-0'
      }`}
      style={{
        backgroundColor: 'var(--jin-bg)',
        borderColor: 'var(--jin-border)',
      }}
    >
      {/* Top workspace header */}
      <div
        className="flex h-14 shrink-0 items-center justify-between gap-2 border-b px-5"
        style={{
          backgroundColor: 'var(--jin-surface)',
          borderColor: 'var(--jin-border)',
        }}
      >
        <div className="min-w-0">
          <h1 className="truncate text-[14px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
            {compact ? 'Session Context' : config?.activeSessionName || 'Jin Desktop Workbench'}
          </h1>
          {!compact && (
            <button
              type="button"
              onClick={onOpenProviders}
              className="truncate font-mono text-[12px] hover:underline"
              style={{ color: 'var(--jin-muted)' }}
            >
              {config
                ? `${config.defaultProvider} / ${config.defaultModel}`
                : 'Connecting to Jin core...'}
            </button>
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
                className="rounded-md border px-2.5 py-1.5 text-[12px] font-medium whitespace-nowrap"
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
              onClick={() => setSessionsOpen((v) => !v)}
              aria-expanded={sessionsOpen}
              className="flex items-center gap-1.5 rounded-md border px-2.5 py-1.5 text-[12px] font-medium whitespace-nowrap"
              style={{
                backgroundColor: sessionsOpen ? 'var(--jin-accent-soft)' : 'var(--jin-bg)',
                borderColor: sessionsOpen ? 'var(--jin-accent)' : 'var(--jin-border)',
                color: sessionsOpen ? 'var(--jin-accent)' : 'var(--jin-fg)',
              }}
            >
              <History className="h-3.5 w-3.5" />
              <span>Sessions</span>
            </button>

            {previewMode === 'hidden' && (
              <button
                type="button"
                onClick={() => onChangePreviewMode('split')}
                className="flex shrink-0 items-center gap-1.5 rounded-md border px-3 py-1.5 text-[12px] font-medium whitespace-nowrap"
                style={{
                  backgroundColor: 'var(--jin-bg)',
                  borderColor: 'var(--jin-border)',
                  color: 'var(--jin-fg)',
                }}
              >
                <PanelRightOpen className="h-3.5 w-3.5" />
                <span>Preview</span>
              </button>
            )}
          </div>
        )}
      </div>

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
        />
      )}

      {errorBanner && (
        <div
          role="alert"
          className="mx-5 mt-3 rounded-lg border px-3.5 py-2 text-[12px]"
          style={{
            backgroundColor: 'var(--jin-surface)',
            borderColor: 'var(--jin-err)',
            color: 'var(--jin-err)',
          }}
        >
          {errorBanner}
        </div>
      )}

      {approval && <ApprovalBanner request={approval} onDecide={onResolveApproval} />}

      {/* Transcript */}
      <div className="min-h-0 flex-1 overflow-y-auto px-5 py-6 jin-scroll">
        <div className={`mx-auto space-y-6 ${compact ? 'max-w-none' : 'max-w-3xl'}`}>
          {turns.length === 0 ? (
            <div className="py-12 text-center">
              <h2 className="text-[16px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                {config?.workdir && !config.workdir.endsWith('/applet')
                  ? `Ready in ${config.workdir.split('/').pop()}`
                  : 'Ready to build'}
              </h2>
              <p
                className="mx-auto mt-2.5 max-w-md text-[13px] leading-relaxed tracking-[0.01em]"
                style={{ color: 'var(--jin-muted)' }}
              >
                Prompts stream directly through Jin Agent&apos;s Rust engine with real tool calls, approval gates, unified diffs, and automatic Live Preview reloads.
              </p>
              {!compact && (
                <div className="mt-5 flex flex-wrap justify-center gap-2">
                  <button
                    type="button"
                    onClick={() => onSubmitPrompt('/tool-demo list')}
                    disabled={turnRunning || !connected}
                    className="rounded-md border px-3 py-1.5 font-mono text-[12px] disabled:opacity-40"
                    style={{
                      backgroundColor: 'var(--jin-surface)',
                      borderColor: 'var(--jin-border)',
                      color: 'var(--jin-fg)',
                    }}
                  >
                    /tool-demo list
                  </button>
                  <button
                    type="button"
                    onClick={onOpenProviders}
                    className="rounded-md border px-3 py-1.5 text-[12px] font-medium"
                    style={{
                      backgroundColor: 'var(--jin-surface)',
                      borderColor: 'var(--jin-border)',
                      color: 'var(--jin-accent)',
                    }}
                  >
                    Configure provider
                  </button>
                </div>
              )}
            </div>
          ) : (
            turns.map((turn) => (
              <article key={turn.id} className="space-y-3">
                <div className="flex items-baseline justify-between gap-4">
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
                  <span className="font-mono text-[12px]" style={{ color: 'var(--jin-subtle)' }}>
                    {turn.timestamp}
                  </span>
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

                {turn.toolCalls && turn.toolCalls.length > 0 && (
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

                {turn.text && (
                  <div
                    className="text-[14px] leading-relaxed whitespace-pre-wrap"
                    style={{ color: turn.error ? 'var(--jin-err)' : 'var(--jin-fg)' }}
                  >
                    {turn.text}
                  </div>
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
                      <div
                        className="flex items-center justify-between border-b px-3.5 py-2 font-mono text-[12px]"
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
                      </div>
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
            ))
          )}
        </div>
      </div>

      {/* Composer */}
      <div
        className="shrink-0 border-t p-4"
        style={{
          backgroundColor: 'var(--jin-surface)',
          borderColor: 'var(--jin-border)',
        }}
      >
        <div
          className={`mx-auto rounded-xl border p-2.5 ${compact ? 'max-w-none' : 'max-w-3xl'}`}
          style={{
            backgroundColor: 'var(--jin-bg)',
            borderColor: 'var(--jin-border-strong)',
          }}
        >
          <textarea
            rows={2}
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && !e.shiftKey) {
                e.preventDefault();
                handleSend();
              }
            }}
            aria-label="Prompt Jin"
            placeholder="Ask Jin to inspect, edit, or build a UI..."
            className="w-full resize-none bg-transparent px-1.5 py-1 text-[13px] leading-relaxed focus:outline-none"
            style={{ color: 'var(--jin-fg)' }}
          />
          <div className="mt-1.5 flex items-center justify-between gap-2 px-1">
            <span className="truncate font-mono text-[12px]" style={{ color: 'var(--jin-subtle)' }}>
              {turnRunning
                ? 'Running agent turn...'
                : compact
                  ? 'Enter to send'
                  : config && config.contextTokens > 0
                    ? `${config.contextTokens} tok · Ctrl+Shift+P expands preview`
                    : 'Enter to send · Ctrl+Shift+P expands preview'}
            </span>
            {turnRunning ? (
              <button
                type="button"
                onClick={onCancelTurn}
                aria-label="Stop running turn"
                className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg"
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
                disabled={!draft.trim()}
                aria-label="Send prompt"
                className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg transition-opacity disabled:opacity-40"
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
    </section>
  );
}
