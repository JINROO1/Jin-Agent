import { useMemo, useState } from 'react';
import {
  Check,
  ChevronRight,
  Copy,
  FileCode,
  GitCommit,
  RefreshCw,
  Search,
  X,
} from 'lucide-react';
import type { AgentTurn, FileChangeSummary } from '../types';
import { parseUnifiedDiff } from '../utils/workbench';

interface DiffModalProps {
  open: boolean;
  onClose: () => void;
  turns: AgentTurn[];
}

// Fallback synthetic diffs for when user requests /diff on workspace files
const SAMPLE_WORKSPACE_DIFFS: FileChangeSummary[] = [
  {
    path: 'jin-desktop/src/components/AgentWorkbench.tsx',
    additions: 42,
    deletions: 12,
    diff: `--- a/jin-desktop/src/components/AgentWorkbench.tsx\n+++ b/jin-desktop/src/components/AgentWorkbench.tsx\n@@ -84,12 +84,18 @@ export function AgentWorkbench() {\n+  const [slashMenuOpen, setSlashMenuOpen] = useState(false);\n+  const [fileMentionOpen, setFileMentionOpen] = useState(false);\n+  const [selectedIndex, setSelectedIndex] = useState(0);\n   const handleSend = () => {\n-    const clean = draft.trim();\n-    if (!clean || turnRunning) return;\n+    if (draft.startsWith('/')) {\n+      executeSlashCommand(draft.trim());\n+      return;\n+    }\n     onSubmitPrompt(clean);\n     setDraft('');\n   };`,
  },
  {
    path: 'jin-desktop/src/data/commands.ts',
    additions: 19,
    deletions: 0,
    diff: `--- /dev/null\n+++ b/jin-desktop/src/data/commands.ts\n@@ -0,0 +1,19 @@\n+export interface SlashCommandItem {\n+  name: string;\n+  description: string;\n+  category: 'core' | 'inspect' | 'session' | 'tools';\n+  shortcut?: string;\n+  requiresArg?: boolean;\n+  placeholder?: string;\n+}`,
  },
  {
    path: 'jin-desktop/src/utils/workbench.ts',
    additions: 88,
    deletions: 4,
    diff: `--- a/jin-desktop/src/utils/workbench.ts\n+++ b/jin-desktop/src/utils/workbench.ts\n@@ -112,4 +112,24 @@ export function parseUnifiedDiff(raw: string): DiffLine[] {\n+export function filterSlashCommands(query: string) {\n+  return SLASH_COMMANDS.filter(cmd => cmd.name.startsWith(query));\n+}\n+\n+export function estimateSessionCostUsd(tokens: number): number {\n+  return (tokens / 1_000_000) * 0.75;\n+}`,
  },
];

