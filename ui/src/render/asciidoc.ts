// AsciiDoc → HTML via asciidoctor.js. No DOM access: runs in a Web Worker
// in the app and under plain Node for the corpus benchmark.
import { convert, BlockProcessor, Extensions, LoggerManager, MemoryLogger } from '@asciidoctor/core';

/** Diagram kinds handled by the shared diagram pipeline (src/diagrams). */
export const DIAGRAM_KINDS = ['wavedrom'] as const;

export interface AdocMessage {
  severity: string;
  text: string;
  line?: number;
  file?: string;
}

export interface AdocResult {
  html: string;
  messages: AdocMessage[];
  ms: number;
}

const esc = (s: string) =>
  s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

// The published typings declare a synchronous process(); the v4 runtime awaits
// it (its Reader API is async), so widen the base type.
const AsyncBlockProcessor = BlockProcessor as unknown as new (...args: any[]) => any;

function diagramBlock(kind: string) {
  return class extends AsyncBlockProcessor {
    static config = { name: kind, contexts: ['listing', 'literal', 'open', 'pass'], contentModel: 'raw' };
    // asciidoctor.js 4 has an async Reader API; the parser awaits process().
    async process(parent: any, reader: any, attrs: Record<string, unknown>): Promise<any> {
      const source: string = await reader.read();
      const title = typeof attrs.title === 'string' ? `<div class="title">${esc(attrs.title)}</div>` : '';
      const id = typeof attrs.id === 'string' ? ` id="${esc(attrs.id)}"` : '';
      const html =
        `<div class="vw-diagram-block"${id}>${title}` +
        `<div class="vw-diagram" data-kind="${kind}">${esc(source)}</div></div>`;
      return this.createBlock(parent, 'pass', html, {});
    }
  };
}

const registry = Extensions.create('docview', function (this: any) {
  for (const kind of DIAGRAM_KINDS) this.block(diagramBlock(kind));
});

// The logger is process-global, so conversions are serialised.
let queue: Promise<unknown> = Promise.resolve();

export function renderAsciidoc(text: string, docName = 'document.adoc'): Promise<AdocResult> {
  const run = queue.then(() => convertOne(text, docName));
  queue = run.catch(() => undefined);
  return run;
}

async function convertOne(text: string, docName: string): Promise<AdocResult> {
  const logger = MemoryLogger.create();
  const previous = LoggerManager.getLogger();
  LoggerManager.setLogger(logger);
  const t0 = performance.now();
  let html: string;
  try {
    html = (await convert(text, {
      // M0: 'secure' disables includes. M2 switches to 'safe' with includes
      // served through the sandboxed doc:// protocol.
      safe: 'secure',
      standalone: false,
      extension_registry: registry,
      attributes: {
        showtitle: '',
        'source-highlighter': 'none',
        docname: docName.replace(/\.[^.]+$/, ''),
        // Cross-document xrefs keep pointing at .adoc files, which the viewer opens.
        relfilesuffix: '.adoc',
      },
    })) as string;
  } finally {
    LoggerManager.setLogger(previous);
  }
  const ms = performance.now() - t0;
  const messages: AdocMessage[] = logger.getMessages().map((m: any) => {
    const loc = m.getSourceLocation?.();
    return {
      severity: String(m.getSeverity?.() ?? m.severity ?? 'INFO'),
      text: String(m.getText?.() ?? m.message ?? m),
      line: loc?.getLineNumber?.() ?? loc?.lineno,
      file: loc?.getFile?.() ?? loc?.file,
    };
  });
  return { html, messages, ms };
}
