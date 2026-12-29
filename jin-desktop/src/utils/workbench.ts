import type {
  DiffLine,
  ExtensionSummary,
  ImageAttachmentPayload,
  PreviewDevice,
  WorkspaceFileEntry,
} from '../types';
import { SLASH_COMMANDS, type SlashCommand } from '../data/commands';

export interface PreviewValidationResult {
  ok: boolean;
  url?: string;
  error?: string;
}

const LOCAL_HOSTS = new Set(['localhost', '127.0.0.1', '[::1]']);

/**
 * Validates a URL for Live Preview. Blocks dangerous schemes and metadata endpoints;
 * defaults to loopback dev servers unless remote HTTPS is explicitly enabled.
 */
export function validatePreviewUrl(
  raw: string,
  allowRemoteHttps = false,
): PreviewValidationResult {
  const trimmed = raw.trim();
  if (!trimmed) {
    return { ok: false, error: 'Enter a local dev server URL (e.g. http://localhost:5173).' };
  }
  const lower = trimmed.toLowerCase();
  if (!lower.startsWith('http://') && !lower.startsWith('https://')) {
    return { ok: false, error: 'Only http:// and https:// URLs are allowed.' };
  }
  if (lower.includes('169.254.169.254') || lower.includes('metadata.google.internal')) {
    return { ok: false, error: 'Link-local metadata endpoints are blocked.' };
  }
  let parsed: URL;
  try {
    parsed = new URL(trimmed);
  } catch {
    return { ok: false, error: 'Malformed URL.' };
  }
  const host = parsed.hostname.toLowerCase();
  const isLocal = LOCAL_HOSTS.has(host);
  if (!isLocal && !(allowRemoteHttps && parsed.protocol === 'https:')) {
    return {
      ok: false,
      error: 'Defaults to localhost/127.0.0.1. Enable remote HTTPS to preview external URLs.',
    };
  }
  return { ok: true, url: parsed.toString() };
}

/**
 * Returns the target width preset (in px) for the preview viewport frame.
 */
export function getPreviewDeviceWidth(device: PreviewDevice): number | null {
  switch (device) {
    case 'mobile':
      return 390;
    case 'tablet':
      return 768;
    case 'desktop':
    default:
      return null;
  }
}

/**
 * Formats byte counts with crisp, tabular-friendly units.
 */
export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  if (bytes < 1024) return `${Math.round(bytes)} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${kb.toFixed(kb >= 10 ? 0 : 1)} KB`;
  return `${(kb / 1024).toFixed(2)} MB`;
}

/**
 * Filters workspace files by crate prefix and case-insensitive substring query.
 */
export function filterWorkspaceFiles(
  files: WorkspaceFileEntry[],
  crateFilter: string,
  query: string,
): WorkspaceFileEntry[] {
  const q = query.trim().toLowerCase();
  const prefix = crateFilter ? `${crateFilter}/` : '';
  return files.filter((entry) => {
    if (prefix && !entry.path.startsWith(prefix)) return false;
    if (q && !entry.path.toLowerCase().includes(q)) return false;
    return true;
  });
}

/**
 * Parses a unified diff string into structured lines for clean rendering.
 */
export function parseUnifiedDiff(diff: string): DiffLine[] {
  return diff
    .replace(/\r\n/g, '\n')
    .split('\n')
    .map((text) => {
      if (text.startsWith('@@') || text.startsWith('--- ') || text.startsWith('+++ ')) {
        return { kind: 'hdr', text };
      }
      if (text.startsWith('+')) return { kind: 'add', text };
      if (text.startsWith('-')) return { kind: 'del', text };
      return { kind: 'ctx', text };
    });
}

/**
 * Strictly separates Desktop-only UI extensions, Terminal-only UI extensions,
 * and host-agnostic functional extensions (`tools` / `providers`).
 */
export function partitionExtensions(items: ExtensionSummary[]): {
  desktop: ExtensionSummary[];
  terminal: ExtensionSummary[];
  shared: ExtensionSummary[];
} {
  const desktop: ExtensionSummary[] = [];
  const terminal: ExtensionSummary[] = [];
  const shared: ExtensionSummary[] = [];
  for (const item of items) {
    if (item.target === 'desktop' || (item.hasDesktopUi && !item.hasTuiUi)) {
      desktop.push(item);
    } else if (item.target === 'tui' || (item.hasTuiUi && !item.hasDesktopUi)) {
      terminal.push(item);
    } else {
      shared.push(item);
    }
  }
  return { desktop, terminal, shared };
}

