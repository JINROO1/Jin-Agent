import { useEffect, useState } from 'react';
import { Blocks, ShieldCheck, TerminalSquare } from 'lucide-react';
import type { ExtensionSummary, SeparatedExtensionsReport } from '../types';
import { fetchSeparatedExtensions } from '../utils/bridge';

interface ExtensionsViewProps {
  mode: 'desktop' | 'terminal';
}

function ExtensionTable({
  rows,
  emptyTitle,
  emptyBody,
}: {
  rows: ExtensionSummary[];
  emptyTitle: string;
  emptyBody: string;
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
            <th className="px-4 py-2.5 text-right font-medium">Tools</th>
          </tr>
        </thead>
        <tbody>
          {rows.map((ext) => (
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
              <td className="px-4 py-3 font-mono text-[12px]" style={{ color: 'var(--jin-muted)' }}>
                {ext.trustState}
              </td>
              <td className="px-4 py-3" style={{ color: 'var(--jin-muted)' }}>
                {ext.description || 'No description'}
              </td>
              <td className="px-4 py-3 text-right font-mono text-[12px]" style={{ color: 'var(--jin-fg)' }}>
                {ext.toolsCount}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export function ExtensionsView({ mode }: ExtensionsViewProps) {
  const [report, setReport] = useState<SeparatedExtensionsReport | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    fetchSeparatedExtensions()
      .then((res) => {
        if (!cancelled) setReport(res);
      })
      .catch((err) => {
        if (!cancelled) setError(String(err));
      });
    return () => {
      cancelled = true;
    };
  }, [mode]);

  const isDesktop = mode === 'desktop';
  const rows = isDesktop
    ? report?.desktopExtensions ?? []
    : report?.terminalExtensions ?? [];
  const sharedRows = report?.sharedFunctional ?? [];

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
                  ? 'Isolated to Jin Desktop (Tauri v2)'
                  : 'Isolated to Jin Terminal (ratatui TUI)'}
              </h2>
              <p className="mt-1 text-[13px] leading-relaxed" style={{ color: 'var(--jin-muted)' }}>
                {isDesktop
                  ? 'Desktop extensions declare [desktop] (accent tokens, CSS custom properties, dockable inspector panels, toolbar actions, and preview layout). Terminal widgets, touch buttons, and ratatui chrome never load here.'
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
              emptyTitle="No shared functional extensions discovered"
              emptyBody="Tools, custom LLM providers, MCP servers, and SKILL.md workflows work identically on both Terminal and Desktop once trusted."
            />
          </div>

          <div
            className="rounded-lg border p-4 font-mono text-[12px] leading-6"
            style={{
              backgroundColor: 'var(--jin-surface)',
              borderColor: 'var(--jin-border)',
              color: 'var(--jin-fg)',
            }}
          >
            <div className="mb-2 text-[12px] font-semibold" style={{ color: 'var(--jin-muted)' }}>
              {isDesktop
                ? 'Sample ~/.jin/agent/desktop-extensions/my-panel/extension.toml'
                : 'Sample ~/.jin/agent/extensions/my-widget/extension.toml'}
            </div>
            <pre className="overflow-x-auto whitespace-pre jin-scroll">
              {isDesktop
                ? `name = "design-tokens"
version = "0.1.0"
target = "desktop"
description = "Inspect live CSS tokens beside the preview"

[desktop]
accent_color = "#2dd4bf"
preview_layout = "split"

[[desktop.dock_panels]]
id = "tokens"
title = "Design Tokens"
zone = "inspector"
description = "Inspect active palette variables"`
                : `name = "git-status-bar"
version = "0.1.0"
target = "tui"
description = "Show active branch inside terminal status bar"

[[widgets]]
id = "branch"
slot = "status_bar"
text = "branch:{branch}"
order = 10`}
            </pre>
          </div>
        </div>
      </div>
    </section>
  );
}
