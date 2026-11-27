// Math with MathJax 4 (TeX in, SVG out). Loaded on demand: this module and
// its font data are split into separate chunks by main.ts.
//
// AsciiMath is converted to TeX first (asciimath2tex): MathJax's own
// AsciiMath input wraps legacy non-strict code that breaks when bundled.
import AsciiMathParser from 'asciimath2tex';
import { mathjax } from '@mathjax/src/js/mathjax.js';
import { TeX } from '@mathjax/src/js/input/tex.js';
import { SVG } from '@mathjax/src/js/output/svg.js';
import { browserAdaptor } from '@mathjax/src/js/adaptors/browserAdaptor.js';
import { RegisterHTMLHandler } from '@mathjax/src/js/handlers/html.js';
import { MathJaxNewcmFont } from '@mathjax/mathjax-newcm-font/js/svg.js';
import '@mathjax/src/js/input/tex/base/BaseConfiguration.js';
import '@mathjax/src/js/input/tex/ams/AmsConfiguration.js';
import '@mathjax/src/js/input/tex/newcommand/NewcommandConfiguration.js';
import '@mathjax/src/js/input/tex/noundefined/NoUndefinedConfiguration.js';
import '@mathjax/src/js/input/tex/boldsymbol/BoldsymbolConfiguration.js';
import '@mathjax/src/js/input/tex/braket/BraketConfiguration.js';
import '@mathjax/src/js/input/tex/cancel/CancelConfiguration.js';
import '@mathjax/src/js/input/tex/color/ColorConfiguration.js';
import '@mathjax/src/js/input/tex/mathtools/MathtoolsConfiguration.js';
import '@mathjax/src/js/input/tex/physics/PhysicsConfiguration.js';
import '@mathjax/src/js/input/tex/textmacros/TextMacrosConfiguration.js';
import '@mathjax/src/js/input/tex/units/UnitsConfiguration.js';
import '@mathjax/src/js/input/tex/gensymb/GensymbConfiguration.js';
import '@mathjax/src/js/input/tex/cases/CasesConfiguration.js';
import '@mathjax/src/js/input/tex/upgreek/UpgreekConfiguration.js';
import '@mathjax/src/js/input/tex/bbox/BboxConfiguration.js';
import '@mathjax/src/js/input/tex/enclose/EncloseConfiguration.js';

// The SVG font loads extra glyph ranges on demand. Bundle them as local
// chunks and hand MathJax a loader for them (no network, ever).
const fontRanges = import.meta.glob('/node_modules/@mathjax/mathjax-newcm-font/mjs/svg/dynamic/*.js');
mathjax.asyncLoad = (name: string) => {
  const file = name.split('/').pop()!.replace(/(\.js)?$/, '.js');
  const load = fontRanges[`/node_modules/@mathjax/mathjax-newcm-font/mjs/svg/dynamic/${file}`];
  return load ? load() : Promise.reject(new Error(`MathJax: no bundled module for ${name}`));
};

const adaptor = browserAdaptor();
RegisterHTMLHandler(adaptor);

// Delimiters match asciidoctor's for TeX: \( \) and \[ \].
const tex = new TeX({
  packages: [
    'base', 'ams', 'newcommand', 'noundefined', 'boldsymbol', 'braket', 'cancel', 'color',
    'mathtools', 'physics', 'textmacros', 'units', 'gensymb', 'cases', 'upgreek', 'bbox', 'enclose',
  ],
  inlineMath: [['\\(', '\\)']],
  displayMath: [['\\[', '\\]']],
  processEscapes: false,
});
const asciimath = new AsciiMathParser();
// 'local' font cache: each SVG is self-contained, nothing shared by id.
const svg = new SVG({ fontData: MathJaxNewcmFont, fontCache: 'local' });
const html = mathjax.document(document, {
  InputJax: [tex],
  OutputJax: svg,
  // asciidoctor's opt-out classes
  ignoreHtmlClass: 'nostem|nolatexmath|noasciimath',
});

/** Typeset all math inside `root`; returns how many expressions. */
export async function typeset(root: HTMLElement): Promise<number> {
  // Markdown (comrak) marks math with data-math-style; add the delimiters.
  // GitHub's $`…`$ and ```math come as <code> / <pre><code>, which MathJax
  // skips: move them into a span or div first.
  for (const el of root.querySelectorAll<HTMLElement>('[data-math-style]')) {
    const display = el.dataset.mathStyle === 'display';
    const tex = (el.textContent ?? '').trim();
    let target: HTMLElement = el;
    if (el.tagName === 'CODE') {
      const host = display && el.parentElement?.tagName === 'PRE' ? el.parentElement : el;
      target = document.createElement(display ? 'div' : 'span');
      target.className = display ? 'math math-display' : 'math';
      host.replaceWith(target);
    }
    target.textContent = display ? `\\[${tex}\\]` : `\\(${tex}\\)`;
    target.removeAttribute('data-math-style');
  }
  asciiMathToTex(root);
  html.clear();
  await mathjax.handleRetriesFor(() => {
    html.findMath({ elements: [root] }).compile().getMetrics().typeset().updateDocument();
  });
  return Array.from(html.math as Iterable<unknown>).length;
}

const ASCIIMATH = /\\\$([\s\S]+?)\\\$/g;

/** asciidoctor writes AsciiMath as \$…\$; rewrite it as TeX in place. */
function asciiMathToTex(root: HTMLElement) {
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
    acceptNode: (n) =>
      n.parentElement?.closest('pre, code, .nostem, .noasciimath') ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT,
  });
  const nodes: Text[] = [];
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    if ((n.nodeValue ?? '').includes('\\$')) nodes.push(n as Text);
  }
  for (const node of nodes) {
    const display = !!node.parentElement?.closest('.stemblock');
    node.nodeValue = (node.nodeValue ?? '').replace(ASCIIMATH, (_, src: string) => {
      const texSrc = asciimath.parse(src.trim());
      return display ? `\\[${texSrc}\\]` : `\\(${texSrc}\\)`;
    });
  }
}
