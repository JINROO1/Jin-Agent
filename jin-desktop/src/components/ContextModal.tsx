import { Layers, X } from 'lucide-react';
import type { AgentTurn, DesktopConfigView, PromptMode } from '../types';
import { getStrings, type Language } from '../utils/i18n';
import { estimateTurnTokens } from '../utils/parity';

interface ContextModalProps {
  open: boolean;
  config: DesktopConfigView | null;
  turns: AgentTurn[];
  promptMode: PromptMode;
  activeAgentName: string | null;
  connected: boolean;
  language: Language;
  onClose: () => void;
}

export function ContextModal({
  open,
  config,
  turns,
  promptMode,
  activeAgentName,
  connected,
  language,
  onClose,
}: ContextModalProps) {
  if (!open) return null;

  const s = getStrings(language);
  const tokens = config?.contextTokens ?? estimateTurnTokens(turns);
  const threshold = config?.compactionThreshold ?? 100000;
  const pct = Math.min(100, Math.round((tokens / Math.max(1, threshold)) * 100));
  const toolCount = turns.reduce((acc, t) => acc + (t.toolCalls?.length ?? 0), 0);

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-xs"
      role="dialog"
      aria-modal="true"
      aria-label={s.contextTitle}
      onClick={onClose}
    >
      <div
        className="w-full max-w-lg overflow-hidden rounded-xl border border-[var(--jin-border-strong)] bg-[var(--jin-surface)] shadow-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-[var(--jin-border)] px-4 py-3">
          <div className="flex items-center gap-2">
            <Layers className="h-4 w-4 text-[var(--jin-accent)]" />
            <h2 className="text-sm font-semibold text-[var(--jin-fg)]">{s.contextTitle}</h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded-md p-1 text-[var(--jin-muted)] hover:bg-[var(--jin-hover)] hover:text-[var(--jin-fg)]"
            aria-label={s.close}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="space-y-4 p-4">
          <div className="rounded-lg border border-[var(--jin-border)] bg-[var(--jin-surface-elevated)] p-3">
            <div className="mb-1.5 flex items-center justify-between text-xs">
              <span className="font-medium text-[var(--jin-fg)]">{s.tokenBudget}</span>
              <span className="font-mono tabular-nums text-[var(--jin-accent)]">
                {tokens.toLocaleString()} / {threshold.toLocaleString()} ({pct}%)
              </span>
            </div>
            <div className="h-2 overflow-hidden rounded-full bg-[var(--jin-bg)]">
              <div
                className="h-full rounded-full bg-[var(--jin-accent)] transition-all"
                style={{ width: `${pct}%` }}
              />
            </div>
          </div>

          <div className="grid grid-cols-2 gap-2.5 text-xs">
            <div className="rounded-lg border border-[var(--jin-border)] p-2.5">
              <div className="text-[11px] text-[var(--jin-subtle)]">{s.providerLabel}</div>
              <div className="mt-0.5 font-mono text-[var(--jin-fg)]">
                {config?.defaultProvider ?? (connected ? '—' : s.bridgeOfflineStatus)}
              </div>
            </div>
            <div className="rounded-lg border border-[var(--jin-border)] p-2.5">
              <div className="text-[11px] text-[var(--jin-subtle)]">{s.modelLabel}</div>
              <div className="mt-0.5 truncate font-mono text-[var(--jin-fg)]">
                {config?.defaultModel ?? '—'}
              </div>
            </div>
            <div className="rounded-lg border border-[var(--jin-border)] p-2.5">
              <div className="text-[11px] text-[var(--jin-subtle)]">{s.promptModeLabel}</div>
              <div className="mt-0.5 font-mono capitalize text-[var(--jin-accent)]">
                {promptMode}
              </div>
            </div>
            <div className="rounded-lg border border-[var(--jin-border)] p-2.5">
              <div className="text-[11px] text-[var(--jin-subtle)]">{s.thinkingLevelLabel}</div>
              <div className="mt-0.5 font-mono capitalize text-[var(--jin-fg)]">
                {config?.thinkingLevel ?? 'medium'}
              </div>
            </div>
            <div className="rounded-lg border border-[var(--jin-border)] p-2.5">
              <div className="text-[11px] text-[var(--jin-subtle)]">{s.turnsToolsLabel}</div>
              <div className="mt-0.5 font-mono tabular-nums text-[var(--jin-fg)]">
                {turns.length} / {toolCount}
              </div>
            </div>
            <div className="rounded-lg border border-[var(--jin-border)] p-2.5">
              <div className="text-[11px] text-[var(--jin-subtle)]">{s.maxIterationsLabel}</div>
              <div className="mt-0.5 font-mono tabular-nums text-[var(--jin-fg)]">
                {config?.maxToolIterations === 0 ? s.unlimited : (config?.maxToolIterations ?? s.unlimited)}
              </div>
            </div>
          </div>

          <div className="rounded-lg border border-[var(--jin-border)] p-3 text-xs">
            <div className="text-[11px] text-[var(--jin-subtle)]">{s.activeProfileLabel}</div>
            <div className="mt-0.5 font-medium text-[var(--jin-fg)]">
              {activeAgentName ?? s.defaultAgent}
            </div>
            {config?.workdir && (
              <div className="mt-2 truncate font-mono text-[11px] text-[var(--jin-muted)]">
                workdir: {config.workdir}
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
