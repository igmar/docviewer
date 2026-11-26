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
  return n;
}
