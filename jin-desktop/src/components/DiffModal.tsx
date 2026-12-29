import { useCallback, useEffect, useMemo, useState } from 'react';
import {
  AlertTriangle,
  Check,
  Copy,
  FileCode,
  GitCommit,
  RefreshCw,
  RotateCcw,
  Search,
  Sparkles,
  X,
} from 'lucide-react';
import type { AgentTurn, FileChangeSummary } from '../types';
import { fetchGitDiff, revertGitFile } from '../utils/bridge';
import type { Language } from '../utils/i18n';
import { parseUnifiedDiff } from '../utils/workbench';

interface DiffModalProps {
  open: boolean;
  onClose: () => void;
  turns: AgentTurn[];
  connected: boolean;
  initialFilePath?: string | null;
  onResolveConflicts?: (files: string[]) => void;
  onReverted?: () => void;
  language?: Language;
}

export function DiffModal({
  open,
  onClose,
  turns,
  connected,
  initialFilePath,
  onResolveConflicts,
  onReverted,
  language = 'en',
}: DiffModalProps) {
  const es = language === 'es';
  const [search, setSearch] = useState('');
  const [copied, setCopied] = useState(false);
  const [activeFileIndex, setActiveFileIndex] = useState(0);
  const [gitFiles, setGitFiles] = useState<FileChangeSummary[]>([]);
  const [conflicts, setConflicts] = useState<string[]>([]);
  const [gitBranch, setGitBranch] = useState<string>('');
  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [confirmRevertPath, setConfirmRevertPath] = useState<string | null>(null);
  const [reverting, setReverting] = useState(false);

  const loadDiff = useCallback(async () => {
    if (!connected) {
      setGitFiles([]);
      setConflicts([]);
      setGitBranch('');
      setStatusMessage(
        es
          ? 'Puente Rust sin conexión. Mostrando ediciones registradas en esta sesión.'
          : 'Rust bridge offline. Showing session edits recorded in this view.',
      );
      return;
    }
    setLoading(true);
    setStatusMessage(null);
    setConfirmRevertPath(null);
    try {
      const res = await fetchGitDiff();
      setGitBranch(res.branch);
      setConflicts(res.conflicts ?? []);
      if (res.available) {
        setGitFiles(
          res.files.map((f) => ({
            path: f.path,
            additions: f.additions,
            deletions: f.deletions,
            diff: f.diff,
          })),
        );
        if (res.files.length === 0 && (res.conflicts?.length ?? 0) === 0) {
          setStatusMessage(
            es
              ? 'Árbol de trabajo limpio (sin cambios de Git sin confirmar).'
              : 'Working tree is clean (no uncommitted Git changes).',
          );
        }
      } else {
        setGitFiles([]);
        setStatusMessage(
          res.message || (es ? 'Repositorio Git no detectado.' : 'Git repository not detected.'),
        );
      }
    } catch (err) {
      setGitFiles([]);
      setConflicts([]);
      setStatusMessage(
        err instanceof Error
          ? err.message
          : es
            ? 'No se pudo cargar el diff de Git.'
            : 'Unable to load Git diff.',
      );
    } finally {
      setLoading(false);
    }
  }, [connected, es]);

  useEffect(() => {
    if (open) {
      void loadDiff();
    }
  }, [open, loadDiff]);

  const handleRevertFile = async (path: string) => {
    if (!connected || reverting) return;
    setReverting(true);
    try {
      const res = await revertGitFile(path);
      setGitBranch(res.branch);
      setConflicts(res.conflicts ?? []);
      setGitFiles(
        res.files.map((f) => ({
          path: f.path,
          additions: f.additions,
          deletions: f.deletions,
          diff: f.diff,
        })),
      );
      setConfirmRevertPath(null);
      setActiveFileIndex(0);
      if (res.files.length === 0) {
        setStatusMessage(
          es
            ? `Archivo ${path} revertido. Árbol de trabajo limpio.`
            : `Reverted ${path}. Working tree is clean.`,
        );
      }
      onReverted?.();
    } catch (err) {
      setStatusMessage(err instanceof Error ? err.message : String(err));
    } finally {
      setReverting(false);
    }
  };

  const sessionChanges = useMemo<FileChangeSummary[]>(() => {
    const list: FileChangeSummary[] = [];
    const seen = new Set<string>();
    for (let i = turns.length - 1; i >= 0; i--) {
      const turn = turns[i];
      if (turn.fileChanges) {
        for (const fc of turn.fileChanges) {
          if (!seen.has(fc.path)) {
            seen.add(fc.path);
            list.push(fc);
          }
        }
      }
    }
    return list;
  }, [turns]);

  const allChanges = useMemo(() => {
    if (gitFiles.length > 0) return gitFiles;
    return sessionChanges;
  }, [gitFiles, sessionChanges]);

  useEffect(() => {
    if (open && initialFilePath) {
      const idx = allChanges.findIndex((f) => f.path === initialFilePath);
      if (idx >= 0) setActiveFileIndex(idx);
    }
  }, [open, initialFilePath, allChanges]);

  const filteredChanges = useMemo(() => {
    if (!search.trim()) return allChanges;
    const q = search.toLowerCase();
    return allChanges.filter((fc) => fc.path.toLowerCase().includes(q));
  }, [allChanges, search]);

  const activeFile = filteredChanges[activeFileIndex] || filteredChanges[0] || null;
  const totalAdditions = useMemo(() => allChanges.reduce((acc, f) => acc + f.additions, 0), [allChanges]);
  const totalDeletions = useMemo(() => allChanges.reduce((acc, f) => acc + f.deletions, 0), [allChanges]);
  const parsedLines = useMemo(() => (activeFile?.diff ? parseUnifiedDiff(activeFile.diff) : []), [activeFile]);

  const handleCopyDiff = async () => {
    if (!activeFile?.diff) return;
    try {
      await navigator.clipboard.writeText(activeFile.diff);
      setCopied(true);
      setTimeout(() => setCopied(false), 1800);
    } catch {
      // clipboard unavailable
    }
  };

  if (!open) return null;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Git Diff Viewer"
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 p-4"
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        className="flex h-[85vh] w-full max-w-5xl flex-col overflow-hidden rounded-xl border shadow-2xl"
        style={{ backgroundColor: 'var(--jin-bg)', borderColor: 'var(--jin-border-strong)' }}
      >
        <div
          className="flex h-14 shrink-0 items-center justify-between gap-3 border-b px-5"
          style={{ backgroundColor: 'var(--jin-surface)', borderColor: 'var(--jin-border)' }}
        >
          <div className="flex min-w-0 items-center gap-3">
            <GitCommit className="h-4 w-4 shrink-0" style={{ color: 'var(--jin-accent)' }} />
            <div className="min-w-0">
              <div className="flex items-center gap-2">
                <h2 className="truncate text-[14px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                  {es ? 'Diff del árbol de trabajo' : 'Working Tree Diff'}
                </h2>
                {gitBranch && (
                  <span className="font-mono text-[12px]" style={{ color: 'var(--jin-muted)' }}>
                    {gitBranch}
                  </span>
                )}
              </div>
              <p className="font-mono text-[11px]" style={{ color: 'var(--jin-muted)' }}>
                {allChanges.length} {es ? 'archivos' : 'files'} ·{' '}
                <span style={{ color: 'var(--jin-ok)' }}>+{totalAdditions}</span> ·{' '}
                <span style={{ color: 'var(--jin-err)' }}>-{totalDeletions}</span>
              </p>
            </div>
          </div>

          <div className="flex shrink-0 items-center gap-2">
            <button
              type="button"
              onClick={() => void loadDiff()}
              disabled={loading}
              aria-label={es ? 'Actualizar diff de Git' : 'Refresh git diff'}
              className="flex items-center gap-1.5 rounded-lg border px-2.5 py-1.5 text-[12px] font-medium whitespace-nowrap disabled:opacity-50"
              style={{
                backgroundColor: 'var(--jin-bg)',
                borderColor: 'var(--jin-border)',
                color: 'var(--jin-fg)',
              }}
            >
              <RefreshCw className={`h-3.5 w-3.5 ${loading ? 'animate-spin' : ''}`} />
              <span>{es ? 'Actualizar' : 'Refresh'}</span>
            </button>
            {activeFile?.diff && (
              <button
                type="button"
                onClick={handleCopyDiff}
                className="flex items-center gap-1.5 rounded-lg border px-2.5 py-1.5 text-[12px] font-medium whitespace-nowrap"
                style={{
                  backgroundColor: 'var(--jin-bg)',
                  borderColor: 'var(--jin-border)',
                  color: copied ? 'var(--jin-ok)' : 'var(--jin-fg)',
                }}
              >
                {copied ? <Check className="h-3.5 w-3.5" /> : <Copy className="h-3.5 w-3.5" />}
                <span>{copied ? (es ? 'Copiado' : 'Copied') : es ? 'Copiar' : 'Copy'}</span>
              </button>
            )}
            <button
              type="button"
              onClick={onClose}
              aria-label={es ? 'Cerrar visor de diff' : 'Close diff viewer'}
              className="flex h-8 w-8 items-center justify-center rounded-lg border"
              style={{
                backgroundColor: 'var(--jin-bg)',
                borderColor: 'var(--jin-border)',
                color: 'var(--jin-muted)',
              }}
            >
              <X className="h-4 w-4" />
            </button>
          </div>
        </div>

        {conflicts.length > 0 && (
          <div
            className="flex shrink-0 flex-wrap items-center justify-between gap-3 border-b px-5 py-2.5 text-[12px]"
            style={{
              backgroundColor: 'var(--jin-surface)',
              borderColor: 'var(--jin-warn)',
              color: 'var(--jin-warn)',
            }}
          >
            <div className="flex min-w-0 items-center gap-2">
              <AlertTriangle className="h-4 w-4 shrink-0" />
              <span className="truncate font-medium">
                {es
                  ? `${conflicts.length} conflicto(s) de fusión: ${conflicts.join(', ')}`
                  : `${conflicts.length} merge conflict(s): ${conflicts.join(', ')}`}
              </span>
            </div>
            {onResolveConflicts && (
              <button
                type="button"
                onClick={() => {
                  onResolveConflicts(conflicts);
                  onClose();
                }}
                className="flex shrink-0 items-center gap-1.5 rounded-md px-3 py-1 text-[11.5px] font-semibold whitespace-nowrap"
                style={{ backgroundColor: 'var(--jin-accent)', color: 'var(--jin-accent-fg)' }}
              >
                <Sparkles className="h-3.5 w-3.5" />
                <span>{es ? 'Resolver con Jin' : 'Resolve with Jin'}</span>
              </button>
            )}
          </div>
        )}

        <div className="flex min-h-0 flex-1 flex-col overflow-hidden md:flex-row">
          <div
            className="flex w-full shrink-0 flex-col border-b md:w-72 md:border-b-0 md:border-r"
            style={{ backgroundColor: 'var(--jin-surface)', borderColor: 'var(--jin-border)' }}
          >
            <div className="border-b p-3" style={{ borderColor: 'var(--jin-border)' }}>
              <div
                className="flex items-center gap-2 rounded-lg border px-2.5 py-1.5"
                style={{ backgroundColor: 'var(--jin-bg)', borderColor: 'var(--jin-border)' }}
              >
                <Search className="h-3.5 w-3.5 shrink-0" style={{ color: 'var(--jin-subtle)' }} />
                <input
                  type="text"
                  placeholder={es ? 'Filtrar archivos modificados...' : 'Filter changed files...'}
                  value={search}
                  onChange={(e) => {
                    setSearch(e.target.value);
                    setActiveFileIndex(0);
                  }}
                  className="w-full bg-transparent text-[12px] outline-none"
                  style={{ color: 'var(--jin-fg)' }}
                />
              </div>
            </div>

            <div className="max-h-40 flex-1 overflow-y-auto p-2 jin-scroll md:max-h-none">
              {filteredChanges.length === 0 ? (
                <div className="p-4 text-center text-[12px]" style={{ color: 'var(--jin-muted)' }}>
                  {es ? 'Sin archivos modificados' : 'No changed files'}
                </div>
              ) : (
                filteredChanges.map((file, idx) => {
                  const isSelected = file.path === activeFile?.path;
                  const parts = file.path.split('/');
                  const fileName = parts.pop() || file.path;
                  const dirName = parts.join('/');
                  return (
                    <button
                      key={file.path}
                      type="button"
                      onClick={() => setActiveFileIndex(idx)}
                      className="mb-1 flex w-full flex-col rounded-lg border p-2.5 text-left transition-colors"
                      style={{
                        backgroundColor: isSelected ? 'var(--jin-accent-soft)' : 'transparent',
                        borderColor: isSelected ? 'var(--jin-accent)' : 'transparent',
                      }}
                    >
                      <div className="flex items-center justify-between gap-1">
                        <span
                          className="truncate text-[12px] font-medium"
                          style={{ color: isSelected ? 'var(--jin-accent)' : 'var(--jin-fg)' }}
                        >
                          {fileName}
                        </span>
                        <span className="shrink-0 font-mono text-[11px]">
                          <span style={{ color: 'var(--jin-ok)' }}>+{file.additions}</span>{' '}
                          <span style={{ color: 'var(--jin-err)' }}>-{file.deletions}</span>
                        </span>
                      </div>
                      {dirName && (
                        <span
                          className="mt-0.5 truncate font-mono text-[11px]"
                          style={{ color: 'var(--jin-subtle)' }}
                        >
                          {dirName}
                        </span>
                      )}
                    </button>
                  );
                })
              )}
            </div>
          </div>

          <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
            {activeFile ? (
              <>
                <div
                  className="flex h-10 shrink-0 items-center justify-between gap-3 border-b px-4 font-mono text-[12px]"
                  style={{
                    backgroundColor: 'var(--jin-surface)',
                    borderColor: 'var(--jin-border)',
                    color: 'var(--jin-muted)',
                  }}
                >
                  <span className="truncate">{activeFile.path}</span>
                  <div className="flex shrink-0 items-center gap-2.5">
                    <span style={{ color: 'var(--jin-ok)' }}>+{activeFile.additions}</span>
                    <span style={{ color: 'var(--jin-err)' }}>-{activeFile.deletions}</span>
                    {connected && gitFiles.some((f) => f.path === activeFile.path) && (
                      confirmRevertPath === activeFile.path ? (
                        <div className="flex items-center gap-1.5">
                          <button
                            type="button"
                            disabled={reverting}
                            onClick={() => void handleRevertFile(activeFile.path)}
                            className="rounded border px-2 py-0.5 text-[11px] font-semibold whitespace-nowrap disabled:opacity-40"
                            style={{ borderColor: 'var(--jin-err)', color: 'var(--jin-err)' }}
                          >
                            {reverting ? '...' : es ? 'Confirmar' : 'Confirm'}
                          </button>
                          <button
                            type="button"
                            disabled={reverting}
                            onClick={() => setConfirmRevertPath(null)}
                            className="rounded border px-2 py-0.5 text-[11px] whitespace-nowrap"
                            style={{ borderColor: 'var(--jin-border)', color: 'var(--jin-muted)' }}
                          >
                            {es ? 'Cancelar' : 'Cancel'}
                          </button>
                        </div>
                      ) : (
                        <button
                          type="button"
                          onClick={() => setConfirmRevertPath(activeFile.path)}
                          className="flex items-center gap-1 rounded border px-2 py-0.5 text-[11px] font-medium whitespace-nowrap"
                          style={{ borderColor: 'var(--jin-border)', color: 'var(--jin-fg)' }}
                        >
                          <RotateCcw className="h-3 w-3" />
                          <span>{es ? 'Revertir' : 'Revert'}</span>
                        </button>
                      )
                    )}
                  </div>
                </div>
                <div className="flex-1 overflow-auto p-4 jin-scroll">
                  <div
                    className="overflow-hidden rounded-lg border font-mono text-[12px] leading-6"
                    style={{ backgroundColor: 'var(--jin-surface)', borderColor: 'var(--jin-border)' }}
                  >
                    {parsedLines.map((line, idx) => (
                      <div
                        key={idx}
                        className="flex px-3"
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
                                  : 'var(--jin-fg)',
                        }}
                      >
                        <span
                          className="w-9 shrink-0 select-none pr-3 text-right text-[11px]"
                          style={{ color: 'var(--jin-subtle)' }}
                        >
                          {idx + 1}
                        </span>
                        <span className="whitespace-pre">{line.text || ' '}</span>
                      </div>
                    ))}
                  </div>
                </div>
              </>
            ) : (
              <div className="flex flex-1 items-center justify-center p-6 text-center">
                <div className="max-w-sm">
                  <FileCode className="mx-auto mb-2.5 h-8 w-8" style={{ color: 'var(--jin-subtle)' }} />
                  <p className="text-[13px] font-medium" style={{ color: 'var(--jin-fg)' }}>
                    {statusMessage || (es ? 'No hay diffs para mostrar' : 'No diffs to display')}
                  </p>
                  <p className="mt-1 text-[12px]" style={{ color: 'var(--jin-muted)' }}>
                    {es
                      ? 'Las ediciones del agente o los cambios de Git sin confirmar aparecen aquí automáticamente.'
                      : 'Edits made by the agent or uncommitted Git changes appear here automatically.'}
                  </p>
                </div>
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
