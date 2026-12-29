import { useMemo } from 'react';
import {
  CheckCircle2,
  Circle,
  FileDiff,
  GitBranch,
  ListTodo,
  Loader2,
  Pin,
  Wrench,
  X,
} from 'lucide-react';
import type {
  AgentTurn,
  DesktopConfigView,
  GitStatusResponse,
  ThinkingLevel,
} from '../types';
import { getStrings, type Language } from '../utils/i18n';
import { extractLatestTodos } from '../utils/parity';
import { estimateSessionCostUsd, formatUsdCost } from '../utils/workbench';

interface InspectorPanelProps {
  open: boolean;
  onClose: () => void;
  config: DesktopConfigView | null;
  turns: AgentTurn[];
  gitStatus: GitStatusResponse | null;
  pinnedTurnIds: string[];
  language: Language;
  onOpenDiff: (filePath?: string) => void;
  onChangeThinking?: (level: ThinkingLevel) => void;
  onJumpToTurn?: (turnId: string) => void;
}

export function InspectorPanel({
  open,
  onClose,
  config,
  turns,
  gitStatus,
  pinnedTurnIds,
  language,
  onOpenDiff,
  onChangeThinking,
  onJumpToTurn,
}: InspectorPanelProps) {
  const s = getStrings(language);
  const stats = useMemo(() => {
    let toolTotal = 0;
    let toolOk = 0;
    let toolErr = 0;
    const filesMap = new Map<string, { path: string; additions: number; deletions: number }>();

    for (const t of turns) {
      if (t.toolCalls) {
        for (const tc of t.toolCalls) {
          toolTotal += 1;
          if (tc.status === 'ok') toolOk += 1;
          else if (tc.status === 'error') toolErr += 1;
        }
      }
      if (t.fileChanges) {
        for (const fc of t.fileChanges) {
          const prev = filesMap.get(fc.path);
          filesMap.set(fc.path, {
            path: fc.path,
            additions: (prev?.additions || 0) + fc.additions,
            deletions: (prev?.deletions || 0) + fc.deletions,
          });
        }
      }
    }
    return {
      toolTotal,
      toolOk,
      toolErr,
      changedFiles: Array.from(filesMap.values()),
    };
  }, [turns]);
  const todos = useMemo(() => extractLatestTodos(turns), [turns]);

  if (!open) return null;

  const tokens = config?.contextTokens || 0;
  const limit = config?.compactionThreshold || 100_000;
  const pct = Math.min(100, Math.round((tokens / Math.max(1, limit)) * 100));
  const estCost = estimateSessionCostUsd(tokens, config?.defaultModel || '');
  const pinnedTurns = turns.filter((t) => pinnedTurnIds.includes(t.id));

  return (
    <div className="fixed inset-0 z-40 flex justify-end bg-black/40" onClick={onClose}>
      <aside
        aria-label={s.inspector}
        onClick={(e) => e.stopPropagation()}
        className="flex h-full w-full max-w-[320px] shrink-0 flex-col border-l shadow-2xl"
        style={{ backgroundColor: 'var(--jin-surface)', borderColor: 'var(--jin-border-strong)' }}
      >
        <div
          className="flex h-14 shrink-0 items-center justify-between border-b px-4"
          style={{ borderColor: 'var(--jin-border)' }}
        >
          <h2 className="text-[13px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
            {s.inspector}
          </h2>
          <button
            type="button"
            onClick={onClose}
            aria-label={s.close}
            className="rounded-md p-1.5"
            style={{ color: 'var(--jin-muted)' }}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

      <div className="min-h-0 flex-1 space-y-5 overflow-y-auto p-4 jin-scroll">
        {/* Context gauge */}
        <section className="space-y-2">
          <div className="flex items-center justify-between text-[12px]">
            <span className="font-medium" style={{ color: 'var(--jin-muted)' }}>
              {s.contextWindow}
            </span>
            <span className="font-mono tabular-nums" style={{ color: 'var(--jin-fg)' }}>
              {pct}%
            </span>
          </div>
          <div
            className="h-1.5 w-full overflow-hidden rounded-full"
            style={{ backgroundColor: 'var(--jin-border)' }}
          >
            <div
              className="h-full transition-all"
              style={{
                width: `${pct}%`,
                backgroundColor:
                  pct >= 85 ? 'var(--jin-err)' : pct >= 65 ? 'var(--jin-warn)' : 'var(--jin-accent)',
              }}
            />
          </div>
          <div
            className="flex items-center justify-between font-mono text-[11px] tabular-nums"
            style={{ color: 'var(--jin-subtle)' }}
          >
            <span>
              {tokens.toLocaleString()} / {limit.toLocaleString()} tok
            </span>
            <span>{formatUsdCost(estCost)}</span>
          </div>
        </section>

        {/* Thinking budget */}
        {config && onChangeThinking && (
          <section className="space-y-2 border-t pt-4" style={{ borderColor: 'var(--jin-border)' }}>
            <div className="text-[12px] font-medium" style={{ color: 'var(--jin-muted)' }}>
              {s.thinkingLevelLabel}
            </div>
            <div className="grid grid-cols-4 gap-1">
              {(['off', 'low', 'medium', 'high'] as ThinkingLevel[]).map((lvl) => {
                const active = config.thinkingLevel === lvl;
                return (
                  <button
                    key={lvl}
                    type="button"
                    onClick={() => onChangeThinking(lvl)}
                    className="rounded-md border px-1.5 py-1 text-[11px] font-medium capitalize"
                    style={{
                      backgroundColor: active ? 'var(--jin-accent-soft)' : 'var(--jin-bg)',
                      borderColor: active ? 'var(--jin-accent)' : 'var(--jin-border)',
                      color: active ? 'var(--jin-accent)' : 'var(--jin-muted)',
                    }}
                  >
                    {lvl}
                  </button>
                );
              })}
            </div>
          </section>
        )}

        {/* Git status */}
        <section className="space-y-2 border-t pt-4" style={{ borderColor: 'var(--jin-border)' }}>
          <div className="flex items-center justify-between">
            <span className="flex items-center gap-1.5 text-[12px] font-medium" style={{ color: 'var(--jin-muted)' }}>
              <GitBranch className="h-3.5 w-3.5" />
              {s.gitStatusLabel}
            </span>
            <button
              type="button"
              onClick={() => onOpenDiff()}
              className="text-[11px] font-medium hover:underline"
              style={{ color: 'var(--jin-accent)' }}
            >
              {s.openDiffLabel}
            </button>
          </div>
          <div className="font-mono text-[12px]" style={{ color: 'var(--jin-fg)' }}>
            {gitStatus?.available
              ? `${gitStatus.branch} · ${gitStatus.dirtyCount} changed`
              : s.bridgeOfflineStatus}
          </div>
        </section>

        {/* Tool stats */}
        <section className="space-y-2 border-t pt-4" style={{ borderColor: 'var(--jin-border)' }}>
          <div className="flex items-center gap-1.5 text-[12px] font-medium" style={{ color: 'var(--jin-muted)' }}>
            <Wrench className="h-3.5 w-3.5" />
            {s.toolCallsLabel}
          </div>
          <div className="grid grid-cols-3 gap-2 font-mono text-[12px] tabular-nums">
            <div>
              <div className="text-[11px]" style={{ color: 'var(--jin-subtle)' }}>Total</div>
              <div className="font-semibold" style={{ color: 'var(--jin-fg)' }}>{stats.toolTotal}</div>
            </div>
            <div>
              <div className="text-[11px]" style={{ color: 'var(--jin-subtle)' }}>OK</div>
              <div className="font-semibold" style={{ color: 'var(--jin-ok)' }}>{stats.toolOk}</div>
            </div>
            <div>
              <div className="text-[11px]" style={{ color: 'var(--jin-subtle)' }}>Err</div>
              <div className="font-semibold" style={{ color: 'var(--jin-err)' }}>{stats.toolErr}</div>
            </div>
          </div>
        </section>

        {/* Live Agent Tasks (todo) */}
        {todos.length > 0 && (
          <section className="space-y-2 border-t pt-4" style={{ borderColor: 'var(--jin-border)' }}>
            <div className="flex items-center justify-between text-[12px] font-medium" style={{ color: 'var(--jin-muted)' }}>
              <span className="flex items-center gap-1.5">
                <ListTodo className="h-3.5 w-3.5" />
                {s.agentTasksLabel}
              </span>
              <span className="font-mono text-[11px] tabular-nums" style={{ color: 'var(--jin-subtle)' }}>
                {todos.filter((t) => t.status === 'done').length}/{todos.length}
              </span>
            </div>
            <div className="space-y-1.5">
              {todos.map((item) => {
                const isDone = item.status === 'done';
                const isActive = item.status === 'in_progress';
                return (
                  <div
                    key={`${item.id}-${item.title}`}
                    className="flex items-start gap-2 rounded-md border px-2.5 py-1.5 text-[12px]"
                    style={{
                      backgroundColor: 'var(--jin-bg)',
                      borderColor: isActive ? 'var(--jin-accent)' : 'var(--jin-border)',
                    }}
                  >
                    {isDone ? (
                      <CheckCircle2 className="mt-0.5 h-3.5 w-3.5 shrink-0" style={{ color: 'var(--jin-ok)' }} />
                    ) : isActive ? (
                      <Loader2 className="mt-0.5 h-3.5 w-3.5 shrink-0 animate-spin" style={{ color: 'var(--jin-accent)' }} />
                    ) : (
                      <Circle className="mt-0.5 h-3.5 w-3.5 shrink-0" style={{ color: 'var(--jin-subtle)' }} />
                    )}
                    <span
                      className={isDone ? 'line-through opacity-70' : ''}
                      style={{ color: 'var(--jin-fg)' }}
                    >
                      {item.title}
                    </span>
                  </div>
                );
              })}
            </div>
          </section>
        )}

        {/* Changed files */}
        <section className="space-y-2 border-t pt-4" style={{ borderColor: 'var(--jin-border)' }}>
          <div className="flex items-center gap-1.5 text-[12px] font-medium" style={{ color: 'var(--jin-muted)' }}>
            <FileDiff className="h-3.5 w-3.5" />
            {s.sessionFileChanges} ({stats.changedFiles.length})
          </div>
          {stats.changedFiles.length === 0 ? (
            <p className="text-[12px]" style={{ color: 'var(--jin-subtle)' }}>
              {s.noEditedFiles}
            </p>
          ) : (
            <div className="space-y-1">
              {stats.changedFiles.map((fc) => (
                <button
                  key={fc.path}
                  type="button"
                  onClick={() => onOpenDiff(fc.path)}
                  className="flex w-full items-center justify-between gap-2 rounded-md border px-2.5 py-1.5 text-left font-mono text-[11px]"
                  style={{ backgroundColor: 'var(--jin-bg)', borderColor: 'var(--jin-border)' }}
                >
                  <span className="truncate" style={{ color: 'var(--jin-fg)' }}>{fc.path}</span>
                  <span className="shrink-0 tabular-nums">
                    <span style={{ color: 'var(--jin-ok)' }}>+{fc.additions}</span>{' '}
                    <span style={{ color: 'var(--jin-err)' }}>-{fc.deletions}</span>
                  </span>
                </button>
              ))}
            </div>
          )}
        </section>

        {/* Pinned messages */}
        <section className="space-y-2 border-t pt-4" style={{ borderColor: 'var(--jin-border)' }}>
          <div className="flex items-center gap-1.5 text-[12px] font-medium" style={{ color: 'var(--jin-muted)' }}>
            <Pin className="h-3.5 w-3.5" />
            {s.pinnedCount} ({pinnedTurns.length})
          </div>
          {pinnedTurns.length === 0 ? (
            <p className="text-[12px]" style={{ color: 'var(--jin-subtle)' }}>
              {s.pinHint}
            </p>
          ) : (
            <div className="space-y-1.5">
              {pinnedTurns.map((pt) => (
                <button
                  key={pt.id}
                  type="button"
                  title={s.jumpToMessage}
                  onClick={() => {
                    onJumpToTurn?.(pt.id);
                    onClose();
                  }}
                  className="w-full rounded-md border px-2.5 py-2 text-left text-[12px] transition hover:border-[var(--jin-accent)]"
                  style={{ backgroundColor: 'var(--jin-bg)', borderColor: 'var(--jin-border)', color: 'var(--jin-fg)' }}
                >
                  <div className="line-clamp-2">{pt.text || '(tool output)'}</div>
                </button>
              ))}
            </div>
          )}
        </section>
      </div>
      </aside>
    </div>
  );
}
