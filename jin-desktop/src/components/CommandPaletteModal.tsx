import { useEffect, useMemo, useRef, useState } from 'react';
import {
  Activity,
  Code2,
  FileCode2,
  FileText,
  GitCompare,
  Globe,
  HelpCircle,
  Layout,
  Maximize2,
  Network,
  Palette,
  Pin,
  RotateCcw,
  Search,
  Sliders,
  Sparkles,
  Trash2,
  Users,
  X,
  Zap,
} from 'lucide-react';
import { SLASH_COMMANDS } from '../data/commands';
import type { NavView, ThemeId } from '../types';
import { THEME_REGISTRY } from '../utils/themes';
import type { Language } from '../utils/i18n';

export interface CommandPaletteModalProps {
  open: boolean;
  onClose: () => void;
  onSelectCommand: (cmdId: string) => void;
  onNavigate: (view: NavView) => void;
  onSelectTheme: (theme: ThemeId) => void;
  onTogglePreview: () => void;
  language: Language;
  onToggleLanguage: () => void;
}

interface PaletteItem {
  id: string;
  title: string;
  description: string;
  category: 'Commands' | 'Navigation' | 'Themes' | 'Actions';
  shortcut?: string;
  icon: typeof Search;
  action: () => void;
}

export function CommandPaletteModal({
  open,
  onClose,
  onSelectCommand,
  onNavigate,
  onSelectTheme,
  onTogglePreview,
  language,
  onToggleLanguage,
}: CommandPaletteModalProps) {
  const [query, setQuery] = useState('');
  const [selectedIndex, setSelectedIndex] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (open) {
      setQuery('');
      setSelectedIndex(0);
      setTimeout(() => inputRef.current?.focus(), 20);
    }
  }, [open]);

  const items = useMemo<PaletteItem[]>(() => {
    const list: PaletteItem[] = [];

    for (const cmd of SLASH_COMMANDS) {
      let icon = Code2;
      if (cmd.id === 'diff') icon = GitCompare;
      else if (cmd.id === 'doctor') icon = Activity;
      else if (cmd.id === 'templates') icon = Sparkles;
      else if (cmd.id === 'agents' || cmd.id === 'agent') icon = Users;
      else if (cmd.id === 'tokens') icon = Zap;
      else if (cmd.id === 'clear') icon = Trash2;
      else if (cmd.id === 'rollback') icon = RotateCcw;
      else if (cmd.id === 'preview') icon = Maximize2;
      else if (cmd.id === 'theme') icon = Palette;
      else if (cmd.id === 'mcp') icon = Network;
      else if (cmd.id === 'pins') icon = Pin;
      else if (cmd.id === 'search') icon = Search;
      else if (cmd.id === 'lang') icon = Globe;

      list.push({
        id: `cmd-${cmd.id}`,
        title: cmd.name,
        description: cmd.description,
        category: 'Commands',
        shortcut: cmd.shortcut,
        icon,
        action: () => {
          onSelectCommand(cmd.id);
          onClose();
        },
      });
    }

    const navs: Array<{ view: NavView; label: string; desc: string; icon: typeof Layout }> = [
      { view: 'workbench', label: 'Go to Workbench', desc: 'Main coding chat and live preview workspace', icon: Layout },
      { view: 'files', label: 'Go to Files Explorer', desc: 'Inspect crate structure and source files', icon: FileCode2 },
      { view: 'docs', label: 'Go to Documentation', desc: 'Embedded Jin architecture and extension guides', icon: FileText },
      { view: 'providers', label: 'Go to Providers & Vault', desc: 'Manage LLM credentials and models', icon: Sliders },
      { view: 'desktop-ext', label: 'Go to Desktop Extensions', desc: 'target="desktop" panels and UI manifests', icon: Sparkles },
      { view: 'terminal-ext', label: 'Go to Terminal Extensions', desc: 'target="tui" ratatui extensions', icon: Code2 },
      { view: 'architecture', label: 'Go to Architecture', desc: 'Inspect workspace crate topology', icon: Layout },
    ];
    for (const nav of navs) {
      list.push({
        id: `nav-${nav.view}`,
        title: nav.label,
        description: nav.desc,
        category: 'Navigation',
        icon: nav.icon,
        action: () => {
          onNavigate(nav.view);
          onClose();
        },
      });
    }

    for (const th of THEME_REGISTRY) {
      list.push({
        id: `theme-${th.id}`,
        title: `Theme: ${th.label}`,
        description: `${th.group} palette (${th.swatch.toUpperCase()})`,
        category: 'Themes',
        icon: Palette,
        action: () => {
          onSelectTheme(th.id);
          onClose();
        },
      });
    }

    list.push({
      id: 'action-toggle-preview',
      title: 'Toggle Live Preview',
      description: 'Switch preview layout between split and expanded',
      category: 'Actions',
      shortcut: 'Ctrl+Shift+P',
      icon: Maximize2,
      action: () => {
        onTogglePreview();
        onClose();
      },
    });
    list.push({
      id: 'action-toggle-lang',
      title: language === 'es' ? 'Switch Language to English' : 'Cambiar idioma a Español',
      description: 'Toggle interface strings between English and Spanish',
      category: 'Actions',
      icon: Globe,
      action: () => {
        onToggleLanguage();
        onClose();
      },
    });

    return list;
  }, [onSelectCommand, onNavigate, onSelectTheme, onTogglePreview, onClose, language, onToggleLanguage]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase().replace(/^\//, '');
    if (!q) return items;
    return items.filter(
      (it) =>
        it.title.toLowerCase().includes(q) ||
        it.description.toLowerCase().includes(q) ||
        it.category.toLowerCase().includes(q),
    );
  }, [items, query]);

  useEffect(() => {
    setSelectedIndex(0);
  }, [query]);

  if (!open) return null;

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      setSelectedIndex((prev) => (filtered.length > 0 ? (prev + 1) % filtered.length : 0));
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      setSelectedIndex((prev) =>
        filtered.length > 0 ? (prev - 1 + filtered.length) % filtered.length : 0,
      );
    } else if (e.key === 'Enter') {
      e.preventDefault();
      const current = filtered[selectedIndex];
      if (current) current.action();
    } else if (e.key === 'Escape') {
      e.preventDefault();
      onClose();
    }
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Command Palette"
      className="fixed inset-0 z-50 flex items-start justify-center p-4 pt-16 sm:pt-24"
      style={{ backgroundColor: 'rgba(0, 0, 0, 0.72)' }}
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        className="flex max-h-[80vh] w-full max-w-2xl flex-col overflow-hidden rounded-xl border shadow-2xl"
        style={{
          backgroundColor: 'var(--jin-surface)',
          borderColor: 'var(--jin-border-strong)',
        }}
        onKeyDown={handleKeyDown}
      >
        <div
          className="flex items-center gap-3 border-b px-4 py-3.5"
          style={{ borderColor: 'var(--jin-border)' }}
        >
          <Search className="h-4 w-4 shrink-0" style={{ color: 'var(--jin-accent)' }} />
          <input
            ref={inputRef}
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Type a command, view, or theme..."
            className="flex-1 bg-transparent text-[14px] outline-none"
            style={{ color: 'var(--jin-fg)' }}
          />
          <button
            type="button"
            onClick={onClose}
            aria-label="Close command palette"
            className="rounded p-1 transition-opacity hover:opacity-75"
            style={{ color: 'var(--jin-muted)' }}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="flex-1 overflow-y-auto p-2 jin-scroll">
          {filtered.length === 0 ? (
            <div className="py-10 text-center" style={{ color: 'var(--jin-muted)' }}>
              <HelpCircle className="mx-auto mb-2 h-6 w-6 opacity-50" />
              <p className="text-[13px]">No commands match &ldquo;{query}&rdquo;</p>
            </div>
          ) : (
            <div className="space-y-0.5">
              {filtered.map((item, idx) => {
                const active = idx === selectedIndex;
                const Icon = item.icon;
                return (
                  <button
                    key={item.id}
                    type="button"
                    onClick={item.action}
                    onMouseEnter={() => setSelectedIndex(idx)}
                    className="flex w-full items-center justify-between gap-3 rounded-lg px-3 py-2 text-left text-[13px] transition-colors"
                    style={{
                      backgroundColor: active ? 'var(--jin-hover)' : 'transparent',
                      color: 'var(--jin-fg)',
                    }}
                  >
                    <div className="flex min-w-0 items-center gap-2.5">
                      <Icon
                        className="h-4 w-4 shrink-0"
                        style={{ color: active ? 'var(--jin-accent)' : 'var(--jin-muted)' }}
                      />
                      <div className="min-w-0">
                        <div className="flex items-center gap-2">
                          <span className="truncate font-medium">{item.title}</span>
                          <span
                            className="shrink-0 text-[11px]"
                            style={{ color: 'var(--jin-subtle)' }}
                          >
                            {item.category}
                          </span>
                        </div>
                        <p className="truncate text-[12px]" style={{ color: 'var(--jin-muted)' }}>
                          {item.description}
                        </p>
                      </div>
                    </div>
                    {item.shortcut && (
                      <kbd
                        className="shrink-0 rounded border px-1.5 py-0.5 font-mono text-[11px]"
                        style={{
                          backgroundColor: 'var(--jin-bg)',
                          borderColor: 'var(--jin-border)',
                          color: 'var(--jin-subtle)',
                        }}
                      >
                        {item.shortcut}
                      </kbd>
                    )}
                  </button>
                );
              })}
            </div>
          )}
        </div>

        <div
          className="flex items-center justify-between border-t px-4 py-2 font-mono text-[11px]"
          style={{
            backgroundColor: 'var(--jin-bg)',
            borderColor: 'var(--jin-border)',
            color: 'var(--jin-subtle)',
          }}
        >
          <span>↑↓ Navigate · ↵ Select · Esc Close</span>
          <span>{SLASH_COMMANDS.length} commands · {THEME_REGISTRY.length} themes</span>
        </div>
      </div>
    </div>
  );
}
