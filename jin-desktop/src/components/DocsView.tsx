import { useEffect, useState } from 'react';
import { BookOpen } from 'lucide-react';
import type { DocMeta } from '../types';
import { fetchDocContent, fetchDocsList } from '../utils/bridge';
import type { Language } from '../utils/i18n';
import { formatBytes } from '../utils/workbench';

interface DocsViewProps {
  language?: Language;
}

export function DocsView({ language = 'en' }: DocsViewProps) {
  const es = language === 'es';
  const [docs, setDocs] = useState<DocMeta[]>([]);
  const [activeKey, setActiveKey] = useState('');
  const [content, setContent] = useState('');
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    fetchDocsList()
      .then((list) => {
        if (cancelled) return;
        setDocs(list);
        const preferred = list.find((d) => d.alias === 'architecture') || list[0];
        if (preferred) setActiveKey(preferred.alias);
      })
      .catch((err) => {
        if (!cancelled) setError(String(err));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    if (!activeKey) return;
    let cancelled = false;
    setError(null);
    fetchDocContent(activeKey)
      .then((text) => {
        if (!cancelled) setContent(text);
      })
      .catch((err) => {
        if (!cancelled) setError(String(err));
      });
    return () => {
      cancelled = true;
    };
  }, [activeKey]);

  const activeDoc = docs.find((d) => d.alias === activeKey);

  return (
    <section aria-label="Embedded Documentation" className="flex min-h-0 flex-1 flex-col">
      <div
        className="flex h-14 shrink-0 items-center justify-between gap-4 border-b px-5"
        style={{
          backgroundColor: 'var(--jin-surface)',
          borderColor: 'var(--jin-border)',
        }}
      >
        <div className="min-w-0">
          <h1 className="truncate text-[14px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
            {es ? 'Documentación' : 'Documentation'}
          </h1>
          <p className="truncate text-[12px]" style={{ color: 'var(--jin-muted)' }}>
            {es
              ? 'Compilada en el binario de Jin para usuarios y la herramienta self_docs del agente'
              : "Compiled into the Jin binary for both users and the agent's self_docs tool"}
          </p>
        </div>
      </div>

      <div className="flex min-h-0 flex-1 flex-col md:flex-row">
        <div
          className="flex w-full shrink-0 flex-col border-b p-3 md:w-[270px] md:border-r md:border-b-0 overflow-y-auto jin-scroll"
          style={{
            backgroundColor: 'var(--jin-surface)',
            borderColor: 'var(--jin-border)',
          }}
        >
          {loading ? (
            <p className="p-2 text-[12px]" style={{ color: 'var(--jin-subtle)' }}>
              {es ? 'Cargando documentación...' : 'Loading docs...'}
            </p>
          ) : (
            docs.map((d) => {
              const active = d.alias === activeKey;
              return (
                <button
                  key={d.alias}
                  type="button"
                  onClick={() => setActiveKey(d.alias)}
                  className="mb-1 rounded-lg px-3 py-2.5 text-left transition-colors"
                  style={{
                    backgroundColor: active ? 'var(--jin-accent-soft)' : 'transparent',
                    color: active ? 'var(--jin-accent)' : 'var(--jin-fg)',
                  }}
                >
                  <div className="text-[13px] font-medium">{d.title}</div>
                  <div
                    className="mt-0.5 font-mono text-[12px]"
                    style={{ color: 'var(--jin-subtle)' }}
                  >
                    {d.path} · {formatBytes(d.bytes)}
                  </div>
                </button>
              );
            })
          )}
        </div>

        <div className="min-h-0 flex-1 overflow-y-auto p-6 jin-scroll" style={{ backgroundColor: 'var(--jin-bg)' }}>
          {error ? (
            <p className="text-[13px]" style={{ color: 'var(--jin-err)' }}>
              {error}
            </p>
          ) : (
            <div className="mx-auto max-w-4xl">
              {activeDoc && (
                <div
                  className="mb-5 flex items-center gap-2 border-b pb-3 font-mono text-[12px]"
                  style={{
                    borderColor: 'var(--jin-border)',
                    color: 'var(--jin-muted)',
                  }}
                >
                  <BookOpen className="h-3.5 w-3.5" />
                  <span>{activeDoc.path}</span>
                  <span>·</span>
                  <span>alias: {activeDoc.alias}</span>
                </div>
              )}
              <pre
                className="font-mono text-[12.5px] leading-6 whitespace-pre-wrap break-words"
                style={{ color: 'var(--jin-fg)' }}
              >
                {content}
              </pre>
            </div>
          )}
        </div>
      </div>
    </section>
  );
}
