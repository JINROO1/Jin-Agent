import { useState } from 'react';
import {
  Check,
  Copy,
  Download,
  GitFork,
  History,
  Minimize2,
  Plus,
  Trash2,
  Undo2,
  X,
} from 'lucide-react';
import type { SessionSummary } from '../types';
import type { Language } from '../utils/i18n';

interface SessionsDrawerProps {
  open: boolean;
  onClose: () => void;
  sessions: SessionSummary[];
  activeSessionId: string;
  checkpointCount: number;
  onCreate: (name?: string) => void;
  onOpen: (id: string) => void;
  onRename: (id: string, name: string) => void;
  onFork: (id: string) => void;
  onDelete: (id: string) => void;
  onExport: (id: string) => void;
  onCompact: () => void;
  onRollback: () => void;
  language?: Language;
}

export function SessionsDrawer({
  open,
  onClose,
  sessions,
  activeSessionId,
  checkpointCount,
  onCreate,
  onOpen,
  onRename,
  onFork,
  onDelete,
  onExport,
  onCompact,
  onRollback,
  language = 'en',
}: SessionsDrawerProps) {
  const es = language === 'es';
  const [editingId, setEditingId] = useState<string | null>(null);
  const [draftName, setDraftName] = useState('');

  if (!open) return null;

  return (
    <div
      role="dialog"
      aria-label={es ? 'Gestor de sesiones' : 'Session Manager'}
      className="border-b px-5 py-4"
      style={{
        backgroundColor: 'var(--jin-surface)',
        borderColor: 'var(--jin-border)',
      }}
    >
      <div className="mb-3 flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <History className="h-4 w-4" style={{ color: 'var(--jin-accent)' }} />
          <h2 className="text-[13px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
            {es ? `Sesiones (${sessions.length})` : `Sessions (${sessions.length})`}
          </h2>
        </div>

        <div className="flex flex-wrap items-center gap-1.5">
          <button
            type="button"
            onClick={() => onCreate()}
            className="flex items-center gap-1 rounded-md px-2.5 py-1 text-[12px] font-medium whitespace-nowrap"
            style={{
              backgroundColor: 'var(--jin-accent)',
              color: 'var(--jin-accent-fg)',
            }}
          >
            <Plus className="h-3.5 w-3.5" />
            <span>{es ? 'Nueva' : 'New'}</span>
          </button>
          <button
            type="button"
            onClick={onCompact}
            className="flex items-center gap-1 rounded-md border px-2.5 py-1 text-[12px] font-medium whitespace-nowrap"
            style={{
              backgroundColor: 'var(--jin-bg)',
              borderColor: 'var(--jin-border)',
              color: 'var(--jin-fg)',
            }}
          >
            <Minimize2 className="h-3.5 w-3.5" />
            <span>{es ? 'Compactar' : 'Compact'}</span>
          </button>
          <button
            type="button"
            onClick={onRollback}
            disabled={checkpointCount === 0}
            className="flex items-center gap-1 rounded-md border px-2.5 py-1 text-[12px] font-medium whitespace-nowrap disabled:opacity-40"
            style={{
              backgroundColor: 'var(--jin-bg)',
              borderColor: 'var(--jin-border)',
              color: 'var(--jin-fg)',
            }}
          >
            <Undo2 className="h-3.5 w-3.5" />
            <span>{es ? `Deshacer (${checkpointCount})` : `Undo (${checkpointCount})`}</span>
          </button>
          <button
            type="button"
            onClick={onClose}
            aria-label={es ? 'Cerrar gestor de sesiones' : 'Close session manager'}
            className="rounded-md p-1"
            style={{ color: 'var(--jin-muted)' }}
          >
            <X className="h-4 w-4" />
          </button>
        </div>
      </div>

      {sessions.length === 0 ? (
        <p className="text-[12px]" style={{ color: 'var(--jin-muted)' }}>
          {es
            ? 'Aún no hay sesiones guardadas en este espacio de trabajo. Envía un prompt o pulsa Nueva.'
            : 'No persisted sessions yet for this workspace. Send a prompt or click New to start.'}
        </p>
      ) : (
        <div className="max-h-56 space-y-1 overflow-y-auto jin-scroll">
          {sessions.map((s) => {
            const active = s.id === activeSessionId;
            const editing = editingId === s.id;
            return (
              <div
                key={s.id}
                className="flex items-center justify-between gap-2 rounded-lg border px-3 py-2"
                style={{
                  backgroundColor: active ? 'var(--jin-accent-soft)' : 'var(--jin-bg)',
                  borderColor: active ? 'var(--jin-accent)' : 'var(--jin-border)',
                }}
              >
                {editing ? (
                  <form
                    className="flex min-w-0 flex-1 items-center gap-1.5"
                    onSubmit={(e) => {
                      e.preventDefault();
                      if (draftName.trim()) onRename(s.id, draftName.trim());
                      setEditingId(null);
                    }}
                  >
                    <input
                      autoFocus
                      type="text"
                      value={draftName}
                      onChange={(e) => setDraftName(e.target.value)}
                      aria-label="Rename session"
                      className="min-w-0 flex-1 rounded border px-2 py-1 text-[12px] focus:outline-none"
                      style={{
                        backgroundColor: 'var(--jin-surface)',
                        borderColor: 'var(--jin-border)',
                        color: 'var(--jin-fg)',
                      }}
                    />
                    <button
                      type="submit"
                      aria-label="Save session name"
                      className="rounded p-1"
                      style={{ color: 'var(--jin-accent)' }}
                    >
                      <Check className="h-3.5 w-3.5" />
                    </button>
                  </form>
                ) : (
                  <button
                    type="button"
                    onClick={() => onOpen(s.id)}
                    className="min-w-0 flex-1 text-left"
                  >
                    <div
                      className="truncate text-[13px] font-medium"
                      style={{ color: active ? 'var(--jin-accent)' : 'var(--jin-fg)' }}
                    >
                      {s.name}
                    </div>
                    <div className="font-mono text-[12px]" style={{ color: 'var(--jin-subtle)' }}>
                      {s.messageCount} msgs · {s.tokenCount} tok
                    </div>
                  </button>
                )}

                {!editing && (
                  <div className="flex shrink-0 items-center gap-1">
                    <button
                      type="button"
                      onClick={() => {
                        setEditingId(s.id);
                        setDraftName(s.name);
                      }}
                      aria-label={`Rename session ${s.name}`}
                      className="rounded p-1.5"
                      style={{ color: 'var(--jin-muted)' }}
                    >
                      <Copy className="h-3.5 w-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={() => onFork(s.id)}
                      aria-label={`Fork session ${s.name}`}
                      className="rounded p-1.5"
                      style={{ color: 'var(--jin-muted)' }}
                    >
                      <GitFork className="h-3.5 w-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={() => onExport(s.id)}
                      aria-label={`Export session ${s.name}`}
                      className="rounded p-1.5"
                      style={{ color: 'var(--jin-muted)' }}
                    >
                      <Download className="h-3.5 w-3.5" />
                    </button>
                    <button
                      type="button"
                      onClick={() => onDelete(s.id)}
                      aria-label={`Delete session ${s.name}`}
                      className="rounded p-1.5"
                      style={{ color: 'var(--jin-muted)' }}
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                    </button>
                  </div>
                )}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