/**
 * Rejects path traversal and hidden/restricted segments on the client before requesting a file.
 */
export function isSafeRelativePath(relPath: string): boolean {
  const normalized = relPath.replace(/\\/g, '/').trim();
  if (!normalized || normalized.startsWith('/') || normalized.includes('\0')) return false;
  const parts = normalized.split('/');
  return parts.every(
    (p) => p && p !== '.' && p !== '..' && !p.startsWith('.') && p !== 'node_modules' && p !== 'target',
  );
}

/**
 * Returns a clean human label for code file extensions.
 */
export function detectFileLanguage(path: string): string {
  const lower = path.toLowerCase();
  if (lower.endsWith('.rs')) return 'Rust';
  if (lower.endsWith('.toml')) return 'TOML';
  if (lower.endsWith('.md')) return 'Markdown';
  if (lower.endsWith('.ts') || lower.endsWith('.tsx')) return 'TypeScript';
  if (lower.endsWith('.json')) return 'JSON';
  if (lower.endsWith('.sh')) return 'Shell';
  if (lower.endsWith('.ps1')) return 'PowerShell';
  if (lower.endsWith('.yml') || lower.endsWith('.yaml')) return 'YAML';
  return 'Text';
}

/**
 * Hydrates persisted `jin-core` session messages into renderable UI turns,
 * pairing `tool` results back onto the preceding assistant turn's tool call cards.
 */
export function hydrateSessionTurns(
  messages: Array<{
    id: string;
    role: 'user' | 'assistant' | 'tool' | 'system';
    content: string;
    thinking?: string;
    tool_calls?: Array<{ id: string; name: string; arguments: string }>;
    tool_name?: string;
    tool_call_id?: string;
    tool_success?: boolean;
    pinned?: boolean;
    attachments?: Array<{ path: string; mime: string; base64?: string; bytes?: number }>;
    timestamp: string;
  }>,
): Array<{
  id: string;
  role: 'user' | 'assistant' | 'system';
  text: string;
  thinking?: string;
  timestamp: string;
  pinned?: boolean;
  attachments?: ImageAttachmentPayload[];
  toolCalls: Array<{
    callId: string;
    tool: string;
    args: string;
    status: 'running' | 'ok' | 'error';
    output: string;
    progressLines: string[];
  }>;
}> {
  const turns: Array<{
    id: string;
    role: 'user' | 'assistant' | 'system';
    text: string;
    thinking?: string;
    timestamp: string;
    pinned?: boolean;
    attachments?: ImageAttachmentPayload[];
    toolCalls: Array<{
      callId: string;
      tool: string;
      args: string;
      status: 'running' | 'ok' | 'error';
      output: string;
      progressLines: string[];
    }>;
  }> = [];

  for (const msg of messages) {
    const timeLabel = formatShortTime(msg.timestamp);
    if (msg.role === 'tool') {
      const targetCallId = msg.tool_call_id || '';
      let matched = false;
      for (let i = turns.length - 1; i >= 0; i--) {
        const hit = turns[i].toolCalls.find((tc) => tc.callId === targetCallId);
        if (hit) {
          hit.status = msg.tool_success === false ? 'error' : 'ok';
          hit.output = msg.content;
          matched = true;
          break;
        }
      }
      if (!matched) {
        turns.push({
          id: msg.id,
          role: 'assistant',
          text: '',
          timestamp: timeLabel,
          pinned: Boolean(msg.pinned),
          toolCalls: [
            {
              callId: targetCallId || msg.id,
              tool: msg.tool_name || 'tool',
              args: '',
              status: msg.tool_success === false ? 'error' : 'ok',
              output: msg.content,
              progressLines: [],
            },
          ],
        });
      }
      continue;
    }

    const mappedAttachments: ImageAttachmentPayload[] | undefined =
      Array.isArray(msg.attachments) && msg.attachments.length > 0
        ? msg.attachments
            .filter((a) => typeof a.base64 === 'string' && a.base64.length > 0)
            .map((a) => ({
              name: a.path || 'image.png',
              mime: a.mime || 'image/png',
              base64: a.base64 || '',
              bytes: Number(a.bytes ?? 0),
            }))
        : undefined;

    turns.push({
      id: msg.id,
      role: msg.role,
      text: msg.content,
      thinking: msg.thinking,
      timestamp: timeLabel,
      pinned: Boolean(msg.pinned),
      attachments: mappedAttachments,
      toolCalls: (msg.tool_calls || []).map((tc) => ({
        callId: tc.id,
        tool: tc.name,
        args: tc.arguments,
        status: 'ok' as const,
        output: '',
        progressLines: [],
      })),
    });
  }
  return turns;
}

