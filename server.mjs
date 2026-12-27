import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = path.dirname(fileURLToPath(import.meta.url));
const REAL_ROOT = fs.realpathSync(ROOT);
const PORT = Number(process.env.PORT || 3000);
const HOST = '0.0.0.0';

const ALLOWED_EXTS = new Set(['.rs', '.toml', '.md', '.txt', '.sh', '.ps1', '.json']);
const SKIP_DIRS = new Set(['target', 'node_modules', '.git', '.github', 'dist']);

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
      if (!ALLOWED_EXTS.has(ext) && entry.name !== 'Cargo.toml') continue;
      if (entry.name === 'server.mjs' || entry.name === 'package.json') continue;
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
  let version = '0.91.0';
  const crates = [];
  if (fs.existsSync(cargoPath)) {
    const raw = fs.readFileSync(cargoPath, 'utf8');
    const verMatch = raw.match(/^\s*version\s*=\s*"([^"]+)"/m);
    if (verMatch) version = verMatch[1];
    const membersMatch = raw.match(/members\s*=\s*\[([\s\S]*?)\]/);
    if (membersMatch) {
      for (const m of membersMatch[1].matchAll(/"([^"]+)"/g)) {
        const name = m[1];
        const crateFiles = files.filter((f) => f.path.startsWith(`${name}/`));
        const rsCount = crateFiles.filter((f) => f.path.endsWith('.rs')).length;
        const totalBytes = crateFiles.reduce((acc, f) => acc + f.bytes, 0);
        crates.push({ name, files: crateFiles.length, rsFiles: rsCount, bytes: totalBytes });
      }
    }
  }
  const rsFiles = files.filter((f) => f.path.endsWith('.rs'));
  return {
    name: 'Jin Agent',
    version,
    crates,
    totalFiles: files.length,
    rustFiles: rsFiles.length,
    files,
  };
}

