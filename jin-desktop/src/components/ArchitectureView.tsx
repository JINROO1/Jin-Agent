import { useState } from 'react';
import { Monitor, TerminalSquare, X } from 'lucide-react';
import type { Language } from '../utils/i18n';

interface MockupItem {
  id: string;
  title: string;
  caption: string;
  src: string;
  group: 'desktop' | 'terminal';
}

const MOCKUPS: MockupItem[] = [
  {
    id: 'desktop-workbench',
    title: 'Jin Desktop — Split Workbench',
    caption: 'Three-pane Pure-Rust layout pairing the agent conversation with the docked mini Live Preview.',
    src: '/docs/assets/mockups/desktop-workbench.svg',
    group: 'desktop',
  },
  {
    id: 'desktop-expanded',
    title: 'Jin Desktop — Expanded Live Preview',
    caption: 'Full-canvas preview mode with device presets (Desktop, Tablet, Mobile) and compact prompt rail.',
    src: '/docs/assets/mockups/desktop-preview-expanded.svg',
    group: 'desktop',
  },
  {
    id: 'terminal-tui',
    title: 'Jin Terminal — Neo-Terminal TUI',
    caption: 'Standalone Rust ratatui terminal interface with monospace diff rendering and Inspector sidebar.',
    src: '/docs/assets/mockups/terminal-tui.svg',
    group: 'terminal',
  },
  {
    id: 'terminal-tui-svg',
    title: 'Jin Terminal — Animated Vector Preview',
    caption: 'Live SVG mockup generated from the real neo-terminal palette inside jin-tui/src/themes.rs.',
    src: '/docs/assets/demo-main.svg',
    group: 'terminal',
  },
];

interface ArchitectureViewProps {
  language?: Language;
}

