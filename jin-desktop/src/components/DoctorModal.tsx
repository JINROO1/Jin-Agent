import { useCallback, useEffect, useState } from 'react';
import { Activity, AlertTriangle, CheckCircle2, RefreshCw, X, XCircle } from 'lucide-react';
import type { DoctorCheck, DoctorReport } from '../types';
import { fetchDoctorReport } from '../utils/bridge';
import type { Language } from '../utils/i18n';

interface DoctorModalProps {
  open: boolean;
  onClose: () => void;
  connected: boolean;
  onRetryConnection: () => void;
  language?: Language;
}

export function DoctorModal({
  open,
  onClose,
  connected,
  onRetryConnection,
  language = 'en',
}: DoctorModalProps) {
  const es = language === 'es';
  const [report, setReport] = useState<DoctorReport | null>(null);
  const [loading, setLoading] = useState(false);

  const runChecks = useCallback(async () => {
    if (!connected) {
      setReport(null);
      return;
    }
    setLoading(true);
    try {
      const res = await fetchDoctorReport();
      setReport(res);
    } catch {
      setReport(null);
    } finally {
      setLoading(false);
    }
  }, [connected]);

  useEffect(() => {
    if (open) void runChecks();
  }, [open, runChecks]);

  if (!open) return null;

  const clientChecks: DoctorCheck[] = [
    {
      id: 'bridge',
      label: es ? 'Demonio Puente Rust' : 'Rust Bridge Daemon',
      status: connected ? 'ok' : 'warn',
      detail: connected
        ? es
          ? 'Conectado a la API local de jin-desktop-bridge'
          : 'Connected to jin-desktop-bridge loopback API'
        : es
          ? 'Sin conexión — compila e inicia jin-desktop-bridge para herramientas reales'
          : 'Offline — build & start jin-desktop-bridge for live agent tools',
    },
    {
      id: 'clipboard',
      label: es ? 'API del Portapapeles' : 'Clipboard API',
      status: typeof navigator !== 'undefined' && navigator.clipboard ? 'ok' : 'warn',
      detail:
        typeof navigator !== 'undefined' && navigator.clipboard
          ? es
            ? 'Portapapeles del navegador disponible para copiar código y diffs'
            : 'Browser clipboard available for code & diff copy'
          : es
            ? 'Contexto de portapapeles restringido'
            : 'Restricted clipboard context',
    },
    {
      id: 'storage',
      label: es ? 'Almacenamiento de preferencias' : 'Local Preferences Storage',
      status: typeof window !== 'undefined' && window.localStorage ? 'ok' : 'warn',
      detail: es
        ? 'Guarda tema, idioma, mensajes fijados y borradores por sesión'
        : 'Persists theme, language, pinned messages, and per-session drafts',
    },
  ];

  const allChecks = report ? [...clientChecks, ...report.checks] : clientChecks;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label={es ? 'Diagnóstico de entorno' : 'Doctor Diagnostics'}
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4"
      onClick={onClose}
    >
      <div
        className="flex max-h-[85vh] w-full max-w-xl flex-col overflow-hidden rounded-xl border shadow-2xl"
        style={{ backgroundColor: 'var(--jin-surface)', borderColor: 'var(--jin-border-strong)' }}
        onClick={(e) => e.stopPropagation()}
      >
        <div
          className="flex items-center justify-between border-b px-5 py-4"
          style={{ borderColor: 'var(--jin-border)' }}
        >
          <div className="flex items-center gap-2.5">
            <Activity className="h-4 w-4" style={{ color: 'var(--jin-accent)' }} />
            <h2 className="text-[15px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
              {es ? 'Diagnóstico del entorno' : 'Environment Diagnostics'}
            </h2>
          </div>
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              onClick={() => {
                onRetryConnection();
                void runChecks();
              }}
              aria-label={es ? 'Ejecutar diagnóstico de nuevo' : 'Run diagnostics again'}
              className="rounded-md p-1.5"
              style={{ color: 'var(--jin-muted)' }}
            >
              <RefreshCw className={`h-4 w-4 ${loading ? 'animate-spin' : ''}`} />
            </button>
            <button
              type="button"
              onClick={onClose}
              aria-label={es ? 'Cerrar diagnóstico' : 'Close diagnostics'}
              className="rounded-md p-1.5"
              style={{ color: 'var(--jin-muted)' }}
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        <div className="min-h-0 flex-1 overflow-y-auto p-5 jin-scroll">
          <div
            className="divide-y rounded-lg border"
            style={{ backgroundColor: 'var(--jin-bg)', borderColor: 'var(--jin-border)' }}
          >
            {allChecks.map((chk) => (
              <div
                key={chk.id}
                className="flex items-start gap-3 px-4 py-3"
                style={{ borderColor: 'var(--jin-border)' }}
              >
                {chk.status === 'ok' ? (
                  <CheckCircle2 className="mt-0.5 h-4 w-4 shrink-0" style={{ color: 'var(--jin-ok)' }} />
                ) : chk.status === 'error' ? (
                  <XCircle className="mt-0.5 h-4 w-4 shrink-0" style={{ color: 'var(--jin-err)' }} />
                ) : (
                  <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" style={{ color: 'var(--jin-warn)' }} />
                )}
                <div className="min-w-0 flex-1">
                  <div className="text-[13px] font-medium" style={{ color: 'var(--jin-fg)' }}>
                    {chk.label}
                  </div>
                  <div className="mt-0.5 font-mono text-[11px] break-all" style={{ color: 'var(--jin-muted)' }}>
                    {chk.detail}
                  </div>
                </div>
              </div>
            ))}
          </div>
        </div>
      </div>
    </div>
  );
}
