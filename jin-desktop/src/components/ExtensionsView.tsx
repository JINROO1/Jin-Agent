import { useEffect, useState } from 'react';
import { Blocks, ShieldCheck, TerminalSquare } from 'lucide-react';
import type {
  DesktopPanelRuntime,
  ExtensionSummary,
  ExtensionTrustAction,
  SeparatedExtensionsReport,
} from '../types';
import { fetchSeparatedExtensions, setExtensionTrust } from '../utils/bridge';

interface ExtensionsViewProps {
  mode: 'desktop' | 'terminal';
  onReportUpdated?: (report: SeparatedExtensionsReport) => void;
  onOpenPanel?: (panel: DesktopPanelRuntime) => void;
}

function ExtensionTable({
  rows,
  emptyTitle,
  emptyBody,
  busyName,
  onTrustAction,
}: {
  rows: ExtensionSummary[];
  emptyTitle: string;
  emptyBody: string;
  busyName: string | null;
  onTrustAction: (name: string, action: ExtensionTrustAction) => void;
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
            <th className="px-4 py-2.5 font-medium">Name</th>
            <th className="px-4 py-2.5 font-medium">Target</th>
            <th className="px-4 py-2.5 font-medium">Trust</th>
            <th className="px-4 py-2.5 font-medium">Description</th>
            <th className="px-4 py-2.5 text-right font-medium">Actions</th>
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
                  {ext.description || 'No description'}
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
                        Trust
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
                        Disable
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

export function ExtensionsView({ mode, onReportUpdated, onOpenPanel }: ExtensionsViewProps) {
  const [report, setReport] = useState<SeparatedExtensionsReport | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busyName, setBusyName] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    fetchSeparatedExtensions()
      .then((res) => {
        if (!cancelled) {
          setReport(res);
          onReportUpdated?.(res);
        }
      })
      .catch((err) => {
        if (!cancelled) setError(String(err));
      });
    return () => {
      cancelled = true;
    };
  }, [mode, onReportUpdated]);

  const handleTrustAction = async (name: string, action: ExtensionTrustAction) => {
    setBusyName(name);
    setError(null);
    try {
      const updated = await setExtensionTrust(name, action);
      setReport(updated);
      onReportUpdated?.(updated);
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
            {isDesktop ? 'Desktop Extensions' : 'Terminal Extensions'}
          </h1>
          <p className="truncate font-mono text-[12px]" style={{ color: 'var(--jin-muted)' }}>
            {isDesktop
              ? report?.desktopDir || '~/.jin/agent/desktop-extensions'
              : report?.terminalDir || '~/.jin/agent/extensions'}
          </p>
        </div>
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
                  ? 'Isolated to Jin Desktop (Pure Rust)'
                  : 'Isolated to Jin Terminal (ratatui TUI)'}
              </h2>
              <p className="mt-1 text-[13px] leading-relaxed" style={{ color: 'var(--jin-muted)' }}>
                {isDesktop
                  ? 'Trusted desktop extensions apply safe --jin-* CSS tokens, register toolbar actions, and open sandboxed dock panels. Trust state persists in ~/.jin/agent/extensions_trust.toml.'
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
              {isDesktop ? 'Desktop UI manifests' : 'Terminal UI manifests'}
            </h3>
            <ExtensionTable
              rows={rows}
              busyName={busyName}
              onTrustAction={handleTrustAction}
              emptyTitle={
                isDesktop
                  ? 'No desktop UI extensions installed yet'
                  : 'No terminal UI extensions installed yet'
              }
              emptyBody={
                isDesktop
                  ? 'Create a manifest with target = "desktop" and a [desktop] section inside ~/.jin/agent/desktop-extensions/<slug>/extension.toml.'
                  : 'Create a manifest with target = "tui" (or run /create extension in the terminal) inside ~/.jin/agent/extensions/<slug>/extension.toml.'
              }
            />
          </div>

          {isDesktop && dockPanels.length > 0 && (
            <div className="space-y-3">
              <h3 className="text-[13px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                Active desktop dock panels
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
                Shared functional extensions (tools &amp; providers)
              </h3>
            </div>
            <p className="text-[13px]" style={{ color: 'var(--jin-muted)' }}>
              Manifests with target = &quot;both&quot; (or only [[tools]] / [[providers]]) run inside the shared Rust security boundary on both Terminal and Desktop.
            </p>
            <ExtensionTable
              rows={sharedRows}
              busyName={busyName}
              onTrustAction={handleTrustAction}
              emptyTitle="No shared functional extensions discovered"
              emptyBody="Tools, custom LLM providers, MCP servers, and SKILL.md workflows work identically on both Terminal and Desktop once trusted."
            />
          </div>
        </div>
      </div>
    </section>
  );
}