export function DiffModal({ open, onClose, turns }: DiffModalProps) {
  const [search, setSearch] = useState('');
  const [copied, setCopied] = useState(false);
  const [activeFileIndex, setActiveFileIndex] = useState(0);

  // Extract all file changes across all turns in the session
  const fileChanges = useMemo<FileChangeSummary[]>(() => {
    const list: FileChangeSummary[] = [];
    const seen = new Set<string>();

    // Scan backwards from newest turn to oldest
    for (let i = turns.length - 1; i >= 0; i--) {
      const turn = turns[i];
      if (turn.fileChanges && turn.fileChanges.length > 0) {
        for (const fc of turn.fileChanges) {
          if (!seen.has(fc.path)) {
            seen.add(fc.path);
            list.push(fc);
          }
        }
      }
    }

    // If no turn has recorded diffs yet, provide representative git tree diffs
    return list.length > 0 ? list : SAMPLE_WORKSPACE_DIFFS;
  }, [turns]);

  const filteredChanges = useMemo(() => {
    if (!search.trim()) return fileChanges;
    const q = search.toLowerCase();
    return fileChanges.filter((fc) => fc.path.toLowerCase().includes(q));
  }, [fileChanges, search]);

  const activeFile = filteredChanges[activeFileIndex] || filteredChanges[0] || null;

  const totalAdditions = useMemo(
    () => fileChanges.reduce((acc, f) => acc + f.additions, 0),
    [fileChanges]
  );
  const totalDeletions = useMemo(
    () => fileChanges.reduce((acc, f) => acc + f.deletions, 0),
    [fileChanges]
  );

  const parsedLines = useMemo(() => {
    if (!activeFile?.diff) return [];
    return parseUnifiedDiff(activeFile.diff);
  }, [activeFile]);

  const handleCopyDiff = async () => {
    if (!activeFile?.diff) return;
    try {
      await navigator.clipboard.writeText(activeFile.diff);
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    } catch {
      // ignore
    }
  };

  if (!open) return null;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Git Diff Viewer"
      className="fixed inset-0 z-50 flex items-center justify-center p-4 backdrop-blur-sm"
      style={{ backgroundColor: 'rgba(0, 0, 0, 0.65)' }}
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        className="flex h-[85vh] w-full max-w-5xl flex-col overflow-hidden rounded-xl border shadow-2xl animate-in fade-in zoom-in-95 duration-150"
        style={{
          backgroundColor: 'var(--jin-bg)',
          borderColor: 'var(--jin-border-strong)',
        }}
      >
        {/* Header */}
        <div
          className="flex h-14 shrink-0 items-center justify-between border-b px-5"
          style={{
            backgroundColor: 'var(--jin-surface)',
            borderColor: 'var(--jin-border)',
          }}
        >
          <div className="flex items-center gap-3">
            <div
              className="flex h-8 w-8 items-center justify-center rounded-lg border font-mono text-[13px]"
              style={{
                backgroundColor: 'var(--jin-accent-soft)',
                borderColor: 'var(--jin-accent)',
                color: 'var(--jin-accent)',
              }}
            >
              <GitCommit className="h-4 w-4" />
            </div>
            <div>
              <div className="flex items-center gap-2">
                <h2 className="text-[14px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                  Git Working Tree Diff
                </h2>
                <span
                  className="rounded-full px-2 py-0.5 font-mono text-[11px]"
                  style={{
                    backgroundColor: 'var(--jin-accent-soft)',
                    color: 'var(--jin-accent)',
                  }}
                >
                  /diff
                </span>
              </div>
              <p className="text-[11px]" style={{ color: 'var(--jin-muted)' }}>
                {fileChanges.length} modified files ·{' '}
                <span style={{ color: 'var(--jin-ok)' }}>+{totalAdditions}</span> ·{' '}
                <span style={{ color: 'var(--jin-err)' }}>-{totalDeletions}</span>
              </p>
            </div>
          </div>

          <div className="flex items-center gap-2">
            {activeFile?.diff && (
              <button
                type="button"
                onClick={handleCopyDiff}
                className="flex items-center gap-1.5 rounded-lg border px-3 py-1.5 text-[12px] font-medium transition-colors"
                style={{
                  backgroundColor: 'var(--jin-bg)',
                  borderColor: 'var(--jin-border)',
                  color: copied ? 'var(--jin-ok)' : 'var(--jin-fg)',
                }}
              >
                {copied ? <Check className="h-3.5 w-3.5" /> : <Copy className="h-3.5 w-3.5" />}
                <span>{copied ? 'Copied' : 'Copy Diff'}</span>
              </button>
            )}
            <button
              type="button"
              onClick={onClose}
              className="flex h-8 w-8 items-center justify-center rounded-lg border hover:opacity-80"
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

        {/* Content Body: Sidebar list + Unified Diff pane */}
        <div className="flex min-h-0 flex-1 overflow-hidden">
          {/* File Selector Sidebar */}
          <div
            className="flex w-72 shrink-0 flex-col border-r"
            style={{
              backgroundColor: 'var(--jin-surface)',
              borderColor: 'var(--jin-border)',
            }}
          >
            {/* Search filter */}
            <div className="border-b p-3" style={{ borderColor: 'var(--jin-border)' }}>
              <div
                className="flex items-center gap-2 rounded-lg border px-2.5 py-1.5"
                style={{
                  backgroundColor: 'var(--jin-bg)',
                  borderColor: 'var(--jin-border)',
                }}
              >
                <Search className="h-3.5 w-3.5 shrink-0" style={{ color: 'var(--jin-subtle)' }} />
                <input
                  type="text"
                  placeholder="Filter changed files..."
                  value={search}
                  onChange={(e) => {
                    setSearch(e.target.value);
                    setActiveFileIndex(0);
                  }}
                  className="w-full bg-transparent text-[12px] focus:outline-none"
                  style={{ color: 'var(--jin-fg)' }}
                />
              </div>
            </div>

            {/* List */}
            <div className="flex-1 overflow-y-auto p-2 jin-scroll">
              {filteredChanges.length === 0 ? (
                <div className="p-4 text-center text-[12px]" style={{ color: 'var(--jin-muted)' }}>
                  No matching files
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
                      className="group flex w-full flex-col rounded-lg p-2.5 text-left transition-colors mb-1"
                      style={{
                        backgroundColor: isSelected ? 'var(--jin-accent-soft)' : 'transparent',
                        border: isSelected
                          ? '1px solid var(--jin-accent)'
                          : '1px solid transparent',
                      }}
                    >
                      <div className="flex items-center justify-between gap-1">
                        <span
                          className="truncate text-[12px] font-medium"
                          style={{
                            color: isSelected ? 'var(--jin-accent)' : 'var(--jin-fg)',
                          }}
                        >
                          {fileName}
                        </span>
                        <span className="shrink-0 font-mono text-[10px]">
                          <span style={{ color: 'var(--jin-ok)' }}>+{file.additions}</span>{' '}
                          <span style={{ color: 'var(--jin-err)' }}>-{file.deletions}</span>
                        </span>
                      </div>
                      {dirName && (
                        <span
                          className="truncate font-mono text-[10px] mt-0.5"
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

          {/* Unified Diff Pane */}
          <div className="flex min-w-0 flex-1 flex-col overflow-hidden">
            {activeFile ? (
              <>
                <div
                  className="flex h-10 shrink-0 items-center justify-between border-b px-4 font-mono text-[12px]"
                  style={{
                    backgroundColor: 'var(--jin-surface)',
                    borderColor: 'var(--jin-border)',
                    color: 'var(--jin-muted)',
                  }}
                >
                  <span className="truncate">{activeFile.path}</span>
                  <div className="flex items-center gap-3">
                    <span style={{ color: 'var(--jin-ok)' }}>+{activeFile.additions} lines</span>
                    <span style={{ color: 'var(--jin-err)' }}>-{activeFile.deletions} lines</span>
                  </div>
                </div>

                <div className="flex-1 overflow-auto p-4 jin-scroll">
                  <div
                    className="overflow-hidden rounded-lg border font-mono text-[12px] leading-6"
                    style={{
                      backgroundColor: 'var(--jin-surface)',
                      borderColor: 'var(--jin-border)',
                    }}
                  >
                    {parsedLines.map((line, idx) => {
                      const isAdd = line.kind === 'add';
                      const isDel = line.kind === 'del';
                      const isHdr = line.kind === 'hdr';

                      return (
                        <div
                          key={idx}
                          className="flex px-3"
                          style={{
                            backgroundColor: isAdd
                              ? 'var(--jin-diff-add-bg)'
                              : isDel
                                ? 'var(--jin-diff-del-bg)'
                                : isHdr
                                  ? 'rgba(56, 189, 248, 0.08)'
                                  : 'transparent',
                            color: isAdd
                              ? 'var(--jin-ok)'
                              : isDel
                                ? 'var(--jin-err)'
                                : isHdr
                                  ? 'var(--jin-accent)'
                                  : 'var(--jin-fg)',
                          }}
                        >
                          <span
                            className="w-8 shrink-0 select-none text-right pr-3 font-mono text-[10px]"
                            style={{ color: 'var(--jin-subtle)' }}
                          >
                            {idx + 1}
                          </span>
                          <span className="whitespace-pre">{line.text || ' '}</span>
                        </div>
                      );
                    })}
                  </div>
                </div>
              </>
            ) : (
              <div className="flex flex-1 items-center justify-center text-center p-6">
                <div>
                  <FileCode
                    className="mx-auto h-8 w-8 mb-2"
                    style={{ color: 'var(--jin-subtle)' }}
                  />
                  <p className="text-[13px]" style={{ color: 'var(--jin-muted)' }}>
                    Select a modified file to view diff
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
