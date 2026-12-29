import { useEffect, useMemo, useState } from 'react';
import { FileCode2, Search } from 'lucide-react';
import type { FileContentResponse, WorkspaceSummary } from '../types';
import { fetchWorkspaceFile } from '../utils/bridge';
import type { Language } from '../utils/i18n';
import {
  detectFileLanguage,
  filterWorkspaceFiles,
  formatBytes,
  isSafeRelativePath,
} from '../utils/workbench';

interface FilesViewProps {
  workspace: WorkspaceSummary | null;
  loading: boolean;
  error: string | null;
  language?: Language;
}

export function FilesView({ workspace, loading, error, language = 'en' }: FilesViewProps) {
  const es = language === 'es';
  const [crateFilter, setCrateFilter] = useState('');
  const [query, setQuery] = useState('');
  const [activePath, setActivePath] = useState('');
  const [fileData, setFileData] = useState<FileContentResponse | null>(null);
  const [fileLoading, setFileLoading] = useState(false);
  const [fileError, setFileError] = useState<string | null>(null);

  const filtered = useMemo(
    () => (workspace ? filterWorkspaceFiles(workspace.files, crateFilter, query) : []),
    [workspace, crateFilter, query],
  );

  useEffect(() => {
    if (!workspace || activePath) return;
    const preferred =
      workspace.files.find((f) => f.path === 'Cargo.toml') || workspace.files[0];
    if (preferred) setActivePath(preferred.path);
  }, [workspace, activePath]);

  useEffect(() => {
    if (!activePath || !isSafeRelativePath(activePath)) return;
    let cancelled = false;
    setFileLoading(true);
    setFileError(null);
    fetchWorkspaceFile(activePath)
      .then((res) => {
        if (!cancelled) setFileData(res);
      })
      .catch((err) => {
        if (!cancelled) setFileError(String(err));
      })
      .finally(() => {
        if (!cancelled) setFileLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [activePath]);

  return (
    <section aria-label="Workspace Files" className="flex min-h-0 flex-1 flex-col">
      <div
        className="flex h-14 shrink-0 items-center justify-between gap-4 border-b px-5"
        style={{
          backgroundColor: 'var(--jin-surface)',
          borderColor: 'var(--jin-border)',
        }}
      >
        <div className="min-w-0">
          <h1 className="truncate text-[14px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
            {es ? 'Archivos del espacio de trabajo' : 'Workspace Files'}
          </h1>
          <p className="truncate text-[12px] font-mono" style={{ color: 'var(--jin-muted)' }}>
            {workspace
              ? es
                ? `${workspace.crates.length} crates · ${workspace.rustFiles} archivos Rust · ${workspace.totalFiles} indexados`
                : `${workspace.crates.length} crates · ${workspace.rustFiles} Rust files · ${workspace.totalFiles} indexed`
              : es
                ? 'Cargando índice del repositorio...'
                : 'Loading repository index...'}
          </p>
        </div>
      </div>

      {error ? (
        <div className="p-6 text-[13px]" style={{ color: 'var(--jin-err)' }}>
          {error}
        </div>
      ) : loading && !workspace ? (
        <div className="p-6 text-[13px]" style={{ color: 'var(--jin-muted)' }}>
          {es ? 'Leyendo estructura del repositorio...' : 'Reading repository structure...'}
        </div>
      ) : (
        <div className="flex min-h-0 flex-1 flex-col md:flex-row">
          {/* File list */}
          <div
            className="flex max-h-[260px] w-full shrink-0 flex-col border-b md:max-h-none md:w-[290px] md:border-r md:border-b-0"
            style={{
              backgroundColor: 'var(--jin-surface)',
              borderColor: 'var(--jin-border)',
            }}
          >
            <div className="space-y-2.5 border-b p-3" style={{ borderColor: 'var(--jin-border)' }}>
              <div className="relative">
                <Search
                  className="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2"
                  style={{ color: 'var(--jin-subtle)' }}
                />
                <input
                  type="text"
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  aria-label={es ? 'Filtrar archivos' : 'Filter workspace files'}
                  placeholder={es ? 'Filtrar archivos...' : 'Filter files...'}
                  className="w-full rounded-md border py-1.5 pr-2.5 pl-8 text-[12px] focus:outline-none"
                  style={{
                    backgroundColor: 'var(--jin-bg)',
                    borderColor: 'var(--jin-border)',
                    color: 'var(--jin-fg)',
                  }}
                />
              </div>

              <select
                aria-label={es ? 'Filtrar por crate' : 'Filter by crate'}
                value={crateFilter}
                onChange={(e) => setCrateFilter(e.target.value)}
                className="w-full rounded-md border px-2.5 py-1.5 text-[12px] focus:outline-none"
                style={{
                  backgroundColor: 'var(--jin-bg)',
                  borderColor: 'var(--jin-border)',
                  color: 'var(--jin-fg)',
                }}
              >
                <option value="">
                  {es
                    ? `Todos los crates (${workspace?.totalFiles ?? 0})`
                    : `All crates (${workspace?.totalFiles ?? 0})`}
                </option>
                {workspace?.crates.map((c) => (
                  <option key={c.name} value={c.name}>
                    {c.name} ({c.rsFiles} .rs)
                  </option>
                ))}
              </select>
            </div>

            <div className="min-h-0 flex-1 overflow-y-auto p-2 jin-scroll">
              {filtered.length === 0 ? (
                <p className="px-2 py-4 text-[12px]" style={{ color: 'var(--jin-subtle)' }}>
                  {es ? 'Ningún archivo coincide con el filtro.' : 'No files match that filter.'}
                </p>
              ) : (
                filtered.map((f) => {
                  const active = f.path === activePath;
                  return (
                    <button
                      key={f.path}
                      type="button"
                      onClick={() => setActivePath(f.path)}
                      className="flex w-full items-center justify-between gap-2 rounded-md px-2.5 py-1.5 text-left font-mono text-[12px] transition-colors"
                      style={{
                        backgroundColor: active ? 'var(--jin-accent-soft)' : 'transparent',
                        color: active ? 'var(--jin-accent)' : 'var(--jin-muted)',
                      }}
                      title={f.path}
                    >
                      <span className="truncate">{f.path}</span>
                    </button>
                  );
                })
              )}
            </div>
          </div>

          {/* Code reader */}
          <div className="flex min-h-0 min-w-0 flex-1 flex-col" style={{ backgroundColor: 'var(--jin-bg)' }}>
            <div
              className="flex h-10 shrink-0 items-center justify-between gap-4 border-b px-4 font-mono text-[12px]"
              style={{
                borderColor: 'var(--jin-border)',
                color: 'var(--jin-muted)',
              }}
            >
              <div className="flex min-w-0 items-center gap-2">
                <FileCode2 className="h-3.5 w-3.5 shrink-0" />
                <span className="truncate" style={{ color: 'var(--jin-fg)' }}>
                  {activePath || (es ? 'Selecciona un archivo' : 'Select a file')}
                </span>
              </div>
              {fileData && (
                <span className="shrink-0 whitespace-nowrap">
                  {detectFileLanguage(fileData.path)} · {formatBytes(fileData.bytes)}
                </span>
              )}
            </div>

            <div className="min-h-0 flex-1 overflow-auto p-5 jin-scroll">
              {fileLoading ? (
                <p className="font-mono text-[12px]" style={{ color: 'var(--jin-subtle)' }}>
                  {es ? 'Cargando archivo...' : 'Loading file...'}
                </p>
              ) : fileError ? (
                <p className="font-mono text-[12px]" style={{ color: 'var(--jin-err)' }}>
                  {fileError}
                </p>
              ) : (
                <pre
                  className="font-mono text-[12px] leading-6 whitespace-pre"
                  style={{ color: 'var(--jin-fg)' }}
                >
                  {fileData?.content || ''}
                </pre>
              )}
            </div>
          </div>
        </div>
      )}
    </section>
  );
}