function safeReadFile(relPath) {
  if (!relPath || typeof relPath !== 'string' || relPath.includes('\0')) {
    return { status: 400, error: 'Invalid path' };
  }
  const normalized = relPath.replace(/\\/g, '/').replace(/^\/+/, '');
  const parts = normalized.split('/');
  if (parts.some((p) => !p || p === '.' || p === '..' || p.startsWith('.') || SKIP_DIRS.has(p))) {
    return { status: 403, error: 'Path not allowed' };
  }
  const ext = path.extname(normalized).toLowerCase();
  if (!ALLOWED_EXTS.has(ext)) {
    return { status: 403, error: 'File type not allowed' };
  }
  const resolved = path.resolve(ROOT, normalized);
  const relCheck = path.relative(ROOT, resolved);
  if (!relCheck || relCheck.startsWith('..') || path.isAbsolute(relCheck)) {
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
  const realRel = path.relative(REAL_ROOT, real);
  if (!realRel || realRel.startsWith('..') || path.isAbsolute(realRel)) {
    return { status: 403, error: 'Path outside workspace' };
  }
  if (stat.size > 512 * 1024) {
    return { status: 413, error: 'File too large to preview' };
  }
  const content = fs.readFileSync(real, 'utf8');
  return { status: 200, path: normalized, bytes: stat.size, content };
}

const HTML = `<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>Jin Agent — Rust Workspace</title>
  <style>
    :root { color-scheme: dark; --bg: #0c0f14; --panel: #131820; --line: #232b36; --text: #e6edf3; --muted: #8b949e; --accent: #58a6ff; --ok: #3fb950; }
    * { box-sizing: border-box; }
    body { margin: 0; font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace; background: var(--bg); color: var(--text); height: 100vh; display: flex; flex-direction: column; }
    header { padding: 14px 20px; border-bottom: 1px solid var(--line); background: var(--panel); display: flex; align-items: baseline; justify-content: space-between; gap: 16px; flex-wrap: wrap; }
    header h1 { margin: 0; font-size: 16px; font-weight: 600; }
    header span { font-size: 12px; color: var(--muted); }
    .meta { display: flex; gap: 16px; padding: 10px 20px; border-bottom: 1px solid var(--line); font-size: 12px; color: var(--muted); flex-wrap: wrap; }
    .meta strong { color: var(--text); }
    main { flex: 1; display: grid; grid-template-columns: 300px 1fr; min-height: 0; }
    aside { border-right: 1px solid var(--line); overflow-y: auto; background: var(--panel); padding: 12px; }
    aside h2 { margin: 12px 0 6px; font-size: 11px; text-transform: uppercase; letter-spacing: 0.08em; color: var(--muted); }
    aside h2:first-child { margin-top: 0; }
    .crates { display: grid; gap: 4px; margin-bottom: 12px; }
    .crate { padding: 6px 8px; border: 1px solid var(--line); border-radius: 4px; display: flex; justify-content: space-between; font-size: 12px; cursor: pointer; background: var(--bg); color: var(--text); text-align: left; }
    .crate:hover, .crate.active { border-color: var(--accent); color: var(--accent); }
    .filter { width: 100%; padding: 6px 8px; margin-bottom: 8px; border: 1px solid var(--line); border-radius: 4px; background: var(--bg); color: var(--text); font: inherit; font-size: 12px; }
    .files { display: grid; gap: 2px; }
    .file { background: transparent; border: none; color: var(--muted); font: inherit; font-size: 12px; text-align: left; padding: 4px 6px; border-radius: 4px; cursor: pointer; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
    .file:hover { background: #1c2430; color: var(--text); }
    .file.active { background: #1c2430; color: var(--accent); }
    section { display: flex; flex-direction: column; min-width: 0; min-height: 0; }
    .viewer-bar { padding: 8px 16px; border-bottom: 1px solid var(--line); font-size: 12px; color: var(--muted); display: flex; justify-content: space-between; }
    pre { margin: 0; padding: 16px; overflow: auto; flex: 1; font-size: 12px; line-height: 1.55; white-space: pre; tab-size: 4; }
    .hint { color: var(--ok); }
    @media (max-width: 760px) { main { grid-template-columns: 1fr; grid-template-rows: 220px 1fr; } aside { border-right: none; border-bottom: 1px solid var(--line); } }
  </style>
</head>
<body>
  <header>
    <h1>Jin Agent <span id="ver"></span></h1>
    <span>Pure Rust Workspace (web simulation removed)</span>
  </header>
  <div class="meta">
    <span>Crates: <strong id="crate-count">-</strong></span>
    <span>Rust files: <strong id="rs-count">-</strong></span>
    <span>Run locally: <strong class="hint">cargo build --release &amp;&amp; cargo test --workspace</strong></span>
  </div>
  <main>
    <aside>
      <h2>Crates</h2>
      <div class="crates" id="crates"></div>
      <h2>Files</h2>
      <input class="filter" id="filter" placeholder="Filter files..." />
      <div class="files" id="files"></div>
    </aside>
    <section>
      <div class="viewer-bar"><span id="active-path">Select a file</span><span id="active-bytes"></span></div>
      <pre id="code">Loading workspace...</pre>
    </section>
  </main>
  <script>
    const state = { files: [], crateFilter: '', activePath: '' };
    const cratesEl = document.getElementById('crates');
    const filesEl = document.getElementById('files');
    const filterEl = document.getElementById('filter');
    const codeEl = document.getElementById('code');
    const pathEl = document.getElementById('active-path');
    const bytesEl = document.getElementById('active-bytes');

    function renderFiles() {
      const q = filterEl.value.trim().toLowerCase();
      const filtered = state.files.filter((f) => {
        if (state.crateFilter && !f.path.startsWith(state.crateFilter + '/')) return false;
        if (q && !f.path.toLowerCase().includes(q)) return false;
        return true;
      });
      filesEl.replaceChildren();
      for (const f of filtered) {
        const btn = document.createElement('button');
        btn.className = 'file' + (f.path === state.activePath ? ' active' : '');
        btn.textContent = f.path;
        btn.title = f.path;
        btn.onclick = () => openFile(f.path);
        filesEl.appendChild(btn);
      }
    }

    async function openFile(filePath) {
      state.activePath = filePath;
      renderFiles();
      pathEl.textContent = filePath;
      bytesEl.textContent = '';
      codeEl.textContent = 'Loading...';
      const res = await fetch('/api/file?path=' + encodeURIComponent(filePath));
      const data = await res.json();
      if (!res.ok) {
        codeEl.textContent = data.error || 'Failed to read file';
        return;
      }
      bytesEl.textContent = data.bytes.toLocaleString() + ' bytes';
      codeEl.textContent = data.content;
    }

    async function init() {
      const res = await fetch('/api/workspace');
      const data = await res.json();
      document.getElementById('ver').textContent = 'v' + data.version;
      document.getElementById('crate-count').textContent = String(data.crates.length);
      document.getElementById('rs-count').textContent = String(data.rustFiles);
      state.files = data.files;

      const allBtn = document.createElement('button');
      allBtn.className = 'crate active';
      allBtn.textContent = 'All crates (' + data.totalFiles + ')';
      allBtn.onclick = () => {
        state.crateFilter = '';
        for (const el of cratesEl.children) el.classList.remove('active');
        allBtn.classList.add('active');
        renderFiles();
      };
      cratesEl.appendChild(allBtn);

      for (const c of data.crates) {
        const btn = document.createElement('button');
        btn.className = 'crate';
        const left = document.createElement('span');
        left.textContent = c.name;
        const right = document.createElement('span');
        right.textContent = c.rsFiles + ' .rs';
        right.style.color = '#8b949e';
        btn.append(left, right);
        btn.onclick = () => {
          state.crateFilter = c.name;
          for (const el of cratesEl.children) el.classList.remove('active');
          btn.classList.add('active');
          renderFiles();
        };
        cratesEl.appendChild(btn);
      }

      renderFiles();
      const first = data.files.find((f) => f.path === 'Cargo.toml') || data.files[0];
      if (first) openFile(first.path);
    }

    filterEl.addEventListener('input', renderFiles);
    init().catch((err) => { codeEl.textContent = String(err); });
  </script>
</body>
</html>
`;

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
    const result = safeReadFile(url.searchParams.get('path') || '');
    if (result.status !== 200) {
      return sendJson(res, result.status, { error: result.error });
    }
    return sendJson(res, 200, result);
  }
  if (url.pathname === '/' || url.pathname === '/index.html') {
    res.writeHead(200, {
      'Content-Type': 'text/html; charset=utf-8',
      'Cache-Control': 'no-store',
    });
    res.end(req.method === 'HEAD' ? undefined : HTML);
    return;
  }
  return sendJson(res, 404, { error: 'Not found' });
});

server.listen(PORT, HOST, () => {
  console.log(`Jin Agent workspace server listening on http://${HOST}:${PORT}`);
});
