// Corpus benchmark: renders every .adoc in DIR with the same modules the app
// uses (asciidoctor.js + WaveDrom), reporting timings, warnings and failures.
//   node scripts/bench-adoc.ts DIR
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { renderAsciidoc } from '../src/render/asciidoc.ts';
import { renderWavedrom } from '../src/diagrams/wavedrom.ts';

const dir = process.argv[2];
if (!dir) throw new Error('usage: bench-adoc.ts DIR');

const unescape = (s: string) =>
  s.replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&amp;/g, '&');

const files = readdirSync(dir).filter((f) => /\.(adoc|asciidoc|asc)$/.test(f)).sort();
let totalMs = 0, failures = 0, warned = 0, diagrams = 0, diagramFailures = 0, diagramMs = 0;
const slowest: [number, string, number][] = [];
for (const f of files) {
  const path = join(dir, f);
  const text = readFileSync(path, 'utf8');
  try {
    const r = await renderAsciidoc(text, { name: f });
    totalMs += r.ms;
    slowest.push([r.ms, f, statSync(path).size]);
    if (r.messages.length) {
      warned++;
      for (const m of r.messages) console.log(`  ${f}:${m.line ?? '?'}: ${m.severity}: ${m.text}`);
    }
    for (const m of r.html.matchAll(/<div class="vw-diagram" data-kind="wavedrom">([\s\S]*?)<\/div>/g)) {
      diagrams++;
      const t0 = performance.now();
      try {
        const { svg } = renderWavedrom(unescape(m[1]), diagrams);
        if (!svg?.startsWith('<svg')) throw new Error('no svg output');
      } catch (e) {
        diagramFailures++;
        console.log(`  ${f}: wavedrom FAILED: ${(e as Error).message}`);
      }
      diagramMs += performance.now() - t0;
    }
  } catch (e) {
    failures++;
    console.log(`  ${f}: CONVERT FAILED: ${(e as Error).message}`);
  }
}
slowest.sort((a, b) => b[0] - a[0]);
console.log(`\nfiles ${files.length}, convert failures ${failures}, files with messages ${warned}`);
console.log(`convert total ${totalMs.toFixed(0)} ms, mean ${(totalMs / files.length).toFixed(1)} ms`);
console.log(`slowest: ${slowest.slice(0, 3).map(([ms, f, sz]) => `${f} (${(sz / 1024).toFixed(0)} KiB) ${ms.toFixed(0)} ms`).join('; ')}`);
console.log(`wavedrom diagrams ${diagrams}, failed ${diagramFailures}, ${diagramMs.toFixed(1)} ms`);
