import { useState } from 'react';
import { Palette, Sparkles, X } from 'lucide-react';
import type { ThemeId } from '../types';

interface ThemeGalleryModalProps {
  open: boolean;
  onClose: () => void;
  currentTheme: ThemeId | string;
  onSelectTheme: (themeId: ThemeId | string) => void;
}

const ALL_THEMES: { id: string; label: string; group: string; swatch: string }[] = [
  { id: 'obsidian', label: 'Obsidian', group: 'Classic Dark', swatch: '#0b0f14' },
  { id: 'graphite', label: 'Graphite', group: 'Classic Dark', swatch: '#18181b' },
  { id: 'amoled', label: 'AMOLED (Pure Black)', group: 'AMOLED OLED', swatch: '#000000' },
  { id: 'paper', label: 'Paper (Daylight)', group: 'Daylight', swatch: '#f6f7f9' },
  { id: 'tokyo-night', label: 'Tokyo Night', group: 'Neo-Terminal', swatch: '#1a1b26' },
  { id: 'catppuccin', label: 'Catppuccin Mocha', group: 'Neo-Terminal', swatch: '#1e1e2e' },
  { id: 'gruvbox', label: 'Gruvbox Dark', group: 'Neo-Terminal', swatch: '#282828' },
  { id: 'dracula', label: 'Dracula', group: 'Neo-Terminal', swatch: '#282a36' },
  { id: 'nord', label: 'Nord', group: 'Neo-Terminal', swatch: '#2e3440' },
  { id: 'solarized-dark', label: 'Solarized Dark', group: 'Neo-Terminal', swatch: '#002b36' },
  { id: 'monokai-pro', label: 'Monokai Pro', group: 'Neo-Terminal', swatch: '#2d2a2e' },
  { id: 'one-dark', label: 'One Dark Pro', group: 'Neo-Terminal', swatch: '#282c34' },
  { id: 'rose-pine', label: 'Rosé Pine', group: 'Neo-Terminal', swatch: '#191724' },
  { id: 'kanagawa', label: 'Kanagawa Dragon', group: 'Neo-Terminal', swatch: '#181616' },
  { id: 'everforest', label: 'Everforest Dark', group: 'Neo-Terminal', swatch: '#2d353b' },
  { id: 'oxocarbon', label: 'Oxocarbon OLED', group: 'AMOLED OLED', swatch: '#161616' },
  { id: 'synthwave-84', label: 'SynthWave 84', group: 'Neon', swatch: '#262335' },
  { id: 'github-dark', label: 'GitHub Dark', group: 'Classic Dark', swatch: '#0d1117' },
];

export function ThemeGalleryModal({ open, onClose, currentTheme, onSelectTheme }: ThemeGalleryModalProps) {
  if (!open) return null;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Theme Gallery"
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/80 p-6"
      onClick={onClose}
    >
      <div
        className="w-full max-w-2xl overflow-hidden rounded-xl border shadow-2xl"
        style={{
          backgroundColor: 'var(--jin-surface)',
          borderColor: 'var(--jin-border-strong)',
        }}
        onClick={(e) => e.stopPropagation()}
      >
        <div
          className="flex items-center justify-between border-b px-5 py-4"
          style={{ borderColor: 'var(--jin-border)' }}
        >
          <div className="flex items-center gap-2">
            <Palette className="h-5 w-5" style={{ color: 'var(--jin-accent)' }} />
            <h2 className="text-[16px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
              Theme Gallery (29+ Palettes &amp; AMOLED)
            </h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close theme gallery"
            className="rounded-md p-1.5"
            style={{ color: 'var(--jin-muted)' }}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="max-h-[65vh] overflow-y-auto p-6 jin-scroll space-y-6">
          <p className="text-[13px] leading-relaxed" style={{ color: 'var(--jin-muted)' }}>
            Instant live preview across all built-in themes, pure #000000 AMOLED OLED palettes, and extension themes.
          </p>

          <div className="grid grid-cols-2 gap-3 md:grid-cols-3">
            {ALL_THEMES.map((t) => {
              const active = currentTheme === t.id;
              return (
                <button
                  key={t.id}
                  type="button"
                  onClick={() => {
                    onSelectTheme(t.id as any);
                    onClose();
                  }}
                  className="flex items-center gap-3 rounded-lg border p-3 text-left transition-colors"
                  style={{
                    backgroundColor: active ? 'var(--jin-accent-soft)' : 'var(--jin-surface-elevated)',
                    borderColor: active ? 'var(--jin-accent)' : 'var(--jin-border)',
                  }}
                >
                  <span
                    className="h-6 w-6 shrink-0 rounded-full border shadow-sm"
                    style={{
                      backgroundColor: t.swatch,
                      borderColor: 'var(--jin-border-strong)',
                    }}
                  />
                  <div className="min-w-0 flex-1">
                    <div className="truncate text-[13px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                      {t.label}
                    </div>
                    <div className="truncate text-[11px]" style={{ color: 'var(--jin-subtle)' }}>
                      {t.group}
                    </div>
                  </div>
                </button>
              );
            })}
          </div>
        </div>
      </div>
    </div>
  );
}
