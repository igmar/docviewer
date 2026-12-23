// PDF documents, shown with pdf.js (Apache-2.0, Mozilla).
//
// Like the other formats, a PDF is untrusted: it is parsed in pdf.js's
// worker, its JavaScript and forms are never run (only the display layer is
// used, no scripting sandbox), and nothing is fetched from the network. The
// file's bytes come through the sandboxed doc:// protocol; the fonts, CMaps
// and image decoders pdf.js needs ship with the app and are handed over by
// `BundledData` instead of being fetched by URL.
//
// Every page gets its box and a selectable text layer straight away (so
// find, the outline and links work across the whole document); its canvas is
// drawn when it comes near the view, at the current zoom.
import * as pdfjs from 'pdfjs-dist';
import type { PDFDocumentLoadingTask, PDFDocumentProxy, PDFPageProxy, PageViewport } from 'pdfjs-dist';
import workerUrl from 'pdfjs-dist/build/pdf.worker.min.mjs?url';
import type { OutlineEntry } from './outline.ts';

pdfjs.GlobalWorkerOptions.workerSrc = workerUrl;

type Urls = Record<string, string>;
const byName = (urls: Urls): Urls => Object.fromEntries(Object.entries(urls).map(([k, v]) => [k.replace(/^.*\//, ''), v]));
// `no-inline`: small files would become data: URLs, which the CSP doesn't let fetch() read.
const CMAPS = byName(import.meta.glob('/node_modules/pdfjs-dist/cmaps/*.bcmap', { query: '?url&no-inline', import: 'default', eager: true }));
// Foxit's standard fonts (BSD). Liberation Sans (GPL-2.0 with a font exception)
// is left out to keep the bundle permissive: PDFs that use Helvetica or Arial
// without embedding them fall back to the system sans-serif.
const FONTS = byName(import.meta.glob('/node_modules/pdfjs-dist/standard_fonts/*.pfb', { query: '?url&no-inline', import: 'default', eager: true }));
// JPEG 2000, JBIG2 and ICC colour decoders.
const WASM = byName(
  import.meta.glob('/node_modules/pdfjs-dist/wasm/{openjpeg,jbig2,qcms_bg}.wasm', { query: '?url&no-inline', import: 'default', eager: true }),
);

/** pdf.js asks the page for fonts, CMaps and decoders by file name. */
class BundledData {
  async fetch({ kind, filename }: { kind: string; filename: string }): Promise<Uint8Array> {
    const table = kind === 'cMapUrl' ? CMAPS : kind === 'standardFontDataUrl' ? FONTS : kind === 'wasmUrl' ? WASM : {};
    const url = table[filename];
    if (!url) throw new Error(`${filename} is not bundled`);
    const res = await fetch(url);
    if (!res.ok) throw new Error(`${filename}: HTTP ${res.status}`);
    return new Uint8Array(await res.arrayBuffer());
  }
}

/**
 * Opens PDF bytes with the settings above (also used for PDF figures).
 * `destroy()` on the task releases the document and its worker.
 */
export function openPdf(data: Uint8Array): PDFDocumentLoadingTask {
  return pdfjs.getDocument({
    data,
    BinaryDataFactory: BundledData,
    useWorkerFetch: false,
    // Placeholders: pdf.js only asks for what has a base URL; BundledData
    // looks the files up by name.
    cMapUrl: 'bundled/',
    cMapPacked: true,
    standardFontDataUrl: 'bundled/',
    wasmUrl: 'bundled/',
    enableXfa: false,
    useSystemFonts: false,
    disableRange: true,
    disableStream: true,
    disableAutoFetch: true,
    // Warnings include the left-out Liberation fonts on every page.
    verbosity: pdfjs.VerbosityLevel.ERRORS,
  });
}

/** Fetches a PDF through doc:// (or any URL the CSP allows). */
export async function fetchPdf(url: string): Promise<Uint8Array> {
  const res = await fetch(url);
  if (!res.ok) throw new Error(res.status === 413 ? 'the file is too large' : `cannot read the file (${res.status})`);
  return new Uint8Array(await res.arrayBuffer());
}

/** CSS pixels per PDF point (96 / 72). */
const CSS_UNITS = pdfjs.PixelsPerInch.PDF_TO_CSS_UNITS;

interface PageSlot {
  page: PDFPageProxy;
  /** CSS pixels per PDF point at zoom 1. */
  scale: number;
  box: HTMLElement;
  canvas: HTMLCanvasElement;
  viewport: PageViewport;
  /** Device pixels per CSS pixel the canvas was drawn at (0: not drawn). */
  drawnAt: number;
  drawing: Promise<void> | null;
}

export interface PdfResult {
  pages: number;
  outline: OutlineEntry[];
  /** Pages or links that could not be shown. */
  problems: string[];
  ms: number;
}

let current: PdfView | null = null;

/** Shows the PDF at `url` in `doc` (replacing its content). */
export async function showPdf(doc: HTMLElement, scroller: HTMLElement, url: string, zoom: () => number): Promise<PdfResult> {
  closePdf();
  const t0 = performance.now();
  const task = openPdf(await fetchPdf(url));
  let pdf;
  try {
    pdf = await task.promise;
  } catch (e) {
    void task.destroy();
    throw e;
  }
  const view = new PdfView(task, pdf, doc, scroller, zoom);
  current = view;
  const result = await view.build();
  return { ...result, ms: performance.now() - t0 };
}

/** Releases the current PDF (another document is shown). */
export function closePdf() {
  current?.destroy();
  current = null;
}

/** The zoom changed: redraw the pages in view at the new resolution. */
export function pdfZoomChanged() {
  current?.redrawVisible();
}

/** Before printing: draw every page, at print resolution. */
export async function drawAllPagesForPrint() {
  await current?.drawAll(2);
}

class PdfView {
  private slots: PageSlot[] = [];
  private byBox = new Map<Element, PageSlot>();
  private observer: IntersectionObserver;
  private visible = new Set<PageSlot>();
  private anchors = 0;
  private destroyed = false;

  constructor(
    private readonly task: PDFDocumentLoadingTask,
    private readonly pdf: PDFDocumentProxy,
    private readonly doc: HTMLElement,
    private readonly scroller: HTMLElement,
    private readonly zoom: () => number,
  ) {
    // Draw pages within a screen of the view.
    this.observer = new IntersectionObserver(
      (entries) => {
        for (const e of entries) {
          const slot = this.byBox.get(e.target);
          if (!slot) continue;
          if (e.isIntersecting) {
            this.visible.add(slot);
            void this.draw(slot, this.outputScale());
          } else this.visible.delete(slot);
        }
      },
      { root: scroller, rootMargin: '100% 0px' },
    );
  }

  async build(): Promise<Omit<PdfResult, 'ms'>> {
    const problems: string[] = [];
    const wrap = document.createElement('div');
    wrap.className = 'vw-pdf';
    // Natural size (100%), or narrower when that is wider than the window.
    const room = (this.scroller.clientWidth - 32) / this.zoom();
    for (let n = 1; n <= this.pdf.numPages; n++) {
      const page = await this.pdf.getPage(n);
      const width = page.getViewport({ scale: 1 }).width;
      const scale = room > 100 ? Math.min(CSS_UNITS, room / width) : CSS_UNITS;
      const viewport = page.getViewport({ scale });
      const box = document.createElement('div');
      box.className = 'vw-pdf-page';
      box.id = `vw-pdf-page-${n}`;
      box.dataset.page = String(n);
      box.style.width = `${viewport.width}px`;
      box.style.height = `${viewport.height}px`;
      box.style.setProperty('--scale-factor', String(viewport.scale));
      box.style.setProperty('--total-scale-factor', String(viewport.scale));
      box.style.setProperty('--vw-pdf-aspect', `${viewport.width} / ${viewport.height}`);
      const canvas = document.createElement('canvas');
      canvas.setAttribute('aria-hidden', 'true');
      box.append(canvas);
      wrap.append(box);
      const slot: PageSlot = { page, scale, box, canvas, viewport, drawnAt: 0, drawing: null };
      this.slots.push(slot);
      this.byBox.set(box, slot);
    }
    if (this.destroyed) return { pages: 0, outline: [], problems };
    this.doc.replaceChildren(wrap);

    // Text and links for every page (cheap next to drawing).
    await Promise.all(
      this.slots.map(async (slot) => {
        try {
          await this.textLayer(slot);
          await this.links(slot, problems);
        } catch (e) {
          problems.push(`page ${slot.box.dataset.page}: ${(e as Error).message}`);
        }
      }),
    );
    const outline = await this.outline().catch((e) => {
      problems.push(`bookmarks: ${(e as Error).message}`);
      return [];
    });
    for (const slot of this.slots) this.observer.observe(slot.box);
    return { pages: this.slots.length, outline, problems };
  }

  destroy() {
    this.destroyed = true;
    this.observer.disconnect();
    void this.task.destroy();
  }

  private outputScale() {
    return (window.devicePixelRatio || 1) * this.zoom();
  }

  redrawVisible() {
    const scale = this.outputScale();
    for (const slot of this.visible) void this.draw(slot, scale);
  }

  async drawAll(scale: number) {
    for (const slot of this.slots) await this.draw(slot, Math.max(scale, this.outputScale()));
  }

  private async draw(slot: PageSlot, scale: number) {
    while (slot.drawing) await slot.drawing;
    if (this.destroyed || slot.drawnAt === scale) return;
    const viewport = slot.page.getViewport({ scale: slot.scale * scale });
    // Draw off-screen, then swap: the old canvas stays visible meanwhile.
    const canvas = document.createElement('canvas');
    canvas.width = Math.floor(viewport.width);
    canvas.height = Math.floor(viewport.height);
    canvas.setAttribute('aria-hidden', 'true');
    slot.drawing = slot.page
      .render({ canvas, viewport })
      .promise.then(() => {
        if (this.destroyed) return;
        slot.canvas.replaceWith(canvas);
        slot.canvas = canvas;
        slot.drawnAt = scale;
      })
      .catch((e) => {
        if (!(e instanceof pdfjs.RenderingCancelledException)) console.warn(`pdf page ${slot.box.dataset.page}:`, e);
      })
      .finally(() => (slot.drawing = null));
    await slot.drawing;
  }

  private async textLayer(slot: PageSlot) {
    const layer = document.createElement('div');
    layer.className = 'textLayer';
    slot.box.append(layer);
    await new pdfjs.TextLayer({ textContentSource: slot.page.streamTextContent(), container: layer, viewport: slot.viewport }).render();
  }

  /** Link annotations as plain anchors: routeLinks handles them like any link. */
  private async links(slot: PageSlot, problems: string[]) {
    for (const a of await slot.page.getAnnotations({ intent: 'display' })) {
      if (a.subtype !== 'Link' || !a.rect) continue;
      let href: string | null = null;
      if (typeof a.url === 'string') href = a.url;
      else if (a.dest) {
        const target = await this.destination(a.dest).catch(() => null);
        if (target) href = `#${target.id}`;
        else problems.push(`page ${slot.box.dataset.page}: a link to a missing destination`);
      }
      if (!href) continue;
      const [x1, y1] = slot.viewport.convertToViewportPoint(a.rect[0], a.rect[1]);
      const [x2, y2] = slot.viewport.convertToViewportPoint(a.rect[2], a.rect[3]);
      const link = document.createElement('a');
      link.className = 'vw-pdf-link';
      link.href = href;
      if (typeof a.url === 'string') link.title = a.url;
      Object.assign(link.style, {
        left: `${Math.min(x1, x2)}px`,
        top: `${Math.min(y1, y2)}px`,
        width: `${Math.abs(x2 - x1)}px`,
        height: `${Math.abs(y2 - y1)}px`,
      });
      slot.box.append(link);
    }
  }

  /** The element to scroll to for a PDF destination (named or explicit). */
  private async destination(dest: unknown): Promise<HTMLElement | null> {
    const explicit = typeof dest === 'string' ? await this.pdf.getDestination(dest) : (dest as unknown[]);
    if (!Array.isArray(explicit) || explicit.length === 0) return null;
    const ref = explicit[0];
    const index = typeof ref === 'number' ? ref : await this.pdf.getPageIndex(ref as never);
    const slot = this.slots[index];
    if (!slot) return null;
    // XYZ, FitH and FitBH carry the top of the target in PDF coordinates.
    const kind = (explicit[1] as { name?: string } | undefined)?.name;
    const top = kind === 'XYZ' ? explicit[3] : kind === 'FitH' || kind === 'FitBH' ? explicit[2] : null;
    if (typeof top !== 'number') return slot.box;
    const [, y] = slot.viewport.convertToViewportPoint(0, top);
    const anchor = document.createElement('span');
    anchor.className = 'vw-pdf-anchor';
    anchor.id = `vw-pdf-dest-${++this.anchors}`;
    anchor.style.top = `${Math.max(0, y)}px`;
    slot.box.append(anchor);
    return anchor;
  }

  /** The PDF's bookmarks, flattened for the outline sidebar. */
  private async outline(): Promise<OutlineEntry[]> {
    const out: OutlineEntry[] = [];
    type Item = { title: string; dest: unknown; items: Item[] };
    const walk = async (items: Item[], depth: number) => {
      for (const item of items) {
        const target = item.dest ? await this.destination(item.dest).catch(() => null) : null;
        if (target && item.title.trim()) out.push({ target, depth, title: item.title.trim() });
        if (item.items?.length) await walk(item.items, target ? depth + 1 : depth);
      }
    };
    await walk(((await this.pdf.getOutline()) ?? []) as Item[], 0);
    return out;
  }
}

/**
 * A page of a PDF figure (`image::figure.pdf[]`, `![](figure.pdf#page=2)`)
 * as a PNG data URL, drawn at twice its CSS size so it stays sharp.
 * Returns its natural size in CSS pixels.
 */
export async function pdfFigure(url: string, pageNumber: number): Promise<{ src: string; width: number; height: number }> {
  const task = openPdf(await fetchPdf(url));
  try {
    const pdf = await task.promise;
    if (pageNumber < 1 || pageNumber > pdf.numPages) throw new Error(`no page ${pageNumber} (the file has ${pdf.numPages})`);
    const page = await pdf.getPage(pageNumber);
    const css = page.getViewport({ scale: CSS_UNITS });
    const viewport = page.getViewport({ scale: CSS_UNITS * Math.max(2, window.devicePixelRatio || 1) });
    const canvas = document.createElement('canvas');
    canvas.width = Math.floor(viewport.width);
    canvas.height = Math.floor(viewport.height);
    await page.render({ canvas, viewport }).promise;
    return { src: canvas.toDataURL('image/png'), width: Math.round(css.width), height: Math.round(css.height) };
  } finally {
    void task.destroy();
  }
}
