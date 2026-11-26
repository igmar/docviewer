// Turns a loaded document into HTML: AsciiDoc in the worker, RST and
// Markdown arrive pre-rendered (and sanitized) from Rust.
import DOMPurify from 'dompurify';
import type { AdocResult } from './asciidoc.ts';
import type { AdocRequest } from './asciidoc.worker.ts';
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

function renderAdoc(req: Omit<AdocRequest, 'id'>): Promise<AdocResult> {
  const id = nextId++;
  return new Promise((resolve, reject) => {
    pending.set(id, { resolve, reject });
    worker.postMessage({ id, ...req });
  });
}

/**
 * AsciiDoc output can carry raw HTML (passthrough blocks, `+++…+++`). The CSP
 * already stops scripts; this also drops <style>, forms, frames and event
 * handlers so a document cannot restyle or overlay the viewer.
 */
function sanitize(html: string): string {
  return DOMPurify.sanitize(html, {
    FORBID_TAGS: ['style', 'form', 'input', 'button', 'textarea', 'select', 'iframe', 'frame', 'object', 'embed', 'base', 'meta', 'link'],
    ADD_ATTR: ['target'],
  });
}

/** `baseUrl`: the document directory as a doc:// URL, without trailing slash. */
export async function render(doc: LoadedDocument, baseUrl: string | undefined): Promise<Rendered> {
  if (doc.format === 'asciidoc') {
    const r = await renderAdoc({ text: doc.text, name: doc.name, baseUrl });
    return { html: sanitize(r.html), converterMs: r.ms, messages: r.messages };
  }
  return {
    html: doc.html ?? '',
    converterMs: doc.load_ms,
    messages: doc.diagnostics.map((d) => ({ severity: d.severity, text: d.message, line: d.line, file: d.file })),
  };
}
