import http from 'node:http';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.dirname(fileURLToPath(import.meta.url));
const REAL_ROOT = fs.realpathSync(ROOT);
const DIST_DIR = path.join(ROOT, 'jin-desktop', 'dist');
const ASSETS_DIR = path.join(ROOT, 'docs', 'assets');
const PORT = Number(process.env.PORT || 3000);
const HOST = '0.0.0.0';

const ALLOWED_TEXT_EXTS = new Set([
  '.rs', '.toml', '.md', '.txt', '.sh', '.ps1', '.json', '.ts', '.tsx', '.js', '.css', '.html', '.yml', '.yaml',
]);
const SKIP_DIRS = new Set(['target', 'node_modules', '.git', 'dist']);

const MIME_TYPES = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.jpeg': 'image/jpeg',
  '.webp': 'image/webp',
  '.woff2': 'font/woff2',
};

const DOC_REGISTRY = [
  { path: 'docs/ARCHITECTURE.md', alias: 'architecture', title: 'Dual-Host Architecture (Desktop & Terminal)' },
  { path: 'docs/DESKTOP_DESIGN.md', alias: 'desktop', title: 'Jin Desktop Design (Tauri v2 & Live Preview)' },
  { path: 'docs/EXTENSION_GUIDE.md', alias: 'extension', title: 'Extension, WASM, Theme, Panel, Skill & MCP Guide' },
  { path: 'docs/TUI_DESIGN.md', alias: 'tui', title: 'Neo-Terminal TUI Design (Themes, 23 Modals, i18n)' },
  { path: 'docs/USER_GUIDE.md', alias: 'user', title: 'User Guide (CLI, TUI, Providers, Agents, Termux)' },
  { path: 'README.md', alias: 'readme', title: 'Jin Agent Overview' },
];

function listWorkspaceFiles(dir = ROOT, out = []) {
  let entries;
  try {
    entries = fs.readdirSync(dir, { withFileTypes: true });
  } catch {
    return out;
  }
  entries.sort((a, b) => {
    if (a.isDirectory() !== b.isDirectory()) return a.isDirectory() ? -1 : 1;
    return a.name.localeCompare(b.name);
  });
  for (const entry of entries) {
    if (entry.isSymbolicLink()) continue;
    if (entry.name.startsWith('.') || SKIP_DIRS.has(entry.name)) continue;
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      listWorkspaceFiles(full, out);
    } else if (entry.isFile()) {
      const ext = path.extname(entry.name).toLowerCase();
      if (!ALLOWED_TEXT_EXTS.has(ext) && entry.name !== 'Cargo.toml') continue;
      if (entry.name === 'server.mjs' || entry.name === 'package-lock.json') continue;
      const stat = fs.statSync(full);
      const rel = path.relative(ROOT, full).replace(/\\/g, '/');
      out.push({ path: rel, bytes: stat.size });
    }
  }
  return out;
}

function readWorkspaceSummary() {
  const files = listWorkspaceFiles();
  const cargoPath = path.join(ROOT, 'Cargo.toml');
  let version = '1.0.2';
  const crateNames = [];
  if (fs.existsSync(cargoPath)) {
    const raw = fs.readFileSync(cargoPath, 'utf8');
    const verMatch = raw.match(/^\s*version\s*=\s*"([^"]+)"/m);
    if (verMatch) version = verMatch[1];
    const membersMatch = raw.match(/members\s*=\s*\[([\s\S]*?)\]/);
    if (membersMatch) {
      for (const m of membersMatch[1].matchAll(/"([^"]+)"/g)) {
        crateNames.push(m[1]);
      }
    }
  }
  if (fs.existsSync(path.join(ROOT, 'jin-desktop'))) {
    crateNames.push('jin-desktop');
  }
  const crates = crateNames.map((name) => {
    const crateFiles = files.filter((f) => f.path.startsWith(`${name}/`));
    return {
      name,
      files: crateFiles.length,
      rsFiles: crateFiles.filter((f) => f.path.endsWith('.rs')).length,
      bytes: crateFiles.reduce((acc, f) => acc + f.bytes, 0),
    };
  });
  return {
    name: 'Jin Agent',
    version,
    crates,
    totalFiles: files.length,
    rustFiles: files.filter((f) => f.path.endsWith('.rs')).length,
    files,
  };
}

