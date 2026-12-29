import test from 'node:test';
import assert from 'node:assert/strict';
import {
  detectFileLanguage,
  estimateSessionCostUsd,
  filterFileMentions,
  filterSafeDesktopCssVars,
  filterSlashCommands,
  filterWorkspaceFiles,
  formatBytes,
  formatUsdCost,
  getPreviewDeviceWidth,
  hydrateSessionTurns,
  isSafeRelativePath,
  parseComposerSpecialInput,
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

test('hydrateSessionTurns pairs tool outputs onto assistant tool call cards', () => {
  const turns = hydrateSessionTurns([
    {
      id: 'u1',
      role: 'user',
      content: 'List files',
      timestamp: '2026-12-28T10:00:00Z',
    },
    {
      id: 'a1',
      role: 'assistant',
      content: 'Checking workspace...',
      tool_calls: [{ id: 'c1', name: 'ls', arguments: '{}' }],
      timestamp: '2026-12-28T10:00:01Z',
    },
    {
      id: 't1',
      role: 'tool',
      content: 'Cargo.toml\njin-core/',
      tool_name: 'ls',
      tool_call_id: 'c1',
      tool_success: true,
      timestamp: '2026-12-28T10:00:02Z',
    },
  ]);
  assert.equal(turns.length, 2);
  assert.equal(turns[1].toolCalls.length, 1);
  assert.equal(turns[1].toolCalls[0].tool, 'ls');
  assert.equal(turns[1].toolCalls[0].output, 'Cargo.toml\njin-core/');
  assert.equal(turns[1].toolCalls[0].status, 'ok');
});

test('filterSafeDesktopCssVars allows only safe --jin-* custom properties', () => {
  const out = filterSafeDesktopCssVars({
    '--jin-accent': '#2dd4bf',
    '--bad-var': '#fff',
    '--jin-evil': 'url(https://evil.example/a)',
    '--jin-semi': '#fff; color: red',
  });
  assert.deepEqual(out, { '--jin-accent': '#2dd4bf' });
});

test('filterSlashCommands matches commands by prefix and keywords', () => {
  const diffHits = filterSlashCommands('diff');
  assert.equal(diffHits[0].name, '/diff');
  const emptyHits = filterSlashCommands('');
  assert.ok(emptyHits.length >= 5);
  const helpHits = filterSlashCommands('/he');
  assert.equal(helpHits[0].name, '/help');
});

test('parseComposerSpecialInput detects slash command and @file tokens', () => {
  assert.deepEqual(parseComposerSpecialInput('/diff'), { type: 'slash', token: '/diff' });
  assert.deepEqual(parseComposerSpecialInput('/doctor'), { type: 'slash', token: '/doctor' });
  assert.deepEqual(parseComposerSpecialInput('Check @src/App.tsx'), {
    type: 'mention',
    token: 'src/App.tsx',
  });
  assert.deepEqual(parseComposerSpecialInput('Normal prompt'), { type: 'none', token: '' });
});

test('filterFileMentions filters files by path substring', () => {
  const files = [
    { path: 'src/App.tsx', bytes: 100 },
    { path: 'src/components/Sidebar.tsx', bytes: 200 },
    { path: 'docs/ARCHITECTURE.md', bytes: 300 },
  ];
  const hits = filterFileMentions('side', files);
  assert.equal(hits.length, 1);
  assert.equal(hits[0].path, 'src/components/Sidebar.tsx');
});

test('estimateSessionCostUsd and formatUsdCost calculate tiered pricing accurately', () => {
  assert.equal(estimateSessionCostUsd(0), 0);
  assert.equal(formatUsdCost(0), '$0.00');
  const cost = estimateSessionCostUsd(100_000, 'claude-3-5-sonnet');
  assert.equal(Number(cost.toFixed(2)), 0.3);
  assert.equal(formatUsdCost(cost), '$0.30');
  assert.equal(formatUsdCost(0.002), '<$0.01');
});


