// Shared diagram pipeline: every converter emits
//   <div class="vw-diagram" data-kind="KIND">escaped source</div>
// and this pass replaces each placeholder with the rendered SVG. Heavy
// renderers are loaded on first use.
import { renderWavedrom } from './wavedrom.ts';
import { NOT_ENABLED, canonical } from './kinds.ts';
import type { RenderedDiagram } from './types.ts';

interface Ctx {
  index: number;
  /** The document's directory URL (doc:// in the app), trailing slash. */
  baseUrl: string;
}

type Renderer = (source: string, ctx: Ctx) => RenderedDiagram | Promise<RenderedDiagram>;

const loaders: Record<string, () => Promise<Renderer>> = {
  wavedrom: async () => (s, c) => renderWavedrom(s, c.index),
  mermaid: () => import('./mermaid.ts').then((m) => (s) => m.render(s)),
  graphviz: () => import('./graphviz.ts').then((m) => (s) => m.render(s)),
  vega: () => import('./vega.ts').then((m) => (s, c) => m.render(s, false, c.baseUrl)),
  vegalite: () => import('./vega.ts').then((m) => (s, c) => m.render(s, true, c.baseUrl)),
  bytefield: () => import('./bytefield.ts').then((m) => (s) => m.render(s)),
  nomnoml: () => import('./nomnoml.ts').then((m) => (s) => m.render(s)),
  svgbob: () => import('./rust.ts').then((m) => (s) => m.render('svgbob', s)),
  ditaa: () => import('./rust.ts').then((m) => (s) => m.render('ditaa', s)),
  pikchr: () => import('./rust.ts').then((m) => (s) => m.render('pikchr', s)),
  geojson: () => import('./geo.ts').then((m) => (s) => m.render(s, false)),
  topojson: () => import('./geo.ts').then((m) => (s) => m.render(s, true)),
  drawio: () => import('./drawio.ts').then((m) => (s) => m.render(s)),
  excalidraw: () => import('./excalidraw.ts').then((m) => (s) => m.render(s)),
  stl: () => import('./stl.ts').then((m) => (s) => ({ element: m.viewer(m.parse(s), 'STL model') })),
};

const loaded = new Map<string, Promise<Renderer>>();

/** Kinds with an enabled local tool (Edit → External Renderers…), rendered in Rust. */
let external = new Set<string>();
export function setExternalKinds(kinds: string[]) {
  external = new Set(kinds);
}

async function renderExternal(kind: string, source: string): Promise<RenderedDiagram> {
  const { invoke } = await import('@tauri-apps/api/core');
  return { svg: await invoke<string>('render_external', { kind, source }) };
}

function renderer(kind: string): Promise<Renderer> | undefined {
  const load = loaders[kind];
  if (!load) return undefined;
  if (!loaded.has(kind)) loaded.set(kind, load());
  return loaded.get(kind);
}

/** Kinds whose output is an approximation of the real tool. */
const APPROXIMATE: Record<string, string> = { ditaa: 'ditaa, approximated with svgbob' };

export interface DiagramStats {
  count: number;
  failed: number;
  /** Tier C kinds shown as source (need an external tool). */
  notEnabled: number;
  /** "kind: message" for each failure. */
  errors: string[];
  ms: number;
}

