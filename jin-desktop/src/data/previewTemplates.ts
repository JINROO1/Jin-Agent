import type { PreviewTemplate } from '../types';

export const PREVIEW_TEMPLATES: PreviewTemplate[] = [
  {
    id: 'release-board',
    label: 'Task Board App',
    summary: 'Sample React-style project UI created by Jin with live filter tabs and interactive task completion.',
    fileHint: 'preview/task-board/index.html',
    html: `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>Northstar Board</title>
<style>
  * { box-sizing: border-box; }
  body { margin: 0; font-family: system-ui, -apple-system, sans-serif; background: #f7f8fa; color: #0f172a; }
  header { padding: 14px 20px; background: #fff; border-bottom: 1px solid #e2e8f0; display: flex; align-items: center; justify-content: space-between; gap: 12px; }
  .brand { font-weight: 700; font-size: 14px; letter-spacing: -0.02em; }
  .tabs { display: flex; gap: 4px; background: #f1f5f9; padding: 3px; border-radius: 8px; }
  .tab { border: 0; background: transparent; padding: 5px 10px; border-radius: 6px; font-size: 12px; font-weight: 500; color: #475569; cursor: pointer; }
  .tab.active { background: #fff; color: #0f172a; box-shadow: 0 1px 2px rgba(15,23,42,.06); }
  main { max-width: 780px; margin: 20px auto; padding: 0 16px; }
  .row-form { display: flex; gap: 8px; margin-bottom: 16px; }
  input { flex: 1; padding: 9px 12px; border: 1px solid #cbd5e1; border-radius: 8px; font-size: 13px; background: #fff; color: #0f172a; }
  input:focus { outline: 2px solid #0d9488; outline-offset: -1px; }
  .btn { padding: 9px 16px; border: 0; border-radius: 8px; background: #0d9488; color: #fff; font-weight: 600; font-size: 13px; cursor: pointer; }
  .btn:hover { background: #0f766e; }
  .list { background: #fff; border: 1px solid #e2e8f0; border-radius: 10px; overflow: hidden; }
  .item { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 12px 14px; border-bottom: 1px solid #f1f5f9; font-size: 13px; }
  .item:last-child { border-bottom: 0; }
  .left { display: flex; align-items: center; gap: 10px; }
  .check { width: 16px; height: 16px; accent-color: #0d9488; cursor: pointer; }
  .done { text-decoration: line-through; color: #94a3b8; }
  .meta { font-size: 12px; color: #64748b; }
  .summary { display: flex; justify-content: space-between; font-size: 12px; color: #64748b; margin-bottom: 10px; }
</style>
</head>
<body>
  <header>
    <span class="brand">Northstar Release</span>
    <div class="tabs">
      <button class="tab active" data-filter="all">All</button>
      <button class="tab" data-filter="open">Open</button>
      <button class="tab" data-filter="done">Done</button>
    </div>
  </header>
  <main>
    <form class="row-form" id="form">
      <input id="input" placeholder="Add a deliverable for v1.1..." />
      <button class="btn" type="submit">Add</button>
    </form>
    <div class="summary"><span id="count"></span><span>Updated just now</span></div>
    <div class="list" id="list"></div>
  </main>
  <script>
    const state = {
      filter: 'all',
      items: [
        { id: 1, title: 'Separate TUI and desktop extension manifests', area: 'jin-ext', done: true },
        { id: 2, title: 'Wire expandable live preview viewport', area: 'jin-desktop', done: true },
        { id: 3, title: 'Verify Windows NSIS and macOS DMG workflow', area: 'CI', done: false },
        { id: 4, title: 'Sync desktop theme tokens with docs', area: 'docs', done: false }
      ]
    };
    const listEl = document.getElementById('list');
    const countEl = document.getElementById('count');
    function render() {
      const visible = state.items.filter(it => state.filter === 'all' || (state.filter === 'done' ? it.done : !it.done));
      const openCount = state.items.filter(it => !it.done).length;
      countEl.textContent = openCount + ' open · ' + (state.items.length - openCount) + ' completed';
      listEl.innerHTML = visible.map(it =>
        '<label class="item"><span class="left"><input class="check" type="checkbox" ' + (it.done ? 'checked' : '') + ' data-id="' + it.id + '"><span class="' + (it.done ? 'done' : '') + '">' + it.title.replace(/</g,'&lt;') + '</span></span><span class="meta">' + it.area + '</span></label>'
      ).join('') || '<div class="item"><span class="meta">No tasks match this filter.</span></div>';
      listEl.querySelectorAll('.check').forEach(cb => {
        cb.addEventListener('change', () => {
          const item = state.items.find(x => x.id === Number(cb.dataset.id));
          if (item) { item.done = !item.done; render(); }
        });
      });
    }
    document.querySelectorAll('.tab').forEach(btn => {
      btn.addEventListener('click', () => {
        state.filter = btn.dataset.filter;
        document.querySelectorAll('.tab').forEach(t => t.classList.toggle('active', t === btn));
        render();
      });
    });
    document.getElementById('form').addEventListener('submit', e => {
      e.preventDefault();
      const inp = document.getElementById('input');
      const text = inp.value.trim();
      if (!text) return;
      state.items.unshift({ id: Date.now(), title: text, area: 'workspace', done: false });
      inp.value = '';
      render();
    });
    render();
  </script>
</body>
</html>`,
  },
  {
    id: 'product-landing',
    label: 'Landing Page',
    summary: 'Clean editorial landing page preview demonstrating responsive desktop, tablet, and mobile breakpoints.',
    fileHint: 'preview/landing/index.html',
    html: `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>Solstice Studio</title>
<style>
  * { box-sizing: border-box; }
  body { margin: 0; font-family: system-ui, -apple-system, sans-serif; color: #111827; background: #ffffff; line-height: 1.5; }
  nav { display: flex; justify-content: space-between; align-items: center; padding: 16px 24px; border-bottom: 1px solid #e5e7eb; }
  nav strong { font-size: 15px; letter-spacing: -0.02em; }
  nav .links { display: flex; gap: 18px; font-size: 13px; color: #4b5563; }
  .cta { padding: 8px 14px; background: #111827; color: #fff; border-radius: 6px; font-size: 12px; font-weight: 600; text-decoration: none; border: 0; cursor: pointer; }
  .hero { max-width: 720px; margin: 0 auto; padding: 48px 24px 36px; text-align: center; }
  h1 { margin: 0 0 12px; font-size: clamp(26px, 5vw, 42px); line-height: 1.1; letter-spacing: -0.03em; }
  p.lead { margin: 0 auto 24px; max-width: 520px; color: #4b5563; font-size: 15px; }
  .grid { max-width: 820px; margin: 0 auto 40px; padding: 0 24px; display: grid; grid-template-columns: repeat(auto-fit, minmax(190px, 1fr)); gap: 16px; }
  .col { padding: 18px; border: 1px solid #e5e7eb; border-radius: 10px; }
  .col h3 { margin: 0 0 6px; font-size: 14px; }
  .col p { margin: 0; font-size: 13px; color: #6b7280; }
  @media (max-width: 520px) { nav .links { display: none; } }
</style>
</head>
<body>
  <nav>
    <strong>Solstice</strong>
    <div class="links"><span>Work</span><span>Systems</span><span>Notes</span></div>
    <button class="cta" onclick="alert('Preview button clicked!')">Start Project</button>
  </nav>
  <section class="hero">
    <h1>Quiet tools built for focused teams.</h1>
    <p class="lead">Preview how your generated layout reflows across desktop, tablet, and mobile viewports before committing.</p>
    <button class="cta" onclick="document.getElementById('cols').scrollIntoView({behavior:'smooth'})">Explore Capabilities</button>
  </section>
  <section class="grid" id="cols">
    <div class="col"><h3>Design Systems</h3><p>Semantic color tokens paired for crisp daylight and low-glare dark modes.</p></div>
    <div class="col"><h3>Responsive Grids</h3><p>Fluid breakpoints verified at 1440px, 768px, and 390px without clipping.</p></div>
    <div class="col"><h3>Zero Runtime Bloat</h3><p>Lean static output ready to ship from any local folder.</p></div>
  </section>
</body>
</html>`,
  },
  {
    id: 'metrics-view',
    label: 'Release Overview',
    summary: 'Clean developer console preview with tabular metrics and flat hairline structure.',
    fileHint: 'preview/release-overview/index.html',
    html: `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>Workspace Overview</title>
<style>
  * { box-sizing: border-box; }
  body { margin: 0; font-family: system-ui, -apple-system, sans-serif; background: #0f141b; color: #e6edf3; padding: 20px; }
  h2 { margin: 0 0 4px; font-size: 16px; }
  .sub { margin: 0 0 18px; font-size: 12px; color: #8b949e; }
  .stats { display: grid; grid-template-columns: repeat(auto-fit, minmax(120px, 1fr)); gap: 10px; margin-bottom: 18px; }
  .stat { border: 1px solid #222b36; background: #141b24; border-radius: 8px; padding: 12px; }
  .label { font-size: 11px; color: #8b949e; }
  .val { font-size: 20px; font-weight: 600; margin-top: 4px; font-variant-numeric: tabular-nums; }
  table { width: 100%; border-collapse: collapse; font-size: 12px; border: 1px solid #222b36; border-radius: 8px; overflow: hidden; }
  th, td { text-align: left; padding: 9px 12px; border-bottom: 1px solid #1d2530; }
  th { color: #8b949e; font-weight: 500; background: #141b24; }
  tr:last-child td { border-bottom: 0; }
  .num { text-align: right; font-variant-numeric: tabular-nums; }
</style>
</head>
<body>
  <h2>Jin Agent Workspace</h2>
  <p class="sub">Shared Rust core · Terminal TUI + Pure-Rust Desktop</p>
  <div class="stats">
    <div class="stat"><div class="label">Shared Crates</div><div class="val">6</div></div>
    <div class="stat"><div class="label">TUI Host</div><div class="val">jin-tui</div></div>
    <div class="stat"><div class="label">Desktop Host</div><div class="val">Pure Rust</div></div>
  </div>
  <table>
    <thead><tr><th>Surface</th><th>Extensions Dir</th><th class="num">Target</th></tr></thead>
    <tbody>
      <tr><td>Terminal (ratatui)</td><td>~/.jin/agent/extensions</td><td class="num">tui</td></tr>
      <tr><td>Desktop (Pure Rust)</td><td>~/.jin/agent/desktop-extensions</td><td class="num">desktop</td></tr>
      <tr><td>Tools &amp; Providers</td><td>Both directories</td><td class="num">both</td></tr>
    </tbody>
  </table>
</body>
</html>`,
  },
];
