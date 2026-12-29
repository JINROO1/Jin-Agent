import { useEffect, useState } from 'react';
import { Brain, Plus, Search, Trash2, X } from 'lucide-react';
import type { MemoryEntry } from '../types';
import { addMemory, deleteMemory, fetchMemories } from '../utils/bridge';
import { getStrings, type Language } from '../utils/i18n';

interface MemoriesModalProps {
  open: boolean;
  connected: boolean;
  initialQuery?: string;
  language: Language;
  onClose: () => void;
}

export function MemoriesModal({ open, connected, initialQuery = '', language, onClose }: MemoriesModalProps) {
  const s = getStrings(language);
  const [query, setQuery] = useState(initialQuery);
  const [entries, setEntries] = useState<MemoryEntry[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [newContent, setNewContent] = useState('');
  const [newKind, setNewKind] = useState<'fact' | 'lesson'>('fact');
  const [newTags, setNewTags] = useState('');

  const load = async (q: string) => {
    if (!connected) {
      setEntries([]);
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const list = await fetchMemories(q);
      setEntries(list);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (open) {
      setQuery(initialQuery);
      void load(initialQuery);
    }
  }, [open, connected, initialQuery]);

  if (!open) return null;

  const handleAdd = async () => {
    if (!newContent.trim() || !connected) return;
    setError(null);
    try {
      const tags = newTags
        .split(',')
        .map((t) => t.trim())
        .filter(Boolean);
      const created = await addMemory({
        kind: newKind,
        content: newContent.trim(),
        tags,
        importance: 7,
      });
      setEntries((prev) => [created, ...prev]);
      setNewContent('');
      setNewTags('');
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  const handleDelete = async (id: string) => {
    try {
      await deleteMemory(id);
      setEntries((prev) => prev.filter((e) => e.id !== id));
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-xs"
      role="dialog"
      aria-modal="true"
      aria-label={s.memoriesTitle}
      onClick={onClose}
    >
      <div
        className="flex max-h-[84vh] w-full max-w-2xl flex-col overflow-hidden rounded-xl border border-[var(--jin-border-strong)] bg-[var(--jin-surface)] shadow-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-[var(--jin-border)] px-4 py-3">
          <div className="flex items-center gap-2">
            <Brain className="h-4 w-4 text-[var(--jin-accent)]" />
            <h2 className="text-sm font-semibold text-[var(--jin-fg)]">{s.memoriesTitle}</h2>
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

        <div className="space-y-3 border-b border-[var(--jin-border)] p-3">
          <div className="flex items-center gap-2 rounded-lg border border-[var(--jin-border)] bg-[var(--jin-bg)] px-2.5 py-1.5">
            <Search className="h-3.5 w-3.5 text-[var(--jin-subtle)]" />
            <input
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') void load(query);
              }}
              placeholder={s.searchMemoriesPlaceholder}
              className="flex-1 bg-transparent text-xs text-[var(--jin-fg)] placeholder:text-[var(--jin-subtle)] focus:outline-none"
            />
            <button
              type="button"
              onClick={() => void load(query)}
              className="rounded bg-[var(--jin-surface-elevated)] px-2 py-0.5 text-[11px] font-medium text-[var(--jin-fg)] hover:bg-[var(--jin-hover)]"
            >
              {s.searchBtn}
            </button>
          </div>

          {connected && (
            <div className="flex flex-col gap-2 rounded-lg border border-[var(--jin-border)] bg-[var(--jin-surface-elevated)] p-2.5 sm:flex-row sm:items-center">
              <select
                value={newKind}
                onChange={(e) => setNewKind(e.target.value === 'lesson' ? 'lesson' : 'fact')}
                className="rounded-md border border-[var(--jin-border)] bg-[var(--jin-bg)] px-2 py-1.5 text-xs text-[var(--jin-fg)]"
              >
                <option value="fact">{s.factLabel}</option>
                <option value="lesson">{s.lessonLabel}</option>
              </select>
              <input
                value={newContent}
                onChange={(e) => setNewContent(e.target.value)}
                placeholder={s.memoryContentPlaceholder}
                className="flex-1 rounded-md border border-[var(--jin-border)] bg-[var(--jin-bg)] px-2.5 py-1.5 text-xs text-[var(--jin-fg)] placeholder:text-[var(--jin-subtle)] focus:border-[var(--jin-accent)] focus:outline-none"
              />
              <input
                value={newTags}
                onChange={(e) => setNewTags(e.target.value)}
                placeholder="tags, csv"
                className="w-full rounded-md border border-[var(--jin-border)] bg-[var(--jin-bg)] px-2.5 py-1.5 text-xs text-[var(--jin-fg)] placeholder:text-[var(--jin-subtle)] sm:w-28"
              />
              <button
                type="button"
                disabled={!newContent.trim()}
                onClick={() => void handleAdd()}
                className="flex items-center justify-center gap-1 rounded-md bg-[var(--jin-accent)] px-2.5 py-1.5 text-xs font-semibold text-[var(--jin-accent-fg)] disabled:opacity-40"
              >
                <Plus className="h-3.5 w-3.5" />
                {s.save}
              </button>
            </div>
          )}

          {error && <p className="text-xs text-[var(--jin-err)]">{error}</p>}
        </div>

        <div className="jin-scroll flex-1 space-y-2 overflow-y-auto p-3">
          {!connected ? (
            <p className="py-10 text-center text-xs text-[var(--jin-muted)]">
              {s.offlineModalNotice}
            </p>
          ) : loading ? (
            <p className="py-10 text-center text-xs text-[var(--jin-muted)]">{s.loading}</p>
          ) : entries.length === 0 ? (
            <p className="py-10 text-center text-xs text-[var(--jin-muted)]">
              {s.noMemoriesMatch}
            </p>
          ) : (
            entries.map((m) => (
              <div
                key={m.id}
                className="flex items-start gap-3 rounded-lg border border-[var(--jin-border)] bg-[var(--jin-surface-elevated)] p-3"
              >
                <div className="min-w-0 flex-1">
                  <div className="mb-1 flex items-center gap-2 font-mono text-[10px] uppercase tracking-wide">
                    <span className="text-[var(--jin-accent)]">
                      {m.kind === 'lesson' ? s.lessonLabel : s.factLabel}
                    </span>
                    <span className="tabular-nums text-[var(--jin-subtle)]">imp {m.importance}/10</span>
                    {m.tags.length > 0 && (
                      <span className="truncate text-[var(--jin-muted)]">{m.tags.join(', ')}</span>
                    )}
                  </div>
                  <p className="whitespace-pre-wrap text-xs leading-relaxed text-[var(--jin-fg)]">
                    {m.content}
                  </p>
                </div>
                <button
                  type="button"
                  onClick={() => void handleDelete(m.id)}
                  className="rounded p-1 text-[var(--jin-subtle)] hover:bg-[var(--jin-hover)] hover:text-[var(--jin-err)]"
                  title={s.delete}
                  aria-label={s.delete}
                >
                  <Trash2 className="h-3.5 w-3.5" />
                </button>
              </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
}
