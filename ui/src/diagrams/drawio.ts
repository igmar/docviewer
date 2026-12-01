// draw.io / diagrams.net diagrams, rendered with jgraph's official offline
// viewer (ui/vendor/drawio, Apache-2.0, pinned) and its bundled stencils, so
// icon libraries (AWS, Azure, Cisco, …) never come from the network.
//
// Input: a `.drawio` / `.dio` file or inline XML (`<mxfile>` with one or
// more pages, compressed or not, or a bare `<mxGraphModel>`). Each page
// becomes an SVG image; several pages get a page selector (print shows all).
import viewerUrl from '../../vendor/drawio/viewer-static.min.js?url';
import stencilsUrl from '../../vendor/drawio/stencils.min.js?url';
import { withIntrinsicSize } from './registry.ts';
import type { RenderedDiagram } from './types.ts';

/* eslint-disable @typescript-eslint/no-explicit-any */
declare const GraphViewer: any;
declare const mxUtils: any;

let loading: Promise<void> | null = null;

function script(src: string): Promise<void> {
  return new Promise((resolve, reject) => {
    const s = document.createElement('script');
    s.src = src;
    s.onload = () => resolve();
    s.onerror = () => reject(new Error(`cannot load ${src.split('/').pop()}`));
    document.head.append(s);
  });
}

function loadViewer(): Promise<void> {
  loading ??= (async () => {
    // No language resources or stylesheets from the network.
    Object.assign(window, { mxLoadResources: false, mxLoadStylesheets: false });
    await script(viewerUrl);
    await script(stencilsUrl);
  })();
  return loading;
}

export interface Page {
  name: string;
  svg: string;
}

/** Render every page of a draw.io file to SVG. */
export async function renderPages(xml: string): Promise<Page[]> {
  await loadViewer();
  const text = xml.trim();
  const wrapped = /^<mxGraphModel[\s>]/.test(text) ? `<mxfile><diagram name="Page-1">${text}</diagram></mxfile>` : text;
  const doc = mxUtils.parseXml(wrapped);
  const root = doc.documentElement;
  if (!root || root.nodeName === 'parsererror' || doc.getElementsByTagName('parsererror').length) {
    throw new Error('not valid draw.io XML');
  }
  if (root.nodeName !== 'mxfile') throw new Error(`expected <mxfile>, found <${root.nodeName}>`);
  const diagrams = Array.from(root.getElementsByTagName('diagram')) as Element[];
  if (diagrams.length === 0) throw new Error('no <diagram> pages');
  const pages: Page[] = [];
  for (const [i, d] of diagrams.entries()) {
    const host = document.createElement('div');
    host.style.cssText = 'position:absolute;left:-100000px;top:0;width:2000px;visibility:hidden';
    document.body.append(host);
    try {
      const viewer = new GraphViewer(host, root, { page: i, nav: false, toolbar: null, lightbox: false, resize: false, 'auto-fit': false });
      // background, scale, border, nocrop, crisp, ignoreSelection, showText,
      // imgExport, linkTarget, hasShadow, incExtFonts, theme
      const svg = viewer.graph.getSvg(null, 1, 8, false, null, true, null, null, null, null, null, 'light');
      pages.push({ name: d.getAttribute('name') || `Page ${i + 1}`, svg: new XMLSerializer().serializeToString(svg) });
    } finally {
      host.remove();
    }
  }
  return pages;
}

/** The diagram pipeline's renderer: one page as an image, several with a selector. */
export async function render(xml: string): Promise<RenderedDiagram> {
  const pages = await renderPages(xml);
  if (pages.length === 1) return { svg: pages[0].svg };
  return { element: pageView(pages) };
}

function image(svg: string, alt: string): HTMLImageElement {
  const sized = withIntrinsicSize(svg);
  const img = document.createElement('img');
  img.alt = alt;
  img.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(sized.svg)}`;
  if (sized.width && sized.height) {
    img.width = Math.round(sized.width);
    img.height = Math.round(sized.height);
  }
  return img;
}

function pageView(pages: Page[]): HTMLElement {
  const wrap = document.createElement('div');
  wrap.className = 'vw-drawio-pages';
  const bar = document.createElement('div');
  bar.className = 'vw-drawio-bar';
  const select = document.createElement('select');
  select.setAttribute('aria-label', 'Diagram page');
  const views = pages.map((p, i) => {
    select.append(new Option(`${i + 1}. ${p.name}`, String(i)));
    const page = document.createElement('div');
    page.className = 'vw-drawio-page';
    page.dataset.title = p.name;
    page.append(image(p.svg, `draw.io page ${p.name}`));
    return page;
  });
  const show = (n: number) => views.forEach((v, i) => v.classList.toggle('vw-active', i === n));
  select.addEventListener('change', () => show(Number(select.value)));
  bar.append('Page ', select, ` of ${pages.length}`);
  wrap.append(bar, ...views);
  show(0);
  return wrap;
}
