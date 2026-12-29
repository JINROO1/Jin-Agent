import { useCallback, useEffect, useState } from 'react';
import { Activity, Network, Plus, RefreshCw, Trash2, X } from 'lucide-react';
import type { McpServerEntry, McpTestResult } from '../types';
import {
  addMcpServer,
  fetchMcpServers,
  removeMcpServer,
  testMcpServers,
} from '../utils/bridge';
import type { Language } from '../utils/i18n';

interface McpManagerModalProps {
  open: boolean;
  onClose: () => void;
  connected: boolean;
  autoTestSignal?: number;
  language?: Language;
}

export function McpManagerModal({
  open,
  onClose,
  connected,
  autoTestSignal = 0,
  language = 'en',
}: McpManagerModalProps) {
  const es = language === 'es';
  const [servers, setServers] = useState<McpServerEntry[]>([]);
  const [loading, setLoading] = useState(false);
  const [testing, setTesting] = useState(false);
  const [testResults, setTestResults] = useState<Record<string, McpTestResult>>({});
  const [error, setError] = useState<string | null>(null);
  const [serverName, setServerName] = useState('');
  const [transport, setTransport] = useState<'stdio' | 'http'>('stdio');
  const [command, setCommand] = useState('');
  const [httpUrl, setHttpUrl] = useState('');
  const [authToken, setAuthToken] = useState('');
  const [exposureMode, setExposureMode] = useState<McpServerEntry['exposureMode']>('Direct');

  const loadServers = useCallback(async () => {
    if (!connected) {
      setServers([]);
      setError(
        es
          ? 'Puente Rust sin conexión. Inicia jin-desktop-bridge para gestionar servidores MCP.'
          : 'Rust bridge offline. Start jin-desktop-bridge to manage MCP servers.',
      );
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const list = await fetchMcpServers();
      setServers(list);
    } catch (err) {
      setError(
        err instanceof Error
          ? err.message
          : es
            ? 'No se pudieron cargar los servidores MCP.'
            : 'Failed to load MCP servers.',
      );
    } finally {
      setLoading(false);
    }
  }, [connected, es]);

  const handleTestAll = useCallback(async () => {
    if (!connected) return;
    setTesting(true);
    setError(null);
    try {
      const results = await testMcpServers();
      const map: Record<string, McpTestResult> = {};
      for (const r of results) map[r.id] = r;
      setTestResults(map);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setTesting(false);
    }
  }, [connected]);

  useEffect(() => {
    if (open) {
      void loadServers();
    }
  }, [open, loadServers]);

  useEffect(() => {
    if (open && autoTestSignal > 0 && connected) {
      void handleTestAll();
    }
  }, [open, autoTestSignal, connected, handleTestAll]);

  if (!open) return null;

  const canSubmit =
    connected &&
    serverName.trim().length > 0 &&
    (transport === 'http' ? httpUrl.trim().length > 0 : command.trim().length > 0);

  const handleAdd = async () => {
    const cleanId = serverName.trim();
    if (!cleanId) return;
    setError(null);
    try {
      if (transport === 'http') {
        const updated = await addMcpServer({
          id: cleanId,
          transport: 'http',
          url: httpUrl.trim(),
          authToken: authToken.trim() || undefined,
          exposureMode,
        });
        setServers(updated);
        setHttpUrl('');
        setAuthToken('');
      } else {
        const parts = command.trim().split(/\s+/).filter(Boolean);
        if (parts.length === 0) return;
        const updated = await addMcpServer({
          id: cleanId,
          transport: 'stdio',
          command: parts[0],
          args: parts.slice(1),
          exposureMode,
        });
        setServers(updated);
        setCommand('');
      }
      setServerName('');
    } catch (err) {
      setError(
        err instanceof Error
          ? err.message
          : es
            ? 'No se pudo registrar el servidor MCP.'
            : 'Failed to register MCP server.',
      );
    }
  };

  const handleRemove = async (id: string) => {
    setError(null);
    try {
      const updated = await removeMcpServer(id);
      setServers(updated);
    } catch (err) {
      setError(
        err instanceof Error
          ? err.message
          : es
            ? 'No se pudo eliminar el servidor MCP.'
            : 'Failed to remove MCP server.',
      );
    }
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={es ? 'Gestor de servidores MCP' : 'MCP Server Manager'}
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
            <Network className="h-4 w-4" style={{ color: 'var(--jin-accent)' }} />
            <h2 className="text-[15px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
              {es ? 'Gestor de servidores MCP' : 'MCP Server Manager'}
            </h2>
          </div>
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              disabled={!connected || testing || servers.length === 0}
              onClick={() => void handleTestAll()}
              className="flex items-center gap-1.5 rounded-md border px-2.5 py-1 text-[11.5px] font-medium whitespace-nowrap disabled:opacity-40"
              style={{ borderColor: 'var(--jin-border)', color: 'var(--jin-fg)' }}
            >
              <Activity className={`h-3.5 w-3.5 ${testing ? 'animate-pulse' : ''}`} />
              <span>{testing ? (es ? 'Probando...' : 'Testing...') : es ? 'Probar todo' : 'Test all'}</span>
            </button>
            <button
              type="button"
              onClick={() => void loadServers()}
              aria-label={es ? 'Actualizar servidores MCP' : 'Refresh MCP servers'}
              className="rounded-md p-1.5"
              style={{ color: 'var(--jin-muted)' }}
            >
              <RefreshCw className={`h-4 w-4 ${loading ? 'animate-spin' : ''}`} />
            </button>
            <button
              type="button"
              onClick={onClose}
              aria-label={es ? 'Cerrar gestor MCP' : 'Close MCP manager'}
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

          <div className="space-y-3">
            <h3 className="text-[12px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
              {es ? `Servidores registrados (${servers.length})` : `Registered servers (${servers.length})`}
            </h3>
            {servers.length === 0 ? (
              <div
                className="rounded-lg border px-4 py-5 text-[12px]"
                style={{ backgroundColor: 'var(--jin-bg)', borderColor: 'var(--jin-border)', color: 'var(--jin-muted)' }}
              >
                {es
                  ? 'Aún no hay servidores MCP registrados en ~/.jin/agent/mcp.json.'
                  : 'No MCP servers registered yet in ~/.jin/agent/mcp.json.'}
              </div>
            ) : (
              <div
                className="divide-y rounded-lg border"
                style={{ backgroundColor: 'var(--jin-bg)', borderColor: 'var(--jin-border)' }}
              >
                {servers.map((srv) => {
                  const test = testResults[srv.id];
                  const targetLabel =
                    srv.transport === 'http'
                      ? srv.url || 'http://...'
                      : `${srv.command} ${srv.args.join(' ')}`.trim();
                  return (
                    <div
                      key={srv.id}
                      className="flex items-center justify-between gap-3 px-4 py-3"
                      style={{ borderColor: 'var(--jin-border)' }}
                    >
                      <div className="min-w-0">
                        <div className="flex flex-wrap items-center gap-2">
                          <span className="font-mono text-[13px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                            {srv.id}
                          </span>
                          <span
                            className="rounded border px-1.5 py-0.5 font-mono text-[10.5px]"
                            style={{ borderColor: 'var(--jin-border)', color: 'var(--jin-muted)' }}
                          >
                            {srv.transport || 'stdio'}
                          </span>
                          <span className="font-mono text-[11px]" style={{ color: 'var(--jin-accent)' }}>
                            {srv.exposureMode}
                          </span>
                          {test && (
                            <span
                              className="font-mono text-[11px]"
                              style={{ color: test.ok ? 'var(--jin-ok)' : 'var(--jin-err)' }}
                            >
                              {test.ok
                                ? `OK · ${test.toolsCount} tool${test.toolsCount === 1 ? '' : 's'}`
                                : `ERR: ${test.error || 'failed'}`}
                            </span>
                          )}
                        </div>
                        <p className="mt-0.5 truncate font-mono text-[11px]" style={{ color: 'var(--jin-muted)' }}>
                          {targetLabel}
                        </p>
                      </div>
                      <button
                        type="button"
                        onClick={() => void handleRemove(srv.id)}
                        aria-label={`Remove ${srv.id}`}
                        className="rounded-md p-1.5 transition-opacity hover:opacity-75"
                        style={{ color: 'var(--jin-err)' }}
                      >
                        <Trash2 className="h-4 w-4" />
                      </button>
                    </div>
                  );
                })}
              </div>
            )}
          </div>

          <div
            className="space-y-3 border-t pt-4"
            style={{ borderColor: 'var(--jin-border)' }}
          >
            <div className="flex items-center justify-between gap-3">
              <h3 className="text-[12px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                {es ? 'Añadir servidor MCP' : 'Add MCP server'}
              </h3>
              <div
                className="inline-flex rounded-md border p-0.5 text-[11.5px]"
                style={{ borderColor: 'var(--jin-border)', backgroundColor: 'var(--jin-bg)' }}
              >
                {(['stdio', 'http'] as const).map((t) => (
                  <button
                    key={t}
                    type="button"
                    onClick={() => setTransport(t)}
                    className="rounded px-2.5 py-0.5 font-mono uppercase transition-colors"
                    style={{
                      backgroundColor: transport === t ? 'var(--jin-accent-soft)' : 'transparent',
                      color: transport === t ? 'var(--jin-accent)' : 'var(--jin-muted)',
                    }}
                  >
                    {t}
                  </button>
                ))}
              </div>
            </div>

            <div className="grid gap-3 sm:grid-cols-2">
              <div className="space-y-1">
                <label className="text-[12px]" style={{ color: 'var(--jin-muted)' }}>
                  {es ? 'Identificador' : 'Identifier'}
                </label>
                <input
                  type="text"
                  value={serverName}
                  onChange={(e) => setServerName(e.target.value)}
                  placeholder={transport === 'http' ? 'linear-mcp' : 'filesystem'}
                  className="w-full rounded-lg border px-3 py-2 font-mono text-[13px] outline-none"
                  style={{ backgroundColor: 'var(--jin-bg)', borderColor: 'var(--jin-border)', color: 'var(--jin-fg)' }}
                />
              </div>
              <div className="space-y-1">
                <label className="text-[12px]" style={{ color: 'var(--jin-muted)' }}>
                  {es ? 'Modo de exposición' : 'Exposure mode'}
                </label>
                <select
                  value={exposureMode}
                  onChange={(e) => setExposureMode(e.target.value as McpServerEntry['exposureMode'])}
                  className="w-full rounded-lg border px-3 py-2 text-[13px] outline-none"
                  style={{ backgroundColor: 'var(--jin-bg)', borderColor: 'var(--jin-border)', color: 'var(--jin-fg)' }}
                >
                  <option value="Direct">Direct</option>
                  <option value="ModelOnly">ModelOnly</option>
                  <option value="Codemode">Codemode</option>
                  <option value="Deferred">Deferred</option>
                  <option value="Hidden">Hidden</option>
                </select>
              </div>
            </div>

            {transport === 'http' ? (
              <div className="grid gap-3 sm:grid-cols-2">
                <div className="space-y-1">
                  <label className="text-[12px]" style={{ color: 'var(--jin-muted)' }}>
                    {es ? 'URL HTTP Streamable' : 'HTTP Streamable URL'}
                  </label>
                  <input
                    type="url"
                    value={httpUrl}
                    onChange={(e) => setHttpUrl(e.target.value)}
                    placeholder="https://mcp.example.com/sse"
                    className="w-full rounded-lg border px-3 py-2 font-mono text-[13px] outline-none"
                    style={{ backgroundColor: 'var(--jin-bg)', borderColor: 'var(--jin-border)', color: 'var(--jin-fg)' }}
                  />
                </div>
                <div className="space-y-1">
                  <label className="text-[12px]" style={{ color: 'var(--jin-muted)' }}>
                    {es ? 'Token Bearer (opcional)' : 'Bearer token (optional)'}
                  </label>
                  <input
                    type="password"
                    value={authToken}
                    onChange={(e) => setAuthToken(e.target.value)}
                    placeholder="mcp_..."
                    className="w-full rounded-lg border px-3 py-2 font-mono text-[13px] outline-none"
                    style={{ backgroundColor: 'var(--jin-bg)', borderColor: 'var(--jin-border)', color: 'var(--jin-fg)' }}
                  />
                </div>
              </div>
            ) : (
              <div className="space-y-1">
                <label className="text-[12px]" style={{ color: 'var(--jin-muted)' }}>
                  {es ? 'Comando y argumentos' : 'Command and arguments'}
                </label>
                <input
                  type="text"
                  value={command}
                  onChange={(e) => setCommand(e.target.value)}
                  placeholder="npx -y @modelcontextprotocol/server-filesystem ."
                  className="w-full rounded-lg border px-3 py-2 font-mono text-[13px] outline-none"
                  style={{ backgroundColor: 'var(--jin-bg)', borderColor: 'var(--jin-border)', color: 'var(--jin-fg)' }}
                />
              </div>
            )}

            <div className="flex justify-end gap-2 pt-1">
              <button
                type="button"
                onClick={onClose}
                className="rounded-lg border px-4 py-2 text-[13px] font-medium"
                style={{ borderColor: 'var(--jin-border)', color: 'var(--jin-muted)' }}
              >
                {es ? 'Cerrar' : 'Close'}
              </button>
              <button
                type="button"
                onClick={() => void handleAdd()}
                disabled={!canSubmit}
                className="flex items-center gap-1.5 rounded-lg px-4 py-2 text-[13px] font-semibold disabled:opacity-40"
                style={{ backgroundColor: 'var(--jin-accent)', color: 'var(--jin-accent-fg)' }}
              >
                <Plus className="h-4 w-4" />
                <span>{es ? 'Registrar' : 'Register'}</span>
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
