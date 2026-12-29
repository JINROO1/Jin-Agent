import { useEffect, useState } from 'react';
import { HelpCircle, Send, X } from 'lucide-react';
import type { AskPrompt } from '../types';
import { getStrings, type Language } from '../utils/i18n';

interface AskModalProps {
  request: AskPrompt | null;
  language: Language;
  onAnswer: (answer: string) => void;
  onClose: () => void;
}

export function AskModal({ request, language, onAnswer, onClose }: AskModalProps) {
  const s = getStrings(language);
  const [custom, setCustom] = useState('');

  useEffect(() => {
    setCustom('');
  }, [request?.id]);

  if (!request) return null;

  const submitCustom = () => {
    const clean = custom.trim();
    if (!clean) return;
    onAnswer(clean);
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-xs"
      role="dialog"
      aria-modal="true"
      aria-label={s.askTitle}
      onClick={onClose}
    >
      <div
        className="w-full max-w-lg overflow-hidden rounded-xl border border-[var(--jin-border-strong)] bg-[var(--jin-surface)] shadow-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-[var(--jin-border)] px-4 py-3">
          <div className="flex items-center gap-2">
            <HelpCircle className="h-4 w-4 text-[var(--jin-accent)]" />
            <h2 className="text-sm font-semibold text-[var(--jin-fg)]">{s.askTitle}</h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="rounded-md p-1 text-[var(--jin-muted)] hover:bg-[var(--jin-hover)] hover:text-[var(--jin-fg)]"
            aria-label={s.close}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="space-y-4 p-4">
          <p className="text-[13px] leading-relaxed text-[var(--jin-fg)] whitespace-pre-wrap">
            {request.question}
          </p>

          {request.options.length > 0 && (
            <div className="space-y-1.5">
              {request.options.map((opt, idx) => (
                <button
                  key={`${idx}-${opt}`}
                  type="button"
                  onClick={() => onAnswer(opt)}
                  className="flex w-full items-center gap-2.5 rounded-lg border border-[var(--jin-border)] bg-[var(--jin-surface-elevated)] px-3 py-2 text-left text-xs text-[var(--jin-fg)] transition hover:border-[var(--jin-accent)] hover:bg-[var(--jin-accent-soft)]"
                >
                  <span className="font-mono text-[11px] text-[var(--jin-accent)]">{idx + 1}.</span>
                  <span>{opt}</span>
                </button>
              ))}
            </div>
          )}

          {request.allowCustom && (
            <div className="flex gap-2">
              <input
                value={custom}
                onChange={(e) => setCustom(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') {
                    e.preventDefault();
                    submitCustom();
                  }
                }}
                placeholder={s.askPlaceholder}
                className="min-w-0 flex-1 rounded-md border border-[var(--jin-border)] bg-[var(--jin-bg)] px-3 py-1.5 text-xs text-[var(--jin-fg)] placeholder:text-[var(--jin-subtle)] focus:border-[var(--jin-accent)] focus:outline-none"
              />
              <button
                type="button"
                disabled={!custom.trim()}
                onClick={submitCustom}
                className="inline-flex shrink-0 items-center gap-1.5 rounded-md bg-[var(--jin-accent)] px-3 py-1.5 text-xs font-semibold text-[var(--jin-accent-fg)] disabled:opacity-40"
              >
                <Send className="h-3.5 w-3.5" />
                {s.sendAnswer}
              </button>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
