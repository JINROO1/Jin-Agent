import test from 'node:test';
import assert from 'node:assert/strict';
import {
  detectFileLanguage,
  filterWorkspaceFiles,
  formatBytes,
  getPreviewDeviceWidth,
  isSafeRelativePath,
  parseUnifiedDiff,
  partitionExtensions,
  validatePreviewUrl,
} from './workbench';

test('validatePreviewUrl allows localhost and blocks unsafe schemes', () => {
  assert.equal(validatePreviewUrl('http://localhost:5173').ok, true);
  assert.equal(validatePreviewUrl('http://127.0.0.1:3000/app').ok, true);
  assert.equal(validatePreviewUrl('javascript:alert(1)').ok, false);
  assert.equal(validatePreviewUrl('data:text/html,<h1>hi</h1>').ok, false);
  assert.equal(validatePreviewUrl('file:///etc/passwd').ok, false);
  assert.equal(validatePreviewUrl('http://169.254.169.254/latest/meta-data').ok, false);
  assert.equal(validatePreviewUrl('https://example.com').ok, false);
  assert.equal(validatePreviewUrl('https://example.com', true).ok, true);
});

test('getPreviewDeviceWidth returns expected frame widths', () => {
  assert.equal(getPreviewDeviceWidth('mobile'), 390);
  assert.equal(getPreviewDeviceWidth('tablet'), 768);
  assert.equal(getPreviewDeviceWidth('desktop'), null);
});

test('formatBytes formats human-readable sizes', () => {
  assert.equal(formatBytes(0), '0 B');
  assert.equal(formatBytes(512), '512 B');
  assert.equal(formatBytes(2048), '2.0 KB');
  assert.equal(formatBytes(15 * 1024), '15 KB');
  assert.equal(formatBytes(2 * 1024 * 1024), '2.00 MB');
});

test('filterWorkspaceFiles filters by crate and query', () => {
  const files = [
    { path: 'jin-core/src/lib.rs', bytes: 100 },
    { path: 'jin-core/src/agent.rs', bytes: 200 },
    { path: 'jin-ext/src/manager.rs', bytes: 300 },
  ];
  assert.equal(filterWorkspaceFiles(files, 'jin-core', '').length, 2);
  assert.deepEqual(
    filterWorkspaceFiles(files, 'jin-core', 'agent').map((f) => f.path),
    ['jin-core/src/agent.rs'],
  );
});

test('parseUnifiedDiff classifies header, add, del, and context lines', () => {
  const lines = parseUnifiedDiff('@@ -1,2 +1,2 @@\n-old\n+new\n same');
  assert.deepEqual(
    lines.map((l) => l.kind),
    ['hdr', 'del', 'add', 'ctx'],
  );
});

test('partitionExtensions keeps desktop and terminal UI extensions strictly separated', () => {
  const result = partitionExtensions([
    {
      name: 'desk-inspector',
      version: '1.0.0',
      description: 'Desktop dock panel',
      target: 'desktop',
      trustState: 'trusted',
      capabilities: [],
      toolsCount: 0,
      providersCount: 0,
      hasDesktopUi: true,
      hasTuiUi: false,
      sourceDir: '~/.jin/agent/desktop-extensions',
    },
    {
      name: 'tui-status',
      version: '1.0.0',
      description: 'Terminal status bar widget',
      target: 'tui',
      trustState: 'trusted',
      capabilities: [],
      toolsCount: 0,
      providersCount: 0,
      hasDesktopUi: false,
      hasTuiUi: true,
      sourceDir: '~/.jin/agent/extensions',
    },
    {
      name: 'shared-search',
      version: '1.0.0',
      description: 'Functional tool',
      target: 'both',
      trustState: 'trusted',
      capabilities: ['fs:read'],
      toolsCount: 1,
      providersCount: 0,
      hasDesktopUi: false,
      hasTuiUi: false,
      sourceDir: '~/.jin/agent/extensions',
    },
  ]);
  assert.deepEqual(result.desktop.map((e) => e.name), ['desk-inspector']);
  assert.deepEqual(result.terminal.map((e) => e.name), ['tui-status']);
  assert.deepEqual(result.shared.map((e) => e.name), ['shared-search']);
});

test('isSafeRelativePath rejects traversal and hidden paths', () => {
  assert.equal(isSafeRelativePath('jin-core/src/lib.rs'), true);
  assert.equal(isSafeRelativePath('../secret.txt'), false);
  assert.equal(isSafeRelativePath('/etc/passwd'), false);
  assert.equal(isSafeRelativePath('.env'), false);
  assert.equal(isSafeRelativePath('node_modules/pkg/index.js'), false);
  assert.equal(detectFileLanguage('docs/ARCHITECTURE.md'), 'Markdown');
});
