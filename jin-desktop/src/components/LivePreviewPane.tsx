import { useEffect, useMemo, useState } from 'react';
import {
  Code2,
  Eye,
  Maximize2,
  Minimize2,
  Monitor,
  Play,
  RotateCw,
  Smartphone,
  Square,
  Tablet,
  X,
} from 'lucide-react';
import type {
  PreviewDetectionReport,
  PreviewDevice,
  PreviewMode,
  PreviewSourceKind,
  PreviewTemplate,
} from '../types';
import {
  fetchPreviewDetection,
  fetchPreviewStatus,
  startPreviewServer,
  stopPreviewServer,
} from '../utils/bridge';
import type { Language } from '../utils/i18n';
import { getPreviewDeviceWidth, validatePreviewUrl } from '../utils/workbench';

interface LivePreviewPaneProps {
  mode: PreviewMode;
  onChangeMode: (mode: PreviewMode) => void;
  device: PreviewDevice;
  onChangeDevice: (device: PreviewDevice) => void;
  templates: PreviewTemplate[];
  activeTemplateId: string;
  onSelectTemplate: (id: string) => void;
  customHtml: string;
  onChangeCustomHtml: (html: string) => void;
  sourceKind: PreviewSourceKind;
  onChangeSourceKind: (kind: PreviewSourceKind) => void;
  reloadSignal: number;
  isDarkTheme?: boolean;
  themeId?: string;
  connected?: boolean;
  language?: Language;
}

