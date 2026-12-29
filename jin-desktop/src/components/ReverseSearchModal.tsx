import { useEffect, useMemo, useRef, useState } from 'react';
import { History, Search, Trash2, X } from 'lucide-react';
import { getStrings, type Language } from '../utils/i18n';
import { filterHistoryFuzzy } from '../utils/parity';

interface ReverseSearchModalProps {
  open: boolean;
  history: string[];
  language: Language;
  onSelect: (prompt: string) => void;
  onClearHistory: () => void;
  onClose: () => void;
}

export function ReverseSearchModal({
  open,
  history,
  language,
  onSelect,
  onClearHistory,
  onClose,
}: ReverseSearchModalProps) {
  const s = getStrings(language);
  const [query, setQuery] = useState('');
  const [selected, setSelected] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);

  const matches = useMemo(() => filterHistoryFuzzy(history, query), [history, query]);

  useEffect(() => {
    if (open) {
      setQuery('');
      setSelected(0);
      setTimeout(() => inputRef.current?.focus(), 20);
    }
  }, [open]);

  useEffect(() => {
    setSelected(0);
  }, [query]);

  if (!open) return null;

  return (
    <div
      className="fixed inset-0 z-50 flex items-start justify-center bg-black/60 p-4 pt-20 backdrop-blur-xs"
      role="dialog"
      aria-modal="true"
      aria-label={s.reverseSearch}
      onClick={onClose}
    >
      <div
        className="flex max-h-[70vh] w-full max-w-xl flex-col overflow-hidden rounded-xl border border-[var(--jin-border-strong)] bg-[var(--jin-surface)] shadow-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center gap-2 border-b border-[var(--jin-border)] px-3 py-2.5">
          <Search className="h-4 w-4 text-[var(--jin-accent)]" />
          <input
            ref={inputRef}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'ArrowDown') {
                e.preventDefault();
                setSelected((i) => Math.min(matches.length - 1, i + 1));
              } else if (e.key === 'ArrowUp') {
                e.preventDefault();
                setSelected((i) => Math.max(0, i - 1));
              } else if (e.key === 'Enter' && matches[selected]) {
                e.preventDefault();
                onSelect(matches[selected]);
                onClose();
              } else if (e.key === 'Escape') {
                e.preventDefault();
                onClose();
              }
            }}
            placeholder={s.reverseSearchPlaceholder}
            className="flex-1 bg-transparent text-sm text-[var(--jin-fg)] placeholder:text-[var(--jin-subtle)] focus:outline-none"
          />
          {history.length > 0 && (
            <button
              type="button"
              onClick={onClearHistory}
              className="rounded p-1 text-[var(--jin-subtle)] hover:bg-[var(--jin-hover)] hover:text-[var(--jin-err)]"
              title={s.clearHistory}
              aria-label={s.clearHistory}
            >
              <Trash2 className="h-3.5 w-3.5" />
            </button>
          )}
          <button
            type="button"
            onClick={onClose}
            className="rounded p-1 text-[var(--jin-muted)] hover:bg-[var(--jin-hover)] hover:text-[var(--jin-fg)]"
            aria-label={s.close}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="jin-scroll flex-1 overflow-y-auto p-2">
          {matches.length === 0 ? (
            <div className="flex flex-col items-center justify-center gap-2 py-10 text-[var(--jin-muted)]">
              <History className="h-5 w-5 opacity-50" />
              <p className="text-xs">{s.noHistoryMatches}</p>
            </div>
          ) : (
            matches.map((entry, idx) => (
              <button
                key={`${idx}-${entry.slice(0, 20)}`}
                type="button"
                onClick={() => {
                  onSelect(entry);
                  onClose();
                }}
                className={`flex w-full items-center gap-2 rounded-lg px-3 py-2 text-left text-xs transition ${
                  idx === selected
                    ? 'bg-[var(--jin-accent-soft)] text-[var(--jin-fg)]'
                    : 'text-[var(--jin-muted)] hover:bg-[var(--jin-hover)] hover:text-[var(--jin-fg)]'
                }`}
              >
                <span className="w-5 shrink-0 font-mono text-[10px] tabular-nums text-[var(--jin-subtle)]">
                  {idx + 1}
                </span>
                <span className="min-w-0 flex-1 truncate font-mono">{entry}</span>
              </button>
            ))
          )}
        </div>
      </div>
    </div>
  );
}