function safeReadTextFile(baseDir, realBaseDir, relPath) {
  if (!relPath || typeof relPath !== 'string' || relPath.includes('\0')) {
    return { status: 400, error: 'Invalid path' };
  }
  const normalized = relPath.replace(/\\/g, '/').replace(/^\/+/, '');
  const parts = normalized.split('/');
  if (parts.some((p) => !p || p === '.' || p === '..' || p.startsWith('.') || SKIP_DIRS.has(p))) {
    return { status: 403, error: 'Path not allowed' };
  }
  const ext = path.extname(normalized).toLowerCase();
  if (!ALLOWED_TEXT_EXTS.has(ext)) {
    return { status: 403, error: 'File type not allowed' };
  }
  const resolved = path.resolve(baseDir, normalized);
  if (!resolved.startsWith(realBaseDir + path.sep)) {
    return { status: 403, error: 'Path outside workspace' };
  }
  let stat;
  try {
    stat = fs.lstatSync(resolved);
  } catch {
    return { status: 404, error: 'File not found' };
  }
  if (!stat.isFile() || stat.isSymbolicLink()) {
    return { status: 403, error: 'Not a regular file' };
  }
  let real;
  try {
    real = fs.realpathSync(resolved);
  } catch {
    return { status: 404, error: 'File not found' };
  }
  if (!real.startsWith(realBaseDir + path.sep)) {
    return { status: 403, error: 'Path outside workspace' };
  }
  if (stat.size > 512 * 1024) {
    return { status: 413, error: 'File too large to preview' };
  }
  return { status: 200, path: normalized, bytes: stat.size, content: fs.readFileSync(real, 'utf8') };
}

function serveStaticConfined(res, method, baseDir, reqRelPath) {
  let realBase;
  try {
    realBase = fs.realpathSync(baseDir);
  } catch {
    return false;
  }
  const cleanRel = decodeURIComponent(reqRelPath).replace(/\\/g, '/').replace(/^\/+/, '');
  if (cleanRel.includes('\0')) return false;
  const parts = cleanRel.split('/').filter(Boolean);
  if (parts.some((p) => p === '.' || p === '..' || p.startsWith('.'))) return false;
  const resolved = path.resolve(realBase, parts.join('/'));
  if (resolved !== realBase && !resolved.startsWith(realBase + path.sep)) return false;
  let stat;
  try {
    stat = fs.lstatSync(resolved);
  } catch {
    return false;
  }
  if (!stat.isFile() || stat.isSymbolicLink()) return false;
  const realFile = fs.realpathSync(resolved);
  if (!realFile.startsWith(realBase + path.sep)) return false;
  const ext = path.extname(realFile).toLowerCase();
  const mime = MIME_TYPES[ext];
  if (!mime) return false;
  res.writeHead(200, {
    'Content-Type': mime,
    'Cache-Control': ext === '.html' ? 'no-store' : 'public, max-age=300',
  });
  if (method === 'HEAD') {
    res.end();
    return true;
  }
  fs.createReadStream(realFile).pipe(res);
  return true;
}

function scanExtensionsDir(dir, hostTarget) {
  const results = [];
  if (!fs.existsSync(dir)) return results;
  let entries = [];
  try {
    entries = fs.readdirSync(dir, { withFileTypes: true });
  } catch {
    return results;
  }
  for (const entry of entries) {
    if (!entry.isDirectory()) continue;
    const manifestPath = path.join(dir, entry.name, 'extension.toml');
    if (!fs.existsSync(manifestPath)) continue;
    try {
      const raw = fs.readFileSync(manifestPath, 'utf8');
      const name = raw.match(/^\s*name\s*=\s*"([^"]+)"/m)?.[1] || entry.name;
      const version = raw.match(/^\s*version\s*=\s*"([^"]+)"/m)?.[1] || '0.0.0';
      const description = raw.match(/^\s*description\s*=\s*"([^"]*)"/m)?.[1] || '';
      const explicitTarget = raw.match(/^\s*target\s*=\s*"(tui|desktop|both)"/m)?.[1];
      const hasDesktopUi = /^\s*\[desktop\]/m.test(raw);
      const hasTuiUi = /^\s*(\[ui\]|\[\[(widgets|touch_buttons|panels|commands|keybindings|themes)\]\])/m.test(raw);
      const toolsCount = (raw.match(/^\s*\[\[tools\]\]/gm) || []).length;
      const providersCount = (raw.match(/^\s*\[\[providers\]\]/gm) || []).length;
      const effective =
        explicitTarget ||
        (hasTuiUi && !hasDesktopUi ? 'tui' : hasDesktopUi && !hasTuiUi ? 'desktop' : 'both');
      if (effective !== 'both' && effective !== hostTarget) continue;
      results.push({
        name,
        version,
        description,
        target: effective,
        trustState: 'pending',
        capabilities: [],
        toolsCount,
        providersCount,
        hasDesktopUi,
        hasTuiUi,
        sourceDir: dir,
      });
    } catch {
      // ignore malformed manifests
    }
  }
  return results;
}

