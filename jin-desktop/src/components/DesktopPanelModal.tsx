import { X } from 'lucide-react';
import type { DesktopPanelRuntime } from '../types';
import type { Language } from '../utils/i18n';

interface DesktopPanelModalProps {
  panel: DesktopPanelRuntime;
  onClose: () => void;
  language?: Language;
}

export function DesktopPanelModal({ panel, onClose, language = 'en' }: DesktopPanelModalProps) {
  const es = language === 'es';
  return (
    <div
      role="dialog"
      aria-label={es ? `Panel de extensión: ${panel.title}` : `Extension panel: ${panel.title}`}
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4"
    >
      <div
        className="flex h-[520px] w-full max-w-2xl flex-col overflow-hidden rounded-xl border"
        style={{
          backgroundColor: 'var(--jin-surface)',
          borderColor: 'var(--jin-border)',
        }}
      >
        <div
          className="flex h-12 shrink-0 items-center justify-between border-b px-4"
          style={{ borderColor: 'var(--jin-border)' }}
        >
          <div className="min-w-0">
            <h2 className="truncate text-[13px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
              {panel.title}
            </h2>
            <p className="truncate font-mono text-[12px]" style={{ color: 'var(--jin-subtle)' }}>
              {panel.extensionName} · {panel.zone}
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label={es ? 'Cerrar panel de extensión' : 'Close extension panel'}
            className="rounded-md p-1.5"
            style={{ color: 'var(--jin-muted)' }}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="min-h-0 flex-1 overflow-auto p-4" style={{ backgroundColor: 'var(--jin-bg)' }}>
          {panel.htmlContent ? (
            <iframe
              title={panel.title}
              srcDoc={panel.htmlContent}
              sandbox="allow-scripts"
              className="h-full min-h-[360px] w-full rounded-lg border border-transparent bg-white"
            />
          ) : (
            <div className="space-y-2 text-[13px]" style={{ color: 'var(--jin-muted)' }}>
              <p>
                {panel.description ||
                  (es
                    ? 'Panel acoplable de escritorio registrado sin archivo de entrada HTML.'
                    : 'Desktop dock panel registered without an HTML entry.')}
              </p>
              {panel.entryPath && (
                <p className="font-mono text-[12px]">
                  {es ? 'Entrada' : 'Entry'}: {panel.entryPath}
                </p>
              )}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
