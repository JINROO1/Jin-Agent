import crypto from 'node:crypto';
import fs from 'node:fs';
import http from 'node:http';
import path from 'node:path';
import { spawn } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const ROOT = path.dirname(fileURLToPath(import.meta.url));
const DIST_DIR = path.join(ROOT, 'jin-desktop', 'dist');
const ASSETS_DIR = path.join(ROOT, 'docs', 'assets');
const PORT = Number(process.env.PORT || 3000);
const HOST = '0.0.0.0';

const BRIDGE_PORT = Number(process.env.JIN_BRIDGE_PORT || 3089);
const BRIDGE_HOST = '127.0.0.1';
const BRIDGE_TOKEN = crypto.randomBytes(32).toString('hex');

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

let bridgeChild = null;
let bridgeReady = false;

function findBridgeBinary() {
  const ext = process.platform === 'win32' ? '.exe' : '';
  const candidates = [
    path.join(ROOT, 'target', 'release', `jin-desktop-bridge${ext}`),
    path.join(ROOT, 'target', 'debug', `jin-desktop-bridge${ext}`),
  ];
  return candidates.find((p) => fs.existsSync(p)) || null;
}

function startBridgeIfAvailable() {
  const bin = findBridgeBinary();
  if (!bin) {
    console.warn('jin-desktop-bridge binary not built; /api/* requires cargo build -p jin-desktop-host --bin jin-desktop-bridge');
    return;
  }
  bridgeChild = spawn(bin, [], {
    cwd: ROOT,
    stdio: ['ignore', 'pipe', 'pipe'],
    env: {
      ...process.env,
      JIN_BRIDGE_PORT: String(BRIDGE_PORT),
      JIN_BRIDGE_TOKEN: BRIDGE_TOKEN,
      JIN_WORKSPACE_ROOT: ROOT,
    },
  });
  bridgeChild.stdout.on('data', (d) => process.stdout.write(`[bridge] ${d}`));
  bridgeChild.stderr.on('data', (d) => process.stderr.write(`[bridge] ${d}`));
  bridgeChild.on('exit', (code) => {
    bridgeReady = false;
    bridgeChild = null;
    console.warn(`jin-desktop-bridge exited with code ${code}`);
  });
  bridgeReady = true;
}

function cleanupBridge() {
  if (bridgeChild) {
    try {
      bridgeChild.kill('SIGTERM');
    } catch {
      // ignore
    }
    bridgeChild = null;
  }
}

process.on('SIGINT', () => {
  cleanupBridge();
  process.exit(0);
});
process.on('SIGTERM', () => {
  cleanupBridge();
  process.exit(0);
});
process.on('exit', cleanupBridge);

function sendJson(res, status, payload) {
  const body = JSON.stringify(payload);
  res.writeHead(status, {
    'Content-Type': 'application/json; charset=utf-8',
    'Cache-Control': 'no-store',
  });
  res.end(body);
}

function serveStaticConfined(res, method, baseDir, reqRelPath) {
  let realBase;
  try {
    realBase = fs.realpathSync(baseDir);
  } catch {
    return false;
  }
  let cleanRel;
  try {
    cleanRel = decodeURIComponent(reqRelPath).replace(/\\/g, '/').replace(/^\/+/, '');
  } catch {
    return false;
  }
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

function isMutationMethod(method) {
  return method === 'POST' || method === 'PUT' || method === 'PATCH' || method === 'DELETE';
}

function checkSameOriginOrHeader(req) {
  if (req.headers['x-jin-client'] === 'desktop') return true;
  const origin = req.headers.origin;
  const host = req.headers['x-forwarded-host'] || req.headers.host;
  if (!origin || !host) return false;
  try {
    const parsed = new URL(origin);
    return parsed.host === host;
  } catch {
    return false;
  }
}

function proxyToBridge(req, res, targetPath, isSse = false, attempt = 0) {
  if (!bridgeReady && !bridgeChild) {
    return sendJson(res, 503, {
      error: 'Jin Rust bridge daemon is not running. Build it with: cargo build -p jin-desktop-host --bin jin-desktop-bridge',
    });
  }
  const headers = {
    Authorization: `Bearer ${BRIDGE_TOKEN}`,
  };
  if (req.headers['content-type']) {
    headers['Content-Type'] = req.headers['content-type'];
  }
  if (req.headers['content-length']) {
    headers['Content-Length'] = req.headers['content-length'];
  }

  const upstream = http.request(
    {
      hostname: BRIDGE_HOST,
      port: BRIDGE_PORT,
      path: targetPath,
      method: req.method,
      headers,
      timeout: isSse ? 0 : 120_000,
    },
    (upRes) => {
      const outHeaders = {
        'Content-Type': upRes.headers['content-type'] || (isSse ? 'text/event-stream' : 'application/json; charset=utf-8'),
        'Cache-Control': isSse ? 'no-cache' : 'no-store',
      };
      if (isSse) {
        outHeaders.Connection = 'keep-alive';
        outHeaders['X-Accel-Buffering'] = 'no';
      }
      res.writeHead(upRes.statusCode || 502, outHeaders);
      upRes.pipe(res);
    },
  );

  upstream.on('error', (err) => {
    if (err.code === 'ECONNREFUSED' && attempt < 15 && req.method === 'GET') {
      setTimeout(() => proxyToBridge(req, res, targetPath, isSse, attempt + 1), 150);
      return;
    }
    if (!res.headersSent) {
      sendJson(res, 502, { error: `Bridge connection failed: ${err.message}` });
    } else {
      res.end();
    }
  });

  req.on('close', () => {
    if (isSse) upstream.destroy();
  });

  if (req.method === 'GET' || req.method === 'HEAD') {
    upstream.end();
  } else {
    req.pipe(upstream);
  }
}

const server = http.createServer((req, res) => {
  const url = new URL(req.url || '/', `http://${HOST}:${PORT}`);

  if (url.pathname === '/healthz') {
    return sendJson(res, 200, { ok: true, bridge: bridgeReady });
  }

  // Real SSE stream from jin-desktop-bridge (jin-core AgentEvent + Approvals + PreviewReload).
  if (url.pathname === '/api/events') {
    if (req.method !== 'GET') return sendJson(res, 405, { error: 'Method not allowed' });
    return proxyToBridge(req, res, '/events', true);
  }

  // Confined preview asset route served through the Rust DesktopHost.
  if (url.pathname.startsWith('/preview-fs/')) {
    if (req.method !== 'GET' && req.method !== 'HEAD') {
      return sendJson(res, 405, { error: 'Method not allowed' });
    }
    const rel = url.pathname.slice('/preview-fs/'.length);
    return proxyToBridge(req, res, `/preview/asset?path=${encodeURIComponent(rel)}`, false);
  }

  // All real /api/* endpoints proxy directly to the pure-Rust jin-desktop-bridge.
  if (url.pathname.startsWith('/api/')) {
    if (isMutationMethod(req.method) && !checkSameOriginOrHeader(req)) {
      return sendJson(res, 403, { error: 'Missing required X-Jin-Client header or matching origin.' });
    }
    const bridgePath = url.pathname.slice('/api'.length) + url.search;
    return proxyToBridge(req, res, bridgePath, false);
  }

  if (req.method !== 'GET' && req.method !== 'HEAD') {
    return sendJson(res, 405, { error: 'Method not allowed' });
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

startBridgeIfAvailable();

server.listen(PORT, HOST, () => {
  console.log(`Jin Desktop workspace server listening on http://${HOST}:${PORT}`);
});