export function extractPinnedTurnIds(
  turns: Array<{ id: string; pinned?: boolean }>,
): string[] {
  return turns.filter((t) => Boolean(t.pinned)).map((t) => t.id);
}

/**
 * Filters `[desktop]` extension CSS overrides strictly to `--jin-*` custom properties
 * without dangerous directives like `url(...)` or braces.
 */
export function filterSafeDesktopCssVars(vars: Record<string, string>): Record<string, string> {
  const safe: Record<string, string> = {};
  for (const [k, v] of Object.entries(vars)) {
    if (!/^--jin-[a-zA-Z0-9_-]{1,58}$/.test(k)) continue;
    const clean = v.trim();
    if (!clean || clean.length > 120) continue;
    if (/url\(|expression\(|[;{}<>\r\n]/i.test(clean)) continue;
    safe[k] = clean;
  }
  return safe;
}

export function formatShortTime(iso: string): string {
  if (!iso) return '';
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso.slice(0, 5);
  return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`;
}

/**
 * Filters the catalog of slash commands based on a user's partial query.
 */
export function filterSlashCommands(query: string, maxResults = 8): SlashCommand[] {
  const clean = query.trim().toLowerCase().replace(/^\//, '');
  if (!clean) return SLASH_COMMANDS.slice(0, maxResults);
  const prefixHits: SlashCommand[] = [];
  const keywordHits: SlashCommand[] = [];
  for (const cmd of SLASH_COMMANDS) {
    const raw = cmd.name.replace(/^\//, '').toLowerCase();
    if (raw.startsWith(clean)) {
      prefixHits.push(cmd);
    } else if (raw.includes(clean) || cmd.description.toLowerCase().includes(clean)) {
      keywordHits.push(cmd);
    }
  }
  return [...prefixHits, ...keywordHits].slice(0, maxResults);
}

/**
 * Extracts any active slash command or @file mention token at the end of the composer text.
 */
export function parseComposerSpecialInput(text: string): {
  type: 'slash' | 'mention' | 'none';
  token: string;
} {
  const trimmedLeading = text.trimStart();
  if (trimmedLeading.startsWith('/') && !trimmedLeading.includes(' ')) {
    return { type: 'slash', token: trimmedLeading };
  }
  const match = /(?:^|\s)@([a-zA-Z0-9_\-./]*)$/.exec(text);
  if (match) {
    return { type: 'mention', token: match[1] };
  }
  return { type: 'none', token: '' };
}

const VIRTUAL_MENTION_TARGETS: WorkspaceFileEntry[] = [
  { path: 'diff', bytes: 0 },
  { path: 'staged', bytes: 0 },
  { path: 'errors', bytes: 0 },
  { path: 'repo', bytes: 0 },
];

/**
 * Filters virtual context targets (@diff, @staged, @errors, @repo) and workspace files
 * for the @ mention autocomplete dropdown.
 */
export function filterFileMentions(
  query: string,
  files: WorkspaceFileEntry[],
  maxResults = 7,
): WorkspaceFileEntry[] {
  const q = query.trim().toLowerCase();
  const virtualHits = q
    ? VIRTUAL_MENTION_TARGETS.filter((v) => v.path.includes(q))
    : VIRTUAL_MENTION_TARGETS;
  const fileHits = q
    ? files.filter((f) => f.path.toLowerCase().includes(q))
    : files;
  return [...virtualHits, ...fileHits].slice(0, maxResults);
}

/**
 * Estimates USD cost based on accumulated token count and model family.
 */
export function estimateSessionCostUsd(tokens: number, model = ''): number {
  if (!Number.isFinite(tokens) || tokens <= 0) return 0;
  const m = model.toLowerCase();
  // Standard tiered pricing estimate per 1M tokens:
  let ratePerMillion = 3.0; // default medium model (e.g. Claude 3.5 Sonnet / GPT-4o)
  if (m.includes('haiku') || m.includes('flash') || m.includes('mini')) {
    ratePerMillion = 0.5;
  } else if (m.includes('opus') || m.includes('o1') || m.includes('o3')) {
    ratePerMillion = 15.0;
  }
  return (tokens / 1_000_000) * ratePerMillion;
}

/**
 * Formats estimated USD cost into a crisp string for the HUD.
 */
export function formatUsdCost(cost: number): string {
  if (cost <= 0) return '$0.00';
  if (cost < 0.01) return `<$0.01`;
  return `$${cost.toFixed(2)}`;
}


