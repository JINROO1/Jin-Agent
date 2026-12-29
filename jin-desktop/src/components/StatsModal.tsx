import { useEffect, useState } from 'react';
import { BarChart3, RefreshCw, X } from 'lucide-react';
import type { AgentTurn, DesktopConfigView, SessionSummary, StatsResponse } from '../types';
import { fetchStats } from '../utils/bridge';
import { getStrings, type Language } from '../utils/i18n';
import { estimateTurnTokens } from '../utils/parity';

interface StatsModalProps {
  open: boolean;
  connected: boolean;
  config: DesktopConfigView | null;
  sessions: SessionSummary[];
  turns: AgentTurn[];
  language: Language;
  onClose: () => void;
}

export function StatsModal({ open, connected, config, sessions, turns, language, onClose }: StatsModalProps) {
  const s = getStrings(language);
  const [stats, setStats] = useState<StatsResponse | null>(null);
  const [loading, setLoading] = useState(false);

  const load = async () => {
    if (!connected) {
      setStats(null);
      return;
    }
    setLoading(true);
    try {
      const data = await fetchStats();
      setStats(data);
    } catch {
      setStats(null);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (open) void load();
  }, [open, connected]);

  if (!open) return null;

  const localTokens = estimateTurnTokens(turns);
  const activeTokens = stats?.activeTokens ?? config?.contextTokens ?? localTokens;
  const totalTokens = stats?.totalTokens ?? activeTokens;
  const cost = stats?.estimatedCostUsd ?? (totalTokens / 1_000_000) * 3;
  const threshold = stats?.compactionThreshold ?? config?.compactionThreshold ?? 100000;

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-xs"
      role="dialog"
      aria-modal="true"
      aria-label={s.statsTitle}
      onClick={onClose}
    >
      <div
        className="w-full max-w-lg overflow-hidden rounded-xl border border-[var(--jin-border-strong)] bg-[var(--jin-surface)] shadow-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-[var(--jin-border)] px-4 py-3">
          <div className="flex items-center gap-2">
            <BarChart3 className="h-4 w-4 text-[var(--jin-accent)]" />
            <h2 className="text-sm font-semibold text-[var(--jin-fg)]">{s.statsTitle}</h2>
          </div>
          <div className="flex items-center gap-1">
            {connected && (
              <button
                type="button"
                onClick={() => void load()}
                className="rounded-md p-1 text-[var(--jin-muted)] hover:bg-[var(--jin-hover)] hover:text-[var(--jin-fg)]"
                aria-label={s.refresh}
              >
                <RefreshCw className={`h-3.5 w-3.5 ${loading ? 'animate-spin' : ''}`} />
              </button>
            )}
            <button
              type="button"
              onClick={onClose}
              className="rounded-md p-1 text-[var(--jin-muted)] hover:bg-[var(--jin-hover)] hover:text-[var(--jin-fg)]"
              aria-label={s.close}
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        <div className="space-y-3 p-4">
          {!connected && (
            <p className="rounded-lg border border-[var(--jin-border)] bg-[var(--jin-surface-elevated)] px-3 py-2 text-xs text-[var(--jin-muted)]">
              {s.statsOfflineNote}
            </p>
          )}
          <div className="grid grid-cols-2 gap-2.5">
            <div className="rounded-lg border border-[var(--jin-border)] bg-[var(--jin-surface-elevated)] p-3">
              <div className="text-[11px] text-[var(--jin-subtle)]">{s.sessions}</div>
              <div className="mt-1 font-mono text-lg font-semibold tabular-nums text-[var(--jin-fg)]">
                {stats?.sessionCount ?? sessions.length}
              </div>
            </div>
            <div className="rounded-lg border border-[var(--jin-border)] bg-[var(--jin-surface-elevated)] p-3">
              <div className="text-[11px] text-[var(--jin-subtle)]">{s.estimatedCost}</div>
              <div className="mt-1 font-mono text-lg font-semibold tabular-nums text-[var(--jin-accent)]">
                ${cost.toFixed(4)}
              </div>
            </div>
            <div className="rounded-lg border border-[var(--jin-border)] bg-[var(--jin-surface-elevated)] p-3">
              <div className="text-[11px] text-[var(--jin-subtle)]">{s.activeSessionTokens}</div>
              <div className="mt-1 font-mono text-sm font-medium tabular-nums text-[var(--jin-fg)]">
                {activeTokens.toLocaleString()}
              </div>
              <div className="mt-0.5 font-mono text-[10px] tabular-nums text-[var(--jin-subtle)]">
                / {threshold.toLocaleString()}
              </div>
            </div>
            <div className="rounded-lg border border-[var(--jin-border)] bg-[var(--jin-surface-elevated)] p-3">
              <div className="text-[11px] text-[var(--jin-subtle)]">{s.cumulativeTokens}</div>
              <div className="mt-1 font-mono text-sm font-medium tabular-nums text-[var(--jin-fg)]">
                {totalTokens.toLocaleString()}
              </div>
              <div className="mt-0.5 font-mono text-[10px] tabular-nums text-[var(--jin-subtle)]">
                {stats?.totalMessages ?? turns.length} {s.messagesLabel}
              </div>
            </div>
          </div>

          <div className="grid grid-cols-2 gap-2.5 text-xs">
            <div className="rounded-lg border border-[var(--jin-border)] p-2.5">
              <span className="text-[var(--jin-subtle)]">{s.customAgents}: </span>
              <span className="font-mono tabular-nums text-[var(--jin-fg)]">{stats?.customAgentsCount ?? 0}</span>
            </div>
            <div className="rounded-lg border border-[var(--jin-border)] p-2.5">
              <span className="text-[var(--jin-subtle)]">{s.memories}: </span>
              <span className="font-mono tabular-nums text-[var(--jin-fg)]">{stats?.memoriesCount ?? 0}</span>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
