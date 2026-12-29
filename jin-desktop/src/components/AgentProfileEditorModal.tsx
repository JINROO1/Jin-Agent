import { useEffect, useState } from 'react';
import { Bot, Check, Plus, Trash2, X } from 'lucide-react';
import type { CustomAgentProfile, LinkedSubagentProfile } from '../types';
import { deleteAgentProfile, fetchAgentProfiles, saveAgentProfile } from '../utils/bridge';
import { getStrings, type Language } from '../utils/i18n';

interface AgentProfileEditorModalProps {
  open: boolean;
  connected: boolean;
  language: Language;
  activeAgentId: string | null;
  onSelectAgent: (profile: CustomAgentProfile | null) => void;
  onClose: () => void;
}

const LOCAL_KEY = 'jin-desktop-custom-agents';

function splitCsv(raw: string): string[] {
  return raw
    .split(',')
    .map((s) => s.trim())
    .filter(Boolean);
}

export function AgentProfileEditorModal({
  open,
  connected,
  language,
  activeAgentId,
  onSelectAgent,
  onClose,
}: AgentProfileEditorModalProps) {
  const s = getStrings(language);
  const es = language === 'es';
  const [profiles, setProfiles] = useState<CustomAgentProfile[]>([]);
  const [id, setId] = useState('');
  const [name, setName] = useState('');
  const [description, setDescription] = useState('');
  const [systemPrompt, setSystemPrompt] = useState('');
  const [provider, setProvider] = useState('');
  const [model, setModel] = useState('');
  const [allowedToolsRaw, setAllowedToolsRaw] = useState('');
  const [subagents, setSubagents] = useState<LinkedSubagentProfile[]>([]);
  const [newSubId, setNewSubId] = useState('');
  const [newSubName, setNewSubName] = useState('');
  const [newSubDesc, setNewSubDesc] = useState('');
  const [newSubPrompt, setNewSubPrompt] = useState('');
  const [newSubToolsRaw, setNewSubToolsRaw] = useState('');
  const [error, setError] = useState<string | null>(null);

  const loadLocal = (): CustomAgentProfile[] => {
    try {
      const raw = window.localStorage.getItem(LOCAL_KEY);
      if (raw) {
        const parsed = JSON.parse(raw);
        if (Array.isArray(parsed)) return parsed;
      }
    } catch {
      // ignore
    }
    return [];
  };

  const persistLocal = (list: CustomAgentProfile[]) => {
    try {
      window.localStorage.setItem(LOCAL_KEY, JSON.stringify(list));
    } catch {
      // ignore
    }
  };

  useEffect(() => {
    if (!open) return;
    setError(null);
    if (connected) {
      fetchAgentProfiles()
        .then((list) => setProfiles(list))
        .catch(() => setProfiles(loadLocal()));
    } else {
      setProfiles(loadLocal());
    }
  }, [open, connected]);

  if (!open) return null;

  const startEdit = (p: CustomAgentProfile) => {
    setId(p.id);
    setName(p.name);
    setDescription(p.description);
    setSystemPrompt(p.systemPrompt);
    setProvider(p.provider ?? '');
    setModel(p.model ?? '');
    setAllowedToolsRaw((p.allowedTools ?? []).join(', '));
    setSubagents(p.subagents ?? []);
    setError(null);
  };

  const resetForm = () => {
    setId('');
    setName('');
    setDescription('');
    setSystemPrompt('');
    setProvider('');
    setModel('');
    setAllowedToolsRaw('');
    setSubagents([]);
    setNewSubId('');
    setNewSubName('');
    setNewSubDesc('');
    setNewSubPrompt('');
    setNewSubToolsRaw('');
    setError(null);
  };

  const handleAddSubagent = () => {
    const slug = newSubId.trim().toLowerCase();
    if (!slug || !/^[a-z0-9_-]+$/.test(slug)) {
      setError(
        es
          ? 'Usa minúsculas, números, "-" o "_" para el ID del subagente.'
          : 'Use lowercase letters, digits, "-" or "_" for Subagent ID.',
      );
      return;
    }
    const sub: LinkedSubagentProfile = {
      id: slug,
      name: newSubName.trim() || slug,
      description: newSubDesc.trim(),
      systemPrompt: newSubPrompt.trim(),
      allowedTools: splitCsv(newSubToolsRaw),
    };
    setSubagents((prev) => [...prev.filter((x) => x.id !== slug), sub]);
    setNewSubId('');
    setNewSubName('');
    setNewSubDesc('');
    setNewSubPrompt('');
    setNewSubToolsRaw('');
    setError(null);
  };

  const handleSave = async () => {
    const slug = id.trim().toLowerCase();
    if (!slug || !/^[a-z0-9_-]+$/.test(slug)) {
      setError(
        es
          ? 'Usa minúsculas, números, "-" o "_" para el ID del agente.'
          : 'Use lowercase letters, digits, "-" or "_" for Agent ID.',
      );
      return;
    }
    const entry: CustomAgentProfile = {
      id: slug,
      name: name.trim() || slug,
      description: description.trim(),
      systemPrompt,
      provider: provider.trim() || null,
      model: model.trim() || null,
      allowedTools: splitCsv(allowedToolsRaw),
      subagents,
    };
    setError(null);
    if (connected) {
      try {
        const updated = await saveAgentProfile(entry);
        setProfiles(updated);
        persistLocal(updated);
        resetForm();
        return;
      } catch (err) {
        setError(err instanceof Error ? err.message : String(err));
        return;
      }
    }
    const next = [...profiles.filter((p) => p.id !== slug), entry];
    setProfiles(next);
    persistLocal(next);
    resetForm();
  };

  const handleDelete = async (targetId: string) => {
    if (connected) {
      try {
        const updated = await deleteAgentProfile(targetId);
        setProfiles(updated);
        persistLocal(updated);
        if (activeAgentId === targetId) onSelectAgent(null);
        return;
      } catch (err) {
        setError(err instanceof Error ? err.message : String(err));
        return;
      }
    }
    const next = profiles.filter((p) => p.id !== targetId);
    setProfiles(next);
    persistLocal(next);
    if (activeAgentId === targetId) onSelectAgent(null);
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-xs"
      role="dialog"
      aria-modal="true"
      aria-label={es ? 'Editor de agentes personalizados' : 'Custom Agents Editor'}
      onClick={onClose}
    >
      <div
        className="flex max-h-[88vh] w-full max-w-4xl flex-col overflow-hidden rounded-xl border border-[var(--jin-border-strong)] bg-[var(--jin-surface)] shadow-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-[var(--jin-border)] px-4 py-3">
          <div className="flex items-center gap-2">
            <Bot className="h-4 w-4 text-[var(--jin-accent)]" />
            <h2 className="text-sm font-semibold text-[var(--jin-fg)]">
              {es ? 'Agentes y prompts personalizados (/agent)' : 'Custom Agents & Prompts (/agent)'}
            </h2>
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

        <div className="grid flex-1 gap-4 overflow-hidden p-4 md:grid-cols-[240px_1fr]">
          <div className="jin-scroll flex flex-col gap-2 overflow-y-auto pr-1">
            <button
              type="button"
              onClick={() => onSelectAgent(null)}
              className={`flex items-center justify-between rounded-lg border px-3 py-2 text-left text-xs ${
                activeAgentId === null
                  ? 'border-[var(--jin-accent)] bg-[var(--jin-accent-soft)] text-[var(--jin-fg)]'
                  : 'border-[var(--jin-border)] text-[var(--jin-muted)] hover:bg-[var(--jin-hover)]'
              }`}
            >
              <span>{s.defaultAgent}</span>
              {activeAgentId === null && <Check className="h-3.5 w-3.5 text-[var(--jin-accent)]" />}
            </button>

            {profiles.map((p) => (
              <div
                key={p.id}
                className={`rounded-lg border p-2.5 text-xs ${
                  activeAgentId === p.id
                    ? 'border-[var(--jin-accent)] bg-[var(--jin-accent-soft)]'
                    : 'border-[var(--jin-border)] bg-[var(--jin-surface-elevated)]'
                }`}
              >
                <div className="flex items-center justify-between gap-1">
                  <button
                    type="button"
                    onClick={() => startEdit(p)}
                    className="min-w-0 flex-1 truncate text-left font-semibold text-[var(--jin-fg)] hover:underline"
                  >
                    {p.name}
                  </button>
                  <button
                    type="button"
                    onClick={() => void handleDelete(p.id)}
                    className="rounded p-0.5 text-[var(--jin-subtle)] hover:text-[var(--jin-err)]"
                    title={s.delete}
                  >
                    <Trash2 className="h-3 w-3" />
                  </button>
                </div>
                {p.description && (
                  <p className="mt-1 line-clamp-2 text-[11px] text-[var(--jin-muted)]">
                    {p.description}
                  </p>
                )}
                {(p.provider || p.model || (p.subagents?.length ?? 0) > 0) && (
                  <p className="mt-1 truncate font-mono text-[10px] text-[var(--jin-subtle)]">
                    {[
                      p.provider || null,
                      p.model || null,
                      p.subagents?.length ? `${p.subagents.length} sub` : null,
                    ]
                      .filter(Boolean)
                      .join(' · ')}
                  </p>
                )}
                <button
                  type="button"
                  onClick={() => onSelectAgent(p)}
                  className="mt-2 rounded border border-[var(--jin-border)] px-2 py-0.5 text-[10px] font-medium text-[var(--jin-fg)] hover:border-[var(--jin-accent)]"
                >
                  {activeAgentId === p.id ? s.active : s.activate}
                </button>
              </div>
            ))}
          </div>

          <div className="jin-scroll flex flex-col gap-2.5 overflow-y-auto pr-1">
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
              <input
                value={id}
                onChange={(e) => setId(e.target.value)}
                placeholder={es ? 'agent-id (ej. auditor)' : 'agent-id (e.g. auditor)'}
                className="rounded-md border border-[var(--jin-border)] bg-[var(--jin-bg)] px-2.5 py-1.5 font-mono text-xs text-[var(--jin-fg)] focus:border-[var(--jin-accent)] focus:outline-none"
              />
              <input
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder={es ? 'Nombre visible' : 'Display name'}
                className="rounded-md border border-[var(--jin-border)] bg-[var(--jin-bg)] px-2.5 py-1.5 text-xs text-[var(--jin-fg)] focus:border-[var(--jin-accent)] focus:outline-none"
              />
            </div>
            <input
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              placeholder={es ? 'Descripción corta del rol' : 'Short role description'}
              className="rounded-md border border-[var(--jin-border)] bg-[var(--jin-bg)] px-2.5 py-1.5 text-xs text-[var(--jin-fg)] focus:border-[var(--jin-accent)] focus:outline-none"
            />
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
              <input
                value={provider}
                onChange={(e) => setProvider(e.target.value)}
                placeholder={s.providerOverride}
                className="rounded-md border border-[var(--jin-border)] bg-[var(--jin-bg)] px-2.5 py-1.5 font-mono text-xs text-[var(--jin-fg)] focus:border-[var(--jin-accent)] focus:outline-none"
              />
              <input
                value={model}
                onChange={(e) => setModel(e.target.value)}
                placeholder={s.modelOverride}
                className="rounded-md border border-[var(--jin-border)] bg-[var(--jin-bg)] px-2.5 py-1.5 font-mono text-xs text-[var(--jin-fg)] focus:border-[var(--jin-accent)] focus:outline-none"
              />
            </div>
            <input
              value={allowedToolsRaw}
              onChange={(e) => setAllowedToolsRaw(e.target.value)}
              placeholder={s.allowedTools}
              className="rounded-md border border-[var(--jin-border)] bg-[var(--jin-bg)] px-2.5 py-1.5 font-mono text-xs text-[var(--jin-fg)] focus:border-[var(--jin-accent)] focus:outline-none"
            />
            <textarea
              value={systemPrompt}
              onChange={(e) => setSystemPrompt(e.target.value)}
              placeholder={
                es
                  ? 'Escribe las instrucciones / system prompt para este agente...'
                  : 'Write custom instructions / system prompt for this agent...'
              }
              className="jin-scroll min-h-[120px] resize-none rounded-md border border-[var(--jin-border)] bg-[var(--jin-bg)] p-3 font-mono text-xs leading-relaxed text-[var(--jin-fg)] focus:border-[var(--jin-accent)] focus:outline-none"
            />

            {/* Linked Subagents section */}
            <div className="space-y-2 rounded-lg border border-[var(--jin-border)] bg-[var(--jin-surface-elevated)] p-3">
              <div className="text-[11px] font-semibold text-[var(--jin-fg)]">
                {s.linkedSubagents} ({subagents.length})
              </div>
              {subagents.length > 0 && (
                <div className="space-y-1.5">
                  {subagents.map((sub) => (
                    <div
                      key={sub.id}
                      className="flex items-start gap-2 rounded-md border border-[var(--jin-border)] bg-[var(--jin-bg)] px-2.5 py-1.5 text-[11px]"
                    >
                      <div className="min-w-0 flex-1">
                        <div className="font-mono font-semibold text-[var(--jin-accent)]">
                          {sub.id}{' '}
                          <span className="font-sans font-normal text-[var(--jin-fg)]">
                            {sub.name !== sub.id ? `(${sub.name})` : ''}
                          </span>
                        </div>
                        {sub.description && (
                          <div className="truncate text-[var(--jin-muted)]">{sub.description}</div>
                        )}
                        {sub.allowedTools.length > 0 && (
                          <div className="truncate font-mono text-[10px] text-[var(--jin-subtle)]">
                            tools: {sub.allowedTools.join(', ')}
                          </div>
                        )}
                      </div>
                      <button
                        type="button"
                        onClick={() => setSubagents((prev) => prev.filter((x) => x.id !== sub.id))}
                        className="rounded p-0.5 text-[var(--jin-subtle)] hover:text-[var(--jin-err)]"
                        title={s.delete}
                      >
                        <Trash2 className="h-3 w-3" />
                      </button>
                    </div>
                  ))}
                </div>
              )}

              <div className="grid grid-cols-1 gap-1.5 sm:grid-cols-2">
                <input
                  value={newSubId}
                  onChange={(e) => setNewSubId(e.target.value)}
                  placeholder={es ? 'sub-id (ej. reviewer)' : 'sub-id (e.g. reviewer)'}
                  className="rounded-md border border-[var(--jin-border)] bg-[var(--jin-bg)] px-2 py-1 font-mono text-[11px] text-[var(--jin-fg)] focus:border-[var(--jin-accent)] focus:outline-none"
                />
                <input
                  value={newSubName}
                  onChange={(e) => setNewSubName(e.target.value)}
                  placeholder={es ? 'Nombre' : 'Name'}
                  className="rounded-md border border-[var(--jin-border)] bg-[var(--jin-bg)] px-2 py-1 text-[11px] text-[var(--jin-fg)] focus:border-[var(--jin-accent)] focus:outline-none"
                />
                <input
                  value={newSubDesc}
                  onChange={(e) => setNewSubDesc(e.target.value)}
                  placeholder={es ? 'Cuándo delegar...' : 'When to delegate...'}
                  className="rounded-md border border-[var(--jin-border)] bg-[var(--jin-bg)] px-2 py-1 text-[11px] text-[var(--jin-fg)] focus:border-[var(--jin-accent)] focus:outline-none"
                />
                <input
                  value={newSubToolsRaw}
                  onChange={(e) => setNewSubToolsRaw(e.target.value)}
                  placeholder={es ? 'tools csv (opcional)' : 'tools csv (optional)'}
                  className="rounded-md border border-[var(--jin-border)] bg-[var(--jin-bg)] px-2 py-1 font-mono text-[11px] text-[var(--jin-fg)] focus:border-[var(--jin-accent)] focus:outline-none"
                />
              </div>
              <div className="flex gap-1.5">
                <input
                  value={newSubPrompt}
                  onChange={(e) => setNewSubPrompt(e.target.value)}
                  placeholder={es ? 'System prompt del subagente...' : 'Subagent system prompt...'}
                  className="min-w-0 flex-1 rounded-md border border-[var(--jin-border)] bg-[var(--jin-bg)] px-2 py-1 font-mono text-[11px] text-[var(--jin-fg)] focus:border-[var(--jin-accent)] focus:outline-none"
                />
                <button
                  type="button"
                  onClick={handleAddSubagent}
                  className="inline-flex shrink-0 items-center gap-1 rounded-md border border-[var(--jin-accent)] px-2.5 py-1 text-[11px] font-medium text-[var(--jin-accent)] hover:bg-[var(--jin-accent-soft)]"
                >
                  <Plus className="h-3 w-3" />
                  {s.addSubagent}
                </button>
              </div>
            </div>

            {error && <p className="text-xs text-[var(--jin-err)]">{error}</p>}
            <div className="flex items-center justify-end gap-2">
              <button
                type="button"
                onClick={resetForm}
                className="rounded-md border border-[var(--jin-border)] px-3 py-1.5 text-xs text-[var(--jin-muted)] hover:bg-[var(--jin-hover)]"
              >
                {s.newItem}
              </button>
              <button
                type="button"
                onClick={() => void handleSave()}
                className="flex items-center gap-1 rounded-md bg-[var(--jin-accent)] px-3 py-1.5 text-xs font-semibold text-[var(--jin-accent-fg)]"
              >
                <Plus className="h-3.5 w-3.5" />
                {s.saveAgent}
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
