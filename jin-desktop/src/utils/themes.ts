import type { ThemeId } from '../types';

export type ThemeCategory = 'amoled' | 'dark' | 'light';

export interface ThemeDefinition {
  id: ThemeId;
  label: string;
  group: string;
  category: ThemeCategory;
  swatch: string;
  accent: string;
  isDark: boolean;
}

export const THEME_REGISTRY: ThemeDefinition[] = [
  // Core defaults
  { id: 'obsidian', label: 'Obsidian', group: 'Core', category: 'dark', swatch: '#0b0f14', accent: '#2dd4bf', isDark: true },
  { id: 'paper', label: 'Paper', group: 'Daylight', category: 'light', swatch: '#f6f7f9', accent: '#0d9488', isDark: false },
  { id: 'graphite', label: 'Graphite', group: 'Core', category: 'dark', swatch: '#111113', accent: '#38bdf8', isDark: true },
  { id: 'amoled', label: 'AMOLED Emerald', group: 'AMOLED', category: 'amoled', swatch: '#000000', accent: '#34d399', isDark: true },

  // All 7 pure #000000 AMOLED OLED palettes (matching TUI)
  { id: 'amoled-cyan', label: 'AMOLED Cyan', group: 'AMOLED', category: 'amoled', swatch: '#000000', accent: '#22d3ee', isDark: true },
  { id: 'amoled-crimson', label: 'AMOLED Crimson', group: 'AMOLED', category: 'amoled', swatch: '#000000', accent: '#fb7185', isDark: true },
  { id: 'amoled-violet', label: 'AMOLED Violet', group: 'AMOLED', category: 'amoled', swatch: '#000000', accent: '#a78bfa', isDark: true },
  { id: 'amoled-amber', label: 'AMOLED Amber', group: 'AMOLED', category: 'amoled', swatch: '#000000', accent: '#fbbf24', isDark: true },
  { id: 'amoled-nord', label: 'AMOLED Nord', group: 'AMOLED', category: 'amoled', swatch: '#000000', accent: '#88c0d0', isDark: true },
  { id: 'amoled-mono', label: 'AMOLED Mono', group: 'AMOLED', category: 'amoled', swatch: '#000000', accent: '#e5e7eb', isDark: true },

  // Classic & Neo-Terminal palettes
  { id: 'tokyo-night', label: 'Tokyo Night', group: 'Neo-Terminal', category: 'dark', swatch: '#1a1b26', accent: '#7aa2f7', isDark: true },
  { id: 'catppuccin', label: 'Catppuccin Mocha', group: 'Neo-Terminal', category: 'dark', swatch: '#1e1e2e', accent: '#cba6f7', isDark: true },
  { id: 'gruvbox', label: 'Gruvbox Dark', group: 'Neo-Terminal', category: 'dark', swatch: '#282828', accent: '#fabd2f', isDark: true },
  { id: 'dracula', label: 'Dracula', group: 'Neo-Terminal', category: 'dark', swatch: '#282a36', accent: '#bd93f9', isDark: true },
  { id: 'nord', label: 'Nord', group: 'Neo-Terminal', category: 'dark', swatch: '#2e3440', accent: '#88c0d0', isDark: true },
  { id: 'solarized-dark', label: 'Solarized Dark', group: 'Neo-Terminal', category: 'dark', swatch: '#002b36', accent: '#2aa198', isDark: true },
  { id: 'monokai-pro', label: 'Monokai Pro', group: 'Neo-Terminal', category: 'dark', swatch: '#2d2a2e', accent: '#ffd866', isDark: true },
  { id: 'one-dark', label: 'One Dark Pro', group: 'Neo-Terminal', category: 'dark', swatch: '#282c34', accent: '#61afef', isDark: true },
  { id: 'rose-pine', label: 'Rosé Pine', group: 'Neo-Terminal', category: 'dark', swatch: '#191724', accent: '#ebbcba', isDark: true },
  { id: 'kanagawa', label: 'Kanagawa Dragon', group: 'Neo-Terminal', category: 'dark', swatch: '#181616', accent: '#7e9cd8', isDark: true },
  { id: 'everforest', label: 'Everforest Dark', group: 'Neo-Terminal', category: 'dark', swatch: '#2d353b', accent: '#a7c080', isDark: true },
  { id: 'oxocarbon', label: 'Oxocarbon', group: 'AMOLED', category: 'amoled', swatch: '#0d0d0d', accent: '#ee5396', isDark: true },
  { id: 'synthwave-84', label: 'SynthWave 84', group: 'Neon', category: 'dark', swatch: '#262335', accent: '#ff7edb', isDark: true },
  { id: 'github-dark', label: 'GitHub Dark', group: 'Core', category: 'dark', swatch: '#0d1117', accent: '#58a6ff', isDark: true },

  // Remaining TUI parity themes
  { id: 'neo-terminal', label: 'Neo-Terminal', group: 'Terminal', category: 'dark', swatch: '#0b0e11', accent: '#39d98a', isDark: true },
  { id: 'high-contrast', label: 'High Contrast', group: 'Accessibility', category: 'amoled', swatch: '#000000', accent: '#ffff00', isDark: true },
  { id: 'neon', label: 'Neon Cyber', group: 'Neon', category: 'dark', swatch: '#090915', accent: '#00f5d4', isDark: true },
  { id: 'solarized-light', label: 'Solarized Light', group: 'Daylight', category: 'light', swatch: '#fdf6e3', accent: '#268bd2', isDark: false },
  { id: 'rose-pine-dawn', label: 'Rosé Pine Dawn', group: 'Daylight', category: 'light', swatch: '#faf4ed', accent: '#b4637a', isDark: false },
  { id: 'ayu-dark', label: 'Ayu Dark', group: 'Neo-Terminal', category: 'dark', swatch: '#0b0e14', accent: '#e6b450', isDark: true },
];

export const THEME_IDS = new Set<ThemeId>(THEME_REGISTRY.map((t) => t.id));

export function isValidThemeId(val: unknown): val is ThemeId {
  return typeof val === 'string' && THEME_IDS.has(val as ThemeId);
}

export function getThemeDefinition(id: ThemeId): ThemeDefinition {
  return THEME_REGISTRY.find((t) => t.id === id) ?? THEME_REGISTRY[0];
}

export function filterThemes(
  query: string,
  category: 'all' | ThemeCategory = 'all',
): ThemeDefinition[] {
  const q = query.trim().toLowerCase();
  return THEME_REGISTRY.filter((t) => {
    if (category !== 'all' && t.category !== category) return false;
    if (!q) return true;
    return (
      t.label.toLowerCase().includes(q) ||
      t.id.toLowerCase().includes(q) ||
      t.group.toLowerCase().includes(q)
    );
  });
}
