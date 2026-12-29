import { useMemo, useState } from 'react';
import { Check, Palette, Search, X } from 'lucide-react';
import type { ThemeId } from '../types';
import type { Language } from '../utils/i18n';
import { filterThemes, THEME_REGISTRY, type ThemeCategory } from '../utils/themes';

interface ThemeGalleryModalProps {
  open: boolean;
  onClose: () => void;
  currentTheme: ThemeId;
  onSelectTheme: (themeId: ThemeId) => void;
  language?: Language;
}

const CATEGORY_TABS: Array<{ id: 'all' | ThemeCategory; label: string; labelEs: string }> = [
  { id: 'all', label: 'All', labelEs: 'Todos' },
  { id: 'amoled', label: 'AMOLED', labelEs: 'AMOLED' },
  { id: 'dark', label: 'Dark', labelEs: 'Oscuros' },
  { id: 'light', label: 'Light', labelEs: 'Claros' },
];

export function ThemeGalleryModal({
  open,
  onClose,
  currentTheme,
  onSelectTheme,
  language = 'en',
}: ThemeGalleryModalProps) {
  const es = language === 'es';
  const [query, setQuery] = useState('');
  const [category, setCategory] = useState<'all' | ThemeCategory>('all');

  const themes = useMemo(() => filterThemes(query, category), [query, category]);
  const amoledCount = useMemo(
    () => THEME_REGISTRY.filter((t) => t.category === 'amoled').length,
    [],
  );

  if (!open) return null;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={es ? 'Galería de temas' : 'Theme Gallery'}
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4"
      onClick={onClose}
    >
      <div
        className="flex max-h-[85vh] w-full max-w-3xl flex-col overflow-hidden rounded-xl border shadow-2xl"
        style={{
          backgroundColor: 'var(--jin-surface)',
          borderColor: 'var(--jin-border-strong)',
        }}
        onClick={(e) => e.stopPropagation()}
      >
        <div
          className="flex shrink-0 items-center justify-between gap-3 border-b px-5 py-4"
          style={{ borderColor: 'var(--jin-border)' }}
        >
          <div className="flex min-w-0 items-center gap-2.5">
            <Palette className="h-5 w-5 shrink-0" style={{ color: 'var(--jin-accent)' }} />
            <div className="min-w-0">
              <h2 className="truncate text-[15px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                {es ? 'Galería de temas' : 'Theme Gallery'}
              </h2>
              <p className="truncate text-[12px]" style={{ color: 'var(--jin-muted)' }}>
                {es
                  ? `${THEME_REGISTRY.length} paletas · ${amoledCount} temas OLED/AMOLED puros`
                  : `${THEME_REGISTRY.length} palettes · ${amoledCount} pure OLED/AMOLED themes`}
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label={es ? 'Cerrar galería de temas' : 'Close theme gallery'}
            className="rounded-md p-1.5 transition-opacity hover:opacity-75 focus-visible:outline-none focus-visible:ring-2"
            style={{ color: 'var(--jin-muted)' }}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div
          className="flex shrink-0 flex-wrap items-center justify-between gap-3 border-b px-5 py-3"
          style={{ backgroundColor: 'var(--jin-bg)', borderColor: 'var(--jin-border)' }}
        >
          <div
            className="flex min-w-[200px] flex-1 items-center gap-2 rounded-lg border px-3 py-1.5"
            style={{ backgroundColor: 'var(--jin-surface)', borderColor: 'var(--jin-border)' }}
          >
            <Search className="h-3.5 w-3.5 shrink-0" style={{ color: 'var(--jin-subtle)' }} />
            <input
              type="text"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder={
                es
                  ? 'Buscar temas (ej. amoled, nord, tokyo)...'
                  : 'Search themes (e.g. amoled, nord, tokyo)...'
              }
              className="w-full bg-transparent text-[13px] outline-none"
              style={{ color: 'var(--jin-fg)' }}
            />
          </div>
          <div
            className="flex items-center rounded-lg border p-0.5"
            style={{ backgroundColor: 'var(--jin-surface)', borderColor: 'var(--jin-border)' }}
            role="tablist"
            aria-label={es ? 'Filtrar temas por categoría' : 'Filter themes by category'}
          >
            {CATEGORY_TABS.map((tab) => {
              const active = category === tab.id;
              return (
                <button
                  key={tab.id}
                  type="button"
                  role="tab"
                  aria-selected={active}
                  onClick={() => setCategory(tab.id)}
                  className="rounded-md px-3 py-1 text-[12px] font-medium whitespace-nowrap transition-colors"
                  style={{
                    backgroundColor: active ? 'var(--jin-accent-soft)' : 'transparent',
                    color: active ? 'var(--jin-accent)' : 'var(--jin-muted)',
                  }}
                >
                  {es ? tab.labelEs : tab.label}
                </button>
              );
            })}
          </div>
        </div>

        <div className="min-h-0 flex-1 overflow-y-auto p-5 jin-scroll">
          {themes.length === 0 ? (
            <p className="py-10 text-center text-[13px]" style={{ color: 'var(--jin-muted)' }}>
              {es
                ? `Ningún tema coincide con «${query}».`
                : `No themes match “${query}”.`}
            </p>
          ) : (
            <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2 lg:grid-cols-3">
              {themes.map((t) => {
                const active = currentTheme === t.id;
                return (
                  <button
                    key={t.id}
                    type="button"
                    onClick={() => onSelectTheme(t.id)}
                    aria-pressed={active}
                    className="flex items-center gap-3 rounded-lg border p-3 text-left transition-colors focus-visible:outline-none focus-visible:ring-2"
                    style={{
                      backgroundColor: active ? 'var(--jin-accent-soft)' : 'var(--jin-bg)',
                      borderColor: active ? 'var(--jin-accent)' : 'var(--jin-border)',
                    }}
                  >
                    <span
                      className="flex h-8 w-8 shrink-0 items-center justify-center rounded-md border"
                      style={{
                        backgroundColor: t.swatch,
                        borderColor: 'var(--jin-border-strong)',
                      }}
                    >
                      <span
                        className="h-2.5 w-2.5 rounded-full"
                        style={{ backgroundColor: t.accent }}
                      />
                    </span>
                    <div className="min-w-0 flex-1">
                      <div className="truncate text-[13px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                        {t.label}
                      </div>
                      <div className="truncate text-[11px]" style={{ color: 'var(--jin-subtle)' }}>
                        {t.group} · {t.swatch.toUpperCase()}
                      </div>
                    </div>
                    {active && <Check className="h-4 w-4 shrink-0" style={{ color: 'var(--jin-accent)' }} />}
                  </button>
                );
              })}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
