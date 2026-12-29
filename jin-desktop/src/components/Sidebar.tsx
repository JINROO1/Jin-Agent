import {
  Activity,
  BarChart3,
  Bell,
  BellOff,
  Blocks,
  BookOpen,
  Bot,
  Brain,
  Command,
  Cpu,
  FolderCode,
  Globe,
  History,
  Layers,
  Maximize2,
  MessageSquareCode,
  Minimize2,
  Network,
  Palette,
  PanelLeftClose,
  ScrollText,
  SlidersHorizontal,
  TerminalSquare,
} from 'lucide-react';
import type { NavView, ThemeId } from '../types';
import { getStrings, type Language } from '../utils/i18n';
import { THEME_REGISTRY } from '../utils/themes';

interface SidebarProps {
  activeView: NavView;
  onSelectView: (view: NavView) => void;
  theme: ThemeId;
  onChangeTheme: (theme: ThemeId) => void;
  language: Language;
  onToggleLanguage: () => void;
  version: string;
  mobileOpen: boolean;
  onCloseMobile: () => void;
  onOpenThemeGallery: () => void;
  onOpenCommandPalette: () => void;
  onOpenMcp: () => void;
  onOpenSubagents: () => void;
  onOpenAgentEditor: () => void;
  onOpenMemories: () => void;
  onOpenStats: () => void;
  onOpenLogs: () => void;
  onOpenCheckpoints: () => void;
  onOpenBansos: () => void;
  onOpenDoctor: () => void;
  focusMode: boolean;
  onToggleFocus: () => void;
  denseMode: boolean;
  onToggleDensity: () => void;
  bellEnabled: boolean;
  onToggleBell: () => void;
}

const QUICK_THEMES: { id: ThemeId; label: string; swatch: string }[] = [
  { id: 'obsidian', label: 'Obsidian', swatch: '#0b0f14' },
  { id: 'paper', label: 'Paper', swatch: '#f6f7f9' },
  { id: 'neo-terminal', label: 'Terminal', swatch: '#0b0e11' },
  { id: 'amoled-cyan', label: 'AMOLED', swatch: '#000000' },
];

