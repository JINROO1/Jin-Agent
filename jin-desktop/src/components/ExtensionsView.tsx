import { useEffect, useRef, useState } from 'react';
import { Blocks, Plus, ShieldCheck, TerminalSquare, Wrench } from 'lucide-react';
import type {
  DesktopPanelRuntime,
  ExtensionSummary,
  ExtensionTrustAction,
  SeparatedExtensionsReport,
  ToolSummary,
} from '../types';
import {
  fetchSeparatedExtensions,
  fetchTools,
  setExtensionTrust,
  toggleTool,
} from '../utils/bridge';
import type { Language } from '../utils/i18n';
import { ExtensionWizardModal } from './ExtensionWizardModal';

interface ExtensionsViewProps {
  mode: 'desktop' | 'terminal';
  connected?: boolean;
  focusToolsSignal?: number;
  onReportUpdated?: (report: SeparatedExtensionsReport) => void;
  onOpenPanel?: (panel: DesktopPanelRuntime) => void;
  language?: Language;
}

function ExtensionTable({
  rows,
  emptyTitle,
  emptyBody,
  busyName,
  onTrustAction,
  es,
}: {
  rows: ExtensionSummary[];
  emptyTitle: string;
  emptyBody: string;
  busyName: string | null;
  onTrustAction: (name: string, action: ExtensionTrustAction) => void;
  es: boolean;
}) {
  if (rows.length === 0) {
    return (
      <div
        className="rounded-lg border px-5 py-8"
        style={{
          backgroundColor: 'var(--jin-surface)',
          borderColor: 'var(--jin-border)',
        }}
      >
        <p className="text-[14px] font-medium" style={{ color: 'var(--jin-fg)' }}>
          {emptyTitle}
        </p>
        <p className="mt-1.5 max-w-xl text-[13px] leading-relaxed" style={{ color: 'var(--jin-muted)' }}>
          {emptyBody}
        </p>
      </div>
    );
  }

  return (
    <div
      className="overflow-x-auto rounded-lg border"
      style={{
        backgroundColor: 'var(--jin-surface)',
        borderColor: 'var(--jin-border)',
      }}
    >
      <table className="w-full border-collapse text-left text-[13px]">
        <thead>
          <tr
            className="border-b text-[12px]"
            style={{
              borderColor: 'var(--jin-border)',
              color: 'var(--jin-subtle)',
            }}
          >
            <th className="px-4 py-2.5 font-medium">{es ? 'Nombre' : 'Name'}</th>
            <th className="px-4 py-2.5 font-medium">{es ? 'Destino' : 'Target'}</th>
            <th className="px-4 py-2.5 font-medium">{es ? 'Confianza' : 'Trust'}</th>
            <th className="px-4 py-2.5 font-medium">{es ? 'Descripción' : 'Description'}</th>
            <th className="px-4 py-2.5 text-right font-medium">{es ? 'Acciones' : 'Actions'}</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((ext) => {
            const busy = busyName === ext.name;
            const isTrusted = ext.trustState === 'trusted';
            const isKilled = ext.trustState === 'killed';
            return (
              <tr
                key={`${ext.target}-${ext.name}`}
                className="border-b last:border-b-0"
                style={{ borderColor: 'var(--jin-border)' }}
              >
                <td className="px-4 py-3 font-medium" style={{ color: 'var(--jin-fg)' }}>
                  {ext.name}
                  <span className="ml-2 font-mono text-[12px]" style={{ color: 'var(--jin-subtle)' }}>
                    v{ext.version}
                  </span>
                </td>
                <td className="px-4 py-3 font-mono text-[12px]" style={{ color: 'var(--jin-accent)' }}>
                  {ext.target}
                </td>
                <td
                  className="px-4 py-3 font-mono text-[12px]"
                  style={{
                    color: isTrusted
                      ? 'var(--jin-ok)'
                      : isKilled
                        ? 'var(--jin-err)'
                        : 'var(--jin-muted)',
                  }}
                >
                  {ext.trustState}
                </td>
                <td className="px-4 py-3" style={{ color: 'var(--jin-muted)' }}>
                  {ext.description || (es ? 'Sin descripción' : 'No description')}
                </td>
                <td className="px-4 py-3 text-right">
                  <div className="inline-flex items-center gap-1.5">
                    {!isTrusted && (
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() => onTrustAction(ext.name, 'trust')}
                        className="rounded border px-2.5 py-1 text-[12px] font-medium whitespace-nowrap disabled:opacity-40"
                        style={{
                          borderColor: 'var(--jin-accent)',
                          color: 'var(--jin-accent)',
                        }}
                      >
                        {es ? 'Confiar' : 'Trust'}
                      </button>
                    )}
                    {!isKilled && (
                      <button
                        type="button"
                        disabled={busy}
                        onClick={() => onTrustAction(ext.name, 'kill')}
                        className="rounded border px-2.5 py-1 text-[12px] font-medium whitespace-nowrap disabled:opacity-40"
                        style={{
                          borderColor: 'var(--jin-border)',
                          color: 'var(--jin-muted)',
                        }}
                      >
                        {es ? 'Desactivar' : 'Disable'}
                      </button>
                    )}
                  </div>
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}

export function ExtensionsView({
  mode,
  connected = false,
  focusToolsSignal = 0,
  onReportUpdated,
  onOpenPanel,
  language = 'en',
}: ExtensionsViewProps) {
  const es = language === 'es';
  const [report, setReport] = useState<SeparatedExtensionsReport | null>(null);
  const [tools, setTools] = useState<ToolSummary[]>([]);
  const [busyTool, setBusyTool] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busyName, setBusyName] = useState<string | null>(null);
  const [wizardOpen, setWizardOpen] = useState(false);
  const toolsSectionRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!connected) {
      setTools([]);
      return;
    }
    let cancelled = false;
    Promise.all([
      fetchSeparatedExtensions(),
      fetchTools().catch(() => [] as ToolSummary[]),
    ])
      .then(([res, toolList]) => {
        if (!cancelled) {
          setReport(res);
          setTools(toolList);
          onReportUpdated?.(res);
        }
      })
      .catch((err) => {
        if (!cancelled) setError(String(err));
      });
    return () => {
      cancelled = true;
    };
  }, [mode, connected, onReportUpdated]);

  useEffect(() => {
    if (focusToolsSignal > 0) {
      setTimeout(() => {
        toolsSectionRef.current?.scrollIntoView({ behavior: 'smooth', block: 'start' });
      }, 40);
    }
  }, [focusToolsSignal]);

  const handleToggleTool = async (name: string, nextActive: boolean) => {
    setBusyTool(name);
    setError(null);
    try {
      const updated = await toggleTool(name, nextActive);
      setTools(updated);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyTool(null);
    }
  };

  const handleTrustAction = async (name: string, action: ExtensionTrustAction) => {
    setBusyName(name);
    setError(null);
    try {
      const updated = await setExtensionTrust(name, action);
      setReport(updated);
      onReportUpdated?.(updated);
      const refreshedTools = await fetchTools().catch(() => null);
      if (refreshedTools) setTools(refreshedTools);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyName(null);
    }
  };

  const isDesktop = mode === 'desktop';
  const rows = isDesktop
    ? report?.desktopExtensions ?? []
    : report?.terminalExtensions ?? [];
  const sharedRows = report?.sharedFunctional ?? [];
  const dockPanels = report?.desktopUi?.dockPanels ?? [];

  return (
    <section
      aria-label={isDesktop ? 'Desktop Extensions' : 'Terminal Extensions'}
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
            {isDesktop
              ? es
                ? 'Extensiones de escritorio'
                : 'Desktop Extensions'
              : es
                ? 'Extensiones de terminal'
                : 'Terminal Extensions'}
          </h1>
          <p className="truncate font-mono text-[12px]" style={{ color: 'var(--jin-muted)' }}>
            {isDesktop
              ? report?.desktopDir || '~/.jin/agent/desktop-extensions'
              : report?.terminalDir || '~/.jin/agent/extensions'}
          </p>
        </div>
        <button
          type="button"
          onClick={() => setWizardOpen(true)}
          className="flex shrink-0 items-center gap-1.5 rounded-md border px-3 py-1.5 text-[12px] font-medium whitespace-nowrap"
          style={{
            backgroundColor: 'var(--jin-bg)',
            borderColor: 'var(--jin-border)',
            color: 'var(--jin-fg)',
          }}
        >
          <Plus className="h-3.5 w-3.5" />
          <span>{es ? 'Nueva extensión' : 'New extension'}</span>
        </button>
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto p-6 jin-scroll" style={{ backgroundColor: 'var(--jin-bg)' }}>
        <div className="mx-auto max-w-4xl space-y-8">
          <div className="flex items-start gap-3">
            {isDesktop ? (
              <Blocks className="mt-0.5 h-5 w-5 shrink-0" style={{ color: 'var(--jin-accent)' }} />
            ) : (
              <TerminalSquare className="mt-0.5 h-5 w-5 shrink-0" style={{ color: 'var(--jin-accent)' }} />
            )}
            <div>
              <h2 className="text-[15px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                {isDesktop
                  ? es
                    ? 'Aisladas a Jin Desktop (Rust puro)'
                    : 'Isolated to Jin Desktop (Pure Rust)'
                  : es
                    ? 'Aisladas a Jin Terminal (ratatui TUI)'
                    : 'Isolated to Jin Terminal (ratatui TUI)'}
              </h2>
              <p className="mt-1 text-[13px] leading-relaxed" style={{ color: 'var(--jin-muted)' }}>
                {isDesktop
                  ? es
                    ? 'Las extensiones de escritorio confiables aplican tokens CSS --jin-* seguros, registran acciones en la barra y abren paneles aislados. El estado de confianza se guarda en ~/.jin/agent/extensions_trust.toml.'
                    : 'Trusted desktop extensions apply safe --jin-* CSS tokens, register toolbar actions, and open sandboxed dock panels. Trust state persists in ~/.jin/agent/extensions_trust.toml.'
                  : es
                    ? 'Las extensiones de terminal declaran [ui], [[widgets]], [[commands]], [[touch_buttons]], [[keybindings]], [[themes]] y [[panels]] para jin-tui. Los paneles [desktop] nunca se cargan en el terminal.'
                    : 'Terminal extensions declare [ui], [[widgets]], [[commands]], [[touch_buttons]], [[keybindings]], [[themes]], and [[panels]] for jin-tui. Desktop [desktop] panels never load in the terminal.'}
              </p>
            </div>
          </div>

          {error && (
            <p className="text-[13px]" style={{ color: 'var(--jin-err)' }}>
              {error}
            </p>
          )}

          <div className="space-y-3">
            <h3 className="text-[13px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
              {isDesktop
                ? es
                  ? 'Manifiestos de interfaz de escritorio'
                  : 'Desktop UI manifests'
                : es
                  ? 'Manifiestos de interfaz de terminal'
                  : 'Terminal UI manifests'}
            </h3>
            <ExtensionTable
              rows={rows}
              busyName={busyName}
              onTrustAction={handleTrustAction}
              es={es}
              emptyTitle={
                isDesktop
                  ? es
                    ? 'Aún no hay extensiones de escritorio instaladas'
                    : 'No desktop UI extensions installed yet'
                  : es
                    ? 'Aún no hay extensiones de terminal instaladas'
                    : 'No terminal UI extensions installed yet'
              }
              emptyBody={
                isDesktop
                  ? es
                    ? 'Crea un manifiesto con target = "desktop" y una sección [desktop] en ~/.jin/agent/desktop-extensions/<slug>/extension.toml.'
                    : 'Create a manifest with target = "desktop" and a [desktop] section inside ~/.jin/agent/desktop-extensions/<slug>/extension.toml.'
                  : es
                    ? 'Crea un manifiesto con target = "tui" (o ejecuta /create extension) en ~/.jin/agent/extensions/<slug>/extension.toml.'
                    : 'Create a manifest with target = "tui" (or run /create extension in the terminal) inside ~/.jin/agent/extensions/<slug>/extension.toml.'
              }
            />
          </div>

          {isDesktop && dockPanels.length > 0 && (
            <div className="space-y-3">
              <h3 className="text-[13px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                {es ? 'Paneles acoplables activos' : 'Active desktop dock panels'}
              </h3>
              <div className="grid gap-3 sm:grid-cols-2">
                {dockPanels.map((panel) => (
                  <button
                    key={`${panel.extensionName}-${panel.id}`}
                    type="button"
                    onClick={() => onOpenPanel?.(panel)}
                    className="rounded-lg border p-4 text-left transition-colors"
                    style={{
                      backgroundColor: 'var(--jin-surface)',
                      borderColor: 'var(--jin-border)',
                    }}
                  >
                    <div className="text-[13px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                      {panel.title}
                    </div>
                    <div className="mt-0.5 font-mono text-[12px]" style={{ color: 'var(--jin-subtle)' }}>
                      {panel.extensionName} · {panel.zone}
                    </div>
                    {panel.description && (
                      <p className="mt-2 text-[12px]" style={{ color: 'var(--jin-muted)' }}>
                        {panel.description}
                      </p>
                    )}
                  </button>
                ))}
              </div>
            </div>
          )}

          <div className="space-y-3">
            <div className="flex items-center gap-2">
              <ShieldCheck className="h-4 w-4" style={{ color: 'var(--jin-muted)' }} />
              <h3 className="text-[13px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                {es
                  ? 'Extensiones funcionales compartidas (herramientas y proveedores)'
                  : 'Shared functional extensions (tools & providers)'}
              </h3>
            </div>
            <p className="text-[13px]" style={{ color: 'var(--jin-muted)' }}>
              {es
                ? 'Los manifiestos con target = "both" (o solo [[tools]] / [[providers]]) se ejecutan en el límite de seguridad Rust compartido tanto en Terminal como en Escritorio.'
                : 'Manifests with target = "both" (or only [[tools]] / [[providers]]) run inside the shared Rust security boundary on both Terminal and Desktop.'}
            </p>
            <ExtensionTable
              rows={sharedRows}
              busyName={busyName}
              onTrustAction={handleTrustAction}
              es={es}
              emptyTitle={
                es
                  ? 'No se encontraron extensiones funcionales compartidas'
                  : 'No shared functional extensions discovered'
              }
              emptyBody={
                es
                  ? 'Las herramientas, proveedores LLM personalizados, servidores MCP y flujos SKILL.md funcionan igual en Terminal y Escritorio una vez confiados.'
                  : 'Tools, custom LLM providers, MCP servers, and SKILL.md workflows work identically on both Terminal and Desktop once trusted.'
              }
            />
          </div>

          <div ref={toolsSectionRef} className="space-y-3">
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <Wrench className="h-4 w-4" style={{ color: 'var(--jin-accent)' }} />
                <h3 className="text-[13px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                  {es ? 'Herramientas activas del agente (/tools manage)' : 'Live Agent Tools (/tools manage)'}
                </h3>
              </div>
              {tools.length > 0 && (
                <span className="font-mono text-[12px]" style={{ color: 'var(--jin-muted)' }}>
                  {tools.filter((t) => t.active).length}/{tools.length} {es ? 'activas' : 'active'}
                </span>
              )}
            </div>
            <p className="text-[13px]" style={{ color: 'var(--jin-muted)' }}>
              {es
                ? 'Activa o desactiva herramientas del registro compartido en tiempo real. Las herramientas esenciales permanecen protegidas.'
                : 'Enable or disable tools in the shared runtime registry live. Essential core tools stay protected.'}
            </p>
            {tools.length === 0 ? (
              <div
                className="rounded-lg border px-5 py-6 text-[13px]"
                style={{
                  backgroundColor: 'var(--jin-surface)',
                  borderColor: 'var(--jin-border)',
                  color: 'var(--jin-muted)',
                }}
              >
                {connected
                  ? es
                    ? 'No hay herramientas disponibles en el registro.'
                    : 'No tools found in registry.'
                  : es
                    ? 'Inicia jin-desktop-bridge para inspeccionar y alternar herramientas del agente.'
                    : 'Start jin-desktop-bridge to inspect and toggle agent tools.'}
              </div>
            ) : (
              <div
                className="overflow-x-auto rounded-lg border"
                style={{
                  backgroundColor: 'var(--jin-surface)',
                  borderColor: 'var(--jin-border)',
                }}
              >
                <table className="w-full border-collapse text-left text-[13px]">
                  <thead>
                    <tr
                      className="border-b text-[12px]"
                      style={{ borderColor: 'var(--jin-border)', color: 'var(--jin-subtle)' }}
                    >
                      <th className="px-4 py-2.5 font-medium">{es ? 'Herramienta' : 'Tool'}</th>
                      <th className="px-4 py-2.5 font-medium">{es ? 'Estado' : 'Status'}</th>
                      <th className="px-4 py-2.5 font-medium">{es ? 'Descripción' : 'Description'}</th>
                      <th className="px-4 py-2.5 text-right font-medium">{es ? 'Acción' : 'Action'}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {tools.map((t) => {
                      const busy = busyTool === t.name;
                      return (
                        <tr
                          key={t.name}
                          className="border-b last:border-b-0"
                          style={{ borderColor: 'var(--jin-border)' }}
                        >
                          <td className="px-4 py-2.5 font-mono text-[12.5px] font-medium" style={{ color: 'var(--jin-fg)' }}>
                            {t.name}
                            {t.essential && (
                              <span
                                className="ml-2 rounded border px-1.5 py-0.5 text-[10px]"
                                style={{
                                  borderColor: 'var(--jin-border)',
                                  color: 'var(--jin-subtle)',
                                }}
                              >
                                {es ? 'esencial' : 'essential'}
                              </span>
                            )}
                          </td>
                          <td
                            className="px-4 py-2.5 font-mono text-[12px]"
                            style={{ color: t.active ? 'var(--jin-ok)' : 'var(--jin-muted)' }}
                          >
                            {t.active ? (es ? 'activa' : 'active') : (es ? 'desactivada' : 'disabled')}
                          </td>
                          <td className="px-4 py-2.5 text-[12.5px]" style={{ color: 'var(--jin-muted)' }}>
                            {t.description || '—'}
                          </td>
                          <td className="px-4 py-2.5 text-right">
                            <button
                              type="button"
                              disabled={busy || (t.essential && t.active)}
                              onClick={() => void handleToggleTool(t.name, !t.active)}
                              className="rounded border px-2.5 py-1 text-[12px] font-medium whitespace-nowrap disabled:opacity-40"
                              style={{
                                borderColor: t.active ? 'var(--jin-border)' : 'var(--jin-accent)',
                                color: t.active ? 'var(--jin-muted)' : 'var(--jin-accent)',
                              }}
                            >
                              {t.active
                                ? es
                                  ? 'Desactivar'
                                  : 'Disable'
                                : es
                                  ? 'Activar'
                                  : 'Enable'}
                            </button>
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            )}
          </div>
        </div>
      </div>
      <ExtensionWizardModal
        open={wizardOpen}
        onClose={() => setWizardOpen(false)}
        connected={connected}
        language={language}
        onCreated={(updated) => {
          setReport(updated);
          onReportUpdated?.(updated);
        }}
      />
    </section>
  );
}