export async function renderDiagrams(root: HTMLElement, baseUrl: string): Promise<DiagramStats> {
  const t0 = performance.now();
  const nodes = Array.from(root.querySelectorAll<HTMLElement>('.vw-diagram[data-kind]'));
  let failed = 0;
  let notEnabled = 0;
  const errors: string[] = [];
  for (const [index, el] of nodes.entries()) {
    const kind = canonical(el.dataset.kind!);
    const source = el.textContent ?? '';
    const viaTool = external.has(kind);
    if (!viaTool && (NOT_ENABLED as readonly string[]).includes(kind)) {
      notEnabled++;
      el.replaceChildren(sourceBox(`${kind}: needs an external program — enable one under Edit → External Renderers…`, source));
      el.classList.add('vw-not-enabled');
      continue;
    }
    try {
      let out: RenderedDiagram;
      if (viaTool) out = await renderExternal(kind, source);
      else {
        const render = await renderer(kind);
        if (!render) throw new Error(`no renderer for "${kind}"`);
        out = await render(source, { index, baseUrl });
      }
      el.replaceChildren(out.element ?? svgImage(out.svg ?? '', kind));
      if (APPROXIMATE[kind] && !viaTool) el.title = APPROXIMATE[kind];
      el.classList.add('vw-rendered', out.dark ? 'vw-dark' : 'vw-light');
    } catch (err) {
      failed++;
      const message = `${kind}: ${String((err as Error)?.message ?? err)}`;
      errors.push(message);
      const box = sourceBox(message, source);
      box.classList.add('vw-diagram-error');
      el.replaceChildren(box);
      el.classList.add('vw-failed');
    }
  }
  return { count: nodes.length, failed, notEnabled, errors, ms: performance.now() - t0 };
}

/**
 * Each diagram is shown as an <img> with an SVG data URI rather than inline
 * SVG. Renderers embed <style> and <defs id=...> that would otherwise leak
 * across diagrams in the same document (WaveDrom skins and mermaid themes
 * do exactly that), and scripts inside an SVG never run when it is loaded
 * as an image.
 */
function svgImage(svg: string, kind: string): HTMLImageElement {
  const sized = withIntrinsicSize(svg);
  const img = document.createElement('img');
  img.alt = `${kind} diagram`;
  img.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(sized.svg)}`;
  // Intrinsic size up front keeps the layout stable while images decode,
  // so restoring the scroll position after a reload lands in the right place.
  if (sized.width && sized.height) {
    img.width = Math.round(sized.width);
    img.height = Math.round(sized.height);
  }
  return img;
}

/**
 * An SVG shown as an <img> needs an absolute width and height. Renderers
 * often emit width="100%" (mermaid) or only a viewBox (pikchr); then the
 * image has no intrinsic size and collapses. Derive one from the viewBox.
 */
export function withIntrinsicSize(svg: string): { svg: string; width?: number; height?: number } {
  const start = svg.indexOf('<svg');
  const end = start < 0 ? -1 : svg.indexOf('>', start);
  if (end < 0) return { svg };
  const head = svg.slice(start, end);
  const attr = (name: string) => new RegExp(`\\s${name}\\s*=\\s*["']([^"']*)["']`).exec(head)?.[1];
  const abs = (v?: string) => {
    const m = v && /^\s*([\d.]+)\s*(px|pt)?\s*$/.exec(v);
    return m ? Number(m[1]) * (m[2] === 'pt' ? 4 / 3 : 1) : undefined;
  };
  let width = abs(attr('width'));
  let height = abs(attr('height'));
  if (width && height) return { svg, width, height };
  const vb = attr('viewBox')?.trim().split(/[\s,]+/).map(Number);
  if (!vb || vb.length !== 4 || vb.some((n) => !Number.isFinite(n))) return { svg };
  // Keep a renderer's preferred max-width (mermaid) when it is smaller.
  const maxW = abs(/max-width:\s*([\d.]+px)/.exec(attr('style') ?? '')?.[1]);
  width = Math.min(vb[2], maxW ?? Infinity);
  height = (vb[3] * width) / vb[2];
  const cleaned = head.replace(/\s(width|height)\s*=\s*["'][^"']*["']/g, '');
  const newHead = `${cleaned} width="${width}" height="${height}"`;
  return { svg: svg.slice(0, start) + newHead + svg.slice(end), width, height };
}

function sourceBox(message: string, source: string): HTMLElement {
  const box = document.createElement('div');
  box.className = 'vw-diagram-source';
  const head = document.createElement('div');
  head.className = 'vw-badge';
  head.textContent = message;
  const pre = document.createElement('pre');
  pre.textContent = source;
  box.append(head, pre);
  return box;
}
