import { invoke } from '@tauri-apps/api/core';
import { getCurrentWebview } from '@tauri-apps/api/webview';
import type { AdocResult } from './render/asciidoc.ts';
import { renderDiagrams } from './diagrams/registry.ts';
import './style.css';

interface Diagnostic {
  line: number;
  severity: string;
  message: string;
}

/** Mirrors `LoadedDocument` in crates/app/src/main.rs. */
interface LoadedDocument {
  path: string;
  name: string;
  format: 'asciidoc' | 'rst' | 'markdown' | 'unknown';
  text: string;
  html: string | null;
  diagnostics: Diagnostic[];
  load_ms: number;
}

const content = document.getElementById('content')!;
const status = document.getElementById('status')!;

// --- AsciiDoc worker -------------------------------------------------------
const worker = new Worker(new URL('./render/asciidoc.worker.ts', import.meta.url), { type: 'module' });
let nextId = 1;
const pending = new Map<number, { resolve: (r: AdocResult) => void; reject: (e: Error) => void }>();
worker.onmessage = (e) => {
  const { id, ok, result, error } = e.data;
  const p = pending.get(id);
  pending.delete(id);
  if (ok) p?.resolve(result);
  else p?.reject(new Error(error));
};
function renderAdoc(text: string, name: string): Promise<AdocResult> {
  const id = nextId++;
  return new Promise((resolve, reject) => {
    pending.set(id, { resolve, reject });
    worker.postMessage({ id, text, name });
  });
}

// --- Rendering --------------------------------------------------------------
let generation = 0;

async function show(doc: LoadedDocument) {
  const gen = ++generation;
  const t0 = performance.now();
  let html: string;
  let converterMs: number;
  let messages: { severity: string; text: string; line?: number }[] = [];

  switch (doc.format) {
    case 'asciidoc': {
      const r = await renderAdoc(doc.text, doc.name);
      html = r.html;
      converterMs = r.ms;
      messages = r.messages;
      break;
    }
    case 'rst':
      html = doc.html ?? '';
      converterMs = doc.load_ms;
      messages = doc.diagnostics.map((d) => ({ severity: d.severity, text: d.message, line: d.line }));
      break;
    default: {
      // Markdown arrives in M1.
      const pre = document.createElement('pre');
      pre.textContent = doc.text;
      html = `<div class="vw-unsupported"><span class="vw-badge">${doc.format}: not rendered yet</span>${pre.outerHTML}</div>`;
      converterMs = 0;
    }
  }
  if (gen !== generation) return; // a newer document replaced this one

  content.innerHTML = html;
  const d = await renderDiagrams(content);
  const total = performance.now() - t0;
  status.textContent =
    `${doc.name} · ${doc.format} · convert ${converterMs.toFixed(0)} ms · ` +
    `diagrams ${d.count}${d.failed ? ` (${d.failed} failed)` : ''} ${d.ms.toFixed(0)} ms · ` +
    `total ${total.toFixed(0)} ms · ${messages.length} message(s)`;
  status.title = messages.map((m) => `${m.line ?? '?'}: ${m.severity}: ${m.text}`).join('\n');
  console.info('[docview]', status.textContent, messages);
  return { converterMs, total, diagrams: d, messages: messages.length };
}

/** See `smoke_report` in crates/app/src/main.rs. */
async function smoke(doc: LoadedDocument | null) {
  const base = { name: doc?.name ?? '', format: doc?.format ?? '', user_agent: navigator.userAgent };
  try {
    if (!doc) throw new Error('no document given');
    const r = await show(doc);
    await invoke('smoke_report', {
      report: {
        ...base,
        ok: true,
        convert_ms: r?.converterMs ?? 0,
        total_ms: r?.total ?? 0,
        diagrams: r?.diagrams.count ?? 0,
        diagrams_failed: r?.diagrams.failed ?? 0,
        messages: r?.messages ?? 0,
        text_chars: content.textContent?.length ?? 0,
      },
    });
  } catch (err) {
    console.error(err);
    await invoke('smoke_report', {
      report: { ...base, ok: false, convert_ms: 0, total_ms: 0, diagrams: 0, diagrams_failed: 0, messages: 0, text_chars: 0 },
    });
  }
}

async function open(path: string) {
  try {
    await show(await invoke<LoadedDocument>('open_document', { path }));
  } catch (err) {
    content.innerHTML = '';
    const box = document.createElement('div');
    box.className = 'vw-diagram-error';
    box.textContent = String(err);
    content.append(box);
  }
}

const inTauri = '__TAURI_INTERNALS__' in window;

/**
 * Dev-only browser preview (`npm run dev`, then open /?doc=/abs/path.adoc):
 * exercises the AsciiDoc + diagram pipeline without the Tauri shell. RST
 * needs the Rust side, so it is not available here. Stripped from builds.
 */
async function previewDocument(): Promise<LoadedDocument | null> {
  const path = new URLSearchParams(location.search).get('doc');
  if (!path) return null;
  const res = await fetch(`/@fs${path}`);
  if (!res.ok) throw new Error(`${path}: HTTP ${res.status}`);
  const name = path.split('/').pop() ?? path;
  const format = /\.(adoc|asciidoc|asc)$/i.test(name) ? 'asciidoc' : 'unknown';
  return { path, name, format, text: await res.text(), html: null, diagnostics: [], load_ms: 0 };
}

const empty = '<p class="vw-empty">Drop a .adoc, .rst or .md file here, or run <code>docview FILE</code>.</p>';

if (inTauri) {
  getCurrentWebview().onDragDropEvent((e) => {
    if (e.payload.type === 'drop' && e.payload.paths.length > 0) void open(e.payload.paths[0]);
  });
  Promise.all([invoke<LoadedDocument | null>('initial_document'), invoke<boolean>('smoke_enabled')]).then(
    ([doc, isSmoke]) => {
      if (isSmoke) void smoke(doc);
      else if (doc) void show(doc);
      else content.innerHTML = empty;
    },
  );
} else if (import.meta.env.DEV) {
  previewDocument().then((doc) => {
    if (doc) void show(doc);
    else content.innerHTML = empty;
  });
}
