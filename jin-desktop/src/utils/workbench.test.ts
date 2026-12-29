import test from 'node:test';
import assert from 'node:assert/strict';
import {
  detectFileLanguage,
  estimateSessionCostUsd,
  extractPinnedTurnIds,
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

test('theme registry defines 30 themes covering all 29 TUI palettes', async () => {
  const { THEME_REGISTRY, filterThemes, isValidThemeId, getThemeDefinition } = await import('./themes');
  assert.equal(THEME_REGISTRY.length, 30);
  const pureBlack = THEME_REGISTRY.filter((t) => t.swatch === '#000000');
  assert.equal(pureBlack.length, 8);
  assert.equal(filterThemes('', 'amoled').length, 9);
  assert.equal(filterThemes('tokyo', 'dark').length, 1);
  assert.equal(filterThemes('', 'light').length, 3);
  assert.equal(isValidThemeId('neo-terminal'), true);
  assert.equal(isValidThemeId('rose-pine-dawn'), true);
  assert.equal(isValidThemeId('amoled-cyan'), true);
  assert.equal(isValidThemeId('nonexistent-theme'), false);
  assert.equal(getThemeDefinition('paper').isDark, false);
  assert.equal(getThemeDefinition('solarized-light').isDark, false);
  assert.equal(getThemeDefinition('amoled-violet').isDark, true);
});

test('i18n returns localized English and Spanish strings', async () => {
  const { getStrings, normalizeLanguage } = await import('./i18n');
  assert.equal(normalizeLanguage('es'), 'es');
  assert.equal(normalizeLanguage('fr'), 'en');
  assert.equal(getStrings('en').workbench, 'Workbench');
  assert.equal(getStrings('es').workbench, 'Espacio de trabajo');
  assert.equal(getStrings('es').allThemes, 'Todos los temas');
  assert.equal(getStrings('es').memories, 'Memorias');
});

test('parity helpers extract code blocks, filter history, and format prompt modes', async () => {
  const { extractCopyableItems, filterHistoryFuzzy, formatPromptWithMode, isPromptMode, estimateTurnTokens } = await import('./parity');
  assert.equal(isPromptMode('plan'), true);
  assert.equal(isPromptMode('bogus'), false);
  assert.equal(formatPromptWithMode('hi', 'default'), 'hi');
  assert.equal(formatPromptWithMode('hi', 'review'), '[mode:review] hi');

  const history = ['refactor auth module', 'fix css overflow on mobile', 'run cargo test'];
  assert.deepEqual(filterHistoryFuzzy(history, 'fix mobile'), ['fix css overflow on mobile']);

  const items = extractCopyableItems([
    {
      id: 'a1',
      role: 'assistant',
      timestamp: '12:00',
      text: 'Here you go:\n```rust\nfn main() {}\n```',
    },
  ]);
  assert.equal(items.length, 2);
  assert.equal(items[0].kind, 'code');
  assert.equal(items[0].language, 'rust');
  assert.equal(items[0].content, 'fn main() {}');
  assert.equal(items[1].kind, 'reply');

  assert.ok(estimateTurnTokens([{ id: '1', role: 'user', timestamp: '12:00', text: 'abcd'.repeat(10) }]) > 0);
});

test('SLASH_COMMANDS achieves full TUI parity command coverage', async () => {
  const { SLASH_COMMANDS } = await import('../data/commands');
  const ids = new Set(SLASH_COMMANDS.map((c) => c.id));
  for (const required of [
    'diff', 'review', 'commit', 'run', 'cd', 'checkpoints', 'rollback', 'context',
    'mode', 'thinking', 'templates', 'agent', 'agents', 'memories', 'model', 'models', 'provider',
    'login', 'attach', 'edit-prompt', 'retry', 'undo', 'queue', 'tools', 'tree', 'sessions',
    'new', 'resume', 'fork', 'rename', 'delete', 'save', 'compact', 'export', 'search',
    'history', 'copy', 'pin', 'pins', 'latest', 'clear', 'theme', 'focus', 'density',
    'bell', 'lang', 'stats', 'cost', 'logs', 'doctor', 'mcp', 'ext', 'create', 'docs', 'bansos', 'help',
    'quit', 'exit',
  ]) {
    assert.ok(ids.has(required), `missing slash command /${required}`);
  }
});

test('suggestSlashArguments completes 2nd-token options across slash commands', async () => {
  const { suggestSlashArguments } = await import('./parity');
  const themes = ['obsidian', 'amoled-cyan', 'tokyo-night'];
  const sessions = [{ id: 'sess-12345678', name: 'Refactor API' }];

  const themeHits = suggestSlashArguments('/theme am', themes, sessions);
  assert.equal(themeHits.length, 1);
  assert.equal(themeHits[0].insertText, '/theme amoled-cyan');

  const modeHits = suggestSlashArguments('/mode p', themes, sessions);
  assert.equal(modeHits[0].value, 'plan');

  const thinkHits = suggestSlashArguments('/thinking ', themes, sessions);
  assert.deepEqual(
    thinkHits.map((h) => h.value),
    ['off', 'low', 'medium', 'high'],
  );

  assert.deepEqual(
    suggestSlashArguments('/lang ', themes, sessions).map((h) => h.value),
    ['en', 'es'],
  );

  assert.equal(suggestSlashArguments('/rollback 2', themes, sessions)[0].insertText, '/rollback 2');
  assert.equal(suggestSlashArguments('/sessions ref', themes, sessions)[0].value, 'sess-12345678');
  assert.ok(suggestSlashArguments('/bansos ', themes, sessions).some((h) => h.value === 'warp'));
  assert.equal(suggestSlashArguments('/create ex', themes, sessions)[0].value, 'extension ');
  assert.deepEqual(suggestSlashArguments('/theme', themes, sessions), []);
});

test('parseSubmitPlanArgs and parseAskArgs validate structured tool payloads', async () => {
  const { parseSubmitPlanArgs, parseAskArgs } = await import('./parity');

  const plan = parseSubmitPlanArgs(
    JSON.stringify({ title: 'Build API', summary: 'REST layer', steps: ['Define schema', 'Add routes'] }),
  );
  assert.deepEqual(plan, {
    title: 'Build API',
    summary: 'REST layer',
    steps: ['Define schema', 'Add routes'],
  });
  assert.equal(parseSubmitPlanArgs('{"title":"","steps":[]}'), null);
  assert.equal(parseSubmitPlanArgs('not-json'), null);

  const ask = parseAskArgs(
    JSON.stringify({
      question: 'Which target?',
      options: ['Cloudflare', { label: 'Vercel' }],
      allow_custom: false,
    }),
  );
  assert.deepEqual(ask, {
    question: 'Which target?',
    options: ['Cloudflare', 'Vercel'],
    allowCustom: false,
  });
  assert.equal(parseAskArgs('{"choices":["A"]}'), null);
  assert.equal(parseAskArgs('{bad'), null);
});

test('suggestSlashArguments localizes descriptions in ES and EN', async () => {
  const { suggestSlashArguments } = await import('./parity');
  const themes = ['obsidian'];
  const enHit = suggestSlashArguments('/theme ', themes, [], 8, 'en')[0];
  const esHit = suggestSlashArguments('/theme ', themes, [], 8, 'es')[0];
  assert.equal(enHit.description, 'Switch theme to obsidian');
  assert.equal(esHit.description, 'Cambiar tema a obsidian');

  const esRollback = suggestSlashArguments('/rollback 2', themes, [], 8, 'es')[0];
  assert.equal(esRollback.description, 'Revertir últimos 2 puntos de control');

  const esQueue = suggestSlashArguments('/queue ', themes, [], 8, 'es')[0];
  assert.equal(esQueue.description, 'Vaciar prompts en cola');
});

test('parseModelProviderSwitch handles direct /model and /provider switches', async () => {
  const { parseModelProviderSwitch } = await import('./parity');
  assert.equal(parseModelProviderSwitch('model', ''), null);
  assert.equal(parseModelProviderSwitch('provider', '   '), null);
  assert.equal(parseModelProviderSwitch('theme', 'nord'), null);
  assert.deepEqual(parseModelProviderSwitch('model', 'openai/gpt-4o'), {
    kind: 'model',
    value: 'openai/gpt-4o',
    patch: { defaultModel: 'openai/gpt-4o' },
  });
  assert.deepEqual(parseModelProviderSwitch('provider', 'deepseek'), {
    kind: 'provider',
    value: 'deepseek',
    patch: { defaultProvider: 'deepseek' },
  });
});

test('parseBansosSlashArgs maps subcommands accurately', async () => {
  const { parseBansosSlashArgs } = await import('./parity');
  assert.equal(parseBansosSlashArgs(''), null);
  assert.equal(parseBansosSlashArgs('status'), null);
  assert.equal(parseBansosSlashArgs('warp'), null);
  assert.deepEqual(parseBansosSlashArgs('on'), { action: 'on' });
  assert.deepEqual(parseBansosSlashArgs('models'), { action: 'refresh-models' });
  assert.deepEqual(parseBansosSlashArgs('warp hop'), { action: 'warp_hop' });
  assert.deepEqual(parseBansosSlashArgs('warp proactive on'), { action: 'warp_proactive_on' });
  assert.deepEqual(parseBansosSlashArgs('url https://relay.example My Relay'), {
    action: 'url',
    arg: 'https://relay.example',
    label: 'My Relay',
  });
  assert.deepEqual(parseBansosSlashArgs('remove https://relay.example'), {
    action: 'remove',
    arg: 'https://relay.example',
  });
});

test('filterFileMentions suggests virtual @diff/@staged/@errors/@repo context targets', () => {
  const files = [
    { path: 'src/App.tsx', bytes: 100 },
    { path: 'docs/README.md', bytes: 50 },
  ];
  const diffHits = filterFileMentions('dif', files);
  assert.equal(diffHits[0].path, 'diff');
  const repoHits = filterFileMentions('rep', files);
  assert.equal(repoHits[0].path, 'repo');
  const allDefault = filterFileMentions('', files, 6);
  assert.equal(allDefault[0].path, 'diff');
  assert.ok(allDefault.some((f) => f.path === 'src/App.tsx'));
});

test('parseDataUrlToImageAttachment extracts valid base64 payloads and rejects invalid data', async () => {
  const { parseDataUrlToImageAttachment } = await import('./parity');
  const parsed = parseDataUrlToImageAttachment(
    'screen.png',
    'data:image/png;base64,iVBORw0KGgo=',
    'image/png',
    8,
  );
  assert.deepEqual(parsed, {
    name: 'screen.png',
    mime: 'image/png',
    base64: 'iVBORw0KGgo=',
    bytes: 8,
  });
  assert.equal(parseDataUrlToImageAttachment('notes.txt', 'data:text/plain;base64,SGVsbG8='), null);
  assert.equal(parseDataUrlToImageAttachment('empty.png', undefined), null);
});

test('parseTodoToolOutput and extractLatestTodos parse active Jin task checklist', async () => {
  const { parseTodoToolOutput, extractLatestTodos } = await import('./parity');
  assert.deepEqual(parseTodoToolOutput('(empty todo list)'), []);
  const entries = parseTodoToolOutput(
    '[done] #1: Audit desktop parity\n[in_progress] #2: Wire @mentions\n[pending] #3: Verify UI',
  );
  assert.deepEqual(entries, [
    { id: 1, status: 'done', title: 'Audit desktop parity' },
    { id: 2, status: 'in_progress', title: 'Wire @mentions' },
    { id: 3, status: 'pending', title: 'Verify UI' },
  ]);

  const latest = extractLatestTodos([
    {
      id: 'a1',
      role: 'assistant',
      text: '',
      timestamp: '10:00',
      toolCalls: [
        {
          callId: 't1',
          tool: 'todo',
          args: '{}',
          status: 'ok',
          output: '[pending] #1: Old task',
          progressLines: [],
        },
        {
          callId: 't2',
          tool: 'todo',
          args: '{}',
          status: 'ok',
          output: '[in_progress] #1: Current task',
          progressLines: [],
        },
      ],
    },
  ]);
  assert.deepEqual(latest, [{ id: 1, status: 'in_progress', title: 'Current task' }]);
});

test('hydrateSessionTurns preserves multimodal user attachments', () => {
  const turns = hydrateSessionTurns([
    {
      id: 'u-img',
      role: 'user',
      content: 'Check screenshot',
      attachments: [
        {
          path: 'shot.png',
          mime: 'image/png',
          base64: 'AAAA',
          bytes: 3,
        },
      ],
      timestamp: '2026-12-28T10:00:00Z',
    },
  ]);
  assert.equal(turns[0].attachments?.length, 1);
  assert.equal(turns[0].attachments?.[0].name, 'shot.png');
  assert.equal(turns[0].attachments?.[0].base64, 'AAAA');
});

test('parseBansosSlashArgs handles deploy targets and list subcommand', async () => {
  const { parseBansosSlashArgs } = await import('./parity');
  assert.equal(parseBansosSlashArgs('list'), null);
  assert.deepEqual(parseBansosSlashArgs('deploy'), {
    action: 'deploy',
    target: 'cloudflare',
    arg: undefined,
    label: undefined,
  });
  assert.deepEqual(parseBansosSlashArgs('deploy vercel tok123 my-relay'), {
    action: 'deploy',
    target: 'vercel',
    arg: 'tok123',
    label: 'my-relay',
  });
  assert.deepEqual(parseBansosSlashArgs('deploy cf tok999'), {
    action: 'deploy',
    target: 'cloudflare',
    arg: 'tok999',
    label: undefined,
  });
});

test('parseProviderViewArgs and parseAttachPathArg handle edge cases', async () => {
  const { parseProviderViewArgs, parseAttachPathArg } = await import('./parity');
  assert.deepEqual(parseProviderViewArgs('provider', 'add'), { openCustom: true });
  assert.deepEqual(parseProviderViewArgs('login', 'OpenRouter'), {
    openCustom: false,
    providerId: 'openrouter',
  });
  assert.deepEqual(parseProviderViewArgs('models', '  '), { openCustom: false });
  assert.equal(parseAttachPathArg('  "src/App.tsx"  '), 'src/App.tsx');
  assert.equal(parseAttachPathArg('   '), null);
});

test('suggestSlashArguments suggests /ext, /mcp, /provider, and /bansos subcommands', async () => {
  const { suggestSlashArguments } = await import('./parity');
  assert.ok(suggestSlashArguments('/ext ', [], []).some((h) => h.value === 'refresh'));
  assert.ok(suggestSlashArguments('/ext ', [], []).some((h) => h.value === 'panel '));
  assert.deepEqual(
    suggestSlashArguments('/mcp ', [], []).map((h) => h.value),
    ['list', 'test'],
  );
  assert.equal(suggestSlashArguments('/provider ', [], [])[0].value, 'add');
  assert.ok(suggestSlashArguments('/bansos ', [], []).some((h) => h.value === 'deploy'));
  assert.ok(suggestSlashArguments('/bansos ', [], []).some((h) => h.value === 'list'));
  assert.deepEqual(
    suggestSlashArguments('/agent ', [], []).map((h) => h.value),
    ['new', 'use default', 'list'],
  );
});

test('hydrateSessionTurns preserves pinned flag and extractPinnedTurnIds collects pinned turn IDs', () => {
  const turns = hydrateSessionTurns([
    {
      id: 'u-pin',
      role: 'user',
      content: 'Audit crate',
      timestamp: '2026-12-28T10:00:00Z',
    },
    {
      id: 'a-pin',
      role: 'assistant',
      content: 'Key architectural finding',
      pinned: true,
      timestamp: '2026-12-28T10:00:01Z',
    },
  ]);
  assert.equal(turns[0].pinned, false);
  assert.equal(turns[1].pinned, true);
  assert.deepEqual(extractPinnedTurnIds(turns), ['a-pin']);
});

test('parseAgentSlashArgs and mapWorkspaceAttachmentToItem handle agent subcommands and image/text files', async () => {
  const { parseAgentSlashArgs, mapWorkspaceAttachmentToItem } = await import('./parity');
  assert.deepEqual(parseAgentSlashArgs(''), { action: 'open' });
  assert.deepEqual(parseAgentSlashArgs('new'), { action: 'new' });
  assert.deepEqual(parseAgentSlashArgs('add'), { action: 'new' });
  assert.deepEqual(parseAgentSlashArgs('list'), { action: 'list' });
  assert.deepEqual(parseAgentSlashArgs('use auditor'), { action: 'use', agentId: 'auditor' });
  assert.deepEqual(parseAgentSlashArgs('use default'), { action: 'use', agentId: null });
  assert.deepEqual(parseAgentSlashArgs('use none'), { action: 'use', agentId: null });

  const imgItem = mapWorkspaceAttachmentToItem({
    path: 'assets/logo.png',
    kind: 'image',
    mime: 'image/png',
    bytes: 4,
    base64: 'iVBORw==',
  });
  assert.equal(imgItem.name, 'assets/logo.png');
  assert.equal(imgItem.dataUrl, 'data:image/png;base64,iVBORw==');
  assert.equal(imgItem.textContent, undefined);

  const txtItem = mapWorkspaceAttachmentToItem({
    path: 'Cargo.toml',
    kind: 'text',
    mime: 'text/plain',
    bytes: 18,
    content: '[workspace]\n',
  });
  assert.equal(txtItem.name, 'Cargo.toml');
  assert.equal(txtItem.textContent, '[workspace]\n');
  assert.equal(txtItem.dataUrl, undefined);
});
