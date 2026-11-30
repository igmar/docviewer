// Syntax highlighting with highlight.js: the common language set plus the
// hardware/low-level languages these docs use. Shared by the AsciiDoc worker
// (server-side, callout-safe) and the main thread (Markdown).
import hljs from 'highlight.js/lib/common';
import armasm from 'highlight.js/lib/languages/armasm';
import cmake from 'highlight.js/lib/languages/cmake';
import dockerfile from 'highlight.js/lib/languages/dockerfile';
import tcl from 'highlight.js/lib/languages/tcl';
import verilog from 'highlight.js/lib/languages/verilog';
import vhdl from 'highlight.js/lib/languages/vhdl';
import x86asm from 'highlight.js/lib/languages/x86asm';

hljs.registerLanguage('armasm', armasm);
hljs.registerLanguage('cmake', cmake);
hljs.registerLanguage('dockerfile', dockerfile);
hljs.registerLanguage('tcl', tcl);
hljs.registerLanguage('verilog', verilog);
hljs.registerLanguage('vhdl', vhdl);
hljs.registerLanguage('x86asm', x86asm);
hljs.registerAliases(['systemverilog', 'sv'], { languageName: 'verilog' });
hljs.registerAliases(['asm', 'nasm'], { languageName: 'x86asm' });
hljs.registerAliases(['sdc', 'xdc'], { languageName: 'tcl' });
hljs.registerAliases(['console', 'sh', 'zsh'], { languageName: 'bash' });

const escape = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

/** Highlighted HTML for `source`; escaped plain text for unknown languages. */
export function highlightCode(source: string, lang: string | null | undefined): string {
  const name = lang?.toLowerCase();
  if (!name || !hljs.getLanguage(name)) return escape(source);
  return hljs.highlight(source, { language: name, ignoreIllegals: true }).value;
}

/** Highlight `<pre><code class="language-x">` blocks (Markdown, RST) in place. */
export function highlightBlocks(root: HTMLElement): number {
  let n = 0;
  for (const code of root.querySelectorAll<HTMLElement>('pre > code[class*="language-"]:not(.hljs)')) {
    const lang = /language-(\S+)/.exec(code.className)?.[1];
    if (!lang || !hljs.getLanguage(lang)) continue;
    code.innerHTML = highlightCode(code.textContent ?? '', lang);
    code.classList.add('hljs');
    n++;
  }
  // RST `:linenos:` / `:lineno-start:` / `:emphasize-lines:`.
  for (const pre of root.querySelectorAll<HTMLElement>('pre[data-linenos], pre[data-emphasize]')) {
    const code = pre.querySelector<HTMLElement>(':scope > code');
    if (!code || code.classList.contains('vw-marked')) continue;
    const numbers = pre.hasAttribute('data-linenos');
    const highlight = (pre.dataset.emphasize ?? '').split(',').map(Number).filter((x) => x > 0);
    code.innerHTML = markLines(code.innerHTML, { numbers, highlight });
    code.classList.add('vw-marked');
    if (numbers) {
      code.classList.add('vw-linenums');
      const start = Number(pre.dataset.linenos) || 1;
      if (start > 1) code.style.counterReset = `vw-line ${start - 1}`;
    }
  }
  return n;
}

/**
 * Re-emit highlighted HTML so every line is a self-contained run of spans
 * (highlight.js spans may cross lines: block comments, multi-line strings).
 */
export function splitSpansPerLine(html: string): string {
  const stack: string[] = [];
  let out = '';
  for (const m of html.matchAll(/(<span\b[^>]*>)|(<\/span>)|([^<]+)/g)) {
    if (m[1]) {
      stack.push(m[1]);
      out += m[1];
    } else if (m[2]) {
      stack.pop();
      out += m[2];
    } else {
      const parts = m[3].split('\n');
      out += parts.map((p, i) => (i > 0 ? '</span>'.repeat(stack.length) + '\n' + stack.join('') : '') + p).join('');
    }
  }
  return out;
}

/**
 * Line numbers and emphasised lines (AsciiDoc `linenums` / `highlight=`,
 * RST `:linenos:` / `:emphasize-lines:`). Numbered code becomes grid rows
 * `<span class="vw-ln"></span><span class="vw-line">…</span>` (the number is
 * a CSS counter, never copied); emphasis alone wraps the line in
 * `<span class="vw-line vw-hl">`. Lines stay one per \n.
 */
export function markLines(html: string, opts: { numbers: boolean; highlight: number[] }): string {
  const hl = new Set(opts.highlight);
  if (!opts.numbers && hl.size === 0) return html;
  const trailing = html.endsWith('\n');
  const lines = splitSpansPerLine(trailing ? html.slice(0, -1) : html).split('\n');
  const out = lines.map((line, i) => {
    const cls = hl.has(i + 1) ? 'vw-line vw-hl' : 'vw-line';
    if (opts.numbers) return `<span class="vw-ln"></span><span class="${cls}">${line}</span>`;
    return hl.has(i + 1) ? `<span class="${cls}">${line}</span>` : line;
  });
  return out.join('\n') + (trailing ? '\n' : '');
}

/** asciidoctor appends callouts after a line's closing tag; move them inside. */
export function moveCalloutsIntoLines(content: string): string {
  return content
    .split('\n')
    .map((line) => {
      const m = /^(.*<span class="vw-line[ "].*)<\/span>(.+)$/.exec(line);
      return m && m[2].includes('class="conum"') ? `${m[1]}${m[2]}</span>` : line;
    })
    .join('\n');
}
