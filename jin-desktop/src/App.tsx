import { useEffect, useState } from 'react';
import { Menu } from 'lucide-react';
import { AgentWorkbench } from './components/AgentWorkbench';
import { ArchitectureView } from './components/ArchitectureView';
import { DocsView } from './components/DocsView';
import { ExtensionsView } from './components/ExtensionsView';
import { FilesView } from './components/FilesView';
import { LivePreviewPane } from './components/LivePreviewPane';
import { Sidebar } from './components/Sidebar';
import { PREVIEW_TEMPLATES } from './data/previewTemplates';
import type {
  AgentTurn,
  NavView,
  PreviewDevice,
  PreviewMode,
  PreviewSourceKind,
  ThemeId,
  WorkspaceSummary,
} from './types';
import { fetchWorkspaceSummary, isTauriRuntime } from './utils/bridge';

const INITIAL_TURNS: AgentTurn[] = [
  {
    id: 't1',
    role: 'user',
    timestamp: '09:12',
    text: 'Separate desktop UI extensions from terminal TUI extensions and scaffold Jin Desktop with a small expandable live preview.',
  },
  {
    id: 't2',
    role: 'assistant',
    timestamp: '09:13',
    text: 'Done. Functional tools and providers remain shared across hosts via jin-core and jin-ext, while terminal UI manifests stay isolated in ~/.jin/agent/extensions and desktop UI manifests live under ~/.jin/agent/desktop-extensions. The docked Live Preview on the right can be expanded to the full canvas or switched across Desktop, Tablet, and Mobile viewports.',
    filesTouched: [
      'jin-ext/src/manager.rs',
      'jin-core/src/config.rs',
      'jin-tui/src/runner.rs',
      'jin-desktop/src-tauri/src/desktop_ext.rs',
    ],
    diffTitle: 'jin-ext/src/manager.rs',
    diff: `@@ -52,6 +52,11 @@
 pub struct ExtensionManifest {
     pub name: String,
     pub version: String,
+    #[serde(default)]
+    pub target: Option<ExtensionTarget>,
+    #[serde(default)]
+    pub desktop: Option<DesktopUiExtensionSpec>,
     pub description: String,`,
    previewTemplateId: 'release-board',
  },
];

