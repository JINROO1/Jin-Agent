import { useCallback, useEffect, useState } from 'react';
import { Cpu, Play, RefreshCw, Send, Square, X } from 'lucide-react';
import type { DesktopConfigView, SubagentProfile, SubagentSummary } from '../types';
import { fetchSubagents, spawnSubagent, steerSubagent, stopSubagent } from '../utils/bridge';
import type { Language } from '../utils/i18n';

interface SubagentManagerModalProps {
  open: boolean;
  onClose: () => void;
  config: DesktopConfigView | null;
  connected: boolean;
  onSubmitPrompt: (prompt: string) => void;
  language?: Language;
}

const DEFAULT_PROFILES: SubagentProfile[] = [
  { id: 'reviewer', label: 'Reviewer', description: 'Code review, structural checks, and regression detection' },
  { id: 'tester', label: 'Tester', description: 'Unit tests, edge cases, and build verification' },
  { id: 'security', label: 'Security', description: 'Capability gates, traversal guards, and secret audits' },
  { id: 'coder', label: 'Coder', description: 'Multi-file implementation and clean refactoring' },
];

export function SubagentManagerModal({
  open,
  onClose,
  config,
  connected,
  onSubmitPrompt,
  language = 'en',
}: SubagentManagerModalProps) {
  const es = language === 'es';
  const [profiles, setProfiles] = useState<SubagentProfile[]>(DEFAULT_PROFILES);
  const [subagents, setSubagents] = useState<SubagentSummary[]>([]);
  const [selectedRole, setSelectedRole] = useState<string>('reviewer');
  const [taskPrompt, setTaskPrompt] = useState('');
  const [steerInputs, setSteerInputs] = useState<Record<string, string>>({});
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const loadSubagents = useCallback(async () => {
    if (!connected) {
      setError(
        es
          ? 'Puente Rust sin conexión. Inicia jin-desktop-bridge para lanzar y gestionar subagentes.'
          : 'Rust bridge offline. Start jin-desktop-bridge to spawn and manage subagents.',
      );
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const res = await fetchSubagents();
      if (res.profiles.length > 0) setProfiles(res.profiles);
      setSubagents(res.subagents);
    } catch (err) {
      setError(
        err instanceof Error
          ? err.message
          : es
            ? 'No se pudieron cargar los subagentes.'
            : 'Unable to load subagents.',
      );
    } finally {
      setLoading(false);
    }
  }, [connected, es]);

  useEffect(() => {
    if (open) void loadSubagents();
  }, [open, loadSubagents]);

  if (!open) return null;

  const handleSpawn = async () => {
    const clean = taskPrompt.trim();
    if (!clean) return;
    if (!connected) {
      onSubmitPrompt(`/agent sub ${selectedRole} ${clean}`);
      setTaskPrompt('');
      onClose();
      return;
    }
    setError(null);
    try {
      const updated = await spawnSubagent(selectedRole, clean);
      setSubagents(updated);
      setTaskPrompt('');
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to spawn subagent.');
    }
  };

  const handleStop = async (id: string) => {
    try {
      const updated = await stopSubagent(id);
      setSubagents(updated);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to stop subagent.');
    }
  };

  const handleSteer = async (id: string) => {
    const msg = (steerInputs[id] || '').trim();
    if (!msg) return;
    try {
      const updated = await steerSubagent(id, msg);
      setSubagents(updated);
      setSteerInputs((prev) => ({ ...prev, [id]: '' }));
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to steer subagent.');
    }
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={es ? 'Gestor de subagentes' : 'Subagent Manager'}
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4"
      onClick={onClose}
    >
      <div
        className="flex max-h-[85vh] w-full max-w-2xl flex-col overflow-hidden rounded-xl border shadow-2xl"
        style={{ backgroundColor: 'var(--jin-surface)', borderColor: 'var(--jin-border-strong)' }}
        onClick={(e) => e.stopPropagation()}
      >
        <div
          className="flex shrink-0 items-center justify-between border-b px-5 py-4"
          style={{ borderColor: 'var(--jin-border)' }}
        >
          <div className="flex items-center gap-2.5">
            <Cpu className="h-4 w-4" style={{ color: 'var(--jin-accent)' }} />
            <div>
              <h2 className="text-[15px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                {es ? 'Subagentes y perfiles' : 'Subagents & Profiles'}
              </h2>
              {config && (
                <p className="font-mono text-[11px]" style={{ color: 'var(--jin-muted)' }}>
                  {es ? 'Principal' : 'Primary'}: {config.defaultProvider} / {config.defaultModel} · thinking {config.thinkingLevel}
                </p>
              )}
            </div>
          </div>
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              onClick={() => void loadSubagents()}
              aria-label={es ? 'Actualizar subagentes' : 'Refresh subagents'}
              className="rounded-md p-1.5"
              style={{ color: 'var(--jin-muted)' }}
            >
              <RefreshCw className={`h-4 w-4 ${loading ? 'animate-spin' : ''}`} />
            </button>
            <button
              type="button"
              onClick={onClose}
              aria-label={es ? 'Cerrar gestor de subagentes' : 'Close subagent manager'}
              className="rounded-md p-1.5"
              style={{ color: 'var(--jin-muted)' }}
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        <div className="min-h-0 flex-1 space-y-5 overflow-y-auto p-5 jin-scroll">
          {error && (
            <div
              className="rounded-lg border px-3.5 py-2.5 text-[12px]"
              style={{ backgroundColor: 'var(--jin-bg)', borderColor: 'var(--jin-warn)', color: 'var(--jin-warn)' }}
            >
              {error}
            </div>
          )}

          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
            {profiles.map((sub) => {
              const active = selectedRole === sub.id;
              return (
                <button
                  key={sub.id}
                  type="button"
                  onClick={() => setSelectedRole(sub.id)}
                  aria-pressed={active}
                  className="rounded-lg border p-3 text-left transition-colors"
                  style={{
                    backgroundColor: active ? 'var(--jin-accent-soft)' : 'var(--jin-bg)',
                    borderColor: active ? 'var(--jin-accent)' : 'var(--jin-border)',
                  }}
                >
                  <div className="text-[13px] font-semibold" style={{ color: active ? 'var(--jin-accent)' : 'var(--jin-fg)' }}>
                    {sub.label}
                  </div>
                  <div className="mt-1 text-[12px] leading-snug" style={{ color: 'var(--jin-muted)' }}>
                    {sub.description}
                  </div>
                </button>
              );
            })}
          </div>

          <div className="space-y-2">
            <label className="text-[12px] font-medium" style={{ color: 'var(--jin-muted)' }}>
              {es ? 'Instrucción de tarea' : 'Task instruction'}
            </label>
            <textarea
              value={taskPrompt}
              onChange={(e) => setTaskPrompt(e.target.value)}
              placeholder={
                es
                  ? 'Audita archivos del espacio de trabajo y reporta pruebas fallidas...'
                  : 'Audit workspace files for traversal guards and report failing tests...'
              }
              rows={3}
              className="w-full rounded-lg border p-3 text-[13px] outline-none"
              style={{ backgroundColor: 'var(--jin-bg)', borderColor: 'var(--jin-border)', color: 'var(--jin-fg)' }}
            />
            <div className="flex justify-end gap-2">
              <button
                type="button"
                onClick={() => void handleSpawn()}
                disabled={!taskPrompt.trim()}
                className="flex items-center gap-1.5 rounded-lg px-4 py-2 text-[13px] font-semibold disabled:opacity-40"
                style={{ backgroundColor: 'var(--jin-accent)', color: 'var(--jin-accent-fg)' }}
              >
                <Play className="h-3.5 w-3.5 fill-current" />
                <span>{es ? 'Encolar subagente' : 'Queue Subagent'}</span>
              </button>
            </div>
          </div>

          {subagents.length > 0 && (
            <div className="space-y-2.5 border-t pt-4" style={{ borderColor: 'var(--jin-border)' }}>
              <h3 className="text-[12px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                {es
                  ? `Subagentes activos y recientes (${subagents.length})`
                  : `Active & recent subagents (${subagents.length})`}
              </h3>
              <div className="space-y-2">
                {subagents.map((item) => (
                  <div
                    key={item.id}
                    className="space-y-2 rounded-lg border p-3"
                    style={{ backgroundColor: 'var(--jin-bg)', borderColor: 'var(--jin-border)' }}
                  >
                    <div className="flex items-start justify-between gap-2">
                      <div className="min-w-0">
                        <div className="flex items-center gap-2 font-mono text-[12px]">
                          <span className="font-semibold" style={{ color: 'var(--jin-accent)' }}>
                            {item.role}
                          </span>
                          <span style={{ color: 'var(--jin-subtle)' }}>{item.status}</span>
                        </div>
                        <p className="mt-1 text-[13px]" style={{ color: 'var(--jin-fg)' }}>
                          {item.task}
                        </p>
                        <p className="mt-0.5 text-[12px]" style={{ color: 'var(--jin-muted)' }}>
                          {item.outputPreview}
                        </p>
                      </div>
                      {item.status !== 'stopped' && (
                        <button
                          type="button"
                          onClick={() => void handleStop(item.id)}
                          aria-label={es ? `Detener ${item.id}` : `Stop ${item.id}`}
                          className="shrink-0 rounded-md border p-1.5"
                          style={{ borderColor: 'var(--jin-border)', color: 'var(--jin-err)' }}
                        >
                          <Square className="h-3.5 w-3.5 fill-current" />
                        </button>
                      )}
                    </div>
                    <div className="flex items-center gap-2">
                      <input
                        type="text"
                        value={steerInputs[item.id] || ''}
                        onChange={(e) =>
                          setSteerInputs((prev) => ({ ...prev, [item.id]: e.target.value }))
                        }
                        placeholder={es ? 'Instrucción para redirigir...' : 'Steer instruction...'}
                        className="min-w-0 flex-1 rounded-md border px-2.5 py-1 text-[12px] outline-none"
                        style={{
                          backgroundColor: 'var(--jin-surface)',
                          borderColor: 'var(--jin-border)',
                          color: 'var(--jin-fg)',
                        }}
                      />
                      <button
                        type="button"
                        onClick={() => void handleSteer(item.id)}
                        aria-label={es ? 'Enviar instrucción' : 'Send steering instruction'}
                        className="flex items-center gap-1 rounded-md border px-2.5 py-1 text-[12px] font-medium"
                        style={{ borderColor: 'var(--jin-border)', color: 'var(--jin-fg)' }}
                      >
                        <Send className="h-3 w-3" />
                        <span>{es ? 'Redirigir' : 'Steer'}</span>
                      </button>
                    </div>
                  </div>
                ))}
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
