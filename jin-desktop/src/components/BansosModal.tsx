import { useEffect, useState } from 'react';
import {
  Cloud,
  Download,
  Eye,
  EyeOff,
  Globe,
  Plus,
  Power,
  RefreshCw,
  Shield,
  Trash2,
  X,
} from 'lucide-react';
import type { BansosStatusResponse } from '../types';
import { fetchBansosStatus, runBansosAction } from '../utils/bridge';
import { getStrings, type Language } from '../utils/i18n';

interface BansosModalProps {
  open: boolean;
  connected: boolean;
  language: Language;
  onNotice?: (text: string) => void;
  onClose: () => void;
}

export function BansosModal({
  open,
  connected,
  language,
  onNotice,
  onClose,
}: BansosModalProps) {
  const s = getStrings(language);
  const es = language === 'es';
  const [status, setStatus] = useState<BansosStatusResponse | null>(null);
  const [loading, setLoading] = useState(false);
  const [busyAction, setBusyAction] = useState<string | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [relayUrl, setRelayUrl] = useState('');
  const [relayLabel, setRelayLabel] = useState('');
  const [deployTarget, setDeployTarget] = useState<'cloudflare' | 'vercel'>('cloudflare');
  const [deployToken, setDeployToken] = useState('');
  const [deployName, setDeployName] = useState('');

  const load = async () => {
    if (!connected) {
      setStatus(null);
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const res = await fetchBansosStatus();
      setStatus(res);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (open) {
      setMessage(null);
      setError(null);
      void load();
    }
  }, [open, connected]);

  if (!open) return null;

  const execAction = async (
    action: string,
    extra?: { arg?: string; label?: string; target?: 'cloudflare' | 'vercel' },
  ) => {
    if (!connected) return;
    setBusyAction(action);
    setError(null);
    setMessage(null);
    try {
      const res = await runBansosAction({ action, ...extra });
      setStatus(res.status);
      setMessage(res.message);
      onNotice?.(res.message);
      if (action === 'url') {
        setRelayUrl('');
        setRelayLabel('');
      }
      if (action === 'deploy') {
        setDeployToken('');
        setDeployName('');
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyAction(null);
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-xs"
      role="dialog"
      aria-modal="true"
      aria-label="Bansos Proxy & WARP Manager"
      onClick={onClose}
    >
      <div
        className="flex max-h-[86vh] w-full max-w-3xl flex-col overflow-hidden rounded-xl border border-[var(--jin-border-strong)] bg-[var(--jin-surface)] shadow-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-[var(--jin-border)] px-4 py-3">
          <div className="flex items-center gap-2">
            <Globe className="h-4 w-4 text-[var(--jin-accent)]" />
            <h2 className="text-sm font-semibold text-[var(--jin-fg)]">
              {es ? 'Gestor Bansos (/bansos)' : 'Bansos Manager (/bansos)'}
            </h2>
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

        <div className="jin-scroll flex-1 space-y-4 overflow-y-auto p-4 text-xs">
          {!connected ? (
            <div className="rounded-lg border border-[var(--jin-border)] bg-[var(--jin-surface-elevated)] p-5 text-center text-[var(--jin-muted)]">
              <p className="font-medium text-[var(--jin-fg)]">{s.bridgeOfflineStatus}</p>
              <p className="mt-1">
                {es
                  ? 'Inicia jin-desktop-bridge para gestionar relays OpenCode/KiloCode, instalación de jin-bansos y túneles WARP reales.'
                  : 'Start jin-desktop-bridge to manage OpenCode/KiloCode relays, jin-bansos installation, and live WARP tunnels.'}
              </p>
            </div>
          ) : (
            <>
              {error && (
                <div className="rounded-lg border border-[var(--jin-err)] bg-[var(--jin-bg)] px-3 py-2 text-[var(--jin-err)]">
                  {error}
                </div>
              )}
              {message && (
                <div className="rounded-lg border border-[var(--jin-accent)] bg-[var(--jin-accent-soft)] px-3 py-2 text-[var(--jin-fg)]">
                  {message}
                </div>
              )}

              {/* Extension install & quick controls */}
              <div className="grid gap-3 sm:grid-cols-2">
                <div className="rounded-lg border border-[var(--jin-border)] bg-[var(--jin-surface-elevated)] p-3">
                  <div className="mb-2 flex items-center justify-between">
                    <span className="font-semibold text-[var(--jin-fg)]">
                      {es ? 'Extensión jin-bansos' : 'jin-bansos Extension'}
                    </span>
                    <span
                      className="font-mono text-[11px]"
                      style={{ color: status?.installed ? 'var(--jin-ok)' : 'var(--jin-muted)' }}
                    >
                      {status?.installed ? (es ? 'instalada' : 'installed') : (es ? 'no instalada' : 'not installed')}
                    </span>
                  </div>
                  <div className="flex flex-wrap gap-2">
                    <button
                      type="button"
                      disabled={busyAction !== null}
                      onClick={() => void execAction('install')}
                      className="inline-flex items-center gap-1.5 rounded-md bg-[var(--jin-accent)] px-2.5 py-1 font-semibold text-[var(--jin-accent-fg)] disabled:opacity-40"
                    >
                      <Download className="h-3.5 w-3.5" />
                      {es ? 'Instalar' : 'Install'}
                    </button>
                    <button
                      type="button"
                      disabled={busyAction !== null || !status?.installed}
                      onClick={() => void execAction('uninstall')}
                      className="inline-flex items-center gap-1.5 rounded-md border border-[var(--jin-border)] px-2.5 py-1 text-[var(--jin-fg)] hover:border-[var(--jin-err)] disabled:opacity-40"
                    >
                      <Trash2 className="h-3.5 w-3.5" />
                      {es ? 'Desinstalar' : 'Uninstall'}
                    </button>
                    <button
                      type="button"
                      disabled={busyAction !== null}
                      onClick={() => void execAction('refresh-models')}
                      className="inline-flex items-center gap-1.5 rounded-md border border-[var(--jin-border)] px-2.5 py-1 text-[var(--jin-fg)] hover:border-[var(--jin-accent)] disabled:opacity-40"
                    >
                      <RefreshCw className={`h-3.5 w-3.5 ${busyAction === 'refresh-models' ? 'animate-spin' : ''}`} />
                      {es ? 'Modelos' : 'Refresh models'}
                    </button>
                  </div>
                </div>

                <div className="rounded-lg border border-[var(--jin-border)] bg-[var(--jin-surface-elevated)] p-3">
                  <div className="mb-2 flex items-center justify-between">
                    <span className="font-semibold text-[var(--jin-fg)]">
                      {es ? 'Estado del Relay' : 'Relay State'}
                    </span>
                    <span
                      className="font-mono text-[11px]"
                      style={{ color: status?.relayEnabled ? 'var(--jin-ok)' : 'var(--jin-muted)' }}
                    >
                      {status?.relayEnabled ? 'ON' : 'OFF'}
                    </span>
                  </div>
                  <div className="flex flex-wrap gap-2">
                    <button
                      type="button"
                      disabled={busyAction !== null}
                      onClick={() => void execAction(status?.relayEnabled ? 'off' : 'on')}
                      className="inline-flex items-center gap-1.5 rounded-md border border-[var(--jin-border)] px-2.5 py-1 text-[var(--jin-fg)] hover:border-[var(--jin-accent)] disabled:opacity-40"
                    >
                      <Power className="h-3.5 w-3.5" />
                      {status?.relayEnabled ? (es ? 'Apagar relay' : 'Relay OFF') : (es ? 'Activar relay' : 'Relay ON')}
                    </button>
                    <button
                      type="button"
                      disabled={busyAction !== null}
                      onClick={() => void execAction(status?.statusBarShown ? 'hide' : 'show')}
                      className="inline-flex items-center gap-1.5 rounded-md border border-[var(--jin-border)] px-2.5 py-1 text-[var(--jin-fg)] hover:border-[var(--jin-accent)] disabled:opacity-40"
                    >
                      {status?.statusBarShown ? <EyeOff className="h-3.5 w-3.5" /> : <Eye className="h-3.5 w-3.5" />}
                      {status?.statusBarShown ? (es ? 'Ocultar barra' : 'Hide bar') : (es ? 'Mostrar barra' : 'Show bar')}
                    </button>
                  </div>
                </div>
              </div>

              {/* Relays list & add */}
              <div className="space-y-2 rounded-lg border border-[var(--jin-border)] p-3">
                <div className="font-semibold text-[var(--jin-fg)]">
                  {es ? 'Relays guardados' : 'Saved Relays'} ({status?.relays.length ?? 0})
                </div>
                {status?.relays && status.relays.length > 0 ? (
                  <div className="space-y-1.5">
                    {status.relays.map((r) => (
                      <div
                        key={r.url}
                        className="flex items-center gap-2 rounded-md border border-[var(--jin-border)] bg-[var(--jin-bg)] px-2.5 py-1.5"
                      >
                        <button
                          type="button"
                          onClick={() => void execAction('use', { arg: r.url, label: r.label })}
                          className="min-w-0 flex-1 truncate text-left font-mono text-[11px] hover:underline"
                          style={{ color: r.active ? 'var(--jin-accent)' : 'var(--jin-fg)' }}
                        >
                          {r.active ? '★ ' : ''}{r.url}
                        </button>
                        <span className="shrink-0 font-mono text-[10px] text-[var(--jin-subtle)]">{r.label}</span>
                        <button
                          type="button"
                          onClick={() => void execAction('remove', { arg: r.url })}
                          className="rounded p-1 text-[var(--jin-subtle)] hover:text-[var(--jin-err)]"
                          title={s.delete}
                        >
                          <Trash2 className="h-3 w-3" />
                        </button>
                      </div>
                    ))}
                  </div>
                ) : (
                  <p className="text-[var(--jin-muted)]">
                    {es ? 'Sin relays guardados todavía.' : 'No saved relays yet.'}
                  </p>
                )}

                <div className="flex flex-col gap-2 pt-1 sm:flex-row">
                  <input
                    value={relayUrl}
                    onChange={(e) => setRelayUrl(e.target.value)}
                    placeholder="https://relay.example.com"
                    className="flex-1 rounded-md border border-[var(--jin-border)] bg-[var(--jin-bg)] px-2.5 py-1.5 font-mono text-[11px] text-[var(--jin-fg)] focus:border-[var(--jin-accent)] focus:outline-none"
                  />
                  <input
                    value={relayLabel}
                    onChange={(e) => setRelayLabel(e.target.value)}
                    placeholder={es ? 'etiqueta (opcional)' : 'label (optional)'}
                    className="w-full rounded-md border border-[var(--jin-border)] bg-[var(--jin-bg)] px-2.5 py-1.5 text-[11px] text-[var(--jin-fg)] sm:w-36"
                  />
                  <button
                    type="button"
                    disabled={!relayUrl.trim() || busyAction !== null}
                    onClick={() => void execAction('url', { arg: relayUrl.trim(), label: relayLabel.trim() || 'manual' })}
                    className="inline-flex items-center justify-center gap-1 rounded-md bg-[var(--jin-accent)] px-3 py-1.5 text-[11px] font-semibold text-[var(--jin-accent-fg)] disabled:opacity-40"
                  >
                    <Plus className="h-3.5 w-3.5" />
                    {s.add}
                  </button>
                </div>
              </div>

              {/* Deploy relay */}
              <div className="space-y-2 rounded-lg border border-[var(--jin-border)] p-3">
                <div className="flex items-center gap-1.5 font-semibold text-[var(--jin-fg)]">
                  <Cloud className="h-3.5 w-3.5 text-[var(--jin-accent)]" />
                  {es ? 'Desplegar relay' : 'Deploy Relay'}
                </div>
                <div className="grid gap-2 sm:grid-cols-[120px_1fr_140px_auto]">
                  <select
                    value={deployTarget}
                    onChange={(e) => setDeployTarget(e.target.value === 'vercel' ? 'vercel' : 'cloudflare')}
                    className="rounded-md border border-[var(--jin-border)] bg-[var(--jin-bg)] px-2 py-1.5 text-[11px] text-[var(--jin-fg)]"
                  >
                    <option value="cloudflare">Cloudflare</option>
                    <option value="vercel">Vercel</option>
                  </select>
                  <input
                    type="password"
                    value={deployToken}
                    onChange={(e) => setDeployToken(e.target.value)}
                    placeholder={es ? 'Token API (o usa variable env)' : 'API Token (or env var)'}
                    className="rounded-md border border-[var(--jin-border)] bg-[var(--jin-bg)] px-2.5 py-1.5 font-mono text-[11px] text-[var(--jin-fg)]"
                  />
                  <input
                    value={deployName}
                    onChange={(e) => setDeployName(e.target.value)}
                    placeholder={es ? 'nombre (opcional)' : 'name (optional)'}
                    className="rounded-md border border-[var(--jin-border)] bg-[var(--jin-bg)] px-2.5 py-1.5 text-[11px] text-[var(--jin-fg)]"
                  />
                  <button
                    type="button"
                    disabled={busyAction !== null}
                    onClick={() => void execAction('deploy', { target: deployTarget, arg: deployToken.trim(), label: deployName.trim() })}
                    className="rounded-md border border-[var(--jin-accent)] px-3 py-1.5 text-[11px] font-medium text-[var(--jin-accent)] hover:bg-[var(--jin-accent-soft)] disabled:opacity-40"
                  >
                    {es ? 'Desplegar' : 'Deploy'}
                  </button>
                </div>
              </div>

              {/* WARP */}
              <div className="space-y-2 rounded-lg border border-[var(--jin-border)] p-3">
                <div className="flex items-center justify-between">
                  <span className="flex items-center gap-1.5 font-semibold text-[var(--jin-fg)]">
                    <Shield className="h-3.5 w-3.5 text-[var(--jin-accent)]" />
                    WARP Egress
                  </span>
                  <span className="font-mono text-[11px] text-[var(--jin-muted)] tabular-nums">
                    {status?.warp.running ? 'RUNNING' : 'STOPPED'}
                    {status?.warp.lastIp ? ` · ${status.warp.lastIp}` : ''}
                    {` · ${status?.warp.hops ?? 0} hops`}
                  </span>
                </div>
                <div className="flex flex-wrap gap-2">
                  <button type="button" disabled={busyAction !== null} onClick={() => void execAction('warp_setup')} className="rounded-md border border-[var(--jin-border)] px-2.5 py-1 text-[var(--jin-fg)] hover:border-[var(--jin-accent)] disabled:opacity-40">
                    Setup
                  </button>
                  <button type="button" disabled={busyAction !== null} onClick={() => void execAction(status?.warp.running ? 'warp_off' : 'warp_on')} className="rounded-md border border-[var(--jin-border)] px-2.5 py-1 text-[var(--jin-fg)] hover:border-[var(--jin-accent)] disabled:opacity-40">
                    {status?.warp.running ? 'WARP OFF' : 'WARP ON'}
                  </button>
                  <button type="button" disabled={busyAction !== null} onClick={() => void execAction('warp_hop')} className="rounded-md border border-[var(--jin-border)] px-2.5 py-1 text-[var(--jin-fg)] hover:border-[var(--jin-accent)] disabled:opacity-40">
                    Hop IP
                  </button>
                  <button
                    type="button"
                    disabled={busyAction !== null}
                    onClick={() => void execAction(status?.warp.proactive ? 'warp_proactive_off' : 'warp_proactive_on')}
                    className="rounded-md border border-[var(--jin-border)] px-2.5 py-1 text-[var(--jin-fg)] hover:border-[var(--jin-accent)] disabled:opacity-40"
                  >
                    {status?.warp.proactive
                      ? (es ? 'Rotación proactiva: ON' : 'Proactive hop: ON')
                      : (es ? 'Rotación proactiva: OFF' : 'Proactive hop: OFF')}
                  </button>
                </div>
                {status?.warp.lastError && (
                  <p className="font-mono text-[11px] text-[var(--jin-err)]">{status.warp.lastError}</p>
                )}
              </div>

              {/* Active models & raw summary */}
              {status?.models && status.models.length > 0 && (
                <div className="space-y-1.5 rounded-lg border border-[var(--jin-border)] p-3">
                  <div className="font-semibold text-[var(--jin-fg)]">
                    {es ? 'Modelos gratuitos activos' : 'Active Free Models'} ({status.models.length})
                  </div>
                  <div className="font-mono text-[11px] leading-relaxed text-[var(--jin-muted)]">
                    {status.models.join(' · ')}
                  </div>
                </div>
              )}

              {status?.summary && (
                <pre className="jin-scroll max-h-40 overflow-auto rounded-lg border border-[var(--jin-border)] bg-[var(--jin-bg)] p-3 font-mono text-[11px] whitespace-pre-wrap text-[var(--jin-muted)]">
                  {status.summary}
                </pre>
              )}
            </>
          )}
        </div>
      </div>
    </div>
  );
}
