import { useMemo, useState } from 'react';
import {
  Code2,
  Eye,
  Maximize2,
  Minimize2,
  Monitor,
  RotateCw,
  Smartphone,
  Tablet,
  X,
} from 'lucide-react';
import type { PreviewDevice, PreviewMode, PreviewSourceKind, PreviewTemplate } from '../types';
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
}: LivePreviewPaneProps) {
  const [reloadTick, setReloadTick] = useState(0);
  const [showSource, setShowSource] = useState(false);
  const [urlInput, setUrlInput] = useState('http://localhost:5173');
  const [appliedUrl, setAppliedUrl] = useState('');
  const [allowRemote, setAllowRemote] = useState(false);
  const [urlError, setUrlError] = useState<string | null>(null);

  const activeTemplate = useMemo(
    () => templates.find((t) => t.id === activeTemplateId) ?? templates[0],
    [templates, activeTemplateId],
  );

  const deviceWidth = getPreviewDeviceWidth(device);
  const isExpanded = mode === 'expanded';

  const handleApplyUrl = () => {
    const check = validatePreviewUrl(urlInput, allowRemote);
    if (!check.ok || !check.url) {
      setUrlError(check.error || 'Invalid URL.');
      return;
    }
    setUrlError(null);
    setAppliedUrl(check.url);
    onChangeSourceKind('url');
    setReloadTick((n) => n + 1);
  };

  const iframeSrcDoc =
    sourceKind === 'custom' ? customHtml : activeTemplate ? activeTemplate.html : '';

  const addressLabel =
    sourceKind === 'url' && appliedUrl
      ? appliedUrl
      : sourceKind === 'custom'
        ? 'custom-preview.html'
        : activeTemplate?.fileHint || 'preview/index.html';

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
        <div className="min-w-0">
          <div className="flex items-center gap-2">
            <h2
              className="truncate text-[13px] font-semibold"
              style={{ color: 'var(--jin-fg)' }}
            >
              Live Preview
            </h2>
            <span
              className="hidden truncate font-mono text-[12px] sm:inline"
              style={{ color: 'var(--jin-subtle)' }}
            >
              {deviceWidth ? `${deviceWidth}px` : 'Fluid'}
            </span>
          </div>
        </div>

        <div className="flex shrink-0 items-center gap-1">
          <div
            className="flex items-center rounded-md border p-0.5"
            style={{
              backgroundColor: 'var(--jin-bg)',
              borderColor: 'var(--jin-border)',
            }}
            role="group"
            aria-label="Preview viewport size"
          >
            {(
              [
                { id: 'desktop', icon: Monitor, label: 'Desktop viewport' },
                { id: 'tablet', icon: Tablet, label: 'Tablet viewport (768px)' },
                { id: 'mobile', icon: Smartphone, label: 'Mobile viewport (390px)' },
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
            aria-label={showSource ? 'Show rendered preview' : 'Edit preview HTML source'}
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
            onClick={() => setReloadTick((n) => n + 1)}
            aria-label="Reload preview"
            className="rounded-md p-1.5 transition-colors"
            style={{ color: 'var(--jin-muted)' }}
          >
            <RotateCw className="h-4 w-4" />
          </button>

          <button
            type="button"
            onClick={() => onChangeMode(isExpanded ? 'split' : 'expanded')}
            aria-label={isExpanded ? 'Restore split view' : 'Expand live preview'}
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
                <span>Restore</span>
              </>
            ) : (
              <>
                <Maximize2 className="h-3.5 w-3.5" />
                <span>Expand</span>
              </>
            )}
          </button>

          {!isExpanded && (
            <button
              type="button"
              onClick={() => onChangeMode('hidden')}
              aria-label="Hide live preview"
              className="rounded-md p-1.5 transition-colors"
              style={{ color: 'var(--jin-muted)' }}
            >
              <X className="h-4 w-4" />
            </button>
          )}
        </div>
      </div>

      {/* Source switcher & local server URL bar */}
      <div
        className="flex shrink-0 flex-wrap items-center gap-2 border-b px-4 py-2.5"
        style={{
          backgroundColor: 'var(--jin-bg)',
          borderColor: 'var(--jin-border)',
        }}
      >
        <select
          aria-label="Select preview target"
          value={sourceKind === 'url' ? '__url__' : sourceKind === 'custom' ? '__custom__' : activeTemplateId}
          onChange={(e) => {
            const val = e.target.value;
            setUrlError(null);
            if (val === '__url__') {
              onChangeSourceKind('url');
            } else if (val === '__custom__') {
              onChangeSourceKind('custom');
              setShowSource(true);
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
          {templates.map((t) => (
            <option key={t.id} value={t.id}>
              {t.label}
            </option>
          ))}
          <option value="__custom__">Custom HTML</option>
          <option value="__url__">Local Server URL</option>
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
              aria-label="Preview server URL"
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
              Load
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

      {sourceKind === 'url' && (
        <div
          className="flex shrink-0 flex-wrap items-center justify-between gap-2 border-b px-4 py-1.5 text-[12px]"
          style={{
            backgroundColor: 'var(--jin-bg)',
            borderColor: 'var(--jin-border)',
            color: urlError ? 'var(--jin-err)' : 'var(--jin-subtle)',
          }}
        >
          <span className="truncate">
            {urlError || 'Restricted to localhost/127.0.0.1 by default.'}
          </span>
          <label className="flex shrink-0 cursor-pointer items-center gap-1.5 whitespace-nowrap">
            <input
              type="checkbox"
              checked={allowRemote}
              onChange={(e) => setAllowRemote(e.target.checked)}
              className="h-3.5 w-3.5 accent-teal-500"
            />
            <span style={{ color: 'var(--jin-muted)' }}>Allow remote HTTPS</span>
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
              <span>Live HTML buffer (runs inside a sandboxed frame)</span>
              <button
                type="button"
                onClick={() => setShowSource(false)}
                className="font-medium"
                style={{ color: 'var(--jin-accent)' }}
              >
                Apply &amp; view
              </button>
            </div>
            <textarea
              aria-label="Custom preview HTML source"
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
              Connect a local dev server
            </p>
            <p className="mt-1.5 max-w-xs text-[13px]" style={{ color: 'var(--jin-muted)' }}>
              Start your generated project server (for example Vite on port 5173) and enter its URL above.
            </p>
          </div>
        ) : (
          <div className="flex min-h-0 flex-1 justify-center">
            <div
              className="flex min-h-[360px] w-full flex-col overflow-hidden rounded-lg border transition-[max-width] duration-200"
              style={{
                maxWidth: deviceWidth ? `${deviceWidth}px` : '100%',
                borderColor: 'var(--jin-border-strong)',
                backgroundColor: '#ffffff',
              }}
            >
              {sourceKind === 'url' ? (
                <iframe
                  key={`url-${reloadTick}-${appliedUrl}`}
                  title="Live Project URL Preview"
                  src={appliedUrl}
                  sandbox="allow-scripts allow-forms allow-same-origin"
                  referrerPolicy="no-referrer"
                  className="h-full min-h-[360px] w-full flex-1 border-0 bg-white"
                />
              ) : (
                <iframe
                  key={`doc-${reloadTick}-${sourceKind}-${activeTemplateId}`}
                  title="Live Project HTML Preview"
                  srcDoc={iframeSrcDoc}
                  sandbox="allow-scripts allow-forms"
                  className="h-full min-h-[360px] w-full flex-1 border-0 bg-white"
                />
              )}
            </div>
          </div>
        )}
      </div>
    </section>
  );
}
