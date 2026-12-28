import { useState } from 'react';
import { ArrowUp, ExternalLink, Maximize2, PanelRightOpen } from 'lucide-react';
import type { AgentTurn, PreviewMode, PreviewTemplate } from '../types';
import { parseUnifiedDiff } from '../utils/workbench';

interface AgentWorkbenchProps {
  turns: AgentTurn[];
  onSubmitPrompt: (prompt: string) => void;
  previewMode: PreviewMode;
  onChangePreviewMode: (mode: PreviewMode) => void;
  onOpenTemplatePreview: (templateId: string) => void;
  templates: PreviewTemplate[];
  compact: boolean;
}

export function AgentWorkbench({
  turns,
  onSubmitPrompt,
  previewMode,
  onChangePreviewMode,
  onOpenTemplatePreview,
  templates,
  compact,
}: AgentWorkbenchProps) {
  const [draft, setDraft] = useState('');

  const handleSend = () => {
    const clean = draft.trim();
    if (!clean) return;
    onSubmitPrompt(clean);
    setDraft('');
  };

  return (
    <section
      aria-label="Agent Workbench"
      className={`flex min-h-0 flex-col ${
        compact ? 'w-[310px] shrink-0 border-r' : 'min-h-[420px] min-w-0 flex-1 lg:min-h-0'
      }`}
      style={{
        backgroundColor: 'var(--jin-bg)',
        borderColor: 'var(--jin-border)',
      }}
    >
      {/* Top workspace header */}
      <div
        className="flex h-14 shrink-0 items-center justify-between gap-3 border-b px-5"
        style={{
          backgroundColor: 'var(--jin-surface)',
          borderColor: 'var(--jin-border)',
        }}
      >
        <div className="min-w-0">
          <h1
            className="truncate text-[14px] font-semibold"
            style={{ color: 'var(--jin-fg)' }}
          >
            {compact ? 'Session Context' : 'Jin Desktop Workbench'}
          </h1>
          {!compact && (
            <p className="truncate text-[12px]" style={{ color: 'var(--jin-muted)' }}>
              Shared Rust core · Terminal and Desktop UI extensions separated
            </p>
          )}
        </div>

        {!compact && previewMode === 'hidden' && (
          <button
            type="button"
            onClick={() => onChangePreviewMode('split')}
            className="flex shrink-0 items-center gap-1.5 rounded-md border px-3 py-1.5 text-[12px] font-medium whitespace-nowrap"
            style={{
              backgroundColor: 'var(--jin-bg)',
              borderColor: 'var(--jin-border)',
              color: 'var(--jin-fg)',
            }}
          >
            <PanelRightOpen className="h-3.5 w-3.5" />
            <span>Open Preview</span>
          </button>
        )}
      </div>

      {/* Transcript */}
      <div className="min-h-0 flex-1 overflow-y-auto px-5 py-6 jin-scroll">
        <div className={`mx-auto space-y-6 ${compact ? 'max-w-none' : 'max-w-3xl'}`}>
          {turns.map((turn) => (
            <article key={turn.id} className="space-y-3">
              <div className="flex items-baseline justify-between gap-4">
                <span
                  className="text-[12px] font-semibold"
                  style={{
                    color: turn.role === 'user' ? 'var(--jin-fg)' : 'var(--jin-accent)',
                  }}
                >
                  {turn.role === 'user' ? 'You' : 'Jin'}
                </span>
                <span
                  className="font-mono text-[12px]"
                  style={{ color: 'var(--jin-subtle)' }}
                >
                  {turn.timestamp}
                </span>
              </div>

              <p
                className="text-[14px] leading-relaxed"
                style={{ color: 'var(--jin-fg)' }}
              >
                {turn.text}
              </p>

              {turn.meta && (
                <div className="text-[12px]" style={{ color: 'var(--jin-muted)' }}>
                  {turn.meta}
                </div>
              )}

              {turn.filesTouched && turn.filesTouched.length > 0 && (
                <div
                  className={`flex font-mono text-[12px] ${
                    compact ? 'flex-col gap-0.5' : 'flex-wrap items-center gap-x-4 gap-y-1'
                  }`}
                  style={{ color: 'var(--jin-muted)' }}
                >
                  {turn.filesTouched.map((f) => (
                    <span key={f} className="truncate">
                      {f}
                    </span>
                  ))}
                </div>
              )}

              {!compact && turn.diff && (
                <div
                  className="overflow-hidden rounded-lg border"
                  style={{
                    backgroundColor: 'var(--jin-surface)',
                    borderColor: 'var(--jin-border)',
                  }}
                >
                  <div
                    className="flex items-center justify-between border-b px-3.5 py-2 font-mono text-[12px]"
                    style={{
                      borderColor: 'var(--jin-border)',
                      color: 'var(--jin-muted)',
                    }}
                  >
                    <span>{turn.diffTitle || 'Changes'}</span>
                  </div>
                  <pre className="overflow-x-auto py-2 font-mono text-[12px] leading-6 jin-scroll">
                    {parseUnifiedDiff(turn.diff).map((line, idx) => (
                      <div
                        key={idx}
                        className="px-3.5"
                        style={{
                          backgroundColor:
                            line.kind === 'add'
                              ? 'var(--jin-diff-add-bg)'
                              : line.kind === 'del'
                                ? 'var(--jin-diff-del-bg)'
                                : 'transparent',
                          color:
                            line.kind === 'add'
                              ? 'var(--jin-ok)'
                              : line.kind === 'del'
                                ? 'var(--jin-err)'
                                : line.kind === 'hdr'
                                  ? 'var(--jin-accent)'
                                  : 'var(--jin-muted)',
                        }}
                      >
                        {line.text || ' '}
                      </div>
                    ))}
                  </pre>
                </div>
              )}

              {turn.previewTemplateId && (
                <div className="flex flex-wrap items-center gap-2 pt-1">
                  <button
                    type="button"
                    onClick={() => onOpenTemplatePreview(turn.previewTemplateId!)}
                    className="flex items-center gap-1.5 rounded-md border px-3 py-1.5 text-[12px] font-medium whitespace-nowrap transition-colors"
                    style={{
                      backgroundColor: 'var(--jin-surface)',
                      borderColor: 'var(--jin-border)',
                      color: 'var(--jin-fg)',
                    }}
                  >
                    <ExternalLink className="h-3.5 w-3.5" />
                    <span>
                      Preview{' '}
                      {templates.find((t) => t.id === turn.previewTemplateId)?.label || 'UI'}
                    </span>
                  </button>
                  {previewMode !== 'expanded' && (
                    <button
                      type="button"
                      onClick={() => {
                        onOpenTemplatePreview(turn.previewTemplateId!);
                        onChangePreviewMode('expanded');
                      }}
                      className="flex items-center gap-1.5 px-2 py-1.5 text-[12px] font-medium whitespace-nowrap"
                      style={{ color: 'var(--jin-accent)' }}
                    >
                      <Maximize2 className="h-3.5 w-3.5" />
                      <span>Open full canvas</span>
                    </button>
                  )}
                </div>
              )}

              <div
                className="border-b pt-2"
                style={{ borderColor: 'var(--jin-border)' }}
              />
            </article>
          ))}
        </div>
      </div>

      {/* Composer */}
      <div
        className="shrink-0 border-t p-4"
        style={{
          backgroundColor: 'var(--jin-surface)',
          borderColor: 'var(--jin-border)',
        }}
      >
        <div
          className={`mx-auto rounded-xl border p-2.5 ${compact ? 'max-w-none' : 'max-w-3xl'}`}
          style={{
            backgroundColor: 'var(--jin-bg)',
            borderColor: 'var(--jin-border-strong)',
          }}
        >
          <textarea
            rows={compact ? 2 : 2}
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Enter' && !e.shiftKey) {
                e.preventDefault();
                handleSend();
              }
            }}
            aria-label="Prompt Jin"
            placeholder="Describe a UI, edit, or extension to preview..."
            className="w-full resize-none bg-transparent px-1.5 py-1 text-[13px] leading-relaxed focus:outline-none"
            style={{ color: 'var(--jin-fg)' }}
          />
          <div className="mt-1.5 flex items-center justify-between gap-2 px-1">
            <span className="truncate font-mono text-[12px]" style={{ color: 'var(--jin-subtle)' }}>
              {compact ? 'Enter to send' : 'Enter to send · Ctrl+Shift+P expands preview'}
            </span>
            <button
              type="button"
              onClick={handleSend}
              disabled={!draft.trim()}
              aria-label="Send prompt"
              className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg transition-opacity disabled:opacity-40"
              style={{
                backgroundColor: 'var(--jin-accent)',
                color: 'var(--jin-accent-fg)',
              }}
            >
              <ArrowUp className="h-4 w-4" />
            </button>
          </div>
        </div>
      </div>
    </section>
  );
}