function readSeparatedExtensions() {
  const jinHome = path.join(os.homedir(), '.jin', 'agent');
  const desktopDir = path.join(jinHome, 'desktop-extensions');
  const terminalDir = path.join(jinHome, 'extensions');
  const deskFound = scanExtensionsDir(desktopDir, 'desktop');
  const tuiFound = scanExtensionsDir(terminalDir, 'tui');

  const desktopExtensions = deskFound.filter((e) => e.target === 'desktop' || e.hasDesktopUi);
  const terminalExtensions = tuiFound.filter((e) => e.target === 'tui' || e.hasTuiUi);
  const sharedMap = new Map();
  for (const e of [...deskFound, ...tuiFound]) {
    if (e.target === 'both' && !e.hasDesktopUi && !e.hasTuiUi) {
      sharedMap.set(e.name, e);
    }
  }
  return {
    desktopDir,
    terminalDir,
    desktopExtensions,
    terminalExtensions,
    sharedFunctional: Array.from(sharedMap.values()).sort((a, b) => a.name.localeCompare(b.name)),
  };
}

function sendJson(res, status, payload) {
  const body = JSON.stringify(payload);
  res.writeHead(status, {
    'Content-Type': 'application/json; charset=utf-8',
    'Cache-Control': 'no-store',
  });
  res.end(body);
}

const server = http.createServer((req, res) => {
  const url = new URL(req.url || '/', `http://${HOST}:${PORT}`);
  if (req.method !== 'GET' && req.method !== 'HEAD') {
    return sendJson(res, 405, { error: 'Method not allowed' });
  }
  if (url.pathname === '/healthz') {
    return sendJson(res, 200, { ok: true });
  }
  if (url.pathname === '/api/workspace') {
    return sendJson(res, 200, readWorkspaceSummary());
  }
  if (url.pathname === '/api/file') {
    const result = safeReadTextFile(ROOT, REAL_ROOT, url.searchParams.get('path') || '');
    if (result.status !== 200) return sendJson(res, result.status, { error: result.error });
    return sendJson(res, 200, result);
  }
  if (url.pathname === '/api/docs') {
    const list = DOC_REGISTRY.filter((d) => fs.existsSync(path.join(ROOT, d.path))).map((d) => ({
      ...d,
      bytes: fs.statSync(path.join(ROOT, d.path)).size,
    }));
    return sendJson(res, 200, list);
  }
  if (url.pathname === '/api/doc') {
    const key = (url.searchParams.get('key') || '').trim().toLowerCase();
    const doc = DOC_REGISTRY.find((d) => d.alias === key || d.path.toLowerCase() === key);
    if (!doc) return sendJson(res, 404, { error: `Unknown doc '${key}'` });
    const full = path.join(ROOT, doc.path);
    if (!fs.existsSync(full)) return sendJson(res, 404, { error: 'Doc file missing' });
    return sendJson(res, 200, {
      path: doc.path,
      alias: doc.alias,
      title: doc.title,
      content: fs.readFileSync(full, 'utf8'),
    });
  }
  if (url.pathname === '/api/extensions') {
    return sendJson(res, 200, readSeparatedExtensions());
  }

  // Local documentation mockup assets (strictly confined under docs/assets/).
  if (url.pathname.startsWith('/docs/assets/')) {
    const rel = url.pathname.slice('/docs/assets/'.length);
    if (serveStaticConfined(res, req.method, ASSETS_DIR, rel)) return;
    return sendJson(res, 404, { error: 'Asset not found' });
  }

  // Built Jin Desktop static bundle.
  if (url.pathname !== '/' && url.pathname !== '/index.html') {
    const rel = url.pathname.slice(1);
    if (serveStaticConfined(res, req.method, DIST_DIR, rel)) return;
  }

  if (serveStaticConfined(res, req.method, DIST_DIR, 'index.html')) return;

  return sendJson(res, 503, {
    error: 'Jin Desktop frontend not built yet. Run npm run build.',
  });
});

server.listen(PORT, HOST, () => {
  console.log(`Jin Desktop workspace server listening on http://${HOST}:${PORT}`);
});
