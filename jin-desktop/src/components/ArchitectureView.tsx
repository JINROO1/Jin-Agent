import { useState } from 'react';
import { Monitor, TerminalSquare, X } from 'lucide-react';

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
    caption: 'Three-pane Tauri v2 layout pairing the agent conversation with the docked mini Live Preview.',
    src: '/docs/assets/mockups/desktop-workbench.jpg',
    group: 'desktop',
  },
  {
    id: 'desktop-expanded',
    title: 'Jin Desktop — Expanded Live Preview',
    caption: 'Full-canvas preview mode with device presets (Desktop, Tablet, Mobile) and compact prompt rail.',
    src: '/docs/assets/mockups/desktop-preview-expanded.jpg',
    group: 'desktop',
  },
  {
    id: 'terminal-tui',
    title: 'Jin Terminal — Neo-Terminal TUI',
    caption: 'Standalone Rust ratatui terminal interface with monospace diff rendering and Inspector sidebar.',
    src: '/docs/assets/mockups/terminal-tui-mockup.jpg',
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

export function ArchitectureView() {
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
            Dual-Host Architecture &amp; Visual Mockups
          </h1>
          <p className="truncate text-[12px]" style={{ color: 'var(--jin-muted)' }}>
            One shared Rust core · Separate Desktop (Tauri v2) and Terminal (ratatui) UI layers
          </p>
        </div>
      </div>

      <div className="min-h-0 flex-1 overflow-y-auto p-6 jin-scroll" style={{ backgroundColor: 'var(--jin-bg)' }}>
        <div className="mx-auto max-w-5xl space-y-10">
          {/* Architecture separation summary */}
          <div className="grid gap-6 md:grid-cols-3">
            <div
              className="rounded-lg border p-5"
              style={{
                backgroundColor: 'var(--jin-surface)',
                borderColor: 'var(--jin-border)',
              }}
            >
              <div className="text-[12px] font-mono" style={{ color: 'var(--jin-accent)' }}>
                Shared core
              </div>
              <h2 className="mt-1.5 text-[15px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                Rust Engine Crates
              </h2>
              <p className="mt-2 text-[13px] leading-relaxed" style={{ color: 'var(--jin-muted)' }}>
                jin-core, jin-security, jin-subagent, jin-rpc, jin-sdk, and functional jin-ext tools/providers stay identical across platforms.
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
                Jin Desktop (Tauri v2)
              </h2>
              <p className="mt-2 text-[13px] leading-relaxed" style={{ color: 'var(--jin-muted)' }}>
                Installable Windows, macOS, and Linux workbench with an expandable Live Preview and extensions in ~/.jin/agent/desktop-extensions.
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
                Portable single binary for desktop shells and Termux (Android) with 29+ themes and extensions in ~/.jin/agent/extensions.
              </p>
            </div>
          </div>

          {/* Desktop mockups (explicitly separated) */}
          <div className="space-y-4">
            <div className="flex items-center gap-2 border-b pb-2.5" style={{ borderColor: 'var(--jin-border)' }}>
              <Monitor className="h-4 w-4" style={{ color: 'var(--jin-accent)' }} />
              <h2 className="text-[15px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                Desktop Version Mockups (Tauri v2)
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

          {/* Terminal mockups (explicitly separated) */}
          <div className="space-y-4">
            <div className="flex items-center gap-2 border-b pb-2.5" style={{ borderColor: 'var(--jin-border)' }}>
              <TerminalSquare className="h-4 w-4" style={{ color: 'var(--jin-accent)' }} />
              <h2 className="text-[15px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                Terminal Version Mockup (Neo-Terminal TUI)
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
                aria-label="Close mockup preview"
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
