import type {
  AgentTurn,
  AttachmentItem,
  ImageAttachmentPayload,
  PromptMode,
  WorkspaceAttachmentResponse,
} from '../types';

export interface CopyableItem {
  id: string;
  label: string;
  kind: 'code' | 'reply';
  language?: string;
  content: string;
  turnTimestamp: string;
}

export const PROMPT_MODES: Array<{ id: PromptMode; label: string; labelEs: string; hint: string }> = [
  { id: 'default', label: 'Default', labelEs: 'Por defecto', hint: 'Balanced coding & reasoning workflow.' },
  { id: 'chat', label: 'Chat', labelEs: 'Chat', hint: 'Concise conversational Q&A without unnecessary edits.' },
  { id: 'code', label: 'Code', labelEs: 'Código', hint: 'Direct implementation focused on minimal clean patches.' },
  { id: 'plan', label: 'Plan', labelEs: 'Plan', hint: 'Analyze first and propose a clear step-by-step plan.' },
  { id: 'review', label: 'Review', labelEs: 'Revisión', hint: 'Audit code for bugs, security risks, and regressions.' },
];

export function isPromptMode(raw: string): raw is PromptMode {
  return raw === 'default' || raw === 'chat' || raw === 'code' || raw === 'plan' || raw === 'review';
}

export function formatPromptWithMode(prompt: string, mode: PromptMode): string {
  if (mode === 'default') return prompt;
  return `[mode:${mode}] ${prompt}`;
}

export function extractCopyableItems(turns: AgentTurn[]): CopyableItem[] {
  const items: CopyableItem[] = [];
  const fenceRegex = /```([a-zA-Z0-9_+-]*)\n([\s\S]*?)```/g;

  for (let i = turns.length - 1; i >= 0; i--) {
    const t = turns[i];
    if (t.role !== 'assistant' || !t.text.trim()) continue;
    let match: RegExpExecArray | null;
    fenceRegex.lastIndex = 0;
    let blockIdx = 0;
    while ((match = fenceRegex.exec(t.text)) !== null) {
      blockIdx++;
      const lang = match[1]?.trim() || 'text';
      const code = match[2].replace(/\n$/, '');
      if (!code.trim()) continue;
      items.push({
        id: `${t.id}:code:${blockIdx}`,
        label: `Code block #${blockIdx} (${lang})`,
        kind: 'code',
        language: lang,
        content: code,
        turnTimestamp: t.timestamp,
      });
    }
    items.push({
      id: `${t.id}:reply`,
      label: t.text.trim().slice(0, 64) + (t.text.trim().length > 64 ? '…' : ''),
      kind: 'reply',
      content: t.text,
      turnTimestamp: t.timestamp,
    });
  }
  return items;
}

export function filterHistoryFuzzy(history: string[], query: string): string[] {
  const q = query.trim().toLowerCase();
  if (!q) return history;
  const terms = q.split(/\s+/);
  return history.filter((entry) => {
    const lower = entry.toLowerCase();
    return terms.every((term) => lower.includes(term));
  });
}

export function estimateTurnTokens(turns: AgentTurn[]): number {
  let chars = 0;
  for (const t of turns) {
    chars += (t.text?.length ?? 0) + (t.thinking?.length ?? 0);
    if (t.toolCalls) {
      for (const tc of t.toolCalls) {
        chars += (tc.args?.length ?? 0) + (tc.output?.length ?? 0);
      }
    }
  }
  return Math.max(0, Math.round(chars / 4));
}

