import { useEffect, useRef, useState } from 'react';
import { Maximize2, Send, X } from 'lucide-react';
import { getStrings, type Language } from '../utils/i18n';

interface ExpandedPromptModalProps {
  open: boolean;
  initialText: string;
  language: Language;
  onSaveDraft: (text: string) => void;
  onSend: (text: string) => void;
  onClose: () => void;
}

export function ExpandedPromptModal({
  open,
  initialText,
  language,
  onSaveDraft,
  onSend,
  onClose,
}: ExpandedPromptModalProps) {
  const s = getStrings(language);
  const [text, setText] = useState(initialText);
  const areaRef = useRef<HTMLTextAreaElement>(null);

  useEffect(() => {
    if (open) {
      setText(initialText);
      setTimeout(() => areaRef.current?.focus(), 20);
    }
  }, [open, initialText]);

  if (!open) return null;

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-xs"
      role="dialog"
      aria-modal="true"
      aria-label={s.expandedEditorTitle}
      onClick={() => {
        onSaveDraft(text);
        onClose();
      }}
    >
      <div
        className="flex h-[75vh] w-full max-w-3xl flex-col overflow-hidden rounded-xl border border-[var(--jin-border-strong)] bg-[var(--jin-surface)] shadow-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-[var(--jin-border)] px-4 py-3">
          <div className="flex items-center gap-2">
            <Maximize2 className="h-4 w-4 text-[var(--jin-accent)]" />
            <h2 className="text-sm font-semibold text-[var(--jin-fg)]">
              {s.expandedEditorTitle}
            </h2>
          </div>
          <button
            type="button"
            onClick={() => {
              onSaveDraft(text);
              onClose();
            }}
            className="rounded-md p-1 text-[var(--jin-muted)] hover:bg-[var(--jin-hover)] hover:text-[var(--jin-fg)]"
            aria-label={s.close}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <textarea
          ref={areaRef}
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if ((e.metaKey || e.ctrlKey) && e.key === 'Enter' && text.trim()) {
              e.preventDefault();
              onSend(text.trim());
              onClose();
            } else if (e.key === 'Escape') {
              e.preventDefault();
              onSaveDraft(text);
              onClose();
            }
          }}
          placeholder={s.promptPlaceholder}
          className="jin-scroll flex-1 resize-none bg-[var(--jin-bg)] p-4 font-mono text-sm leading-relaxed text-[var(--jin-fg)] placeholder:text-[var(--jin-subtle)] focus:outline-none"
        />

        <div className="flex items-center justify-between border-t border-[var(--jin-border)] px-4 py-2.5">
          <span className="font-mono text-[11px] tabular-nums text-[var(--jin-subtle)]">
            {text.length} chars · ~{Math.round(text.length / 4)} tokens · Ctrl+Enter
          </span>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => {
                onSaveDraft(text);
                onClose();
              }}
              className="rounded-md border border-[var(--jin-border)] px-3 py-1.5 text-xs font-medium text-[var(--jin-fg)] hover:bg-[var(--jin-hover)]"
            >
              {s.keepInComposer}
            </button>
            <button
              type="button"
              disabled={!text.trim()}
              onClick={() => {
                onSend(text.trim());
                onClose();
              }}
              className="flex items-center gap-1.5 rounded-md bg-[var(--jin-accent)] px-3 py-1.5 text-xs font-semibold text-[var(--jin-accent-fg)] disabled:opacity-40"
            >
              <Send className="h-3.5 w-3.5" />
              {s.sendBtn}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
