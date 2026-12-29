import { useEffect, useMemo, useState } from 'react';
import { Check, KeyRound, Plus, RefreshCw, Save, Search, Trash2, X } from 'lucide-react';
import type { DesktopConfigPatch, DesktopConfigView, ProviderSummary, ThinkingLevel } from '../types';
import {
  addCustomProvider,
  deleteProviderApiKey,
  discoverProviderModels,
  fetchConfig,
  fetchProviders,
  saveProviderApiKey,
  updateConfig,
} from '../utils/bridge';
import type { Language } from '../utils/i18n';

interface ProvidersViewProps {
  onConfigUpdated: (cfg: DesktopConfigView) => void;
  initialProviderId?: string | null;
  openCustomSignal?: number;
  language?: Language;
}

export function ProvidersView({
  onConfigUpdated,
  initialProviderId = null,
  openCustomSignal = 0,
  language = 'en',
}: ProvidersViewProps) {
  const es = language === 'es';
  const [config, setConfig] = useState<DesktopConfigView | null>(null);
  const [providers, setProviders] = useState<ProviderSummary[]>([]);
  const [search, setSearch] = useState('');
  const [selectedId, setSelectedId] = useState('');
  const [modelInput, setModelInput] = useState('');
  const [apiKeyInput, setApiKeyInput] = useState('');
  const [temperature, setTemperature] = useState('0.4');
  const [maxIter, setMaxIter] = useState('0');
  const [thinking, setThinking] = useState<ThinkingLevel>('medium');
  const [autoVerify, setAutoVerify] = useState(false);
  const [systemPrompt, setSystemPrompt] = useState('');

  const [busy, setBusy] = useState(false);
  const [discovering, setDiscovering] = useState(false);
  const [notice, setNotice] = useState<{ kind: 'ok' | 'err'; text: string } | null>(null);
  const [addOpen, setAddOpen] = useState(false);
  const [cpId, setCpId] = useState('');
  const [cpName, setCpName] = useState('');
  const [cpProto, setCpProto] = useState<'openai_compat' | 'anthropic' | 'gemini'>('openai_compat');
  const [cpUrl, setCpUrl] = useState('');
  const [cpModel, setCpModel] = useState('');
  const [cpEnv, setCpEnv] = useState('');

  useEffect(() => {
    let cancelled = false;
    Promise.all([fetchConfig(), fetchProviders()])
      .then(([cfg, list]) => {
        if (cancelled) return;
        setConfig(cfg);
        setProviders(list);
        const query = initialProviderId?.trim().toLowerCase();
        const match = query
          ? list.find((p) => p.id.toLowerCase() === query) ??
            list.find(
              (p) =>
                p.id.toLowerCase().includes(query) ||
                p.displayName.toLowerCase().includes(query),
            )
          : null;
        if (match) {
          setSelectedId(match.id);
          setModelInput(match.cachedModels[0] || match.defaultModel);
        } else {
          setSelectedId(cfg.defaultProvider);
          setModelInput(cfg.defaultModel);
        }
        setTemperature(String(Number(cfg.temperature.toFixed(2))));
        setMaxIter(String(cfg.maxToolIterations));
        setThinking(cfg.thinkingLevel);
        setAutoVerify(cfg.autoVerify);
        setSystemPrompt(cfg.systemPrompt);
      })
      .catch((err) => {
        if (!cancelled) setNotice({ kind: 'err', text: String(err) });
      });
    return () => {
      cancelled = true;
    };
  }, [initialProviderId]);

  useEffect(() => {
    if (!initialProviderId || providers.length === 0) return;
    const query = initialProviderId.trim().toLowerCase();
    const match =
      providers.find((p) => p.id.toLowerCase() === query) ??
      providers.find(
        (p) =>
          p.id.toLowerCase().includes(query) ||
          p.displayName.toLowerCase().includes(query),
      );
    if (match) {
      setSelectedId(match.id);
      setModelInput(match.cachedModels[0] || match.defaultModel);
    }
  }, [initialProviderId, providers]);

  useEffect(() => {
    if (openCustomSignal > 0) {
      setAddOpen(true);
    }
  }, [openCustomSignal]);

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    if (!q) return providers;
    return providers.filter(
      (p) =>
        p.id.toLowerCase().includes(q) ||
        p.displayName.toLowerCase().includes(q) ||
        p.protocol.toLowerCase().includes(q),
    );
  }, [providers, search]);

  const selected = useMemo(
    () => providers.find((p) => p.id === selectedId) ?? providers[0] ?? null,
    [providers, selectedId],
  );

  const handleSaveKey = async () => {
    if (!selected || !apiKeyInput.trim()) return;
    setBusy(true);
    setNotice(null);
    try {
      const updated = await saveProviderApiKey(selected.id, apiKeyInput.trim());
      setProviders((prev) => prev.map((p) => (p.id === updated.id ? updated : p)));
      setApiKeyInput('');
      setNotice({ kind: 'ok', text: `API key saved securely for ${updated.displayName}.` });
    } catch (err) {
      setNotice({ kind: 'err', text: err instanceof Error ? err.message : String(err) });
    } finally {
      setBusy(false);
    }
  };

  const handleRemoveKey = async () => {
    if (!selected) return;
    setBusy(true);
    setNotice(null);
    try {
      const updated = await deleteProviderApiKey(selected.id);
      setProviders((prev) => prev.map((p) => (p.id === updated.id ? updated : p)));
      setNotice({ kind: 'ok', text: `API key removed for ${updated.displayName}.` });
    } catch (err) {
      setNotice({ kind: 'err', text: err instanceof Error ? err.message : String(err) });
    } finally {
      setBusy(false);
    }
  };

  const handleDiscoverModels = async () => {
    if (!selected) return;
    setDiscovering(true);
    setNotice(null);
    try {
      const models = await discoverProviderModels(selected.id, apiKeyInput.trim() || undefined);
      setProviders((prev) =>
        prev.map((p) => (p.id === selected.id ? { ...p, cachedModels: models } : p)),
      );
      if (models.length > 0 && !models.includes(modelInput)) {
        setModelInput(models[0]);
      }
      setNotice({
        kind: 'ok',
        text: `Discovered ${models.length} model${models.length === 1 ? '' : 's'} from ${selected.displayName}.`,
      });
    } catch (err) {
      setNotice({ kind: 'err', text: err instanceof Error ? err.message : String(err) });
    } finally {
      setDiscovering(false);
    }
  };

  const handleSaveConfig = async () => {
    if (!selected) return;
    setBusy(true);
    setNotice(null);
    try {
      const patch: DesktopConfigPatch = {
        defaultProvider: selected.id,
        defaultModel: modelInput.trim() || selected.defaultModel,
        temperature: Math.max(0, Math.min(2, Number(temperature) || 0.4)),
        maxToolIterations: Math.max(0, Math.floor(Number(maxIter) || 0)),
        thinkingLevel: thinking,
        autoVerify,
        systemPrompt: systemPrompt.trim() || config?.systemPrompt,
      };
      const updated = await updateConfig(patch);
      setConfig(updated);
      onConfigUpdated(updated);
      setNotice({
        kind: 'ok',
        text: `Saved active runtime: ${updated.defaultProvider} / ${updated.defaultModel}.`,
      });
    } catch (err) {
      setNotice({ kind: 'err', text: err instanceof Error ? err.message : String(err) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <section
      aria-label="Providers and Runtime Settings"
      className="flex min-h-0 flex-1 flex-col"
    >
      <div
        className="flex h-14 shrink-0 items-center justify-between gap-4 border-b px-5"
        style={{
          backgroundColor: 'var(--jin-surface)',
          borderColor: 'var(--jin-border)',
        }}
      >
        <div className="min-w-0">
          <h1 className="truncate text-[14px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
            {es ? 'Proveedores y ajustes' : 'Providers & Settings'}
          </h1>
          <p className="truncate font-mono text-[12px]" style={{ color: 'var(--jin-muted)' }}>
            {config
              ? `${config.defaultProvider} · ${config.defaultModel}`
              : es
                ? 'Cargando ~/.jin/agent/config.toml'
                : 'Loading ~/.jin/agent/config.toml'}
          </p>
        </div>

        <button
          type="button"
          onClick={handleSaveConfig}
          disabled={busy || !selected}
          className="flex shrink-0 items-center gap-1.5 rounded-md px-3 py-1.5 text-[12px] font-medium whitespace-nowrap disabled:opacity-50"
          style={{
            backgroundColor: 'var(--jin-accent)',
            color: 'var(--jin-accent-fg)',
          }}
        >
          <Save className="h-3.5 w-3.5" />
          <span>{es ? 'Guardar y aplicar' : 'Save & apply'}</span>
        </button>
      </div>

      <div className="flex min-h-0 flex-1 flex-col overflow-hidden md:flex-row">
        {/* Provider catalog */}
        <div
          className="flex max-h-64 w-full shrink-0 flex-col border-b md:max-h-none md:w-72 md:border-r md:border-b-0"
          style={{
            backgroundColor: 'var(--jin-surface)',
            borderColor: 'var(--jin-border)',
          }}
        >
          <div className="space-y-2 border-b p-3" style={{ borderColor: 'var(--jin-border)' }}>
            <div
              className="flex items-center gap-2 rounded-md border px-2.5 py-1.5"
              style={{
                backgroundColor: 'var(--jin-bg)',
                borderColor: 'var(--jin-border)',
              }}
            >
              <Search className="h-3.5 w-3.5 shrink-0" style={{ color: 'var(--jin-subtle)' }} />
              <input
                type="search"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                aria-label={es ? 'Filtrar proveedores' : 'Filter providers'}
                placeholder={es ? 'Filtrar 40+ proveedores...' : 'Filter 40+ providers...'}
                className="w-full bg-transparent text-[12px] focus:outline-none"
                style={{ color: 'var(--jin-fg)' }}
              />
            </div>
            <button
              type="button"
              onClick={() => setAddOpen((v) => !v)}
              className="flex w-full items-center justify-center gap-1.5 rounded-md border px-2.5 py-1.5 text-[11.5px] font-medium"
              style={{
                borderColor: 'var(--jin-border)',
                color: 'var(--jin-accent)',
                backgroundColor: 'var(--jin-bg)',
              }}
            >
              {addOpen ? <X className="h-3.5 w-3.5" /> : <Plus className="h-3.5 w-3.5" />}
              <span>
                {addOpen
                  ? es
                    ? 'Cancelar'
                    : 'Cancel'
                  : es
                    ? 'Añadir proveedor personalizado'
                    : 'Add custom provider'}
              </span>
            </button>
            {addOpen && (
              <div
                className="space-y-1.5 rounded-md border p-2.5 text-[11px]"
                style={{ borderColor: 'var(--jin-border)', backgroundColor: 'var(--jin-bg)' }}
              >
                <input
                  value={cpId}
                  onChange={(e) => setCpId(e.target.value)}
                  placeholder="id (e.g. local-vllm)"
                  className="w-full rounded border border-[var(--jin-border)] bg-transparent px-2 py-1 font-mono"
                  style={{ color: 'var(--jin-fg)' }}
                />
                <input
                  value={cpName}
                  onChange={(e) => setCpName(e.target.value)}
                  placeholder="Display name"
                  className="w-full rounded border border-[var(--jin-border)] bg-transparent px-2 py-1"
                  style={{ color: 'var(--jin-fg)' }}
                />
                <select
                  value={cpProto}
                  onChange={(e) => setCpProto(e.target.value as 'openai_compat' | 'anthropic' | 'gemini')}
                  className="w-full rounded border border-[var(--jin-border)] bg-[var(--jin-surface)] px-2 py-1"
                  style={{ color: 'var(--jin-fg)' }}
                >
                  <option value="openai_compat">OpenAI-compatible</option>
                  <option value="anthropic">Anthropic</option>
                  <option value="gemini">Gemini</option>
                </select>
                <input
                  value={cpUrl}
                  onChange={(e) => setCpUrl(e.target.value)}
                  placeholder="https://.../v1"
                  className="w-full rounded border border-[var(--jin-border)] bg-transparent px-2 py-1 font-mono"
                  style={{ color: 'var(--jin-fg)' }}
                />
                <input
                  value={cpModel}
                  onChange={(e) => setCpModel(e.target.value)}
                  placeholder="Default model ID"
                  className="w-full rounded border border-[var(--jin-border)] bg-transparent px-2 py-1 font-mono"
                  style={{ color: 'var(--jin-fg)' }}
                />
                <input
                  value={cpEnv}
                  onChange={(e) => setCpEnv(e.target.value)}
                  placeholder="API key env (optional)"
                  className="w-full rounded border border-[var(--jin-border)] bg-transparent px-2 py-1 font-mono"
                  style={{ color: 'var(--jin-fg)' }}
                />
                <button
                  type="button"
                  disabled={!cpId.trim() || !cpUrl.trim() || !cpModel.trim() || busy}
                  onClick={async () => {
                    setBusy(true);
                    setNotice(null);
                    try {
                      const next = await addCustomProvider({
                        id: cpId.trim(),
                        displayName: cpName.trim() || cpId.trim(),
                        protocol: cpProto,
                        baseUrl: cpUrl.trim(),
                        defaultModel: cpModel.trim(),
                        apiKeyEnv: cpEnv.trim() || undefined,
                      });
                      setProviders(next);
                      setSelectedId(cpId.trim().toLowerCase());
                      setModelInput(cpModel.trim());
                      setCpId('');
                      setCpName('');
                      setCpUrl('');
                      setCpModel('');
                      setCpEnv('');
                      setAddOpen(false);
                      setNotice({ kind: 'ok', text: 'Custom provider saved to config.toml.' });
                    } catch (err) {
                      setNotice({ kind: 'err', text: err instanceof Error ? err.message : String(err) });
                    } finally {
                      setBusy(false);
                    }
                  }}
                  className="w-full rounded px-2 py-1.5 font-semibold disabled:opacity-40"
                  style={{ backgroundColor: 'var(--jin-accent)', color: 'var(--jin-accent-fg)' }}
                >
                  Save provider
                </button>
              </div>
            )}
          </div>

          <div className="min-h-0 flex-1 overflow-y-auto p-2 jin-scroll">
            {filtered.map((p) => {
              const active = selected?.id === p.id;
              return (
                <button
                  key={p.id}
                  type="button"
                  onClick={() => {
                    setSelectedId(p.id);
                    setModelInput(p.cachedModels[0] || p.defaultModel);
                    setNotice(null);
                  }}
                  className="mb-0.5 flex w-full items-center justify-between gap-2 rounded-md px-3 py-2 text-left transition-colors"
                  style={{
                    backgroundColor: active ? 'var(--jin-accent-soft)' : 'transparent',
                    color: active ? 'var(--jin-accent)' : 'var(--jin-fg)',
                  }}
                >
                  <div className="min-w-0">
                    <div className="truncate text-[13px] font-medium">{p.displayName}</div>
                    <div className="truncate font-mono text-[12px]" style={{ color: 'var(--jin-subtle)' }}>
                      {p.id}
                    </div>
                  </div>
                  {p.hasKey && (
                    <span
                      title={`Configured (${p.keySource})`}
                      className="shrink-0 rounded px-1.5 py-0.5 font-mono text-[12px]"
                      style={{ color: 'var(--jin-ok)' }}
                    >
                      <Check className="h-3.5 w-3.5" />
                    </span>
                  )}
                </button>
              );
            })}
          </div>
        </div>

        {/* Provider detail & runtime form */}
        <div className="min-h-0 flex-1 overflow-y-auto p-6 jin-scroll" style={{ backgroundColor: 'var(--jin-bg)' }}>
          <div className="mx-auto max-w-2xl space-y-6">
            {notice && (
              <div
                role="status"
                className="rounded-lg border px-4 py-2.5 text-[13px]"
                style={{
                  backgroundColor: 'var(--jin-surface)',
                  borderColor: notice.kind === 'ok' ? 'var(--jin-ok)' : 'var(--jin-err)',
                  color: notice.kind === 'ok' ? 'var(--jin-ok)' : 'var(--jin-err)',
                }}
              >
                {notice.text}
              </div>
            )}

            {selected && (
              <>
                <div className="space-y-1">
                  <h2 className="text-[16px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                    {selected.displayName}
                  </h2>
                  <p className="font-mono text-[12px]" style={{ color: 'var(--jin-muted)' }}>
                    {selected.protocol} · {selected.baseUrl || 'local runtime'}
                  </p>
                </div>

                {/* API Key section */}
                {selected.id !== 'local-echo' && (
                  <div
                    className="space-y-3 rounded-xl border p-4"
                    style={{
                      backgroundColor: 'var(--jin-surface)',
                      borderColor: 'var(--jin-border)',
                    }}
                  >
                    <div className="flex items-center justify-between gap-2">
                      <div className="flex items-center gap-2 text-[13px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                        <KeyRound className="h-4 w-4" style={{ color: 'var(--jin-accent)' }} />
                        <span>{es ? 'Clave API' : 'API Key'}</span>
                      </div>
                      <span className="font-mono text-[12px]" style={{ color: 'var(--jin-muted)' }}>
                        {selected.hasKey
                          ? es
                            ? `guardada (${selected.keySource})`
                            : `stored (${selected.keySource})`
                          : es
                            ? 'sin configurar'
                            : 'not configured'}
                      </span>
                    </div>

                    <div className="flex flex-wrap gap-2">
                      <input
                        type="password"
                        value={apiKeyInput}
                        onChange={(e) => setApiKeyInput(e.target.value)}
                        aria-label={`API key for ${selected.displayName}`}
                        placeholder={
                          selected.hasKey
                            ? es
                              ? 'Introduce una nueva clave para reemplazar...'
                              : 'Enter new key to replace...'
                            : es
                              ? `Pega ${selected.apiKeyEnv || 'la clave API'}...`
                              : `Paste ${selected.apiKeyEnv || 'API key'}...`
                        }
                        className="min-w-0 flex-1 rounded-md border px-3 py-1.5 font-mono text-[12px] focus:outline-none"
                        style={{
                          backgroundColor: 'var(--jin-bg)',
                          borderColor: 'var(--jin-border)',
                          color: 'var(--jin-fg)',
                        }}
                      />
                      <button
                        type="button"
                        onClick={handleSaveKey}
                        disabled={busy || !apiKeyInput.trim()}
                        className="rounded-md border px-3 py-1.5 text-[12px] font-medium whitespace-nowrap disabled:opacity-40"
                        style={{
                          backgroundColor: 'var(--jin-surface-elevated)',
                          borderColor: 'var(--jin-border)',
                          color: 'var(--jin-fg)',
                        }}
                      >
                        {es ? 'Guardar clave' : 'Save key'}
                      </button>
                      {selected.hasKey && selected.keySource !== 'env' && (
                        <button
                          type="button"
                          onClick={handleRemoveKey}
                          disabled={busy}
                          aria-label={`Remove stored API key for ${selected.displayName}`}
                          className="rounded-md border px-2.5 py-1.5 text-[12px] whitespace-nowrap"
                          style={{
                            borderColor: 'var(--jin-err)',
                            color: 'var(--jin-err)',
                          }}
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      )}
                    </div>
                  </div>
                )}

                {/* Model & live discovery */}
                <div
                  className="space-y-3 rounded-xl border p-4"
                  style={{
                    backgroundColor: 'var(--jin-surface)',
                    borderColor: 'var(--jin-border)',
                  }}
                >
                  <div className="flex items-center justify-between gap-2">
                    <label
                      htmlFor="active-model-input"
                      className="text-[13px] font-semibold"
                      style={{ color: 'var(--jin-fg)' }}
                    >
                      {es ? 'Modelo activo' : 'Active model'}
                    </label>
                    <button
                      type="button"
                      onClick={handleDiscoverModels}
                      disabled={discovering}
                      className="flex items-center gap-1.5 rounded-md border px-2.5 py-1 text-[12px] font-medium whitespace-nowrap disabled:opacity-50"
                      style={{
                        backgroundColor: 'var(--jin-bg)',
                        borderColor: 'var(--jin-border)',
                        color: 'var(--jin-fg)',
                      }}
                    >
                      <RefreshCw className={`h-3.5 w-3.5 ${discovering ? 'animate-spin' : ''}`} />
                      <span>
                        {discovering
                          ? es
                            ? 'Obteniendo...'
                            : 'Fetching...'
                          : es
                            ? 'Obtener modelos'
                            : 'Fetch models'}
                      </span>
                    </button>
                  </div>

                  <input
                    id="active-model-input"
                    type="text"
                    value={modelInput}
                    onChange={(e) => setModelInput(e.target.value)}
                    placeholder={selected.defaultModel}
                    className="w-full rounded-md border px-3 py-1.5 font-mono text-[12px] focus:outline-none"
                    style={{
                      backgroundColor: 'var(--jin-bg)',
                      borderColor: 'var(--jin-border)',
                      color: 'var(--jin-fg)',
                    }}
                  />

                  {selected.cachedModels.length > 0 && (
                    <div className="max-h-40 overflow-y-auto rounded-md border p-2 jin-scroll" style={{ borderColor: 'var(--jin-border)', backgroundColor: 'var(--jin-bg)' }}>
                      <div className="flex flex-wrap gap-1.5">
                        {selected.cachedModels.map((m) => (
                          <button
                            key={m}
                            type="button"
                            onClick={() => setModelInput(m)}
                            className="rounded border px-2 py-1 font-mono text-[12px]"
                            style={{
                              borderColor: m === modelInput ? 'var(--jin-accent)' : 'var(--jin-border)',
                              color: m === modelInput ? 'var(--jin-accent)' : 'var(--jin-muted)',
                            }}
                          >
                            {m}
                          </button>
                        ))}
                      </div>
                    </div>
                  )}
                </div>

                {/* Runtime parameters */}
                <div
                  className="grid gap-4 rounded-xl border p-4 sm:grid-cols-2"
                  style={{
                    backgroundColor: 'var(--jin-surface)',
                    borderColor: 'var(--jin-border)',
                  }}
                >
                  <label className="space-y-1.5 text-[12px]" style={{ color: 'var(--jin-muted)' }}>
                    <span className="font-medium" style={{ color: 'var(--jin-fg)' }}>
                      {es ? 'Temperatura' : 'Temperature'}
                    </span>
                    <input
                      type="number"
                      step="0.1"
                      min="0"
                      max="2"
                      value={temperature}
                      onChange={(e) => setTemperature(e.target.value)}
                      className="w-full rounded-md border px-3 py-1.5 font-mono text-[12px]"
                      style={{
                        backgroundColor: 'var(--jin-bg)',
                        borderColor: 'var(--jin-border)',
                        color: 'var(--jin-fg)',
                      }}
                    />
                  </label>

                  <label className="space-y-1.5 text-[12px]" style={{ color: 'var(--jin-muted)' }}>
                    <span className="font-medium" style={{ color: 'var(--jin-fg)' }}>
                      {es ? 'Nivel de razonamiento' : 'Thinking level'}
                    </span>
                    <select
                      value={thinking}
                      onChange={(e) => setThinking(e.target.value as ThinkingLevel)}
                      className="w-full rounded-md border px-3 py-1.5 font-mono text-[12px]"
                      style={{
                        backgroundColor: 'var(--jin-bg)',
                        borderColor: 'var(--jin-border)',
                        color: 'var(--jin-fg)',
                      }}
                    >
                      <option value="off">off</option>
                      <option value="low">low</option>
                      <option value="medium">medium</option>
                      <option value="high">high</option>
                    </select>
                  </label>

                  <label className="space-y-1.5 text-[12px]" style={{ color: 'var(--jin-muted)' }}>
                    <span className="font-medium" style={{ color: 'var(--jin-fg)' }}>
                      {es ? 'Iteraciones máx. (0 = ilimitado)' : 'Max iterations (0 = unlimited)'}
                    </span>
                    <input
                      type="number"
                      min="0"
                      max="500"
                      value={maxIter}
                      onChange={(e) => setMaxIter(e.target.value)}
                      className="w-full rounded-md border px-3 py-1.5 font-mono text-[12px]"
                      style={{
                        backgroundColor: 'var(--jin-bg)',
                        borderColor: 'var(--jin-border)',
                        color: 'var(--jin-fg)',
                      }}
                    />
                  </label>

                  <label className="flex items-center gap-2.5 self-end pb-1.5 text-[13px]" style={{ color: 'var(--jin-fg)' }}>
                    <input
                      type="checkbox"
                      checked={autoVerify}
                      onChange={(e) => setAutoVerify(e.target.checked)}
                      className="h-4 w-4 accent-teal-500"
                    />
                    <span>{es ? 'Autoverificar tras editar' : 'Auto-verify after edits'}</span>
                  </label>

                  <label className="space-y-1.5 text-[12px] sm:col-span-2" style={{ color: 'var(--jin-muted)' }}>
                    <span className="font-medium" style={{ color: 'var(--jin-fg)' }}>
                      {es ? 'Prompt de sistema' : 'System prompt'}
                    </span>
                    <textarea
                      rows={3}
                      value={systemPrompt}
                      onChange={(e) => setSystemPrompt(e.target.value)}
                      className="w-full rounded-md border p-2.5 text-[12px] leading-relaxed focus:outline-none"
                      style={{
                        backgroundColor: 'var(--jin-bg)',
                        borderColor: 'var(--jin-border)',
                        color: 'var(--jin-fg)',
                      }}
                    />
                  </label>
                </div>
              </>
            )}
          </div>
        </div>
      </div>
    </section>
  );
}