export function parseBytesLabel(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

export interface SlashArgSuggestion {
  value: string;
  insertText: string;
  label: string;
  description: string;
}

const MODE_ARGS = ['default', 'chat', 'code', 'plan', 'review'] as const;
const THINKING_ARGS = ['off', 'low', 'medium', 'high'] as const;
const LANG_ARGS = ['en', 'es'] as const;
const ROLLBACK_ARGS = ['1', '2', '3', '5'] as const;
const BANSOS_ARGS = ['status', 'list', 'install', 'uninstall', 'on', 'off', 'show', 'hide', 'refresh-models', 'deploy', 'warp'] as const;
const EXPORT_ARGS = ['md', 'json'] as const;
const PREVIEW_ARGS = ['split', 'expand', 'hide'] as const;
const EXT_ARGS = ['refresh', 'reload', 'panel '] as const;
const MCP_ARGS = ['list', 'test'] as const;

const PROMPT_MODE_HINTS_ES: Record<PromptMode, string> = {
  default: 'Flujo equilibrado de código y razonamiento.',
  chat: 'Conversación concisa sin ediciones innecesarias.',
  code: 'Implementación directa con parches limpios.',
  plan: 'Analiza primero y propone un plan paso a paso.',
  review: 'Audita errores, seguridad y regresiones.',
};

export interface ModelProviderSwitchResult {
  kind: 'model' | 'provider';
  value: string;
  patch: { defaultModel?: string; defaultProvider?: string };
}

export function parseModelProviderSwitch(
  cmdId: string,
  args: string,
): ModelProviderSwitchResult | null {
  const trimmed = args.trim();
  if (!trimmed) return null;
  if (cmdId === 'model') {
    return { kind: 'model', value: trimmed, patch: { defaultModel: trimmed } };
  }
  if (cmdId === 'provider') {
    return { kind: 'provider', value: trimmed, patch: { defaultProvider: trimmed } };
  }
  return null;
}

/**
 * Computes 2nd-token autocomplete suggestions for slash commands like
 * `/theme `, `/mode `, `/thinking `, `/lang `, `/rollback `, `/sessions `,
 * `/export `, `/preview `, `/bansos `, `/create `.
 */
export function suggestSlashArguments(
  draft: string,
  themeIds: string[],
  sessions: Array<{ id: string; name: string }> = [],
  maxResults = 12,
  lang: 'en' | 'es' = 'en',
): SlashArgSuggestion[] {
  const leading = draft.trimStart();
  if (!leading.startsWith('/')) return [];
  const spaceIdx = leading.indexOf(' ');
  if (spaceIdx === -1) return [];

  const es = lang === 'es';
  const cmd = leading.slice(1, spaceIdx).toLowerCase();
  const argRaw = leading.slice(spaceIdx + 1);
  // Only complete single-token argument (except /create extension)
  const q = argRaw.trim().toLowerCase();

  const makeItems = (
    candidates: Array<{ value: string; label?: string; description: string }>,
  ): SlashArgSuggestion[] =>
    candidates
      .filter((c) => !q || c.value.toLowerCase().includes(q) || (c.label ?? '').toLowerCase().includes(q))
      .slice(0, maxResults)
      .map((c) => ({
        value: c.value,
        insertText: `/${cmd} ${c.value}`,
        label: c.label ?? c.value,
        description: c.description,
      }));

  switch (cmd) {
    case 'theme':
      return makeItems(
        themeIds.map((id) => ({
          value: id,
          description: es ? `Cambiar tema a ${id}` : `Switch theme to ${id}`,
        })),
      );
    case 'mode':
      return makeItems(
        MODE_ARGS.map((m) => ({
          value: m,
          description: es
            ? PROMPT_MODE_HINTS_ES[m]
            : (PROMPT_MODES.find((pm) => pm.id === m)?.hint ?? m),
        })),
      );
    case 'thinking':
      return makeItems(
        THINKING_ARGS.map((lvl) => ({
          value: lvl,
          description: es ? `Nivel de razonamiento: ${lvl}` : `Set thinking effort: ${lvl}`,
        })),
      );
    case 'lang':
      return makeItems(
        LANG_ARGS.map((l) => ({
          value: l,
          description: l === 'es' ? 'Español' : 'English',
        })),
      );
    case 'rollback':
      return makeItems(
        ROLLBACK_ARGS.map((n) => ({
          value: n,
          description: es
            ? `Revertir últimos ${n} punto${n === '1' ? '' : 's'} de control`
            : `Rollback last ${n} checkpoint${n === '1' ? '' : 's'}`,
        })),
      );
    case 'sessions':
    case 'resume':
      return makeItems(
        sessions.map((s) => ({
          value: s.id,
          label: `${s.name} (${s.id.slice(0, 8)})`,
          description: es ? 'Abrir sesión guardada' : 'Open saved session',
        })),
      );
    case 'export':
      return makeItems(
        EXPORT_ARGS.map((f) => ({
          value: f,
          description:
            f === 'json'
              ? es
                ? 'Exportar sesión como JSON'
                : 'Export session as JSON'
              : es
                ? 'Exportar sesión como Markdown'
                : 'Export session as Markdown',
        })),
      );
    case 'preview':
      return makeItems(
        PREVIEW_ARGS.map((p) => ({
          value: p,
          description: es ? `Modo de vista previa: ${p}` : `Preview pane mode: ${p}`,
        })),
      );
    case 'bansos':
      return makeItems(
        BANSOS_ARGS.map((b) => ({
          value: b,
          description: es ? `Subcomando bansos: ${b}` : `Bansos subcommand: ${b}`,
        })),
      );
    case 'create':
      return makeItems([
        {
          value: 'extension ',
          label: 'extension <prompt>',
          description: es
            ? 'Crear una extensión de Jin con guía self_docs'
            : 'Build a Jin extension with self_docs guidance',
        },
      ]);
    case 'queue':
      return makeItems([
        {
          value: 'clear',
          description: es ? 'Vaciar prompts en cola' : 'Clear queued prompts',
        },
      ]);
    case 'tools':
      return makeItems([
        {
          value: 'manage',
          description: es ? 'Abrir gestor de extensiones y herramientas' : 'Open Extensions & Tools manager',
        },
      ]);
    case 'ext':
      return makeItems(
        EXT_ARGS.map((a) => ({
          value: a,
          description:
            a === 'panel '
              ? es
                ? 'Abrir panel de extensión por ID'
                : 'Open desktop extension panel by ID'
              : es
                ? 'Recargar manifiestos de extensiones'
                : 'Reload extension manifests',
        })),
      );
    case 'mcp':
      return makeItems(
        MCP_ARGS.map((a) => ({
          value: a,
          description:
            a === 'test'
              ? es
                ? 'Probar conexión con servidores MCP'
                : 'Test MCP server connections'
              : es
                ? 'Listar servidores MCP registrados'
                : 'List registered MCP servers',
        })),
      );
    case 'provider':
      return makeItems([
        {
          value: 'add',
          description: es ? 'Añadir un proveedor personalizado' : 'Add a custom OpenAI/Anthropic/Gemini provider',
        },
      ]);
    case 'agent':
      return makeItems([
        {
          value: 'new',
          description: es ? 'Crear un nuevo perfil de agente' : 'Create a new custom agent profile',
        },
        {
          value: 'use default',
          description: es ? 'Volver al agente por defecto' : 'Switch back to default agent',
        },
        {
          value: 'list',
          description: es ? 'Listar perfiles de agente guardados' : 'List saved custom agent profiles',
        },
      ]);
    default:
      return [];
  }
}

export function parseProviderViewArgs(
  cmdId: string,
  args: string,
): { openCustom: boolean; providerId?: string } {
  const trimmed = args.trim();
  if (cmdId === 'provider' && trimmed.toLowerCase() === 'add') {
    return { openCustom: true };
  }
  if (trimmed) {
    return { openCustom: false, providerId: trimmed.toLowerCase() };
  }
  return { openCustom: false };
}

export function parseAttachPathArg(args: string): string | null {
  const trimmed = args.trim().replace(/^["']|["']$/g, '').trim();
  return trimmed || null;
}

export interface ParsedSubmitPlan {
  title: string;
  summary?: string;
  steps: string[];
}

export function parseSubmitPlanArgs(argsJson: string): ParsedSubmitPlan | null {
  try {
    const parsed = JSON.parse(argsJson) as Record<string, unknown>;
    const title = typeof parsed.title === 'string' ? parsed.title.trim() : '';
    const summary = typeof parsed.summary === 'string' ? parsed.summary.trim() : undefined;
    const rawSteps = Array.isArray(parsed.steps) ? parsed.steps : [];
    const steps = rawSteps
      .map((s) => (typeof s === 'string' ? s.trim() : ''))
      .filter(Boolean);
    if (!title || steps.length === 0) return null;
    return { title, summary: summary || undefined, steps };
  } catch {
    return null;
  }
}

export interface ParsedAskQuestion {
  question: string;
  options: string[];
  allowCustom: boolean;
}

export function parseAskArgs(argsJson: string): ParsedAskQuestion | null {
  try {
    const parsed = JSON.parse(argsJson) as Record<string, unknown>;
    const question =
      typeof parsed.question === 'string'
        ? parsed.question.trim()
        : typeof parsed.prompt === 'string'
          ? parsed.prompt.trim()
          : '';
    if (!question) return null;
    const rawOpts = Array.isArray(parsed.options)
      ? parsed.options
      : Array.isArray(parsed.choices)
        ? parsed.choices
        : [];
    const options = rawOpts
      .map((o) => {
        if (typeof o === 'string') return o.trim();
        if (o && typeof o === 'object' && 'label' in o && typeof (o as { label?: unknown }).label === 'string') {
          return String((o as { label: string }).label).trim();
        }
        return '';
      })
      .filter(Boolean);
    const allowCustom = parsed.allow_custom !== false && parsed.allowCustom !== false;
    return { question, options, allowCustom };
  } catch {
    return null;
  }
}

export interface ParsedBansosCommand {
  action: string;
  arg?: string;
  label?: string;
  target?: 'cloudflare' | 'vercel';
}

export function parseBansosSlashArgs(args: string): ParsedBansosCommand | null {
  const tokens = args.trim().split(/\s+/).filter(Boolean);
  if (tokens.length === 0) return null;
  const first = tokens[0].toLowerCase();
  if (first === 'status' || first === 'list') return null;

  if (first === 'models' || first === 'refresh-models') {
    return { action: 'refresh-models' };
  }
  if (
    first === 'on' ||
    first === 'off' ||
    first === 'show' ||
    first === 'hide' ||
    first === 'install' ||
    first === 'uninstall'
  ) {
    return { action: first };
  }
  if (first === 'url' || first === 'use') {
    const url = tokens[1];
    if (!url) return null;
    const label = tokens.slice(2).join(' ').trim() || undefined;
    return { action: 'url', arg: url, label };
  }
  if (first === 'remove') {
    const url = tokens[1];
    if (!url) return null;
    return { action: 'remove', arg: url };
  }
  if (first === 'deploy') {
    const sub = (tokens[1] ?? '').toLowerCase();
    const hasExplicitTarget = sub === 'vercel' || sub === 'cf' || sub === 'cloudflare';
    const target: 'cloudflare' | 'vercel' = sub === 'vercel' ? 'vercel' : 'cloudflare';
    const tokenArg = hasExplicitTarget ? tokens[2] : tokens[1];
    const nameArg = hasExplicitTarget
      ? tokens.slice(3).join(' ').trim()
      : tokens.slice(2).join(' ').trim();
    return {
      action: 'deploy',
      target,
      arg: tokenArg || undefined,
      label: nameArg || undefined,
    };
  }
  if (first === 'warp') {
    const sub = (tokens[1] ?? '').toLowerCase();
    if (!sub || sub === 'status') return null;
    if (sub === 'on') return { action: 'warp_on' };
    if (sub === 'off') return { action: 'warp_off' };
    if (sub === 'hop') return { action: 'warp_hop' };
    if (sub === 'setup' || sub === 'install') return { action: 'warp_setup' };
    if (sub === 'proactive') {
      const third = (tokens[2] ?? '').toLowerCase();
      if (third === 'on') return { action: 'warp_proactive_on' };
      if (third === 'off') return { action: 'warp_proactive_off' };
    }
    return null;
  }

  return null;
}

export function parseDataUrlToImageAttachment(
  name: string,
  dataUrl: string | undefined,
  fallbackMime = 'image/png',
  bytes = 0,
): ImageAttachmentPayload | null {
  if (!dataUrl || typeof dataUrl !== 'string') return null;
  const match = /^data:(image\/[a-zA-Z0-9.+-]+);base64,([A-Za-z0-9+/=\r\n]+)$/.exec(dataUrl.trim());
  if (!match) return null;
  const mime = match[1].toLowerCase() || fallbackMime;
  const base64 = match[2].replace(/\s+/g, '');
  if (!base64) return null;
  const estimatedBytes = bytes > 0 ? bytes : Math.floor((base64.length * 3) / 4);
  return {
    name: name.trim() || 'image.png',
    mime,
    base64,
    bytes: estimatedBytes,
  };
}

export interface TodoEntry {
  id: number;
  status: 'pending' | 'in_progress' | 'done' | string;
  title: string;
}

/**
 * Parses `jin-core`'s `TodoTool` output format (`[status] #id: title`).
 */
export function parseTodoToolOutput(text: string): TodoEntry[] {
  const trimmed = text.trim();
  if (!trimmed || trimmed === '(empty todo list)') return [];
  const items: TodoEntry[] = [];
  for (const line of trimmed.split(/\r?\n/)) {
    const clean = line.trim();
    if (!clean.startsWith('[')) continue;
    const closeIdx = clean.indexOf(']');
    if (closeIdx === -1) continue;
    const status = clean.slice(1, closeIdx).trim().toLowerCase();
    const after = clean.slice(closeIdx + 1).trim();
    if (!after.startsWith('#')) continue;
    const colonIdx = after.indexOf(':');
    if (colonIdx === -1) continue;
    const id = Number.parseInt(after.slice(1, colonIdx).trim(), 10) || 0;
    const title = after.slice(colonIdx + 1).trim();
    if (title) {
      items.push({ id, status, title });
    }
  }
  return items;
}

/**
 * Extracts the latest `todo` tool call output across session turns.
 */
export function extractLatestTodos(turns: AgentTurn[]): TodoEntry[] {
  for (let i = turns.length - 1; i >= 0; i--) {
    const tcs = turns[i].toolCalls;
    if (!tcs || tcs.length === 0) continue;
    for (let j = tcs.length - 1; j >= 0; j--) {
      const tc = tcs[j];
      if (tc.tool === 'todo' && tc.output && tc.status === 'ok') {
        return parseTodoToolOutput(tc.output);
      }
    }
  }
  return [];
}

export type ParsedAgentCommand =
  | { action: 'open' }
  | { action: 'new' }
  | { action: 'list' }
  | { action: 'use'; agentId: string | null };

export function parseAgentSlashArgs(args: string): ParsedAgentCommand {
  const trimmed = args.trim();
  if (!trimmed) return { action: 'open' };
  const [rawSub, ...restParts] = trimmed.split(/\s+/);
  const sub = rawSub.toLowerCase();
  const rest = restParts.join(' ').trim();
  if (sub === 'new' || sub === 'add') {
    return { action: 'new' };
  }
  if (sub === 'list') {
    return { action: 'list' };
  }
  if (sub === 'use' || sub === 'activate') {
    if (!rest || rest.toLowerCase() === 'default' || rest.toLowerCase() === 'none') {
      return { action: 'use', agentId: null };
    }
    return { action: 'use', agentId: rest };
  }
  return { action: 'open' };
}

export function mapWorkspaceAttachmentToItem(
  res: WorkspaceAttachmentResponse,
  idPrefix = 'fs',
): AttachmentItem {
  const id = `${idPrefix}-${Date.now()}`;
  if (res.kind === 'image' && res.base64) {
    const mime = res.mime || 'image/png';
    return {
      id,
      name: res.path,
      mimeType: mime,
      size: res.bytes,
      dataUrl: `data:${mime};base64,${res.base64}`,
    };
  }
  return {
    id,
    name: res.path,
    mimeType: res.mime || 'text/plain',
    size: res.bytes,
    textContent: res.content ?? '',
  };
}