export function LivePreviewPane({
  mode,
  onChangeMode,
  device,
  onChangeDevice,
  templates,
  activeTemplateId,
  onSelectTemplate,
  customHtml,
  onChangeCustomHtml,
  sourceKind,
  onChangeSourceKind,
  reloadSignal,
  isDarkTheme = true,
  themeId = 'obsidian',
  connected = false,
  language = 'en',
}: LivePreviewPaneProps) {
  const es = language === 'es';
  const [reloadTick, setReloadTick] = useState(0);
  const [showSource, setShowSource] = useState(false);
  const [urlInput, setUrlInput] = useState('http://localhost:5173');
  const [appliedUrl, setAppliedUrl] = useState('');
  const [allowRemote, setAllowRemote] = useState(false);
  const [urlError, setUrlError] = useState<string | null>(null);
  const [detection, setDetection] = useState<PreviewDetectionReport | null>(null);
  const [selectedProjectFile, setSelectedProjectFile] = useState<string>('');
  const [serverBusy, setServerBusy] = useState(false);

  const activeTemplate = useMemo(
    () => templates.find((t) => t.id === activeTemplateId) ?? templates[0],
    [templates, activeTemplateId],
  );

  const refreshDetection = () => {
    if (!connected) return;
    fetchPreviewDetection()
      .then((res) => {
        setDetection(res);
        if (!selectedProjectFile && res.staticFiles.length > 0) {
          setSelectedProjectFile(res.staticFiles[0]);
        }
        if (res.serverStatus.url && !appliedUrl && sourceKind === 'url') {
          setAppliedUrl(res.serverStatus.url);
          setUrlInput(res.serverStatus.url);
        }
      })
      .catch(() => {
        // leave existing state intact
      });
  };

  useEffect(() => {
    refreshDetection();
  }, [reloadSignal, connected]);

  // Poll preview dev-server status while running so discovered localhost URL loads automatically.
  useEffect(() => {
    if (!detection?.serverStatus.running) return;
    const id = window.setInterval(() => {
      fetchPreviewStatus()
        .then((st) => {
          setDetection((prev) => (prev ? { ...prev, serverStatus: st } : prev));
          if (st.url && sourceKind === 'url' && st.url !== appliedUrl) {
            setUrlInput(st.url);
            setAppliedUrl(st.url);
            setReloadTick((n) => n + 1);
          }
        })
        .catch(() => undefined);
    }, 1500);
    return () => window.clearInterval(id);
  }, [detection?.serverStatus.running, sourceKind, appliedUrl]);

  const deviceWidth = getPreviewDeviceWidth(device);
  const isExpanded = mode === 'expanded';

  const handleApplyUrl = () => {
    const check = validatePreviewUrl(urlInput, allowRemote);
    if (!check.ok || !check.url) {
      setUrlError(check.error || (es ? 'URL no válida.' : 'Invalid URL.'));
      return;
    }
    setUrlError(null);
    setAppliedUrl(check.url);
    onChangeSourceKind('url');
    setReloadTick((n) => n + 1);
  };

  const handleStartScript = async (dir: string, script: string) => {
    setServerBusy(true);
    setUrlError(null);
    try {
      const st = await startPreviewServer(dir, script);
      setDetection((prev) => (prev ? { ...prev, serverStatus: st } : prev));
      onChangeSourceKind('url');
    } catch (err) {
      setUrlError(err instanceof Error ? err.message : String(err));
    } finally {
      setServerBusy(false);
    }
  };

  const handleStopServer = async () => {
    setServerBusy(true);
    try {
      const st = await stopPreviewServer();
      setDetection((prev) => (prev ? { ...prev, serverStatus: st } : prev));
    } finally {
      setServerBusy(false);
    }
  };

  const projectAssetUrl = selectedProjectFile
    ? `/preview-fs/${selectedProjectFile.split('/').map(encodeURIComponent).join('/')}`
    : '';

  const iframeSrcDoc = useMemo(() => {
    const raw = sourceKind === 'custom' ? customHtml : activeTemplate ? activeTemplate.html : '';
    if (sourceKind !== 'template' || !raw) return raw;
    const isAmoled = themeId.startsWith('amoled') || themeId === 'oxocarbon';
    const overrideCss = isDarkTheme
      ? `<style data-jin-theme>
          :root { color-scheme: dark; }
          html, body { background: ${isAmoled ? '#000000' : '#0d1218'} !important; color: #e7edf4 !important; }
          header, nav, .list, .col, .stat, table { background: ${isAmoled ? '#090c10' : '#131a23'} !important; border-color: ${isAmoled ? '#1b2430' : '#243040'} !important; color: #e7edf4 !important; }
          .item, th, td { border-color: ${isAmoled ? '#151c25' : '#1f2a38'} !important; }
          th { background: ${isAmoled ? '#0d1218' : '#17202b'} !important; color: #94a3b8 !important; }
          .tabs { background: ${isAmoled ? '#0f141c' : '#1a2330'} !important; }
          .tab { color: #94a3b8 !important; }
          .tab.active { background: ${isAmoled ? '#1a2430' : '#263447'} !important; color: #f1f5f9 !important; box-shadow: none !important; }
          input { background: ${isAmoled ? '#070a0e' : '#0f151d'} !important; border-color: #263344 !important; color: #f1f5f9 !important; }
          .cta { background: #2dd4bf !important; color: #06211e !important; }
          .meta, .summary, p.lead, .col p, nav .links, .sub, .label { color: #8b98a8 !important; }
          .done { color: #5f6d7f !important; }
        </style>`
      : `<style data-jin-theme>
          :root { color-scheme: light; }
          html, body { background: #f6f7f9 !important; color: #0f172a !important; }
          header, nav, .list, .col, .stat, table { background: #ffffff !important; border-color: #e1e6ed !important; color: #0f172a !important; }
          .item, th, td { border-color: #eef1f5 !important; }
          th { background: #f8fafc !important; color: #475569 !important; }
          .meta, .summary, p.lead, .col p, nav .links, .sub, .label { color: #526074 !important; }
        </style>`;
    return raw.includes('</head>') ? raw.replace('</head>', `${overrideCss}</head>`) : `${overrideCss}${raw}`;
  }, [sourceKind, customHtml, activeTemplate, isDarkTheme, themeId]);

  const addressLabel =
    sourceKind === 'url' && appliedUrl
      ? appliedUrl
      : sourceKind === 'project' && selectedProjectFile
        ? selectedProjectFile
        : sourceKind === 'custom'
          ? 'custom-preview.html'
          : activeTemplate?.fileHint || 'preview/index.html';

  const combinedTick = reloadTick + reloadSignal;

  return (
    <section
      aria-label="Live Project Preview"
      data-testid="live-preview-pane"
      data-mode={mode}
      className={`flex min-h-0 min-w-0 flex-col border-t lg:border-t-0 lg:border-l ${
        isExpanded
          ? 'min-h-[520px] flex-1 lg:border-l-0'
          : 'min-h-[460px] w-full shrink-0 lg:min-h-0 lg:w-[400px] xl:w-[460px]'
      }`}
      style={{
        backgroundColor: 'var(--jin-surface)',
        borderColor: 'var(--jin-border)',
      }}
    >
      {/* Header bar */}
      <div
        className="flex h-14 shrink-0 items-center justify-between gap-2 border-b px-4"
        style={{ borderColor: 'var(--jin-border)' }}
      >
        <div className="flex min-w-0 items-center gap-2">
          <h2 className="truncate text-[13px] font-semibold" style={{ color: 'var(--jin-fg)' }}>
            {es ? 'Vista previa en vivo' : 'Live Preview'}
          </h2>
          <span
            className="hidden truncate font-mono text-[12px] sm:inline"
            style={{ color: 'var(--jin-subtle)' }}
          >
            {deviceWidth ? `${deviceWidth}px` : es ? 'Fluido' : 'Fluid'}
          </span>
        </div>

        <div className="flex shrink-0 items-center gap-1">
          <div
            className="flex items-center rounded-md border p-0.5"
            style={{
              backgroundColor: 'var(--jin-bg)',
              borderColor: 'var(--jin-border)',
            }}
            role="group"
            aria-label={es ? 'Tamaño de vista previa' : 'Preview viewport size'}
          >
            {(
              [
                { id: 'desktop', icon: Monitor, label: es ? 'Vista escritorio' : 'Desktop viewport' },
                { id: 'tablet', icon: Tablet, label: es ? 'Vista tableta (768px)' : 'Tablet viewport (768px)' },
                { id: 'mobile', icon: Smartphone, label: es ? 'Vista móvil (390px)' : 'Mobile viewport (390px)' },
              ] as const
            ).map(({ id, icon: Icon, label }) => {
              const active = device === id;
              return (
                <button
                  key={id}
                  type="button"
                  onClick={() => onChangeDevice(id)}
                  aria-label={label}
                  aria-pressed={active}
                  className="rounded px-1.5 py-1 transition-colors"
                  style={{
                    backgroundColor: active ? 'var(--jin-surface-elevated)' : 'transparent',
                    color: active ? 'var(--jin-fg)' : 'var(--jin-muted)',
                  }}
                >
                  <Icon className="h-3.5 w-3.5" />
                </button>
              );
            })}
          </div>

          <button
            type="button"
            onClick={() => setShowSource((v) => !v)}
            aria-label={
              showSource
                ? es
                  ? 'Mostrar vista renderizada'
                  : 'Show rendered preview'
                : es
                  ? 'Editar código HTML de vista previa'
                  : 'Edit preview HTML source'
            }
            aria-pressed={showSource}
            className="rounded-md p-1.5 transition-colors"
            style={{
              backgroundColor: showSource ? 'var(--jin-accent-soft)' : 'transparent',
              color: showSource ? 'var(--jin-accent)' : 'var(--jin-muted)',
            }}
          >
            {showSource ? <Eye className="h-4 w-4" /> : <Code2 className="h-4 w-4" />}
          </button>

          <button
            type="button"
            onClick={() => {
              setReloadTick((n) => n + 1);
              refreshDetection();
            }}
            aria-label={es ? 'Recargar vista previa' : 'Reload preview'}
            className="rounded-md p-1.5 transition-colors"
            style={{ color: 'var(--jin-muted)' }}
          >
            <RotateCw className="h-4 w-4" />
          </button>

          <button
            type="button"
            onClick={() => onChangeMode(isExpanded ? 'split' : 'expanded')}
            aria-label={
              isExpanded
                ? es
                  ? 'Restaurar vista dividida'
                  : 'Restore split view'
                : es
                  ? 'Expandir vista previa'
                  : 'Expand live preview'
            }
            className="flex items-center gap-1.5 rounded-md border px-2.5 py-1 text-[12px] font-medium whitespace-nowrap transition-colors"
            style={{
              backgroundColor: isExpanded ? 'var(--jin-accent)' : 'var(--jin-bg)',
              borderColor: isExpanded ? 'var(--jin-accent)' : 'var(--jin-border)',
              color: isExpanded ? 'var(--jin-accent-fg)' : 'var(--jin-fg)',
            }}
          >
            {isExpanded ? (
              <>
                <Minimize2 className="h-3.5 w-3.5" />
                <span>{es ? 'Restaurar' : 'Restore'}</span>
              </>
            ) : (
              <>
                <Maximize2 className="h-3.5 w-3.5" />
                <span>{es ? 'Expandir' : 'Expand'}</span>
              </>
            )}
          </button>

          {!isExpanded && (
            <button
              type="button"
              onClick={() => onChangeMode('hidden')}
              aria-label={es ? 'Ocultar vista previa' : 'Hide live preview'}
              className="rounded-md p-1.5 transition-colors"
              style={{ color: 'var(--jin-muted)' }}
            >
              <X className="h-4 w-4" />
            </button>
          )}
        </div>
      </div>

      {/* Source switcher & local server controls */}
      <div
        className="flex shrink-0 flex-wrap items-center gap-2 border-b px-4 py-2.5"
        style={{
          backgroundColor: 'var(--jin-bg)',
          borderColor: 'var(--jin-border)',
        }}
      >
        <select
          aria-label="Select preview target"
          value={
            sourceKind === 'url'
              ? '__url__'
              : sourceKind === 'custom'
                ? '__custom__'
                : sourceKind === 'project'
                  ? `proj:${selectedProjectFile}`
                  : activeTemplateId
          }
          onChange={(e) => {
            const val = e.target.value;
            setUrlError(null);
            if (val === '__url__') {
              onChangeSourceKind('url');
            } else if (val === '__custom__') {
              onChangeSourceKind('custom');
              setShowSource(true);
            } else if (val.startsWith('proj:')) {
              setSelectedProjectFile(val.slice(5));
              onChangeSourceKind('project');
              setShowSource(false);
            } else {
              onSelectTemplate(val);
              onChangeSourceKind('template');
              setShowSource(false);
            }
          }}
          className="rounded-md border px-2.5 py-1.5 text-[12px] font-medium focus:outline-none"
          style={{
            backgroundColor: 'var(--jin-surface)',
            borderColor: 'var(--jin-border)',
            color: 'var(--jin-fg)',
          }}
        >
          {detection && detection.staticFiles.length > 0 && (
            <optgroup label={es ? 'HTML del espacio de trabajo' : 'Workspace HTML'}>
              {detection.staticFiles.map((f) => (
                <option key={f} value={`proj:${f}`}>
                  {f}
                </option>
              ))}
            </optgroup>
          )}
          <optgroup label={es ? 'Servidor local / Búfer' : 'Local Server / Buffer'}>
            <option value="__url__">
              {es ? 'URL de servidor de desarrollo' : 'Local Dev Server URL'}
            </option>
            <option value="__custom__">
              {es ? 'Búfer HTML personalizado' : 'Custom HTML Buffer'}
            </option>
          </optgroup>
          <optgroup label={es ? 'Ejemplos de sandbox' : 'Sandbox Samples'}>
            {templates.map((t) => (
              <option key={t.id} value={t.id}>
                {t.label}
              </option>
            ))}
          </optgroup>
        </select>

        {sourceKind === 'url' ? (
          <form
            className="flex min-w-0 flex-1 items-center gap-1.5"
            onSubmit={(e) => {
              e.preventDefault();
              handleApplyUrl();
            }}
          >
            <input
              type="text"
              value={urlInput}
              onChange={(e) => setUrlInput(e.target.value)}
              aria-label={es ? 'URL del servidor de vista previa' : 'Preview server URL'}
              placeholder="http://localhost:5173"
              className="min-w-0 flex-1 rounded-md border px-2.5 py-1.5 font-mono text-[12px] focus:outline-none"
              style={{
                backgroundColor: 'var(--jin-surface)',
                borderColor: urlError ? 'var(--jin-err)' : 'var(--jin-border)',
                color: 'var(--jin-fg)',
              }}
            />
            <button
              type="submit"
              className="shrink-0 rounded-md border px-2.5 py-1.5 text-[12px] font-medium whitespace-nowrap"
              style={{
                backgroundColor: 'var(--jin-surface-elevated)',
                borderColor: 'var(--jin-border)',
                color: 'var(--jin-fg)',
              }}
            >
              {es ? 'Cargar' : 'Load'}
            </button>
          </form>
        ) : (
          <div
            className="min-w-0 flex-1 truncate rounded-md border px-2.5 py-1.5 font-mono text-[12px]"
            style={{
              backgroundColor: 'var(--jin-surface)',
              borderColor: 'var(--jin-border)',
              color: 'var(--jin-muted)',
            }}
            title={addressLabel}
          >
            {addressLabel}
          </div>
        )}
      </div>

      {/* Detected dev scripts / active server bar */}
      {sourceKind === 'url' && (
        <div
          className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b px-4 py-1.5 text-[12px]"
          style={{
            backgroundColor: 'var(--jin-bg)',
            borderColor: 'var(--jin-border)',
            color: urlError ? 'var(--jin-err)' : 'var(--jin-subtle)',
          }}
        >
          <div className="flex flex-wrap items-center gap-1.5">
            {detection?.serverStatus.running ? (
              <button
                type="button"
                disabled={serverBusy}
                onClick={handleStopServer}
                className="flex items-center gap-1 rounded border px-2 py-0.5 font-mono text-[12px]"
                style={{ borderColor: 'var(--jin-err)', color: 'var(--jin-err)' }}
              >
                <Square className="h-3 w-3 fill-current" />
                <span>{es ? 'Detener' : 'Stop'} ({detection.serverStatus.script})</span>
              </button>
            ) : (
              detection?.devScripts.slice(0, 2).map((cand) => (
                <button
                  key={`${cand.path}-${cand.script}`}
                  type="button"
                  disabled={serverBusy || !cand.script}
                  onClick={() => cand.script && handleStartScript(cand.path, cand.script)}
                  className="flex items-center gap-1 rounded border px-2 py-0.5 font-mono text-[12px]"
                  style={{
                    borderColor: 'var(--jin-border)',
                    color: 'var(--jin-fg)',
                  }}
                >
                  <Play className="h-3 w-3" />
                  <span>{cand.label}</span>
                </button>
              ))
            )}
            {urlError && <span>{urlError}</span>}
          </div>

          <label className="flex shrink-0 cursor-pointer items-center gap-1.5 whitespace-nowrap">
            <input
              type="checkbox"
              checked={allowRemote}
              onChange={(e) => setAllowRemote(e.target.checked)}
              className="h-3.5 w-3.5 accent-teal-500"
            />
            <span style={{ color: 'var(--jin-muted)' }}>{es ? 'HTTPS remoto' : 'Remote HTTPS'}</span>
          </label>
        </div>
      )}

      {/* Main viewport / source editor */}
      <div
        className="flex min-h-0 flex-1 flex-col overflow-auto p-3 jin-scroll"
        style={{ backgroundColor: 'var(--jin-bg)' }}
      >
        {showSource ? (
          <div className="flex min-h-0 flex-1 flex-col gap-2">
            <div className="flex items-center justify-between text-[12px]" style={{ color: 'var(--jin-muted)' }}>
              <span>
                {es ? 'Búfer HTML en vivo (iframe aislado)' : 'Live HTML buffer (sandboxed iframe)'}
              </span>
              <button
                type="button"
                onClick={() => setShowSource(false)}
                className="font-medium"
                style={{ color: 'var(--jin-accent)' }}
              >
                {es ? 'Aplicar y ver' : 'Apply & view'}
              </button>
            </div>
            <textarea
              aria-label={es ? 'Código HTML personalizado' : 'Custom preview HTML source'}
              value={sourceKind === 'custom' ? customHtml : activeTemplate.html}
              onChange={(e) => {
                onChangeSourceKind('custom');
                onChangeCustomHtml(e.target.value);
              }}
              className="min-h-[260px] flex-1 resize-none rounded-lg border p-3 font-mono text-[12px] leading-relaxed focus:outline-none"
              style={{
                backgroundColor: 'var(--jin-surface)',
                borderColor: 'var(--jin-border)',
                color: 'var(--jin-fg)',
              }}
            />
          </div>
        ) : sourceKind === 'url' && !appliedUrl ? (
          <div
            className="flex flex-1 flex-col items-center justify-center rounded-lg border p-6 text-center"
            style={{
              backgroundColor: 'var(--jin-surface)',
              borderColor: 'var(--jin-border)',
            }}
          >
            <p className="text-[14px] font-medium" style={{ color: 'var(--jin-fg)' }}>
              {es
                ? 'Conecta o inicia un servidor de desarrollo local'
                : 'Connect or start a local dev server'}
            </p>
            <p className="mt-1.5 max-w-xs text-[13px]" style={{ color: 'var(--jin-muted)' }}>
              {es
                ? 'Inicia uno de los scripts detectados arriba o introduce una URL localhost.'
                : 'Start one of the detected workspace scripts above or enter a localhost URL.'}
            </p>
            {detection && detection.activeLocalUrls.length > 0 && (
              <div className="mt-4 flex flex-wrap justify-center gap-2">
                {detection.activeLocalUrls.map((u) => (
                  <button
                    key={u}
                    type="button"
                    onClick={() => {
                      setUrlInput(u);
                      setAppliedUrl(u);
                      setReloadTick((n) => n + 1);
                    }}
                    className="rounded-md border px-2.5 py-1 font-mono text-[12px]"
                    style={{
                      borderColor: 'var(--jin-accent)',
                      color: 'var(--jin-accent)',
                    }}
                  >
                    {u}
                  </button>
                ))}
              </div>
            )}
            {detection && detection.serverStatus.lastOutput.length > 0 && (
              <pre
                className="mt-4 max-h-36 w-full max-w-md overflow-auto rounded-md border p-2 text-left font-mono text-[12px] jin-scroll"
                style={{
                  backgroundColor: 'var(--jin-bg)',
                  borderColor: 'var(--jin-border)',
                  color: 'var(--jin-muted)',
                }}
              >
                {detection.serverStatus.lastOutput.slice(-8).join('\n')}
              </pre>
            )}
          </div>
        ) : (
          <div className="flex min-h-0 flex-1 justify-center">
            <div
              className="flex min-h-[360px] w-full flex-col overflow-hidden rounded-lg border transition-[max-width] duration-200"
              style={{
                maxWidth: deviceWidth ? `${deviceWidth}px` : '100%',
                borderColor: 'var(--jin-border-strong)',
                backgroundColor: sourceKind === 'template' ? 'var(--jin-bg)' : '#ffffff',
              }}
            >
              {sourceKind === 'url' ? (
                <iframe
                  key={`url-${combinedTick}-${appliedUrl}`}
                  title="Live Project URL Preview"
                  src={appliedUrl}
                  sandbox="allow-scripts allow-forms allow-same-origin"
                  referrerPolicy="no-referrer"
                  className="h-full min-h-[360px] w-full flex-1 border-0 bg-white"
                />
              ) : sourceKind === 'project' && projectAssetUrl ? (
                <iframe
                  key={`proj-${combinedTick}-${projectAssetUrl}`}
                  title="Workspace HTML File Preview"
                  src={projectAssetUrl}
                  sandbox="allow-scripts allow-forms"
                  className="h-full min-h-[360px] w-full flex-1 border-0 bg-white"
                />
              ) : (
                <iframe
                  key={`doc-${combinedTick}-${sourceKind}-${activeTemplateId}-${themeId}`}
                  title="Live Project HTML Preview"
                  srcDoc={iframeSrcDoc}
                  sandbox="allow-scripts allow-forms"
                  className="h-full min-h-[360px] w-full flex-1 border-0"
                  style={{ backgroundColor: 'var(--jin-bg)' }}
                />
              )}
            </div>
          </div>
        )}
      </div>
    </section>
  );
}
