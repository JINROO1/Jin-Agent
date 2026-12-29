import { useEffect, useState } from 'react';
import { History, RotateCcw, X } from 'lucide-react';
import type { CheckpointSummary } from '../types';
import { fetchCheckpoints, rollbackCheckpoints } from '../utils/bridge';
import { getStrings, type Language } from '../utils/i18n';

interface CheckpointsModalProps {
  open: boolean;
  connected: boolean;
  language: Language;
  onRolledBack: (summary: string) => void;
  onClose: () => void;
}

export function CheckpointsModal({
  open,
  connected,
  language,
  onRolledBack,
  onClose,
}: CheckpointsModalProps) {
  const s = getStrings(language);
  const [items, setItems] = useState<CheckpointSummary[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const load = async () => {
    if (!connected) {
      setItems([]);
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const list = await fetchCheckpoints();
      setItems(list);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (open) void load();
  }, [open, connected]);

  if (!open) return null;

  const handleRollback = async (steps: number) => {
    setError(null);
    try {
      const rolled = await rollbackCheckpoints(steps);
      onRolledBack(
        rolled.length > 0
          ? language === 'es'
            ? `Se restauraron ${rolled.length} checkpoint(s).`
            : `Rolled back ${rolled.length} checkpoint(s).`
          : language === 'es'
            ? 'No quedan checkpoints para restaurar.'
            : 'No checkpoints left to roll back.',
      );
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-xs"
      role="dialog"
      aria-modal="true"
      aria-label={s.checkpointsTitle}
      onClick={onClose}
    >
      <div
        className="flex max-h-[80vh] w-full max-w-xl flex-col overflow-hidden rounded-xl border border-[var(--jin-border-strong)] bg-[var(--jin-surface)] shadow-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-[var(--jin-border)] px-4 py-3">
          <div className="flex items-center gap-2">
            <History className="h-4 w-4 text-[var(--jin-accent)]" />
            <h2 className="text-sm font-semibold text-[var(--jin-fg)]">{s.checkpointsTitle}</h2>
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

        <div className="jin-scroll flex-1 space-y-2 overflow-y-auto p-4">
          {error && <p className="text-xs text-[var(--jin-err)]">{error}</p>}
          {!connected ? (
            <p className="py-10 text-center text-xs text-[var(--jin-muted)]">
              {s.offlineModalNotice}
            </p>
          ) : loading ? (
            <p className="py-10 text-center text-xs text-[var(--jin-muted)]">{s.loading}</p>
          ) : items.length === 0 ? (
            <p className="py-10 text-center text-xs text-[var(--jin-muted)]">
              {s.noCheckpointsYet}
            </p>
          ) : (
            items.map((cp, idx) => (
              <div
                key={`${cp.label}-${idx}`}
                className="flex items-center gap-3 rounded-lg border border-[var(--jin-border)] bg-[var(--jin-surface-elevated)] p-3"
              >
                <div className="min-w-0 flex-1">
                  <div className="font-mono text-xs font-medium text-[var(--jin-fg)]">
                    {cp.label}
                  </div>
                  <div className="mt-0.5 truncate font-mono text-[11px] text-[var(--jin-muted)]">
                    {cp.files.join(', ') || '—'}
                  </div>
                </div>
                <button
                  type="button"
                  onClick={() => void handleRollback(idx + 1)}
                  className="flex shrink-0 items-center gap-1 rounded-md border border-[var(--jin-border)] px-2.5 py-1 text-[11px] font-medium tabular-nums text-[var(--jin-fg)] hover:border-[var(--jin-accent)]"
                >
                  <RotateCcw className="h-3 w-3" />
                  {s.rollbackBtn} {idx + 1}
                </button>
              </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
}