export function Sidebar({
  activeView,
  onSelectView,
  theme,
  onChangeTheme,
  language,
  onToggleLanguage,
  version,
  mobileOpen,
  onCloseMobile,
  onOpenThemeGallery,
  onOpenCommandPalette,
  onOpenMcp,
  onOpenSubagents,
  onOpenAgentEditor,
  onOpenMemories,
  onOpenStats,
  onOpenLogs,
  onOpenCheckpoints,
  onOpenBansos,
  onOpenDoctor,
  focusMode,
  onToggleFocus,
  denseMode,
  onToggleDensity,
  bellEnabled,
  onToggleBell,
}: SidebarProps) {
  const s = getStrings(language);
  const navItems: { id: NavView; label: string; icon: typeof MessageSquareCode }[] = [
    { id: 'workbench', label: s.workbench, icon: MessageSquareCode },
    { id: 'files', label: s.files, icon: FolderCode },
    { id: 'docs', label: s.docs, icon: BookOpen },
    { id: 'providers', label: s.providers, icon: SlidersHorizontal },
    { id: 'desktop-ext', label: s.desktopExt, icon: Blocks },
    { id: 'terminal-ext', label: s.terminalExt, icon: TerminalSquare },
    { id: 'architecture', label: s.architecture, icon: Layers },
  ];

  const handleSelect = (id: NavView) => {
    onSelectView(id);
    onCloseMobile();
  };

  const handleToolAction = (fn: () => void) => {
    fn();
    onCloseMobile();
  };

  const toolItems = [
    { id: 'commands', label: s.commands, icon: Command, shortcut: '^K', fn: onOpenCommandPalette },
    { id: 'agent-editor', label: s.customAgents, icon: Bot, fn: onOpenAgentEditor },
    { id: 'subagents', label: s.subagents, icon: Cpu, fn: onOpenSubagents },
    { id: 'memories', label: s.memories, icon: Brain, fn: onOpenMemories },
    { id: 'checkpoints', label: s.checkpoints, icon: History, fn: onOpenCheckpoints },
    { id: 'mcp', label: s.mcp, icon: Network, fn: onOpenMcp },
    { id: 'bansos', label: s.bansos, icon: Globe, fn: onOpenBansos },
    { id: 'stats', label: s.stats, icon: BarChart3, fn: onOpenStats },
    { id: 'logs', label: s.logs, icon: ScrollText, fn: onOpenLogs },
    { id: 'doctor', label: s.doctor, icon: Activity, fn: onOpenDoctor },
  ];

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

        <nav aria-label="Workspace navigation" className="flex-1 overflow-y-auto px-3 py-3 jin-scroll">
          <div className="space-y-0.5">
            {navItems.map((item) => {
              const Icon = item.icon;
              const active = activeView === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => handleSelect(item.id)}
                  aria-current={active ? 'page' : undefined}
                  className="flex w-full items-center gap-2.5 rounded-lg px-3 py-1.5 text-left text-[13px] font-medium whitespace-nowrap transition-colors focus-visible:outline-none focus-visible:ring-2"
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

          <div
            className="mt-4 space-y-0.5 border-t pt-3"
            style={{ borderColor: 'var(--jin-border)' }}
          >
            {toolItems.map((t) => {
              const Icon = t.icon;
              return (
                <button
                  key={t.id}
                  type="button"
                  onClick={() => handleToolAction(t.fn)}
                  className="flex w-full items-center justify-between rounded-lg px-3 py-1.5 text-left text-[12.5px] whitespace-nowrap transition-colors hover:bg-[var(--jin-hover)]"
                  style={{ color: 'var(--jin-muted)' }}
                >
                  <span className="flex items-center gap-2.5">
                    <Icon className="h-3.5 w-3.5 shrink-0" />
                    <span>{t.label}</span>
                  </span>
                  {t.shortcut && (
                    <kbd className="font-mono text-[10px]" style={{ color: 'var(--jin-subtle)' }}>
                      {t.shortcut}
                    </kbd>
                  )}
                </button>
              );
            })}
          </div>
        </nav>

        <div
          className="shrink-0 space-y-2.5 border-t p-3.5"
          style={{ borderColor: 'var(--jin-border)' }}
        >
          {/* Compact quick-toggles matching TUI /focus, /density, /bell */}
          <div className="grid grid-cols-3 gap-1">
            <button
              type="button"
              onClick={onToggleFocus}
              title={focusMode ? s.exitFocus : s.focusMode}
              className="flex items-center justify-center gap-1 rounded-md border px-1.5 py-1 text-[10.5px] font-medium"
              style={{
                borderColor: focusMode ? 'var(--jin-accent)' : 'var(--jin-border)',
                color: focusMode ? 'var(--jin-accent)' : 'var(--jin-muted)',
              }}
            >
              {focusMode ? <Minimize2 className="h-3 w-3" /> : <Maximize2 className="h-3 w-3" />}
              <span className="truncate">{s.focusMode}</span>
            </button>
            <button
              type="button"
              onClick={onToggleDensity}
              title="Toggle density"
              className="rounded-md border px-1.5 py-1 text-[10.5px] font-medium"
              style={{
                borderColor: denseMode ? 'var(--jin-accent)' : 'var(--jin-border)',
                color: denseMode ? 'var(--jin-accent)' : 'var(--jin-muted)',
              }}
            >
              {denseMode ? s.compact : s.comfortable}
            </button>
            <button
              type="button"
              onClick={onToggleBell}
              title={bellEnabled ? s.bellOn : s.bellOff}
              className="flex items-center justify-center rounded-md border px-1.5 py-1 text-[10.5px]"
              style={{
                borderColor: bellEnabled ? 'var(--jin-accent)' : 'var(--jin-border)',
                color: bellEnabled ? 'var(--jin-accent)' : 'var(--jin-subtle)',
              }}
            >
              {bellEnabled ? <Bell className="h-3 w-3" /> : <BellOff className="h-3 w-3" />}
            </button>
          </div>

          <div className="space-y-2">
            <div className="flex items-center justify-between">
              <span className="text-[11px] font-medium" style={{ color: 'var(--jin-subtle)' }}>
                {s.appearance}
              </span>
              <button
                type="button"
                onClick={onToggleLanguage}
                aria-label="Toggle language"
                className="flex items-center gap-1 rounded px-1.5 py-0.5 font-mono text-[11px] transition-opacity hover:opacity-80"
                style={{ color: 'var(--jin-muted)' }}
              >
                <Globe className="h-3 w-3" />
                <span>{language.toUpperCase()}</span>
              </button>
            </div>
            <div className="grid grid-cols-2 gap-1.5">
              {QUICK_THEMES.map((t) => {
                const selected =
                  theme === t.id || (t.id === 'amoled-cyan' && theme.startsWith('amoled'));
                return (
                  <button
                    key={t.id}
                    type="button"
                    onClick={() => onChangeTheme(t.id)}
                    aria-pressed={selected}
                    className="flex items-center gap-2 rounded-md border px-2 py-1 text-[11.5px] font-medium whitespace-nowrap transition-colors"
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
                    <span className="truncate">{t.label}</span>
                  </button>
                );
              })}
            </div>
            <button
              type="button"
              onClick={() => handleToolAction(onOpenThemeGallery)}
              className="flex w-full items-center justify-between rounded-md border px-2.5 py-1.5 text-[12px] font-medium whitespace-nowrap transition-colors"
              style={{
                backgroundColor: 'var(--jin-bg)',
                borderColor: 'var(--jin-border)',
                color: 'var(--jin-accent)',
              }}
            >
              <span className="flex items-center gap-2">
                <Palette className="h-3.5 w-3.5" />
                <span>{s.allThemes}</span>
              </span>
              <span className="font-mono text-[11px]" style={{ color: 'var(--jin-subtle)' }}>
                {THEME_REGISTRY.length}
              </span>
            </button>
          </div>

          <div
            className="flex items-center justify-between font-mono text-[11px]"
            style={{ color: 'var(--jin-subtle)' }}
          >
            <span>v{version}</span>
            <span>Pure Rust</span>
          </div>
        </div>
      </aside>
    </>
  );
}
