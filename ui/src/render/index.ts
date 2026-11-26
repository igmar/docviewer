// Turns a loaded document into HTML: AsciiDoc in the worker, RST and
// Markdown arrive pre-rendered (and sanitized) from Rust.
import type { AdocResult } from './asciidoc.ts';
import type { LoadedDocument, Message } from '../types.ts';

export interface Rendered {
  html: string;
  converterMs: number;
  messages: Message[];
}

const worker = new Worker(new URL('./asciidoc.worker.ts', import.meta.url), { type: 'module' });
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

export async function render(doc: LoadedDocument): Promise<Rendered> {
  if (doc.format === 'asciidoc') {
    const r = await renderAdoc(doc.text, doc.name);
    return { html: r.html, converterMs: r.ms, messages: r.messages };
  }
  return {
    html: doc.html ?? '',
    converterMs: doc.load_ms,
    messages: doc.diagnostics.map((d) => ({ severity: d.severity, text: d.message, line: d.line })),
  };
}
