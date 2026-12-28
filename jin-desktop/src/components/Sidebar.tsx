import {
  Blocks,
  BookOpen,
  FolderCode,
  Layers,
  MessageSquareCode,
  PanelLeftClose,
  SlidersHorizontal,
  TerminalSquare,
} from 'lucide-react';
import type { NavView, ThemeId } from '../types';

interface SidebarProps {
  activeView: NavView;
  onSelectView: (view: NavView) => void;
  theme: ThemeId;
  onChangeTheme: (theme: ThemeId) => void;
  version: string;
  isTauri: boolean;
  mobileOpen: boolean;
  onCloseMobile: () => void;
}

const NAV_ITEMS: { id: NavView; label: string; icon: typeof MessageSquareCode }[] = [
  { id: 'workbench', label: 'Workbench', icon: MessageSquareCode },
  { id: 'files', label: 'Files', icon: FolderCode },
  { id: 'docs', label: 'Docs', icon: BookOpen },
  { id: 'providers', label: 'Providers', icon: SlidersHorizontal },
  { id: 'desktop-ext', label: 'Desktop Extensions', icon: Blocks },
  { id: 'terminal-ext', label: 'Terminal Extensions', icon: TerminalSquare },
  { id: 'architecture', label: 'Architecture', icon: Layers },
];

const THEMES: { id: ThemeId; label: string; swatch: string }[] = [
  { id: 'obsidian', label: 'Obsidian', swatch: '#0b0f14' },
  { id: 'paper', label: 'Paper', swatch: '#f6f7f9' },
  { id: 'graphite', label: 'Graphite', swatch: '#18181b' },
  { id: 'amoled', label: 'AMOLED', swatch: '#000000' },
];

export function Sidebar({
  activeView,
  onSelectView,
  theme,
  onChangeTheme,
  version,
  isTauri,
  mobileOpen,
  onCloseMobile,
}: SidebarProps) {
  const handleSelect = (id: NavView) => {
    onSelectView(id);
    onCloseMobile();
  };

  return (
    <>
      {mobileOpen && (
        <button
          type="button"
          aria-label="Close navigation menu"
          className="fixed inset-0 z-30 bg-black/50 lg:hidden"
          onClick={onCloseMobile}
        />
      )}
      <aside
        className={`fixed inset-y-0 left-0 z-40 flex w-[244px] shrink-0 flex-col border-r transition-transform duration-200 lg:static lg:translate-x-0 ${
          mobileOpen ? 'translate-x-0' : '-translate-x-full'
        }`}
        style={{
          backgroundColor: 'var(--jin-surface)',
          borderColor: 'var(--jin-border)',
        }}
      >
        <div
          className="flex h-14 shrink-0 items-center justify-between border-b px-5"
          style={{ borderColor: 'var(--jin-border)' }}
        >
          <span
            className="whitespace-nowrap text-[15px] font-semibold tracking-tight"
            style={{ color: 'var(--jin-fg)' }}
          >
            Jin Desktop
          </span>
          <button
            type="button"
            onClick={onCloseMobile}
            aria-label="Collapse sidebar"
            className="rounded-md p-1.5 lg:hidden"
            style={{ color: 'var(--jin-muted)' }}
          >
            <PanelLeftClose className="h-4 w-4" />
          </button>
        </div>

        <nav aria-label="Workspace navigation" className="flex-1 overflow-y-auto px-3 py-4 jin-scroll">
          <div className="space-y-0.5">
            {NAV_ITEMS.map((item) => {
              const Icon = item.icon;
              const active = activeView === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => handleSelect(item.id)}
                  aria-current={active ? 'page' : undefined}
                  className="flex w-full items-center gap-2.5 rounded-lg px-3 py-2 text-left text-[13px] font-medium whitespace-nowrap transition-colors focus-visible:outline-none focus-visible:ring-2"
                  style={{
                    backgroundColor: active ? 'var(--jin-accent-soft)' : 'transparent',
                    color: active ? 'var(--jin-accent)' : 'var(--jin-muted)',
                  }}
                >
                  <Icon className="h-4 w-4 shrink-0" />
                  <span className="truncate">{item.label}</span>
                </button>
              );
            })}
          </div>
        </nav>

        <div
          className="shrink-0 space-y-3 border-t p-4"
          style={{ borderColor: 'var(--jin-border)' }}
        >
          <div>
            <div
              className="mb-2 text-[12px] font-medium"
              style={{ color: 'var(--jin-subtle)' }}
            >
              Appearance
            </div>
            <div className="grid grid-cols-2 gap-1.5">
              {THEMES.map((t) => {
                const selected = theme === t.id;
                return (
                  <button
                    key={t.id}
                    type="button"
                    onClick={() => onChangeTheme(t.id)}
                    aria-pressed={selected}
                    className="flex items-center gap-2 rounded-md border px-2.5 py-1.5 text-[12px] font-medium whitespace-nowrap transition-colors"
                    style={{
                      backgroundColor: selected ? 'var(--jin-surface-elevated)' : 'transparent',
                      borderColor: selected ? 'var(--jin-accent)' : 'var(--jin-border)',
                      color: selected ? 'var(--jin-fg)' : 'var(--jin-muted)',
                    }}
                  >
                    <span
                      aria-hidden="true"
                      className="h-2.5 w-2.5 shrink-0 rounded-full border"
                      style={{
                        backgroundColor: t.swatch,
                        borderColor: 'var(--jin-border-strong)',
                      }}
                    />
                    <span>{t.label}</span>
                  </button>
                );
              })}
            </div>
          </div>

          <div
            className="flex items-center justify-between text-[12px] font-mono"
            style={{ color: 'var(--jin-subtle)' }}
          >
            <span>v{version}</span>
            <span>{isTauri ? 'Tauri v2' : 'Web Preview'}</span>
          </div>
        </div>
      </aside>
    </>
  );
}
