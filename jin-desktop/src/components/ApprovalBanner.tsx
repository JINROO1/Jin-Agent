import { ShieldAlert } from 'lucide-react';
import type { ApprovalDecision, ApprovalPrompt } from '../types';
import type { Language } from '../utils/i18n';

interface ApprovalBannerProps {
  request: ApprovalPrompt;
  onDecide: (id: string, decision: ApprovalDecision) => void;
  language?: Language;
}

export function ApprovalBanner({ request, onDecide, language = 'en' }: ApprovalBannerProps) {
  const es = language === 'es';
  return (
    <div
      role="alertdialog"
      aria-label={
        es ? `Aprobación requerida para ${request.tool}` : `Approval required for ${request.tool}`
      }
      className="mx-5 mt-4 rounded-xl border p-4"
      style={{
        backgroundColor: 'var(--jin-surface)',
        borderColor: 'var(--jin-accent)',
      }}
    >
      <div className="flex items-start gap-3">
        <ShieldAlert className="mt-0.5 h-5 w-5 shrink-0" style={{ color: 'var(--jin-accent)' }} />
        <div className="min-w-0 flex-1 space-y-2">
          <div className="flex flex-wrap items-baseline justify-between gap-2">
            <h3 className="text-[13px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
              {es ? 'Permiso requerido: ' : 'Permission required: '}
              <span className="font-mono">{request.tool}</span>
            </h3>
          </div>
          <p className="text-[13px]" style={{ color: 'var(--jin-fg)' }}>
            {request.summary}
          </p>
          {request.detail && (
            <pre
              className="max-h-28 overflow-auto rounded-md border p-2 font-mono text-[12px] jin-scroll"
              style={{
                backgroundColor: 'var(--jin-bg)',
                borderColor: 'var(--jin-border)',
                color: 'var(--jin-muted)',
              }}
            >
              {request.detail}
            </pre>
          )}
          <div className="flex flex-wrap items-center gap-2 pt-1">
            <button
              type="button"
              onClick={() => onDecide(request.id, 'allow_once')}
              className="rounded-md px-3 py-1.5 text-[12px] font-medium whitespace-nowrap"
              style={{
                backgroundColor: 'var(--jin-accent)',
                color: 'var(--jin-accent-fg)',
              }}
            >
              {es ? 'Permitir una vez' : 'Allow once'}
            </button>
            <button
              type="button"
              onClick={() => onDecide(request.id, 'allow_session')}
              className="rounded-md border px-3 py-1.5 text-[12px] font-medium whitespace-nowrap"
              style={{
                backgroundColor: 'var(--jin-bg)',
                borderColor: 'var(--jin-border)',
                color: 'var(--jin-fg)',
              }}
            >
              {es ? 'Permitir sesión' : 'Allow session'}
            </button>
            <button
              type="button"
              onClick={() => onDecide(request.id, 'always_allow_rule')}
              className="rounded-md border px-3 py-1.5 text-[12px] font-medium whitespace-nowrap"
              style={{
                backgroundColor: 'var(--jin-bg)',
                borderColor: 'var(--jin-border)',
                color: 'var(--jin-muted)',
              }}
            >
              {es ? 'Permitir siempre' : 'Always allow'}
            </button>
            <button
              type="button"
              onClick={() => onDecide(request.id, 'deny')}
              className="rounded-md border px-3 py-1.5 text-[12px] font-medium whitespace-nowrap"
              style={{
                backgroundColor: 'var(--jin-bg)',
                borderColor: 'var(--jin-err)',
                color: 'var(--jin-err)',
              }}
            >
              {es ? 'Denegar' : 'Deny'}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
