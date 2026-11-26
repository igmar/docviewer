// Shared diagram pipeline: every converter emits
//   <div class="vw-diagram" data-kind="KIND">escaped source</div>
// and this pass replaces each placeholder with rendered SVG.
import { renderWavedrom } from './wavedrom.ts';
import type { RenderedDiagram } from './types.ts';

type Renderer = (source: string, index: number) => RenderedDiagram | Promise<RenderedDiagram>;

const renderers: Record<string, Renderer> = {
  wavedrom: renderWavedrom,
};

export interface DiagramStats {
  count: number;
  failed: number;
  ms: number;
}

export async function renderDiagrams(root: HTMLElement): Promise<DiagramStats> {
  const t0 = performance.now();
  const nodes = Array.from(root.querySelectorAll<HTMLElement>('.vw-diagram[data-kind]'));
  let failed = 0;
  for (const [i, el] of nodes.entries()) {
    const kind = el.dataset.kind!;
    const source = el.textContent ?? '';
    const render = renderers[kind];
    try {
      if (!render) throw new Error(`no renderer for "${kind}"`);
      const out = await render(source, i);
      el.replaceChildren(svgImage(out.svg, kind));
      el.classList.add('vw-rendered', out.dark ? 'vw-dark' : 'vw-light');
    } catch (err) {
      failed++;
      el.replaceChildren(errorBox(kind, String((err as Error)?.message ?? err), source));
      el.classList.add('vw-failed');
    }
  }
  return { count: nodes.length, failed, ms: performance.now() - t0 };
}

/**
 * Each diagram is shown as an <img> with an SVG data URI rather than inline
 * SVG. Renderers embed <style> and <defs id=...> that would otherwise leak
 * across diagrams in the same document (WaveDrom skins do exactly that), and
 * scripts inside an SVG never run when it is loaded as an image.
 */
function svgImage(svg: string, kind: string): HTMLImageElement {
  const img = document.createElement('img');
  img.alt = `${kind} diagram`;
  img.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
  // Intrinsic size up front keeps the layout stable while images decode,
  // so restoring the scroll position after a reload lands in the right place.
  const head = svg.slice(0, svg.indexOf('>'));
  const w = /\swidth="([\d.]+)"/.exec(head)?.[1];
  const h = /\sheight="([\d.]+)"/.exec(head)?.[1];
  if (w && h) {
    img.width = Math.round(Number(w));
    img.height = Math.round(Number(h));
  }
  return img;
}

function errorBox(kind: string, message: string, source: string): HTMLElement {
  const box = document.createElement('div');
  box.className = 'vw-diagram-error';
  const head = document.createElement('div');
  head.className = 'vw-badge';
  head.textContent = `${kind}: ${message}`;
  const pre = document.createElement('pre');
  pre.textContent = source;
  box.append(head, pre);
  return box;
}
