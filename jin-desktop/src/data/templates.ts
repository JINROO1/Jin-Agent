export interface PromptTemplate {
  id: string;
  title: string;
  titleEs?: string;
  category: 'workflow' | 'extension' | 'testing' | 'design';
  description: string;
  descriptionEs?: string;
  prompt: string;
}

export const PROMPT_TEMPLATES: PromptTemplate[] = [
  {
    id: 'desktop-ext',
    title: 'Create Desktop UI Extension',
    titleEs: 'Crear extensión de interfaz Desktop',
    category: 'extension',
    description: 'Scaffold a sandboxed target="desktop" extension with custom CSS vars and a dock panel',
    descriptionEs: 'Genera una extensión target="desktop" aislada con variables CSS y panel acoplable',
    prompt:
      'Create a new desktop extension named "metrics-panel" targeting "desktop". Define a manifest in ~/.jin/agent/desktop-extensions/metrics-panel/extension.toml with [desktop] accent_color = "#38bdf8", custom css_vars, and a dock panel rendering system metrics.',
  },
  {
    id: 'vitest-refactor',
    title: 'Vitest & Refactor Component',
    titleEs: 'Refactorizar componente y pruebas',
    category: 'testing',
    description: 'Decouple core component logic, write unit tests, and verify before previewing',
    descriptionEs: 'Desacopla la lógica central, añade pruebas unitarias y verifica antes de previsualizar',
    prompt:
      'Refactor the active UI component to decouple its business logic into a dedicated helper module under src/utils/. Add unit tests using node:test and verify that all test assertions pass before updating the preview.',
  },
  {
    id: 'security-audit',
    title: 'Security Audit & Sandboxing',
    titleEs: 'Auditoría de seguridad y sandbox',
    category: 'workflow',
    description: 'Check command mediation, SSRF protection, and path traversal defenses',
    descriptionEs: 'Revisa mediación de comandos, protección SSRF y defensas contra traversal de rutas',
    prompt:
      'Audit the workspace for security hardening: check that path traversal attempts (../ and absolute symlinks) are blocked, that loopback preview SSRF guards are strictly enforced, and that sensitive API tokens are never leaked to logs.',
  },
  {
    id: 'tailwind-polish',
    title: 'Tailwind Design & Obsidian Theme',
    titleEs: 'Diseño Tailwind y tema Obsidian',
    category: 'design',
    description: 'Polish visual hierarchy, typography, and contrast across all 4 color themes',
    descriptionEs: 'Pule jerarquía visual, tipografía y contraste en los temas claros, oscuros y AMOLED',
    prompt:
      'Audit the desktop UI hierarchy: ensure deliberate type scale, crisp high-contrast cards, zero awkward margins, and flawless styling across all 4 appearance modes (Obsidian, Paper, Graphite, and AMOLED).',
  },
  {
    id: 'mobile-responsive',
    title: 'Mobile Responsive Grid (390px)',
    titleEs: 'Cuadrícula móvil adaptable (390px)',
    category: 'design',
    description: 'Ensure layout reflows seamlessly from desktop to 768px tablet and 390px mobile',
    descriptionEs: 'Asegura adaptación limpia de escritorio a tableta 768px y móvil 390px sin desbordes',
    prompt:
      'Audit the active page for mobile responsiveness: verify that multi-column grids collapse cleanly into single-column cards on 390px viewports without horizontal scrolling or clipped labels.',
  },
  {
    id: 'explain-arch',
    title: 'Explain Architecture & Host Separation',
    titleEs: 'Explicar arquitectura y separación Host',
    category: 'workflow',
    description: 'Summarize the 9+1 crate architecture and the strict isolation between Desktop and TUI',
    descriptionEs: 'Resume la arquitectura de 10 crates y el aislamiento estricto entre Desktop y TUI',
    prompt:
      'Explain the relationship between jin-core, jin-desktop-host, jin-ext, and jin-tui. Detail how extension manifests isolate target="desktop" from target="tui" so terminal and GUI environments never collide.',
  },
];
