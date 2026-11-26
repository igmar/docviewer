import { convertFileSrc, invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import { renderDiagrams } from './diagrams/registry.ts';
import { render } from './render/index.ts';
import { View } from './app/view.ts';
import { Outline } from './app/outline.ts';
import { routeLinks, scrollToFragment } from './app/links.ts';
import { loadImages } from './app/images.ts';
import { highlightBlocks } from './highlight.ts';
import type { DocLoaded, LoadedDocument, Message, UiInit } from './types.ts';
import './style.css';
import './asciidoc.css';

const inTauri = '__TAURI_INTERNALS__' in window;

const scroller = document.getElementById('vw-content')!;
const docEl = document.getElementById('vw-doc')!;
const statusEl = document.getElementById('vw-status-doc')!;
const noticeEl = document.getElementById('vw-status-notice')!;
const view = new View(docEl, (v) => inTauri && void invoke('save_view', { view: v }));
const outline = new Outline(document.getElementById('vw-outline')!, scroller, docEl);
let smoke = false;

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
  const base = baseUrl(doc);
  let r;
  try {
    r = await render(doc, base.replace(/\/$/, ''));
  } catch (err) {
    notify(`Could not render ${doc.name}: ${(err as Error).message}`, true);
    if (smoke) report(doc, null);
    return;
  }
  if (gen !== generation) return; // a newer document replaced this one

  docEl.innerHTML = r.html;
  highlightBlocks(docEl);
  const [diagrams, images, math] = await Promise.all([renderDiagrams(docEl), loadImages(docEl, base), typesetMath()]);
  if (gen !== generation) return;
  if (inTauri) void invoke('watch_dependencies');
  outline.rebuild();
  scroller.scrollTop = keepScroll;
  if (fragment && !scrollToFragment(docEl, fragment)) notify(`No target for #${fragment}`);
  if (!reload) noticeEl.textContent = '';

  const total = performance.now() - t0;
  statusEl.textContent =
    `${doc.format} · convert ${r.converterMs.toFixed(0)} ms · total ${total.toFixed(0)} ms` +
    (diagrams.count ? ` · ${diagrams.count} diagram(s)${diagrams.failed ? `, ${diagrams.failed} failed` : ''}` : '') +
    (images.failed ? ` · ${images.failed} image(s) missing` : '') +
    (images.remote ? ` · ${images.remote} remote image(s) not loaded` : '') +
    (math.failed ? ` · math failed: ${math.failed}` : '') +
    (r.messages.length ? ` · ${r.messages.length} message(s)` : '');
  statusEl.title = describe(r.messages);
  if (reload) notify(`Reloaded ${doc.name}`);
  if (smoke) report(doc, { ...r, total, diagrams, images, math });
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

const describe = (messages: Message[]) =>
  messages.map((m) => `${m.line ?? '?'}: ${m.severity}: ${m.text}`).join('\n');

/** Smoke mode: report what rendered, then Rust exits (see smoke_report). */
function report(doc: LoadedDocument, r: Record<string, any> | null) {
  void invoke('smoke_report', {
    report: {
      name: doc.name,
      format: doc.format,
      ok: r != null,
      convert_ms: r?.converterMs ?? 0,
      total_ms: r?.total ?? 0,
      diagrams: r?.diagrams.count ?? 0,
      diagrams_failed: r?.diagrams.failed ?? 0,
      images: r?.images.count ?? 0,
      images_failed: r?.images.failed ?? 0,
      math: r?.math.count ?? 0,
      math_failed: Boolean(r?.math.failed),
      messages: r?.messages.length ?? 0,
      text_chars: docEl.textContent?.length ?? 0,
      user_agent: navigator.userAgent,
    },
  });
}

// --- Wiring -----------------------------------------------------------------
routeLinks(docEl, notify);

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
  or run <code>docview FILE</code>.</p><p>AsciiDoc · reStructuredText · Markdown</p></div>`;

async function start() {
  if (!inTauri) return startPreview();
  await listen<DocLoaded>('doc:loaded', (e) => void show(e.payload));
  await listen<string>('doc:error', (e) => {
    notify(e.payload, true);
    if (smoke) void invoke('smoke_report', { report: { name: '', format: '', ok: false, convert_ms: 0, total_ms: 0, diagrams: 0, diagrams_failed: 0, images: 0, images_failed: 0, messages: 0, text_chars: 0, user_agent: navigator.userAgent } });
  });
  await listen<{ action: string }>('view', (e) => view.handle(e.payload.action));
  await getCurrentWebview().onDragDropEvent((e) => {
    if (e.payload.type === 'drop' && e.payload.paths.length > 0) {
      void invoke('open_path', { path: e.payload.paths[0] }).catch(() => {});
    }
  });
  const init = await invoke<UiInit>('ui_ready');
  smoke = init.smoke;
  view.apply(init.view);
  if (!docEl.hasChildNodes()) docEl.innerHTML = empty;
}

/**
 * Dev-only browser preview (`npm run dev`), stripped from builds:
 *   /?doc=/abs/file.adoc                       AsciiDoc via the worker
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
  });
  (window as any).__vw = { view, calls, show };
  const q = new URLSearchParams(location.search);
  const docPath = q.get('doc');
  const htmlPath = q.get('html');
  const path = docPath ?? htmlPath;
  if (!path) {
    docEl.innerHTML = empty;
    return;
  }
  const text = await (await fetch(`/@fs${path}`)).text();
  const name = q.get('name') ?? path.split('/').pop() ?? path;
  const format = (q.get('format') ?? 'asciidoc') as LoadedDocument['format'];
  const doc: LoadedDocument = docPath
    ? { path, name, format: 'asciidoc', text, html: null, diagnostics: [], load_ms: 0, base: '' }
    : { path, name, format, text: '', html: text, diagnostics: [], load_ms: 0, base: '' };
  await show({ doc, fragment: location.hash.slice(1) || null, reload: false });
}

void start();
