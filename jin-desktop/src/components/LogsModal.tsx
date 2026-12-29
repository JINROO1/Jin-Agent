import { useEffect, useState } from 'react';
import { RefreshCw, ScrollText, X } from 'lucide-react';
import type { LogLine } from '../types';
import { fetchLogs } from '../utils/bridge';
import { getStrings, type Language } from '../utils/i18n';

interface LogsModalProps {
  open: boolean;
  connected: boolean;
  clientLogs: LogLine[];
  language: Language;
  limit?: number;
  onClose: () => void;
}

export function LogsModal({ open, connected, clientLogs, language, limit = 120, onClose }: LogsModalProps) {
  const s = getStrings(language);
  const [serverLogs, setServerLogs] = useState<LogLine[]>([]);
  const [loading, setLoading] = useState(false);

  const load = async () => {
    if (!connected) {
      setServerLogs([]);
      return;
    }
    setLoading(true);
    try {
      const list = await fetchLogs(limit);
      setServerLogs(list);
    } catch {
      setServerLogs([]);
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (open) void load();
  }, [open, connected, limit]);

  if (!open) return null;

  const combined = [...serverLogs, ...clientLogs];

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-xs"
      role="dialog"
      aria-modal="true"
      aria-label={s.logsTitle}
      onClick={onClose}
    >
      <div
        className="flex max-h-[80vh] w-full max-w-3xl flex-col overflow-hidden rounded-xl border border-[var(--jin-border-strong)] bg-[var(--jin-surface)] shadow-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-[var(--jin-border)] px-4 py-3">
          <div className="flex items-center gap-2">
            <ScrollText className="h-4 w-4 text-[var(--jin-accent)]" />
            <h2 className="text-sm font-semibold text-[var(--jin-fg)]">{s.logsTitle}</h2>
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

        <div className="jin-scroll flex-1 overflow-y-auto bg-[var(--jin-bg)] p-3 font-mono text-[11px] leading-relaxed">
          {combined.length === 0 ? (
            <p className="py-10 text-center text-xs text-[var(--jin-muted)]">
              {s.noLogsYet}
            </p>
          ) : (
            combined.map((line, i) => (
              <div
                key={`${i}-${line.timestamp}`}
                className="flex gap-2 border-b border-[var(--jin-border)]/40 py-1"
              >
                <span className="shrink-0 text-[var(--jin-subtle)]">{line.source}</span>
                <span
                  className={`shrink-0 uppercase ${
                    line.level === 'error'
                      ? 'text-[var(--jin-err)]'
                      : line.level === 'warn'
                        ? 'text-[var(--jin-warn)]'
                        : 'text-[var(--jin-accent)]'
                  }`}
                >
                  {line.level}
                </span>
                <span className="min-w-0 flex-1 break-all text-[var(--jin-fg)]">
                  {line.message}
                </span>
              </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
}
