import { convertFileSrc, invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { renderDiagrams, setExternalKinds } from './diagrams/registry.ts';
import { render, type Rendered } from './render/index.ts';
import { View } from './app/view.ts';
import { Outline } from './app/outline.ts';
import { routeLinks, scrollToFragment } from './app/links.ts';
import { loadImages, mediaReady } from './app/images.ts';
import { Find } from './app/find.ts';
import { About } from './app/about.ts';
import { ToolsDialog } from './app/tools.ts';
import { applyExtras } from './app/extras.ts';
import { annotateLinksForPrint, exportPdf, printDocument } from './app/print.ts';
import { highlightBlocks } from './highlight.ts';
import type { DocLoaded, LoadedDocument, Message, UiInit } from './types.ts';
import '@fortawesome/fontawesome-free/css/all.min.css';
import '@fortawesome/fontawesome-free/css/v4-shims.min.css';
import './style.css';
import './asciidoc.css';
import './rst.css';
import './print.css';

const inTauri = '__TAURI_INTERNALS__' in window;

const scroller = document.getElementById('vw-content')!;
const docEl = document.getElementById('vw-doc')!;
const statusEl = document.getElementById('vw-status-doc')!;
const problemsBtn = document.getElementById('vw-status-problems') as HTMLButtonElement;
const problemsEl = document.getElementById('vw-problems')!;
const noticeEl = document.getElementById('vw-status-notice')!;
/** pdf.js and the PDF view, loaded with the first PDF. */
let pdfModule: typeof import('./app/pdf.ts') | null = null;
const view = new View(docEl, (v) => {
  if (inTauri) void invoke('save_view', { view: v });
  pdfModule?.pdfZoomChanged();
});
const outline = new Outline(document.getElementById('vw-outline')!, scroller, docEl);
const findBar = document.getElementById('vw-find')!;
const about = new About();
// After saving, re-render with the new set (Rust reloads nothing itself, so
// the kinds are in place before the document arrives again).
const toolsDialog = new ToolsDialog((kinds) => {
  setExternalKinds(kinds);
  if (inTauri) void invoke('reload');
});
const find = new Find(findBar, findBar.querySelector('input')!, findBar.querySelector('.vw-find-count')!, docEl);
let smoke = false;
let smokeFind: string | null = null;
let smokePdf: string | null = null;

let noticeTimer = 0;
function notify(message: string, sticky = false) {
  noticeEl.textContent = message;
  noticeEl.title = message;
  clearTimeout(noticeTimer);
  if (!sticky) noticeTimer = window.setTimeout(() => (noticeEl.textContent = ''), 6000);
}

// --- Rendering --------------------------------------------------------------
let generation = 0;

async function show({ doc, fragment, reload }: DocLoaded) {
  const gen = ++generation;
  const t0 = performance.now();
  const keepScroll = reload ? scroller.scrollTop : 0;
  if (doc.format === 'pdf') return showPdf({ doc, fragment, reload }, gen, t0, keepScroll);
  pdfModule?.closePdf();
  const base = baseUrl(doc);
  let r;
  try {
    r = await render(doc, base.replace(/\/$/, ''));
  } catch (err) {
    notify(`Could not render ${doc.name}: ${(err as Error).message}`, true);
    if (smoke) void report(doc, null);
    return;
  }
  if (gen !== generation) return; // a newer document replaced this one

  docEl.innerHTML = r.html;
  applyExtras(docEl);
  if (docEl.querySelector('span.vw-octicon')) {
    await import('./app/octicons.ts').then((m) => m.fillOcticons(docEl));
    if (gen !== generation) return;
  }
  if (r.attributes && /\b(cite(np)?:\[|bibliography::\[\])/.test(r.html)) {
    await bibliography(docEl, base, r);
    if (gen !== generation) return;
  } else if (doc.format === 'rst' && /vw-(cite|bibliography)-src/.test(r.html)) {
    await sphinxBibliography(docEl, base, doc, r);
    if (gen !== generation) return;
  }
  highlightBlocks(docEl);
  const [diagrams, images, math] = await Promise.all([renderDiagrams(docEl, base), loadImages(docEl, base), typesetMath()]);
  if (gen !== generation) return;
  if (inTauri) void invoke('watch_dependencies');
  outline.rebuild();
  annotateLinksForPrint(docEl);
  scroller.scrollTop = keepScroll;
  find.refresh();
  if (fragment && !scrollToFragment(docEl, fragment)) notify(`No target for #${fragment}`);
  if (!reload) noticeEl.textContent = '';

  const total = performance.now() - t0;
  statusEl.textContent =
    `${doc.format} · convert ${r.converterMs.toFixed(0)} ms · total ${total.toFixed(0)} ms` +
    (diagrams.count ? ` · ${diagrams.count} diagram(s)${diagrams.failed ? `, ${diagrams.failed} failed` : ''}` : '') +
    (diagrams.notEnabled ? ` · ${diagrams.notEnabled} need an external renderer` : '') +
    (images.failed ? ` · ${images.failed} image(s) missing` : '') +
    (images.remote ? ` · ${images.remote} remote image(s) not loaded` : '') +
    (math.failed ? ` · math failed: ${math.failed}` : '');
  showProblems(r.messages, doc.name);
  if (reload) notify(`Reloaded ${doc.name}`);
  if (smoke) void report(doc, { ...r, total, diagrams, images, math });
}

/** A PDF: pages, text and links from pdf.js; its bookmarks become the outline. */
async function showPdf({ doc, fragment, reload }: DocLoaded, gen: number, t0: number, keepScroll: number) {
  let r;
  try {
    pdfModule ??= await import('./app/pdf.ts');
    if (gen !== generation) return;
    r = await pdfModule.showPdf(docEl, scroller, baseUrl(doc) + encodeURIComponent(doc.name), () => view.settings.zoom);
  } catch (err) {
    if (gen !== generation) return;
    docEl.replaceChildren();
    outline.build([]);
    notify(`Could not show ${doc.name}: ${(err as Error).message}`, true);
    if (smoke) void report(doc, null);
    return;
  }
  if (gen !== generation) return;
  if (inTauri) void invoke('watch_dependencies');
  outline.build(r.outline);
  scroller.scrollTop = keepScroll;
  find.refresh();
  if (fragment && !scrollToFragment(docEl, fragment)) notify(`No target for #${fragment}`);
  if (!reload) noticeEl.textContent = '';
  const total = performance.now() - t0;
  statusEl.textContent = `pdf · ${r.pages} page${r.pages === 1 ? '' : 's'} · total ${total.toFixed(0)} ms`;
  const messages: Message[] = r.problems.map((text) => ({ severity: 'WARN', text }));
  showProblems(messages, doc.name);
  if (reload) notify(`Reloaded ${doc.name}`);
  if (smoke) {
    const none = { count: 0, failed: 0, errors: [], notEnabled: 0, remote: 0 };
    void report(doc, { converterMs: r.ms, total, messages, diagrams: none, images: none, math: { count: 0, failed: '' }, pages: r.pages });
  }
}

/** asciidoctor-bibtex citations: load the .bib, then format in place. */
async function bibliography(doc: HTMLElement, base: string, r: Rendered) {
  const { applyBibliography } = await import('./app/bibtex.ts');
  let file = r.attributes?.bibtexFile;
  if (!file && inTauri) file = (await invoke<string | null>('find_bibtex')) ?? undefined;
  let bib = '';
  try {
    if (!file) throw new Error('no .bib file next to the document (set :bibtex-file:)');
    const res = await fetch(new URL(file, base));
    if (!res.ok) throw new Error(`cannot read ${file} (${res.status})`);
    bib = await res.text();
  } catch (e) {
    r.messages.push({ severity: 'WARN', text: `bibliography: ${(e as Error).message}` });
  }
  const out = applyBibliography(doc, { bib, style: r.attributes?.bibtexStyle, order: r.attributes?.bibtexOrder });
  for (const key of out.missing) r.messages.push({ severity: 'WARN', text: `citation to unknown bibliography entry "${key}"` });
}

/** sphinxcontrib-bibtex: the .bib files named in conf.py. */
async function sphinxBibliography(doc: HTMLElement, base: string, loaded: LoadedDocument, r: Rendered) {
  const { applySphinxBibliography } = await import('./app/bibtex.ts');
  const cfg = loaded.bibtex;
  const texts: string[] = [];
  for (const file of cfg?.files ?? []) {
    try {
      const res = await fetch(new URL(file, base));
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      texts.push(await res.text());
    } catch (e) {
      r.messages.push({ severity: 'WARN', text: `bibliography: cannot read ${file}: ${(e as Error).message}` });
    }
  }
  if (doc.querySelector('.vw-bibliography-src') && !cfg?.files.length) {
    r.messages.push({ severity: 'WARN', text: 'bibliography: no bibtex_bibfiles in a conf.py next to the document or above it' });
  }
  const out = applySphinxBibliography(doc, { bib: texts.join('\n'), style: cfg?.style, referenceStyle: cfg?.reference_style });
  for (const key of out.missing) r.messages.push({ severity: 'WARN', text: `citation to unknown bibliography entry "${key}"` });
}

/** The document's directory as a URL with trailing slash: doc:// in the app. */
function baseUrl(doc: LoadedDocument): string {
  if (inTauri) return convertFileSrc('', 'doc') + doc.base;
  return `${location.origin}/@fs${doc.path.replace(/[^/]*$/, '')}`;
}

const MATH = /\\\(|\\\[|\\\$/;

/** MathJax is large: load it only when the document has math. */
async function typesetMath(): Promise<{ count: number; failed: string }> {
  if (!docEl.querySelector('.stemblock, [data-math-style]') && !MATH.test(docEl.textContent ?? '')) {
    return { count: 0, failed: '' };
  }
  try {
    const { typeset } = await import('./math.ts');
    return { count: await typeset(docEl), failed: '' };
  } catch (err) {
    console.error(err);
    return { count: 0, failed: String((err as Error)?.message ?? err) };
  }
}

/** Status-bar count + collapsible list of conversion messages. */
function showProblems(messages: Message[], name: string) {
  problemsBtn.hidden = messages.length === 0;
  problemsBtn.textContent = `${messages.length} message${messages.length === 1 ? '' : 's'}`;
  const worst = messages.some((m) => /error|severe|fatal/i.test(m.severity)) ? 'error' : 'warning';
  problemsBtn.dataset.level = worst;
  const list = document.createElement('ul');
  for (const m of messages) {
    const li = document.createElement('li');
    li.dataset.level = /error|severe|fatal/i.test(m.severity) ? 'error' : /warn/i.test(m.severity) ? 'warning' : 'info';
    const where = document.createElement('span');
    where.className = 'vw-problem-where';
    where.textContent = `${m.file ?? name}:${m.line ?? '?'}`;
    const sev = document.createElement('span');
    sev.className = 'vw-problem-severity';
    sev.textContent = m.severity.toLowerCase();
    li.append(where, sev, document.createTextNode(m.text));
    list.append(li);
  }
  problemsEl.replaceChildren(list);
  if (!messages.length) problemsEl.hidden = true;
}

problemsBtn.addEventListener('click', () => {
  problemsEl.hidden = !problemsEl.hidden;
});

/** Smoke mode: report what rendered, then Rust exits (see smoke_report). */
/** Smoke mode: wait until each video/audio has its metadata (or fails). */
async function checkMedia(): Promise<{ count: number; failed: string[] }> {
  await mediaReady();
  const media = Array.from(docEl.querySelectorAll<HTMLMediaElement>('video, audio'));
  const failed: string[] = [];
  await Promise.all(
    media.map(
      (m) =>
        new Promise<void>((resolve) => {
          let settled = false;
          const done = (ok: boolean) => {
            if (settled) return;
            settled = true;
            if (!ok) failed.push(`${m.title || m.currentSrc || m.src}: ${m.error?.message || m.error?.code || 'no metadata'}`);
            resolve();
          };
          if (m.readyState >= 1) return done(true);
          m.addEventListener('loadedmetadata', () => done(true), { once: true });
          m.addEventListener('error', () => done(false), { once: true });
          setTimeout(() => done(m.readyState >= 1), 10000);
          m.load();
        }),
    ),
  );
  return { count: media.length, failed };
}

async function report(doc: LoadedDocument, r: Record<string, any> | null) {
  const media = r ? await checkMedia() : { count: 0, failed: [] };
  let pdf: Record<string, unknown> | undefined;
  if (r && smokePdf) {
    try {
      pdf = { ok: true, path: await exportPdf(docEl, smokePdf) };
    } catch (e) {
      pdf = { ok: false, error: String(e) };
    }
  }
  void invoke('smoke_report', {
    report: {
      name: doc.name,
      format: doc.format,
      ok: r != null,
      convert_ms: r?.converterMs ?? 0,
      total_ms: r?.total ?? 0,
      diagrams: r?.diagrams.count ?? 0,
      diagrams_failed: r?.diagrams.failed ?? 0,
      diagram_errors: r?.diagrams.errors ?? [],
      diagrams_not_enabled: r?.diagrams.notEnabled ?? 0,
      images: r?.images.count ?? 0,
      images_failed: r?.images.failed ?? 0,
      math: r?.math.count ?? 0,
      math_failed: Boolean(r?.math.failed),
      media: media.count,
      media_errors: media.failed,
      messages: r?.messages.length ?? 0,
      text_chars: docEl.textContent?.length ?? 0,
      user_agent: navigator.userAgent,
      // Web platform features the viewer relies on.
      capabilities: [
        'CSS.highlights' in window.CSS ? 'css-highlights' : '',
        typeof Element.prototype.checkVisibility === 'function' ? 'check-visibility' : '',
        typeof WebAssembly === 'object' ? 'wasm' : '',
      ].filter(Boolean),
      find: r && smokeFind ? find.selfTest(smokeFind) : undefined,
      pages: r?.pages,
      pdf,
    },
  });
}

// --- Wiring -----------------------------------------------------------------
routeLinks(docEl, notify);

/** Menu actions forwarded by Rust (`view` event). */
function handleAction(action: string) {
  switch (action) {
    case 'find':
      return find.open();
    case 'find-next':
      return find.step(1);
    case 'find-prev':
      return find.step(-1);
    case 'about':
      return void about.open();
    case 'tools':
      return void toolsDialog.open().catch((e) => notify(`External renderers: ${e}`, true));
    case 'print':
      return void printDocument(docEl).catch((e) => notify(`Print failed: ${e}`, true));
    case 'export-pdf':
      return void exportPdf(docEl).then(
        (path) => path && notify(`Exported ${path}`),
        (e) => notify(`PDF export failed: ${e}`, true),
      );
    default:
      return view.handle(action);
  }
}

// The native menu owns these shortcuts in the app; in the browser preview
// there is no menu, so handle them here.
if (!inTauri) {
  window.addEventListener('keydown', (e) => {
    const mod = e.ctrlKey || e.metaKey;
    if (mod && e.key.toLowerCase() === 'f') handleAction('find');
    else if (mod && e.key.toLowerCase() === 'p') window.print();
    else if (e.key === 'F3') handleAction(e.shiftKey ? 'find-prev' : 'find-next');
    else return;
    e.preventDefault();
  });
}

// Ctrl/Cmd + wheel zooms the document.
window.addEventListener(
  'wheel',
  (e) => {
    if (!(e.ctrlKey || e.metaKey)) return;
    e.preventDefault();
    view.zoom(e.deltaY < 0 ? 1 : -1);
  },
  { passive: false },
);

const empty = `<div class="vw-empty"><p>Open a document with <kbd>Ctrl</kbd>+<kbd>O</kbd>, drop one here,
  or run <code>docview FILE</code>.</p><p>AsciiDoc · reStructuredText · Markdown · PDF</p></div>`;

async function start() {
  if (!inTauri) return startPreview();
  await listen<DocLoaded>('doc:loaded', (e) => void show(e.payload));
  await listen<string>('doc:error', (e) => {
    notify(e.payload, true);
    if (smoke) void invoke('smoke_report', { report: { name: '', format: '', ok: false, convert_ms: 0, total_ms: 0, diagrams: 0, diagrams_failed: 0, images: 0, images_failed: 0, messages: 0, text_chars: 0, user_agent: navigator.userAgent } });
  });
  await listen<{ action: string }>('view', (e) => handleAction(e.payload.action));
  await getCurrentWebview().onDragDropEvent((e) => {
    if (e.payload.type === 'drop' && e.payload.paths.length > 0) {
      void invoke('open_path', { path: e.payload.paths[0] }).catch(() => {});
    }
  });
  const init = await invoke<UiInit>('ui_ready');
  smoke = init.smoke;
  smokeFind = init.smoke_find;
  smokePdf = init.smoke_pdf;
  setExternalKinds(init.external ?? []);
  view.apply(init.view);
  if (!docEl.hasChildNodes()) docEl.innerHTML = empty;
}

/**
 * Dev-only browser preview (`npm run dev`), stripped from builds:
 *   /?doc=/abs/file.adoc                       AsciiDoc via the worker (or a .pdf)
 *   /?html=/abs/file.html&format=markdown      HTML pre-rendered by Rust
 *                                              (cargo run -p docview-core --example md2html)
 * Tauri IPC is mocked; calls are recorded on `window.__vw.calls` and the
 * view is exposed as `window.__vw.view`, so behaviour can be scripted.
 */
async function startPreview() {
  if (!import.meta.env.DEV) return;
  const { mockIPC } = await import('@tauri-apps/api/mocks');
  const calls: { cmd: string; args: unknown }[] = [];
  mockIPC((cmd, args) => {
    calls.push({ cmd, args });
    if (cmd === 'open_link') return { status: 'external' };
    if (cmd === 'external_tools') {
      return [
        { kind: 'plantuml', label: 'PlantUML', enabled: true, command: '', default_command: 'plantuml -tsvg -pipe -charset UTF-8', found: '/usr/bin/plantuml' },
        { kind: 'd2', label: 'D2', enabled: false, command: '', default_command: 'd2 - -', found: null },
        { kind: 'tikz', label: 'TikZ (a wrapper that turns TikZ into SVG)', enabled: false, command: '', default_command: '', found: null },
      ];
    }
    if (cmd === 'save_external_tools') return ['plantuml'];
  });
  (window as any).__vw = { view, calls, show, find, handleAction };
  const q = new URLSearchParams(location.search);
  const docPath = q.get('doc');
  const htmlPath = q.get('html');
  const path = docPath ?? htmlPath;
  if (!path) {
    docEl.innerHTML = empty;
    return;
  }
  const name = q.get('name') ?? path.split('/').pop() ?? path;
  const isPdf = /\.pdf$/i.test(path); // /?doc=/abs/file.pdf: pdf.js reads it itself
  const text = isPdf ? '' : await (await fetch(`/@fs${path}`)).text();
  const format = (q.get('format') ?? 'asciidoc') as LoadedDocument['format'];
  const doc: LoadedDocument = isPdf
    ? { path, name, format: 'pdf', text, html: null, diagnostics: [], load_ms: 0, base: '' }
    : docPath
      ? { path, name, format: 'asciidoc', text, html: null, diagnostics: [], load_ms: 0, base: '' }
      : { path, name, format, text: '', html: text, diagnostics: [], load_ms: 0, base: '' };
  await show({ doc, fragment: location.hash.slice(1) || null, reload: false });
}

void start();
