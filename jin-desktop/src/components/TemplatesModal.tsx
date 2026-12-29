import { useEffect, useMemo, useState } from 'react';
import { Sparkles, X } from 'lucide-react';
import { PROMPT_TEMPLATES, type PromptTemplate } from '../data/templates';
import { fetchCustomTemplates } from '../utils/bridge';
import type { Language } from '../utils/i18n';

interface TemplatesModalProps {
  open: boolean;
  onClose: () => void;
  onSelectTemplate: (prompt: string) => void;
  connected?: boolean;
  language?: Language;
}

const CATEGORIES: Array<'all' | PromptTemplate['category']> = [
  'all',
  'workflow',
  'extension',
  'testing',
  'design',
];

const CATEGORY_LABELS_ES: Record<'all' | PromptTemplate['category'], string> = {
  all: 'Todas',
  workflow: 'Flujo',
  extension: 'Extensión',
  testing: 'Pruebas',
  design: 'Diseño',
};

export function TemplatesModal({
  open,
  onClose,
  onSelectTemplate,
  connected = false,
  language = 'en',
}: TemplatesModalProps) {
  const es = language === 'es';
  const [category, setCategory] = useState<'all' | PromptTemplate['category']>('all');
  const [customTemplates, setCustomTemplates] = useState<PromptTemplate[]>([]);

  useEffect(() => {
    if (!open || !connected) return;
    fetchCustomTemplates()
      .then((list) => {
        setCustomTemplates(
          list.map((t) => ({
            id: t.id,
            title: t.title,
            description: t.description,
            prompt: t.prompt,
            category:
              t.category === 'workflow' ||
              t.category === 'extension' ||
              t.category === 'testing' ||
              t.category === 'design'
                ? t.category
                : 'workflow',
          })),
        );
      })
      .catch(() => undefined);
  }, [open, connected]);

  const items = useMemo(() => {
    const merged = [...customTemplates, ...PROMPT_TEMPLATES];
    return category === 'all' ? merged : merged.filter((t) => t.category === category);
  }, [category, customTemplates]);

  if (!open) return null;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={es ? 'Plantillas de prompts' : 'Prompt Templates'}
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4"
      onClick={onClose}
    >
      <div
        className="flex max-h-[85vh] w-full max-w-2xl flex-col overflow-hidden rounded-xl border shadow-2xl"
        style={{ backgroundColor: 'var(--jin-surface)', borderColor: 'var(--jin-border-strong)' }}
        onClick={(e) => e.stopPropagation()}
      >
        <div
          className="flex items-center justify-between border-b px-5 py-4"
          style={{ borderColor: 'var(--jin-border)' }}
        >
          <div className="flex items-center gap-2.5">
            <Sparkles className="h-4 w-4" style={{ color: 'var(--jin-accent)' }} />
            <h2 className="text-[15px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
              {es ? 'Plantillas de prompts' : 'Prompt Templates'}
            </h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label={es ? 'Cerrar plantillas de prompts' : 'Close prompt templates'}
            className="rounded-md p-1.5"
            style={{ color: 'var(--jin-muted)' }}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div
          className="flex flex-wrap gap-1.5 border-b px-5 py-3"
          style={{ backgroundColor: 'var(--jin-bg)', borderColor: 'var(--jin-border)' }}
        >
          {CATEGORIES.map((cat) => {
            const active = category === cat;
            return (
              <button
                key={cat}
                type="button"
                onClick={() => setCategory(cat)}
                className="rounded-md px-2.5 py-1 text-[12px] font-medium capitalize transition-colors"
                style={{
                  backgroundColor: active ? 'var(--jin-accent-soft)' : 'transparent',
                  color: active ? 'var(--jin-accent)' : 'var(--jin-muted)',
                }}
              >
                {es ? CATEGORY_LABELS_ES[cat] : cat}
              </button>
            );
          })}
        </div>

        <div className="grid min-h-0 flex-1 gap-3 overflow-y-auto p-5 sm:grid-cols-2 jin-scroll">
          {items.map((tpl) => (
            <button
              key={tpl.id}
              type="button"
              onClick={() => {
                onSelectTemplate(tpl.prompt);
                onClose();
              }}
              className="flex flex-col rounded-lg border p-3.5 text-left transition-colors"
              style={{ backgroundColor: 'var(--jin-bg)', borderColor: 'var(--jin-border)' }}
            >
              <div className="flex items-center justify-between gap-2">
                <span className="text-[13px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                  {es && tpl.titleEs ? tpl.titleEs : tpl.title}
                </span>
                <span className="text-[11px] capitalize" style={{ color: 'var(--jin-subtle)' }}>
                  {tpl.id.startsWith('custom-')
                    ? 'templates.toml'
                    : es
                      ? CATEGORY_LABELS_ES[tpl.category]
                      : tpl.category}
                </span>
              </div>
              <p className="mt-1.5 text-[12px] leading-relaxed" style={{ color: 'var(--jin-muted)' }}>
                {es && tpl.descriptionEs ? tpl.descriptionEs : tpl.description}
              </p>
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}