export function ArchitectureView({ language = 'en' }: ArchitectureViewProps) {
  const es = language === 'es';
  const [zoomed, setZoomed] = useState<MockupItem | null>(null);

  const desktopMockups = MOCKUPS.filter((m) => m.group === 'desktop');
  const terminalMockups = MOCKUPS.filter((m) => m.group === 'terminal');

  return (
    <section aria-label="Architecture and Mockups" className="flex min-h-0 flex-1 flex-col">
      <div
        className="flex h-14 shrink-0 items-center justify-between gap-4 border-b px-5"
        style={{
          backgroundColor: 'var(--jin-surface)',
          borderColor: 'var(--jin-border)',
        }}
      >
        <div className="min-w-0">
          <h1 className="truncate text-[14px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
            {es
              ? 'Arquitectura dual y maquetas visuales'
              : 'Dual-Host Architecture & Visual Mockups'}
          </h1>
          <p className="truncate text-[12px]" style={{ color: 'var(--jin-muted)' }}>
            {es
              ? 'Un núcleo Rust compartido · Capas UI separadas para Escritorio (Rust puro) y Terminal (ratatui)'
              : 'One shared Rust core · Separate Desktop (Pure Rust) and Terminal (ratatui) UI layers'}
          </p>
        </div>
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto p-6 jin-scroll" style={{ backgroundColor: 'var(--jin-bg)' }}>
        <div className="mx-auto max-w-5xl space-y-10">
          <div className="grid gap-6 md:grid-cols-3">
            <div
              className="rounded-lg border p-5"
              style={{
                backgroundColor: 'var(--jin-surface)',
                borderColor: 'var(--jin-border)',
              }}
            >
              <div className="text-[12px] font-mono" style={{ color: 'var(--jin-accent)' }}>
                {es ? 'Núcleo compartido' : 'Shared core'}
              </div>
              <h2 className="mt-1.5 text-[15px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                {es ? 'Crates del motor Rust' : 'Rust Engine Crates'}
              </h2>
              <p className="mt-2 text-[13px] leading-relaxed" style={{ color: 'var(--jin-muted)' }}>
                {es
                  ? 'jin-core, jin-security, jin-subagent, jin-rpc, jin-sdk y las herramientas/proveedores de jin-ext son idénticos en ambas plataformas.'
                  : 'jin-core, jin-security, jin-subagent, jin-rpc, jin-sdk, and functional jin-ext tools/providers stay identical across platforms.'}
              </p>
            </div>

            <div
              className="rounded-lg border p-5"
              style={{
                backgroundColor: 'var(--jin-surface)',
                borderColor: 'var(--jin-border)',
              }}
            >
              <div className="text-[12px] font-mono" style={{ color: 'var(--jin-accent)' }}>
                target = &quot;desktop&quot;
              </div>
              <h2 className="mt-1.5 text-[15px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                {es ? 'Jin Desktop (Rust puro)' : 'Jin Desktop (Pure Rust)'}
              </h2>
              <p className="mt-2 text-[13px] leading-relaxed" style={{ color: 'var(--jin-muted)' }}>
                {es
                  ? 'Binario instalable para Windows, macOS y Linux con banco de trabajo, vista previa expandible y extensiones en ~/.jin/agent/desktop-extensions.'
                  : 'Installable Windows, macOS, and Linux pure-Rust binary embedding the workbench UI, expandable Live Preview, and extensions in ~/.jin/agent/desktop-extensions.'}
              </p>
            </div>

            <div
              className="rounded-lg border p-5"
              style={{
                backgroundColor: 'var(--jin-surface)',
                borderColor: 'var(--jin-border)',
              }}
            >
              <div className="text-[12px] font-mono" style={{ color: 'var(--jin-accent)' }}>
                target = &quot;tui&quot;
              </div>
              <h2 className="mt-1.5 text-[15px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                Jin Terminal (jin-tui)
              </h2>
              <p className="mt-2 text-[13px] leading-relaxed" style={{ color: 'var(--jin-muted)' }}>
                {es
                  ? 'Binario portable único para terminales de escritorio y Termux (Android) con 29+ temas y extensiones en ~/.jin/agent/extensions.'
                  : 'Portable single binary for desktop shells and Termux (Android) with 29+ themes and extensions in ~/.jin/agent/extensions.'}
              </p>
            </div>
          </div>

          <div className="space-y-4">
            <div className="flex items-center gap-2 border-b pb-2.5" style={{ borderColor: 'var(--jin-border)' }}>
              <Monitor className="h-4 w-4" style={{ color: 'var(--jin-accent)' }} />
              <h2 className="text-[15px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                {es
                  ? 'Maquetas de la versión de escritorio (Rust puro)'
                  : 'Desktop Version Mockups (Pure Rust)'}
              </h2>
            </div>

            <div className="grid gap-6 md:grid-cols-2">
              {desktopMockups.map((item) => (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => setZoomed(item)}
                  className="group overflow-hidden rounded-lg border text-left transition-colors"
                  style={{
                    backgroundColor: 'var(--jin-surface)',
                    borderColor: 'var(--jin-border)',
                  }}
                >
                  <div className="aspect-video w-full overflow-hidden bg-black/30">
                    <img
                      src={item.src}
                      alt={item.title}
                      referrerPolicy="no-referrer"
                      className="h-full w-full object-cover transition-transform duration-200 group-hover:scale-[1.01]"
                    />
                  </div>
                  <div className="p-4">
                    <div className="text-[14px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                      {item.title}
                    </div>
                    <p className="mt-1 text-[13px] leading-relaxed" style={{ color: 'var(--jin-muted)' }}>
                      {item.caption}
                    </p>
                  </div>
                </button>
              ))}
            </div>
          </div>

          <div className="space-y-4">
            <div className="flex items-center gap-2 border-b pb-2.5" style={{ borderColor: 'var(--jin-border)' }}>
              <TerminalSquare className="h-4 w-4" style={{ color: 'var(--jin-accent)' }} />
              <h2 className="text-[15px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                {es
                  ? 'Maquetas de la versión de terminal (Neo-Terminal TUI)'
                  : 'Terminal Version Mockup (Neo-Terminal TUI)'}
              </h2>
            </div>

            <div className="grid gap-6 md:grid-cols-2">
              {terminalMockups.map((item) => (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => setZoomed(item)}
                  className="group overflow-hidden rounded-lg border text-left transition-colors"
                  style={{
                    backgroundColor: 'var(--jin-surface)',
                    borderColor: 'var(--jin-border)',
                  }}
                >
                  <div className="aspect-video w-full overflow-hidden bg-black/30">
                    <img
                      src={item.src}
                      alt={item.title}
                      referrerPolicy="no-referrer"
                      className="h-full w-full object-cover transition-transform duration-200 group-hover:scale-[1.01]"
                    />
                  </div>
                  <div className="p-4">
                    <div className="text-[14px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                      {item.title}
                    </div>
                    <p className="mt-1 text-[13px] leading-relaxed" style={{ color: 'var(--jin-muted)' }}>
                      {item.caption}
                    </p>
                  </div>
                </button>
              ))}
            </div>
          </div>
        </div>
      </div>

      {zoomed && (
        <div
          role="dialog"
          aria-modal="true"
          aria-label={zoomed.title}
          className="fixed inset-0 z-50 flex items-center justify-center bg-black/80 p-6"
          onClick={() => setZoomed(null)}
        >
          <div
            className="relative max-w-5xl overflow-hidden rounded-xl border"
            style={{
              backgroundColor: 'var(--jin-surface)',
              borderColor: 'var(--jin-border-strong)',
            }}
            onClick={(e) => e.stopPropagation()}
          >
            <div
              className="flex items-center justify-between border-b px-4 py-3"
              style={{ borderColor: 'var(--jin-border)' }}
            >
              <div>
                <div className="text-[14px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                  {zoomed.title}
                </div>
                <div className="text-[12px]" style={{ color: 'var(--jin-muted)' }}>
                  {zoomed.caption}
                </div>
              </div>
              <button
                type="button"
                onClick={() => setZoomed(null)}
                aria-label={es ? 'Cerrar vista de maqueta' : 'Close mockup preview'}
                className="rounded-md p-1.5"
                style={{ color: 'var(--jin-muted)' }}
              >
                <X className="h-4 w-4" />
              </button>
            </div>
            <img
              src={zoomed.src}
              alt={zoomed.title}
              referrerPolicy="no-referrer"
              className="max-h-[75vh] w-full object-contain bg-black"
            />
          </div>
        </div>
      )}
    </section>
  );
}