export function App() {
  const [activeView, setActiveView] = useState<NavView>('workbench');
  const [theme, setTheme] = useState<ThemeId>(() => {
    try {
      const saved = window.localStorage.getItem('jin-desktop-theme');
      if (saved === 'obsidian' || saved === 'paper' || saved === 'graphite' || saved === 'amoled') {
        return saved;
      }
    } catch {
      // ignore storage failure
    }
    return 'obsidian';
  });
  const [previewMode, setPreviewMode] = useState<PreviewMode>('split');
  const [previewDevice, setPreviewDevice] = useState<PreviewDevice>('desktop');
  const [sourceKind, setSourceKind] = useState<PreviewSourceKind>('template');
  const [activeTemplateId, setActiveTemplateId] = useState(PREVIEW_TEMPLATES[0].id);
  const [customHtml, setCustomHtml] = useState(PREVIEW_TEMPLATES[0].html);
  const [mobileMenuOpen, setMobileMenuOpen] = useState(false);

  const [workspace, setWorkspace] = useState<WorkspaceSummary | null>(null);
  const [wsLoading, setWsLoading] = useState(true);
  const [wsError, setWsError] = useState<string | null>(null);
  const [turns, setTurns] = useState<AgentTurn[]>(INITIAL_TURNS);

  const tauri = isTauriRuntime();

  useEffect(() => {
    const html = document.documentElement;
    html.setAttribute('data-theme', theme);
    if (theme === 'paper') {
      html.classList.remove('dark');
    } else {
      html.classList.add('dark');
    }
    try {
      window.localStorage.setItem('jin-desktop-theme', theme);
    } catch {
      // ignore storage failure
    }
  }, [theme]);

  useEffect(() => {
    let cancelled = false;
    fetchWorkspaceSummary()
      .then((res) => {
        if (!cancelled) setWorkspace(res);
      })
      .catch((err) => {
        if (!cancelled) setWsError(String(err));
      })
      .finally(() => {
        if (!cancelled) setWsLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.shiftKey && e.key.toLowerCase() === 'p') {
        e.preventDefault();
        setActiveView('workbench');
        setPreviewMode((m) => (m === 'expanded' ? 'split' : 'expanded'));
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  const handleSubmitPrompt = (prompt: string) => {
    const now = new Date().toTimeString().slice(0, 5);
    const lower = prompt.toLowerCase();
    const matchedTemplate =
      lower.includes('landing')
        ? 'product-landing'
        : lower.includes('overview') || lower.includes('table') || lower.includes('metrics')
          ? 'metrics-view'
          : 'release-board';

    setTurns((prev) => [
      ...prev,
      {
        id: `u-${Date.now()}`,
        role: 'user',
        timestamp: now,
        text: prompt,
      },
      {
        id: `a-${Date.now() + 1}`,
        role: 'assistant',
        timestamp: now,
        text: tauri
          ? 'Prompt queued for the local Jin Agent runtime. Use the Live Preview pane to inspect generated UI changes at Desktop, Tablet, or Mobile widths.'
          : 'Browser preview mode displays the interactive Jin Desktop shell without executing local LLM calls. Switch to the Tauri v2 desktop binary to run live agent turns; you can already inspect the updated Live Preview target below.',
        previewTemplateId: matchedTemplate,
        meta: 'Live Preview updated',
      },
    ]);
    setActiveTemplateId(matchedTemplate);
    setSourceKind('template');
    if (previewMode === 'hidden') setPreviewMode('split');
  };

  const handleOpenTemplatePreview = (templateId: string) => {
    setActiveTemplateId(templateId);
    setSourceKind('template');
    if (previewMode === 'hidden') setPreviewMode('split');
  };

  return (
    <div
      className="flex h-screen w-full overflow-hidden"
      style={{ backgroundColor: 'var(--jin-bg)', color: 'var(--jin-fg)' }}
    >
      <Sidebar
        activeView={activeView}
        onSelectView={setActiveView}
        theme={theme}
        onChangeTheme={setTheme}
        version={workspace?.version || '1.0.2'}
        isTauri={tauri}
        mobileOpen={mobileMenuOpen}
        onCloseMobile={() => setMobileMenuOpen(false)}
      />

      <div className="flex min-w-0 flex-1 flex-col">
        {/* Compact mobile top bar */}
        <div
          className="flex h-12 shrink-0 items-center justify-between border-b px-4 lg:hidden"
          style={{
            backgroundColor: 'var(--jin-surface)',
            borderColor: 'var(--jin-border)',
          }}
        >
          <button
            type="button"
            onClick={() => setMobileMenuOpen(true)}
            aria-label="Open navigation menu"
            className="flex items-center gap-2 text-[13px] font-medium"
            style={{ color: 'var(--jin-fg)' }}
          >
            <Menu className="h-4 w-4" />
            <span>Jin Desktop</span>
          </button>
        </div>

        <main className="flex min-h-0 flex-1 flex-col overflow-y-auto lg:flex-row lg:overflow-hidden">
          {activeView === 'workbench' && (
            <>
              <div className="flex min-h-0 min-w-0 flex-1 flex-col lg:flex-row">
                {previewMode !== 'expanded' ? (
                  <AgentWorkbench
                    turns={turns}
                    onSubmitPrompt={handleSubmitPrompt}
                    previewMode={previewMode}
                    onChangePreviewMode={setPreviewMode}
                    onOpenTemplatePreview={handleOpenTemplatePreview}
                    templates={PREVIEW_TEMPLATES}
                    compact={false}
                  />
                ) : (
                  <div className="hidden min-h-0 lg:flex">
                    <AgentWorkbench
                      turns={turns}
                      onSubmitPrompt={handleSubmitPrompt}
                      previewMode={previewMode}
                      onChangePreviewMode={setPreviewMode}
                      onOpenTemplatePreview={handleOpenTemplatePreview}
                      templates={PREVIEW_TEMPLATES}
                      compact={true}
                    />
                  </div>
                )}

                {previewMode !== 'hidden' && (
                  <LivePreviewPane
                    mode={previewMode}
                    onChangeMode={setPreviewMode}
                    device={previewDevice}
                    onChangeDevice={setPreviewDevice}
                    templates={PREVIEW_TEMPLATES}
                    activeTemplateId={activeTemplateId}
                    onSelectTemplate={setActiveTemplateId}
                    customHtml={customHtml}
                    onChangeCustomHtml={setCustomHtml}
                    sourceKind={sourceKind}
                    onChangeSourceKind={setSourceKind}
                  />
                )}
              </div>
            </>
          )}

          {activeView === 'files' && (
            <FilesView workspace={workspace} loading={wsLoading} error={wsError} />
          )}

          {activeView === 'docs' && <DocsView />}

          {activeView === 'desktop-ext' && <ExtensionsView mode="desktop" />}

          {activeView === 'terminal-ext' && <ExtensionsView mode="terminal" />}

          {activeView === 'architecture' && <ArchitectureView />}
        </main>
      </div>
    </div>
  );
}
