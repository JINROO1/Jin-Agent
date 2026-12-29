import { useState } from 'react';
import { Network, Play, Plus, RefreshCw, Trash2, X } from 'lucide-react';

interface McpManagerModalProps {
  open: boolean;
  onClose: () => void;
  onSubmitPrompt: (prompt: string) => void;
}

export function McpManagerModal({ open, onClose, onSubmitPrompt }: McpManagerModalProps) {
  const [serverName, setServerName] = useState('');
  const [command, setCommand] = useState('');
  const [exposureMode, setExposureMode] = useState<'ModelOnly' | 'Direct' | 'Codemode' | 'Deferred' | 'Hidden'>('ModelOnly');

  if (!open) return null;

  const handleAdd = () => {
    if (!serverName.trim() || !command.trim()) return;
    onSubmitPrompt(`jin mcp add ${serverName.trim()} ${command.trim()} --mode ${exposureMode}`);
    setServerName('');
    setCommand('');
    onClose();
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="MCP Server Manager"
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
            <Network className="h-5 w-5" style={{ color: 'var(--jin-accent)' }} />
            <h2 className="text-[16px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
              MCP Client &amp; Server Manager
            </h2>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Close MCP manager"
            className="rounded-md p-1.5"
            style={{ color: 'var(--jin-muted)' }}
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="p-6 space-y-6">
          <p className="text-[13px] leading-relaxed" style={{ color: 'var(--jin-muted)' }}>
            Register and manage Model Context Protocol (MCP) servers via stdio transport with granular exposure modes.
          </p>

          <div className="space-y-4">
            <div className="space-y-1.5">
              <label className="text-[12px] font-medium" style={{ color: 'var(--jin-subtle)' }}>
                Server Identifier
              </label>
              <input
                type="text"
                value={serverName}
                onChange={(e) => setServerName(e.target.value)}
                placeholder="e.g. filesystem or sqlite-tools"
                className="w-full rounded-lg border p-3 text-[13px] focus:outline-none focus:ring-2"
                style={{
                  backgroundColor: 'var(--jin-bg)',
                  borderColor: 'var(--jin-border)',
                  color: 'var(--jin-fg)',
                }}
              />
            </div>

            <div className="space-y-1.5">
              <label className="text-[12px] font-medium" style={{ color: 'var(--jin-subtle)' }}>
                Command &amp; Args
              </label>
              <input
                type="text"
                value={command}
                onChange={(e) => setCommand(e.target.value)}
                placeholder="e.g. npx -y @modelcontextprotocol/server-filesystem /path"
                className="w-full rounded-lg border p-3 text-[13px] focus:outline-none focus:ring-2"
                style={{
                  backgroundColor: 'var(--jin-bg)',
                  borderColor: 'var(--jin-border)',
                  color: 'var(--jin-fg)',
                }}
              />
            </div>

            <div className="space-y-1.5">
              <label className="text-[12px] font-medium" style={{ color: 'var(--jin-subtle)' }}>
                Exposure Mode
              </label>
              <select
                value={exposureMode}
                onChange={(e) => setExposureMode(e.target.value as any)}
                className="w-full rounded-lg border p-3 text-[13px] focus:outline-none focus:ring-2"
                style={{
                  backgroundColor: 'var(--jin-bg)',
                  borderColor: 'var(--jin-border)',
                  color: 'var(--jin-fg)',
                }}
              >
                <option value="ModelOnly">ModelOnly — Exposed to LLM tools only</option>
                <option value="Direct">Direct — Available directly</option>
                <option value="Codemode">Codemode — Executed via JavaScript sandboxed engine</option>
                <option value="Deferred">Deferred — Lazy loaded on demand</option>
                <option value="Hidden">Hidden — Background integration</option>
              </select>
            </div>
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
              onClick={handleAdd}
              disabled={!serverName.trim() || !command.trim()}
              className="flex items-center gap-2 rounded-lg px-4 py-2 text-[13px] font-semibold transition-opacity disabled:opacity-50"
              style={{
                backgroundColor: 'var(--jin-accent)',
                color: '#070a0f',
              }}
            >
              <Plus className="h-4 w-4" />
              <span>Register MCP Server</span>
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
