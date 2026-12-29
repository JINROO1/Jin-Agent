import { useEffect, useState } from 'react';
import { Check, ClipboardList, MessageSquare, X } from 'lucide-react';
import type { PlanApprovalPrompt } from '../types';
import { getStrings, type Language } from '../utils/i18n';

interface PlanApprovalModalProps {
  plan: PlanApprovalPrompt | null;
  language: Language;
  onApprove: () => void;
  onRequestChanges: (feedback: string) => void;
  onReject: () => void;
  onClose: () => void;
}

export function PlanApprovalModal({
  plan,
  language,
  onApprove,
  onRequestChanges,
  onReject,
  onClose,
}: PlanApprovalModalProps) {
  const s = getStrings(language);
  const [feedback, setFeedback] = useState('');

  useEffect(() => {
    setFeedback('');
  }, [plan?.id]);

  if (!plan) return null;

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-xs"
      role="dialog"
      aria-modal="true"
      aria-label={s.planApprovalTitle}
      onClick={onClose}
    >
      <div
        className="flex max-h-[85vh] w-full max-w-xl flex-col overflow-hidden rounded-xl border border-[var(--jin-border-strong)] bg-[var(--jin-surface)] shadow-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-[var(--jin-border)] px-4 py-3">
          <div className="flex items-center gap-2">
            <ClipboardList className="h-4 w-4 text-[var(--jin-accent)]" />
            <h2 className="text-sm font-semibold text-[var(--jin-fg)]">
              {s.planApprovalTitle}
            </h2>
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

        <div className="jin-scroll flex-1 space-y-3 overflow-y-auto p-4">
          <h3 className="text-[14px] font-semibold text-[var(--jin-fg)]">{plan.title}</h3>
          {plan.summary && (
            <p className="text-xs leading-relaxed text-[var(--jin-muted)]">{plan.summary}</p>
          )}
          <ol className="space-y-2">
            {plan.steps.map((step, idx) => (
              <li
                key={`${idx}-${step.slice(0, 16)}`}
                className="flex items-start gap-2.5 rounded-lg border border-[var(--jin-border)] bg-[var(--jin-surface-elevated)] px-3 py-2 text-xs text-[var(--jin-fg)]"
              >
                <span className="mt-0.5 shrink-0 font-mono text-[11px] font-semibold text-[var(--jin-accent)] tabular-nums">
                  {idx + 1}.
                </span>
                <span className="leading-relaxed">{step}</span>
              </li>
            ))}
          </ol>
          <textarea
            value={feedback}
            onChange={(e) => setFeedback(e.target.value)}
            rows={2}
            placeholder={s.planChangesPlaceholder}
            className="w-full resize-none rounded-md border border-[var(--jin-border)] bg-[var(--jin-bg)] p-2.5 text-xs text-[var(--jin-fg)] placeholder:text-[var(--jin-subtle)] focus:border-[var(--jin-accent)] focus:outline-none"
          />
        </div>

        <div className="flex flex-wrap items-center justify-end gap-2 border-t border-[var(--jin-border)] px-4 py-3">
          <button
            type="button"
            onClick={onReject}
            className="rounded-md border border-[var(--jin-border)] px-3 py-1.5 text-xs font-medium text-[var(--jin-err)] hover:border-[var(--jin-err)]"
          >
            {s.rejectPlan}
          </button>
          <button
            type="button"
            disabled={!feedback.trim()}
            onClick={() => onRequestChanges(feedback.trim())}
            className="inline-flex items-center gap-1.5 rounded-md border border-[var(--jin-border)] px-3 py-1.5 text-xs font-medium text-[var(--jin-fg)] hover:border-[var(--jin-accent)] disabled:opacity-40"
          >
            <MessageSquare className="h-3.5 w-3.5" />
            {s.requestChanges}
          </button>
          <button
            type="button"
            onClick={onApprove}
            className="inline-flex items-center gap-1.5 rounded-md bg-[var(--jin-accent)] px-3 py-1.5 text-xs font-semibold text-[var(--jin-accent-fg)]"
          >
            <Check className="h-3.5 w-3.5" />
            {s.approvePlan}
          </button>
        </div>
      </div>
    </div>
  );
}
