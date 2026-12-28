import type {
  DocMeta,
  FileContentResponse,
  SeparatedExtensionsReport,
  WorkspaceSummary,
} from '../types';

declare global {
  interface Window {
    __TAURI_INTERNALS__?: {
      invoke?: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
    };
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && typeof window.__TAURI_INTERNALS__?.invoke === 'function';
}

async function tauriInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const fn = window.__TAURI_INTERNALS__?.invoke;
  if (!fn) throw new Error('Tauri runtime not available');
  return (await fn(cmd, args)) as T;
}

export async function fetchWorkspaceSummary(): Promise<WorkspaceSummary> {
  if (isTauriRuntime()) {
    const res = await tauriInvoke<{
      name: string;
      version: string;
      root: string;
      crates: { name: string; files: number; rs_files: number; bytes: number }[];
      total_files: number;
      rust_files: number;
      files: { path: string; bytes: number }[];
    }>('get_workspace_summary');
    return {
      name: res.name,
      version: res.version,
      root: res.root,
      totalFiles: res.total_files,
      rustFiles: res.rust_files,
      files: res.files,
      crates: res.crates.map((c) => ({
        name: c.name,
        files: c.files,
        rsFiles: c.rs_files,
        bytes: c.bytes,
      })),
    };
  }
  const r = await fetch('/api/workspace');
  if (!r.ok) throw new Error(`Failed to load workspace (${r.status})`);
  return (await r.json()) as WorkspaceSummary;
}

export async function fetchWorkspaceFile(path: string): Promise<FileContentResponse> {
  if (isTauriRuntime()) {
    return tauriInvoke<FileContentResponse>('read_workspace_file', { path });
  }
  const r = await fetch(`/api/file?path=${encodeURIComponent(path)}`);
  const data = (await r.json()) as FileContentResponse & { error?: string };
  if (!r.ok) throw new Error(data.error || `Failed to read file (${r.status})`);
  return data;
}

export async function fetchDocsList(): Promise<DocMeta[]> {
  if (isTauriRuntime()) {
    return tauriInvoke<DocMeta[]>('list_docs');
  }
  const r = await fetch('/api/docs');
  if (!r.ok) throw new Error(`Failed to list docs (${r.status})`);
  return (await r.json()) as DocMeta[];
}

export async function fetchDocContent(key: string): Promise<string> {
  if (isTauriRuntime()) {
    return tauriInvoke<string>('read_doc', { key });
  }
  const r = await fetch(`/api/doc?key=${encodeURIComponent(key)}`);
  const data = (await r.json()) as { content?: string; error?: string };
  if (!r.ok) throw new Error(data.error || `Failed to read doc (${r.status})`);
  return data.content || '';
}

export async function fetchSeparatedExtensions(): Promise<SeparatedExtensionsReport> {
  if (isTauriRuntime()) {
    const res = await tauriInvoke<{
      desktop_dir: string;
      terminal_dir: string;
      desktop_extensions: Array<Record<string, unknown>>;
      terminal_extensions: Array<Record<string, unknown>>;
      shared_functional: Array<Record<string, unknown>>;
    }>('list_extensions_separated');
    const mapExt = (e: Record<string, unknown>) => ({
      name: String(e.name ?? ''),
      version: String(e.version ?? ''),
      description: String(e.description ?? ''),
      target: (e.target as 'tui' | 'desktop' | 'both') ?? 'both',
      trustState: String(e.trust_state ?? 'pending'),
      capabilities: Array.isArray(e.capabilities) ? e.capabilities.map(String) : [],
      toolsCount: Number(e.tools_count ?? 0),
      providersCount: Number(e.providers_count ?? 0),
      hasDesktopUi: Boolean(e.has_desktop_ui),
      hasTuiUi: Boolean(e.has_tui_ui),
      sourceDir: String(e.source_dir ?? ''),
    });
    return {
      desktopDir: res.desktop_dir,
      terminalDir: res.terminal_dir,
      desktopExtensions: res.desktop_extensions.map(mapExt),
      terminalExtensions: res.terminal_extensions.map(mapExt),
      sharedFunctional: res.shared_functional.map(mapExt),
    };
  }
  const r = await fetch('/api/extensions');
  if (!r.ok) throw new Error(`Failed to load extensions (${r.status})`);
  return (await r.json()) as SeparatedExtensionsReport;
}
