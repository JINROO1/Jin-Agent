import { useEffect, useState } from 'react';
import { GitCommitHorizontal, ShieldAlert, Sparkles, X } from 'lucide-react';
import type { GitReviewResponse } from '../types';
import { fetchGitReview, runGitCommit } from '../utils/bridge';
import { getStrings, type Language } from '../utils/i18n';

interface GitReviewCommitModalProps {
  open: boolean;
  initialTab: 'review' | 'commit';
  connected: boolean;
  language: Language;
  onNotice: (text: string) => void;
  onClose: () => void;
}

export function GitReviewCommitModal({
  open,
  initialTab,
  connected,
  language,
  onNotice,
  onClose,
}: GitReviewCommitModalProps) {
  const s = getStrings(language);
  const [tab, setTab] = useState<'review' | 'commit'>(initialTab);
  const [review, setReview] = useState<GitReviewResponse | null>(null);
  const [commitMsg, setCommitMsg] = useState('');
  const [stageAll, setStageAll] = useState(true);
  const [busy, setBusy] = useState(false);
  const [output, setOutput] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setTab(initialTab);
    setOutput(null);
    setError(null);
    if (!connected) return;
    setBusy(true);
    Promise.all([
      fetchGitReview().catch(() => null),
      runGitCommit({ stageAll: false }).catch(() => null),
    ])
      .then(([rev, sug]) => {
        if (rev) setReview(rev);
        if (sug?.suggestedMessage) setCommitMsg(sug.suggestedMessage);
      })
      .finally(() => setBusy(false));
  }, [open, initialTab, connected]);

  if (!open) return null;

  const handleCommit = async () => {
    if (!connected || !commitMsg.trim()) return;
    setBusy(true);
    setError(null);
    setOutput(null);
    try {
      const res = await runGitCommit({ message: commitMsg.trim(), stageAll });
      setOutput(res.output);
      onNotice(res.committed ? `Committed: ${res.suggestedMessage}` : res.output);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4 backdrop-blur-xs"
      role="dialog"
      aria-modal="true"
      aria-label={`Git ${s.reviewTab} & ${s.commitTab}`}
      onClick={onClose}
    >
      <div
        className="flex max-h-[82vh] w-full max-w-2xl flex-col overflow-hidden rounded-xl border border-[var(--jin-border-strong)] bg-[var(--jin-surface)] shadow-2xl"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-[var(--jin-border)] px-4 py-3">
          <div className="flex items-center gap-2">
            {tab === 'review' ? (
              <ShieldAlert className="h-4 w-4 text-[var(--jin-accent)]" />
            ) : (
              <GitCommitHorizontal className="h-4 w-4 text-[var(--jin-accent)]" />
            )}
            <h2 className="text-sm font-semibold text-[var(--jin-fg)]">
              Git {tab === 'review' ? `${s.reviewTab} (/review)` : `${s.commitTab} (/commit)`}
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

        <div className="flex gap-2 border-b border-[var(--jin-border)] px-4 py-2">
          {(['review', 'commit'] as const).map((t) => (
            <button
              key={t}
              type="button"
              onClick={() => setTab(t)}
              className={`rounded-md px-2.5 py-1 text-xs font-medium ${
                tab === t
                  ? 'bg-[var(--jin-accent-soft)] text-[var(--jin-accent)]'
                  : 'text-[var(--jin-muted)] hover:bg-[var(--jin-hover)]'
              }`}
            >
              {t === 'review' ? s.reviewTab : s.commitTab}
            </button>
          ))}
        </div>

        <div className="jin-scroll flex-1 overflow-y-auto p-4">
          {!connected ? (
            <p className="py-10 text-center text-xs text-[var(--jin-muted)]">
              {s.offlineModalNotice}
            </p>
          ) : tab === 'review' ? (
            <div className="space-y-3">
              <p className="text-xs text-[var(--jin-muted)]">
                {busy ? s.loading : (review?.summary ?? '—')}
              </p>
              {review?.findings.map((f, idx) => (
                <div
                  key={`${f.file}-${idx}`}
                  className="rounded-lg border border-[var(--jin-border)] bg-[var(--jin-surface-elevated)] p-3 text-xs"
                >
                  <div className="mb-1 flex items-center gap-2 font-mono text-[11px]">
                    <span
                      className={`uppercase ${
                        f.severity === 'error'
                          ? 'text-[var(--jin-err)]'
                          : f.severity === 'warn'
                            ? 'text-[var(--jin-warn)]'
                            : 'text-[var(--jin-accent)]'
                      }`}
                    >
                      {f.severity}
                    </span>
                    <span className="truncate text-[var(--jin-muted)]">{f.file}</span>
                  </div>
                  <p className="text-[var(--jin-fg)]">{f.message}</p>
                </div>
              ))}
            </div>
          ) : (
            <div className="space-y-3">
              <label className="block text-xs font-medium text-[var(--jin-fg)]">
                {s.commitMessageLabel}
              </label>
              <input
                value={commitMsg}
                onChange={(e) => setCommitMsg(e.target.value)}
                placeholder="feat: describe your change"
                className="w-full rounded-lg border border-[var(--jin-border)] bg-[var(--jin-bg)] px-3 py-2 font-mono text-xs text-[var(--jin-fg)] focus:border-[var(--jin-accent)] focus:outline-none"
              />
              <label className="flex items-center gap-2 text-xs text-[var(--jin-muted)]">
                <input
                  type="checkbox"
                  checked={stageAll}
                  onChange={(e) => setStageAll(e.target.checked)}
                />
                {s.stageAllLabel}
              </label>
              {error && <p className="whitespace-pre-wrap text-xs text-[var(--jin-err)]">{error}</p>}
              {output && (
                <pre className="rounded-lg border border-[var(--jin-border)] bg-[var(--jin-bg)] p-3 font-mono text-[11px] text-[var(--jin-ok)]">
                  {output}
                </pre>
              )}
              <button
                type="button"
                disabled={busy || !commitMsg.trim()}
                onClick={() => void handleCommit()}
                className="flex items-center gap-1.5 rounded-md bg-[var(--jin-accent)] px-3 py-1.5 text-xs font-semibold text-[var(--jin-accent-fg)] disabled:opacity-40"
              >
                <Sparkles className="h-3.5 w-3.5" />
                {busy ? s.committing : s.createCommit}
              </button>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
