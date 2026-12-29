import { useMemo, useState } from 'react';
import { Check, Code2, Copy, MessageSquareText, X } from 'lucide-react';
import type { AgentTurn } from '../types';
import { getStrings, type Language } from '../utils/i18n';
import { extractCopyableItems } from '../utils/parity';

interface CopyPickerModalProps {
  open: boolean;
  turns: AgentTurn[];
  language: Language;
  onClose: () => void;
}

export function CopyPickerModal({ open, turns, language, onClose }: CopyPickerModalProps) {
  const s = getStrings(language);
  const [filter, setFilter] = useState<'all' | 'code' | 'reply'>('all');
  const [copiedId, setCopiedId] = useState<string | null>(null);

  const items = useMemo(() => {
    const all = extractCopyableItems(turns);
    if (filter === 'all') return all;
    return all.filter((i) => i.kind === filter);
  }, [turns, filter]);

  if (!open) return null;

  const handleCopy = (id: string, content: string) => {
    void navigator.clipboard?.writeText(content).then(() => {
      setCopiedId(id);
      setTimeout(() => setCopiedId((prev) => (prev === id ? null : prev)), 1500);
    });
  };

  const tabLabel = (tab: 'all' | 'code' | 'reply') =>
    tab === 'all' ? s.allTab : tab === 'code' ? s.codeTab : s.replyTab;

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-xs"
      role="dialog"
      aria-modal="true"
      aria-label={s.copyPickerTitle}
      onClick={onClose}
    >
      <div
        className="flex max-h-[82vh] w-full max-w-2xl flex-col overflow-hidden rounded-xl border border-[var(--jin-border-strong)] bg-[var(--jin-surface)] shadow-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-[var(--jin-border)] px-4 py-3">
          <div className="flex items-center gap-2">
            <Copy className="h-4 w-4 text-[var(--jin-accent)]" />
            <h2 className="text-sm font-semibold text-[var(--jin-fg)]">{s.copyPickerTitle}</h2>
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

        <div className="flex items-center gap-2 border-b border-[var(--jin-border)] px-4 py-2">
          {(['all', 'code', 'reply'] as const).map((tab) => (
            <button
              key={tab}
              type="button"
              onClick={() => setFilter(tab)}
              className={`rounded-md px-2.5 py-1 text-xs font-medium capitalize transition ${
                filter === tab
                  ? 'bg-[var(--jin-accent-soft)] text-[var(--jin-accent)]'
                  : 'text-[var(--jin-muted)] hover:bg-[var(--jin-hover)] hover:text-[var(--jin-fg)]'
              }`}
            >
              {tabLabel(tab)}
            </button>
          ))}
          <span className="ml-auto font-mono text-[11px] tabular-nums text-[var(--jin-subtle)]">
            {items.length}
          </span>
        </div>

        <div className="jin-scroll flex-1 space-y-2 overflow-y-auto p-4">
          {items.length === 0 ? (
            <p className="py-10 text-center text-xs text-[var(--jin-muted)]">
              {s.noCopyableItems}
            </p>
          ) : (
            items.map((item) => {
              const isCopied = copiedId === item.id;
              return (
                <div
                  key={item.id}
                  className="overflow-hidden rounded-lg border border-[var(--jin-border)] bg-[var(--jin-surface-elevated)]"
                >
                  <div className="flex items-center gap-2 border-b border-[var(--jin-border)] px-3 py-2">
                    {item.kind === 'code' ? (
                      <Code2 className="h-3.5 w-3.5 shrink-0 text-[var(--jin-accent)]" />
                    ) : (
                      <MessageSquareText className="h-3.5 w-3.5 shrink-0 text-[var(--jin-muted)]" />
                    )}
                    <span className="min-w-0 flex-1 truncate text-xs font-medium text-[var(--jin-fg)]">
                      {item.label}
                    </span>
                    <span className="font-mono text-[10px] tabular-nums text-[var(--jin-subtle)]">
                      {item.turnTimestamp}
                    </span>
                    <button
                      type="button"
                      onClick={() => handleCopy(item.id, item.content)}
                      className="flex items-center gap-1 rounded-md border border-[var(--jin-border)] px-2 py-1 text-[11px] font-medium text-[var(--jin-fg)] hover:border-[var(--jin-accent)]"
                    >
                      {isCopied ? (
                        <>
                          <Check className="h-3 w-3 text-[var(--jin-ok)]" />
                          {s.copied}
                        </>
                      ) : (
                        <>
                          <Copy className="h-3 w-3" />
                          {s.copy}
                        </>
                      )}
                    </button>
                  </div>
                  <pre className="jin-scroll max-h-36 overflow-auto px-3 py-2 font-mono text-[11px] leading-relaxed text-[var(--jin-muted)]">
                    {item.content.slice(0, 600)}
                    {item.content.length > 600 ? '\n…' : ''}
                  </pre>
                </div>
              );
            })
          )}
        </div>
      </div>
    </div>
  );
}
