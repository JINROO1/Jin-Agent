import { useState } from 'react';
import { Sparkles, Wand2, X } from 'lucide-react';

interface ExtensionWizardModalProps {
  open: boolean;
  onClose: () => void;
  onSubmitPrompt: (prompt: string) => void;
}

export function ExtensionWizardModal({ open, onClose, onSubmitPrompt }: ExtensionWizardModalProps) {
  const [extPrompt, setExtPrompt] = useState('');
  const [targetHost, setTargetHost] = useState<'desktop' | 'tui' | 'both'>('desktop');

  if (!open) return null;

  const handleGenerate = () => {
    if (!extPrompt.trim()) return;
    onSubmitPrompt(`/create extension ${extPrompt.trim()} targeting ${targetHost}`);
    setExtPrompt('');
    onClose();
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Extension Authoring Wizard"
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/80 p-6"
      onClick={onClose}
    >
      <div
        className="w-full max-w-xl overflow-hidden rounded-xl border shadow-2xl"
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
            <Wand2 className="h-5 w-5" style={{ color: 'var(--jin-accent)' }} />
            <h2 className="text-[16px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
              Guided /create extension Wizard
            </h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close extension wizard"
            className="rounded-md p-1.5"
            style={{ color: 'var(--jin-muted)' }}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="p-6 space-y-6">
          <p className="text-[13px] leading-relaxed" style={{ color: 'var(--jin-muted)' }}>
            Have Jin consult all embedded self_docs and generate a fully compliant extension with sandboxed WASM or UI manifests instantly.
          </p>

          <div className="space-y-4">
            <div className="space-y-1.5">
              <label className="text-[12px] font-medium" style={{ color: 'var(--jin-subtle)' }}>
                Target Host &amp; Isolation
              </label>
              <div className="grid grid-cols-3 gap-2">
                {[
                  { id: 'desktop', label: 'Desktop [desktop]' },
                  { id: 'tui', label: 'Terminal [ui]' },
                  { id: 'both', label: 'Both (Tools)' },
                ].map((t) => {
                  const active = targetHost === t.id;
                  return (
                    <button
                      key={t.id}
                      type="button"
                      onClick={() => setTargetHost(t.id as any)}
                      className="rounded-lg border px-3 py-2 text-[12px] font-medium transition-colors"
                      style={{
                        backgroundColor: active ? 'var(--jin-accent-soft)' : 'var(--jin-surface-elevated)',
                        borderColor: active ? 'var(--jin-accent)' : 'var(--jin-border)',
                        color: active ? 'var(--jin-fg)' : 'var(--jin-muted)',
                      }}
                    >
                      {t.label}
                    </button>
                  );
                })}
              </div>
            </div>

            <div className="space-y-1.5">
              <label className="text-[12px] font-medium" style={{ color: 'var(--jin-subtle)' }}>
                Extension Requirement &amp; Description
              </label>
              <textarea
                value={extPrompt}
                onChange={(e) => setExtPrompt(e.target.value)}
                placeholder="e.g. Add a metrics-panel dockable widget with custom css_vars and toolbar button..."
                rows={3}
                className="w-full rounded-lg border p-3 text-[13px] focus:outline-none focus:ring-2"
                style={{
                  backgroundColor: 'var(--jin-bg)',
                  borderColor: 'var(--jin-border)',
                  color: 'var(--jin-fg)',
                }}
              />
            </div>
          </div>

          <div className="flex items-center justify-end gap-3 pt-2">
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg border px-4 py-2 text-[13px] font-medium transition-colors"
              style={{
                borderColor: 'var(--jin-border)',
                color: 'var(--jin-muted)',
                backgroundColor: 'transparent',
              }}
            >
              Cancel
            </button>
            <button
              type="button"
              onClick={handleGenerate}
              disabled={!extPrompt.trim()}
              className="flex items-center gap-2 rounded-lg px-4 py-2 text-[13px] font-semibold transition-opacity disabled:opacity-50"
              style={{
                backgroundColor: 'var(--jin-accent)',
                color: '#070a0f',
              }}
            >
              <Sparkles className="h-4 w-4" />
              <span>Generate Extension</span>
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
