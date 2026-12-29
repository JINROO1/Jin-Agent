import { useState } from 'react';
import { Bot, CheckCircle2, Cpu, GitBranch, Play, Plus, RefreshCw, Shield, Trash2, X } from 'lucide-react';
import type { DesktopConfigView } from '../types';

interface SubagentManagerModalProps {
  open: boolean;
  onClose: () => void;
  config: DesktopConfigView | null;
  onSubmitPrompt: (prompt: string) => void;
}

export function SubagentManagerModal({ open, onClose, config, onSubmitPrompt }: SubagentManagerModalProps) {
  const [agentPrompt, setAgentPrompt] = useState('');
  const [selectedSubagent, setSelectedSubagent] = useState<'reviewer' | 'tester' | 'security' | 'coder'>('reviewer');

  if (!open) return null;

  const handleSpawn = () => {
    if (!agentPrompt.trim()) return;
    onSubmitPrompt(`/agent sub ${selectedSubagent} ${agentPrompt.trim()}`);
    setAgentPrompt('');
    onClose();
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Subagent Manager"
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/80 p-6"
      onClick={onClose}
    >
      <div
        className="w-full max-w-xl overflow-hidden rounded-xl border shadow-2xl"
        style={{
          backgroundColor: 'var(--jin-surface)',
          borderColor: 'var(--jin-border-strong)',
        }}
        onClick={(e) => e.stopPropagation()}
      >
        <div
          className="flex items-center justify-between border-b px-5 py-4"
          style={{ borderColor: 'var(--jin-border)' }}
        >
          <div className="flex items-center gap-2">
            <Cpu className="h-5 w-5" style={{ color: 'var(--jin-accent)' }} />
            <h2 className="text-[16px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
              Subagent Orchestration &amp; Profiles
            </h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close subagent manager"
            className="rounded-md p-1.5"
            style={{ color: 'var(--jin-muted)' }}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="p-6 space-y-6">
          <p className="text-[13px] leading-relaxed" style={{ color: 'var(--jin-muted)' }}>
            Spawn specialized background subagents with dedicated tool budgets and sandboxed execution profiles to assist your primary agent.
          </p>

          <div className="grid grid-cols-2 gap-3">
            {[
              { id: 'reviewer', name: 'reviewer', desc: 'Code review, grep, and structural checks' },
              { id: 'tester', name: 'tester', desc: 'Unit tests and test coverage verification' },
              { id: 'security', name: 'security', desc: 'Capability gate and vulnerability scan' },
              { id: 'coder', name: 'coder', desc: 'Multi-file implementation and refactoring' },
            ].map((sub) => {
              const active = selectedSubagent === sub.id;
              return (
                <button
                  key={sub.id}
                  type="button"
                  onClick={() => setSelectedSubagent(sub.id as any)}
                  className="rounded-lg border p-3 text-left transition-colors"
                  style={{
                    backgroundColor: active ? 'var(--jin-accent-soft)' : 'var(--jin-surface-elevated)',
                    borderColor: active ? 'var(--jin-accent)' : 'var(--jin-border)',
                  }}
                >
                  <div className="text-[13px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
                    {sub.name}
                  </div>
                  <div className="mt-1 text-[11px] leading-snug" style={{ color: 'var(--jin-muted)' }}>
                    {sub.desc}
                  </div>
                </button>
              );
            })}
          </div>

          <div className="space-y-2">
            <label className="text-[12px] font-medium" style={{ color: 'var(--jin-subtle)' }}>
              Subagent Prompt / Task Instruction
            </label>
            <textarea
              value={agentPrompt}
              onChange={(e) => setAgentPrompt(e.target.value)}
              placeholder="e.g. Audit all workspace files for path traversal and verify tests pass..."
              rows={3}
              className="w-full rounded-lg border p-3 text-[13px] focus:outline-none focus:ring-2"
              style={{
                backgroundColor: 'var(--jin-bg)',
                borderColor: 'var(--jin-border)',
                color: 'var(--jin-fg)',
              }}
            />
          </div>

          <div className="flex items-center justify-end gap-3 pt-2">
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg border px-4 py-2 text-[13px] font-medium transition-colors"
              style={{
                borderColor: 'var(--jin-border)',
                color: 'var(--jin-muted)',
                backgroundColor: 'transparent',
              }}
            >
              Cancel
            </button>
            <button
              type="button"
              onClick={handleSpawn}
              disabled={!agentPrompt.trim()}
              className="flex items-center gap-2 rounded-lg px-4 py-2 text-[13px] font-semibold transition-opacity disabled:opacity-50"
              style={{
                backgroundColor: 'var(--jin-accent)',
                color: '#070a0f',
              }}
            >
              <Play className="h-4 w-4 fill-current" />
              <span>Spawn Subagent</span>
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
