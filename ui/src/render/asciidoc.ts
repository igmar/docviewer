// AsciiDoc → HTML via asciidoctor.js. No DOM access: runs in a Web Worker
// in the app and under plain Node for the corpus scripts.
import {
  convert,
  BlockMacroProcessor,
  BlockProcessor,
  Extensions,
  LoggerManager,
  MemoryLogger,
  SyntaxHighlighter,
  SyntaxHighlighterBase,
} from '@asciidoctor/core';
import { highlightCode } from '../highlight.ts';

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

export interface AdocOptions {
  /** File name, used for `docname`. */
  name: string;
  /**
   * Base URL of the document's directory, no trailing slash (in the app
   * `doc://localhost/dir`). Includes and block-macro targets are fetched
   * relative to it through the sandboxed doc:// protocol. Without it, the
   * document is converted in secure mode (no includes).
   */
  baseUrl?: string;
}

const esc = (s: string) =>
  s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

// The published typings declare synchronous process(); the v4 runtime awaits
// it (its Reader API is async), so widen the base types.
const AsyncBlockProcessor = BlockProcessor as unknown as new (...args: any[]) => any;
const AsyncBlockMacroProcessor = BlockMacroProcessor as unknown as new (...args: any[]) => any;
const HighlighterBase = SyntaxHighlighterBase as unknown as new (...args: any[]) => any;

function diagramHtml(kind: string, source: string, attrs: Record<string, unknown>): string {
  const title = typeof attrs.title === 'string' ? `<div class="title">${esc(attrs.title)}</div>` : '';
  const id = typeof attrs.id === 'string' ? ` id="${esc(attrs.id)}"` : '';
  return (
    `<div class="vw-diagram-block"${id}>${title}` +
    `<div class="vw-diagram" data-kind="${kind}">${esc(source)}</div></div>`
  );
}

/** `[wavedrom]` on a listing/literal/open/pass block. */
function diagramBlock(kind: string) {
  return class extends AsyncBlockProcessor {
    static config = { name: kind, contexts: ['listing', 'literal', 'open', 'pass'], contentModel: 'raw' };
    async process(parent: any, reader: any, attrs: Record<string, unknown>): Promise<any> {
      return this.createBlock(parent, 'pass', diagramHtml(kind, await reader.read(), attrs), {});
    }
  };
}

/** `wavedrom::timing.json[]`: diagram source read from a file. */
function diagramMacro(kind: string) {
  return class extends AsyncBlockMacroProcessor {
    static config = { name: kind };
    async process(parent: any, target: string, attrs: Record<string, unknown>): Promise<any> {
      const doc = parent.getDocument();
      const base = doc.getAttribute('docview-base');
      let html: string;
      try {
        if (!base) throw new Error('reading diagram files is not available here');
        const res = await fetch(new URL(target, `${base}/`));
        if (!res.ok) throw new Error(`HTTP ${res.status}`);
        html = diagramHtml(kind, await res.text(), attrs);
      } catch (err) {
        doc.getLogger?.()?.warn?.(`${kind}::${target}[]: ${(err as Error).message}`);
        html = `<div class="vw-diagram-error"><span class="vw-badge">${kind}: cannot read ${esc(target)}</span></div>`;
      }
      return this.createBlock(parent, 'pass', html, {});
    }
  };
}

/**
 * Server-side highlight.js: asciidoctor strips callouts before calling
 * highlight() and re-inserts them afterwards, which client-side highlighting
 * of the finished HTML would destroy.
 */
class DocviewHighlighter extends HighlighterBase {
  constructor(...args: any[]) {
    super(...args);
    this.name = 'docview';
    this._preClass = 'highlightjs';
  }
  handlesHighlighting() {
    return true;
  }
  highlight(_node: unknown, source: string, lang: string | null) {
    return highlightCode(source, lang);
  }
  format(node: any, lang: string | null, opts: Record<string, unknown>) {
    return super.format(node, lang, {
      ...opts,
      transform: (_pre: Record<string, string>, code: Record<string, string>) => {
        code.class = `language-${lang ?? 'none'} hljs`;
      },
    });
  }
}
(SyntaxHighlighter as any).register(DocviewHighlighter, 'docview');

const registry = Extensions.create('docview', function (this: any) {
  for (const kind of DIAGRAM_KINDS) {
    this.block(diagramBlock(kind));
    this.blockMacro(diagramMacro(kind));
  }
});

// The logger is process-global, so conversions are serialised.
let queue: Promise<unknown> = Promise.resolve();

export function renderAsciidoc(text: string, opts: AdocOptions): Promise<AdocResult> {
  const run = queue.then(() => convertOne(text, opts));
  queue = run.catch(() => undefined);
  return run;
}

async function convertOne(text: string, { name, baseUrl }: AdocOptions): Promise<AdocResult> {
  const logger = MemoryLogger.create();
  const previous = LoggerManager.getLogger();
  LoggerManager.setLogger(logger);
  const t0 = performance.now();
  let html: string;
  try {
    html = (await convert(text, {
      // With a doc:// base, 'safe' allows includes: asciidoctor resolves them
      // as URLs under the base and fetches them; Rust confines what it serves.
      safe: baseUrl ? 'safe' : 'secure',
      ...(baseUrl ? { base_dir: baseUrl } : {}),
      standalone: false,
      extension_registry: registry,
      attributes: {
        showtitle: '',
        'source-highlighter': 'docview',
        // Font-mode icons (drawn by our CSS); image icons would need icon files.
        icons: 'font',
        docname: name.replace(/\.[^.]+$/, ''),
        // Cross-document xrefs keep pointing at .adoc files, which the viewer opens.
        relfilesuffix: '.adoc',
        // URL includes (our doc:// base). Remote URLs are blocked by the CSP.
        ...(baseUrl ? { 'allow-uri-read': '', 'docview-base': baseUrl } : {}),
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
