// Fidelity check: convert every .adoc in DIR with asciidoctor.js (the engine
// the viewer uses) and with Ruby asciidoctor, then compare the HTML
// structure (tags + classes) and the visible text.
//   node scripts/compare-asciidoctor.ts DIR [--show N]
// Both run with the same options: secure mode, embedded output, showtitle.
import { execFileSync } from 'node:child_process';
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { convert, LoggerManager, MemoryLogger } from '@asciidoctor/core';

const dir = process.argv[2];
if (!dir) throw new Error('usage: compare-asciidoctor.ts DIR [--show N]');
const showIdx = process.argv.indexOf('--show');
const show = showIdx > 0 ? Number(process.argv[showIdx + 1]) : 5;

/** Tag/class tokens: "<div.paragraph", "</div". Attributes other than class are ignored. */
function structure(html: string): string[] {
  const out: string[] = [];
  for (const m of html.matchAll(/<(\/?)([a-zA-Z][a-zA-Z0-9]*)([^>]*)>/g)) {
    const [, close, tag, attrs] = m;
    const cls = /\sclass="([^"]*)"/.exec(attrs)?.[1].trim().split(/\s+/).sort().join('.') ?? '';
    out.push(close ? `</${tag}` : `<${tag}${cls ? '.' + cls : ''}`);
  }
  return out;
}

function text(html: string): string {
  return html
    .replace(/<[^>]+>/g, ' ')
    .replace(/&#(\d+);/g, (_, n) => String.fromCodePoint(Number(n)))
    .replace(/&#x([0-9a-f]+);/gi, (_, n) => String.fromCodePoint(parseInt(n, 16)))
    .replace(/&amp;/g, '&').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"')
    .replace(/\s+/g, ' ')
    .trim();
}

function firstDiff(a: string[], b: string[]): number {
  const n = Math.min(a.length, b.length);
  for (let i = 0; i < n; i++) if (a[i] !== b[i]) return i;
  return a.length === b.length ? -1 : n;
}

const files = readdirSync(dir).filter((f) => /\.(adoc|asciidoc|asc)$/.test(f)).sort();
let sameStructure = 0, sameText = 0, shown = 0;
const diffKinds = new Map<string, number>();
for (const f of files) {
  const path = join(dir, f);
  const src = readFileSync(path, 'utf8');
  const ruby = execFileSync('asciidoctor', ['-s', '-S', 'secure', '-a', 'showtitle', '-o', '-', path], {
    encoding: 'utf8',
    stdio: ['ignore', 'pipe', 'ignore'],
  });
  LoggerManager.setLogger(MemoryLogger.create());
  const js = (await convert(src, { safe: 'secure', standalone: false, attributes: { showtitle: '' } })) as string;
  const [rs, jsS] = [structure(ruby), structure(js)];
  const i = firstDiff(rs, jsS);
  const textSame = text(ruby) === text(js);
  if (i < 0) sameStructure++;
  if (textSame) sameText++;
  if (i >= 0) {
    const kind = `${rs[i] ?? '(end)'}  vs  ${jsS[i] ?? '(end)'}`;
    diffKinds.set(kind, (diffKinds.get(kind) ?? 0) + 1);
    if (shown++ < show) {
      console.log(`\n${f}: structure differs at token ${i}`);
      console.log(`  ruby: ${rs.slice(Math.max(0, i - 3), i + 4).join(' ')}`);
      console.log(`  js:   ${jsS.slice(Math.max(0, i - 3), i + 4).join(' ')}`);
    }
  } else if (!textSame && shown++ < show) {
    const [rt, jt] = [text(ruby), text(js)];
    let k = 0;
    while (k < rt.length && rt[k] === jt[k]) k++;
    console.log(`\n${f}: text differs at char ${k}`);
    console.log(`  ruby: …${rt.slice(Math.max(0, k - 40), k + 60)}…`);
    console.log(`  js:   …${jt.slice(Math.max(0, k - 40), k + 60)}…`);
  }
}
console.log(`\nfiles ${files.length}: identical structure ${sameStructure}, identical text ${sameText}`);
if (diffKinds.size) {
  console.log('first structural difference, by kind:');
  for (const [k, n] of [...diffKinds].sort((a, b) => b[1] - a[1]).slice(0, 10)) console.log(`  ${n}× ${k}`);
}
