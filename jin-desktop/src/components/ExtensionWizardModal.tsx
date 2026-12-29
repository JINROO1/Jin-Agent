import { useState } from 'react';
import { Sparkles, Wand2, X } from 'lucide-react';
import type { SeparatedExtensionsReport } from '../types';
import { createExtensionScaffold } from '../utils/bridge';
import type { Language } from '../utils/i18n';

interface ExtensionWizardModalProps {
  open: boolean;
  onClose: () => void;
  connected: boolean;
  onCreated?: (report: SeparatedExtensionsReport) => void;
  language?: Language;
}

export function ExtensionWizardModal({
  open,
  onClose,
  connected,
  onCreated,
  language = 'en',
}: ExtensionWizardModalProps) {
  const es = language === 'es';
  const [name, setName] = useState('');
  const [description, setDescription] = useState('');
  const [targetHost, setTargetHost] = useState<'desktop' | 'tui' | 'both'>('desktop');
  const [accentColor, setAccentColor] = useState('#2dd4bf');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [createdPath, setCreatedPath] = useState<string | null>(null);

  if (!open) return null;

  const handleGenerate = async () => {
    const slug = name.trim().toLowerCase().replace(/[^a-z0-9-_]/g, '-');
    if (!slug) {
      setError(
        es
          ? 'Introduce un identificador válido (letras, dígitos y guiones).'
          : 'Enter a valid extension slug (letters, digits, hyphens).',
      );
      return;
    }
    if (!connected) {
      setError(
        es
          ? 'Puente Rust sin conexión. Inicia jin-desktop-bridge para crear manifiestos de extensión.'
          : 'Rust bridge offline. Start jin-desktop-bridge to scaffold extension manifests.',
      );
      return;
    }
    setBusy(true);
    setError(null);
    setCreatedPath(null);
    try {
      const res = await createExtensionScaffold({
        name: slug,
        description: description.trim() || `${slug} extension for Jin Agent`,
        target: targetHost,
        accentColor: targetHost === 'desktop' ? accentColor : undefined,
        panelTitle: slug,
      });
      setCreatedPath(res.manifestPath);
      onCreated?.(res.report);
      setName('');
      setDescription('');
    } catch (err) {
      setError(
        err instanceof Error
          ? err.message
          : es
            ? 'No se pudo crear la plantilla de extensión.'
            : 'Failed to create extension scaffold.',
      );
    } finally {
      setBusy(false);
    }
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={es ? 'Asistente de creación de extensiones' : 'Extension Authoring Wizard'}
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4"
      onClick={onClose}
    >
      <div
        className="w-full max-w-xl overflow-hidden rounded-xl border shadow-2xl"
        style={{ backgroundColor: 'var(--jin-surface)', borderColor: 'var(--jin-border-strong)' }}
        onClick={(e) => e.stopPropagation()}
      >
        <div
          className="flex items-center justify-between border-b px-5 py-4"
          style={{ borderColor: 'var(--jin-border)' }}
        >
          <div className="flex items-center gap-2.5">
            <Wand2 className="h-4 w-4" style={{ color: 'var(--jin-accent)' }} />
            <h2 className="text-[15px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
              {es ? 'Crear plantilla de extensión' : 'Create Extension Scaffold'}
            </h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label={es ? 'Cerrar asistente de extensiones' : 'Close extension wizard'}
            className="rounded-md p-1.5"
            style={{ color: 'var(--jin-muted)' }}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="space-y-4 p-5">
          {error && (
            <div
              className="rounded-lg border px-3.5 py-2.5 text-[12px]"
              style={{ backgroundColor: 'var(--jin-bg)', borderColor: 'var(--jin-warn)', color: 'var(--jin-warn)' }}
            >
              {error}
            </div>
          )}
          {createdPath && (
            <div
              className="rounded-lg border px-3.5 py-2.5 font-mono text-[12px]"
              style={{ backgroundColor: 'var(--jin-bg)', borderColor: 'var(--jin-ok)', color: 'var(--jin-ok)' }}
            >
              {es ? 'Creada: ' : 'Created: '}
              {createdPath}
            </div>
          )}

          <div className="space-y-1.5">
            <label className="text-[12px] font-medium" style={{ color: 'var(--jin-muted)' }}>
              {es ? 'Host de destino' : 'Target host'}
            </label>
            <div className="grid grid-cols-3 gap-2">
              {(
                [
                  { id: 'desktop', label: es ? 'Escritorio [desktop]' : 'Desktop [desktop]' },
                  { id: 'tui', label: 'Terminal [ui]' },
                  { id: 'both', label: es ? 'Ambos (compartida)' : 'Both (shared)' },
                ] as const
              ).map((t) => {
                const active = targetHost === t.id;
                return (
                  <button
                    key={t.id}
                    type="button"
                    onClick={() => setTargetHost(t.id)}
                    className="rounded-lg border px-3 py-2 text-[12px] font-medium transition-colors"
                    style={{
                      backgroundColor: active ? 'var(--jin-accent-soft)' : 'var(--jin-bg)',
                      borderColor: active ? 'var(--jin-accent)' : 'var(--jin-border)',
                      color: active ? 'var(--jin-accent)' : 'var(--jin-muted)',
                    }}
                  >
                    {t.label}
                  </button>
                );
              })}
            </div>
          </div>

          <div className="grid gap-3 sm:grid-cols-2">
            <div className="space-y-1">
              <label className="text-[12px] font-medium" style={{ color: 'var(--jin-muted)' }}>
                {es ? 'Identificador (slug)' : 'Extension slug'}
              </label>
              <input
                type="text"
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="metrics-panel"
                className="w-full rounded-lg border px-3 py-2 font-mono text-[13px] outline-none"
                style={{ backgroundColor: 'var(--jin-bg)', borderColor: 'var(--jin-border)', color: 'var(--jin-fg)' }}
              />
            </div>
            {targetHost === 'desktop' && (
              <div className="space-y-1">
                <label className="text-[12px] font-medium" style={{ color: 'var(--jin-muted)' }}>
                  {es ? 'Color de acento (hex)' : 'Accent hex color'}
                </label>
                <input
                  type="text"
                  value={accentColor}
                  onChange={(e) => setAccentColor(e.target.value)}
                  placeholder="#2dd4bf"
                  className="w-full rounded-lg border px-3 py-2 font-mono text-[13px] outline-none"
                  style={{ backgroundColor: 'var(--jin-bg)', borderColor: 'var(--jin-border)', color: 'var(--jin-fg)' }}
                />
              </div>
            )}
          </div>

          <div className="space-y-1">
            <label className="text-[12px] font-medium" style={{ color: 'var(--jin-muted)' }}>
              {es ? 'Descripción' : 'Description'}
            </label>
            <textarea
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              placeholder={
                es
                  ? 'Panel acoplable que resume diagnósticos y estado de compilación...'
                  : 'Dock panel summarizing workspace diagnostics and build state...'
              }
              rows={3}
              className="w-full rounded-lg border p-3 text-[13px] outline-none"
              style={{ backgroundColor: 'var(--jin-bg)', borderColor: 'var(--jin-border)', color: 'var(--jin-fg)' }}
            />
          </div>

          <div className="flex items-center justify-end gap-2 pt-1">
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg border px-4 py-2 text-[13px] font-medium"
              style={{ borderColor: 'var(--jin-border)', color: 'var(--jin-muted)' }}
            >
              {es ? 'Cerrar' : 'Close'}
            </button>
            <button
              type="button"
              onClick={() => void handleGenerate()}
              disabled={busy || !name.trim()}
              className="flex items-center gap-1.5 rounded-lg px-4 py-2 text-[13px] font-semibold disabled:opacity-40"
              style={{ backgroundColor: 'var(--jin-accent)', color: 'var(--jin-accent-fg)' }}
            >
              <Sparkles className="h-4 w-4" />
              <span>
                {busy
                  ? es
                    ? 'Creando...'
                    : 'Creating...'
                  : es
                    ? 'Crear extensión'
                    : 'Create Extension'}
              </span>
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
