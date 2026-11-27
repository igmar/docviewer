// Renders each diagram kind that runs without a browser and checks the SVG
// contains the expected labels; broken sources must raise errors.
//   node scripts/test-diagrams.ts
// (mermaid needs a DOM and the Rust kinds need the app: both are covered
// by the WebKitGTK smoke test on tests/corpus/diagrams/*.)
import { renderWavedrom } from '../src/diagrams/wavedrom.ts';
import { render as graphviz } from '../src/diagrams/graphviz.ts';
import { render as vega } from '../src/diagrams/vega.ts';
import { render as nomnoml } from '../src/diagrams/nomnoml.ts';
import { render as bytefield } from '../src/diagrams/bytefield.ts';

let failures = 0;
async function check(name: string, run: () => Promise<{ svg: string }> | { svg: string }, expect: string[]) {
  try {
    const { svg } = await run();
    const missing = expect.filter((e) => !svg.includes(e));
    if (!svg.trimStart().startsWith('<svg') && !svg.includes('<svg')) throw new Error('no <svg> in output');
    if (missing.length) throw new Error(`missing ${missing.join(', ')}`);
    console.log(`ok    ${name} (${svg.length} bytes)`);
  } catch (e) {
    failures++;
    console.log(`FAIL  ${name}: ${(e as Error).message}`);
  }
}
async function rejects(name: string, run: () => Promise<unknown> | unknown) {
  try {
    await run();
    failures++;
    console.log(`FAIL  ${name}: expected an error`);
  } catch {
    console.log(`ok    ${name} raises an error`);
  }
}

await check('wavedrom', () => renderWavedrom("{ signal: [ { name: 'clk', wave: 'p..' } ] }", 0), ['clk']);
await check('graphviz', () => graphviz('digraph { CPU -> VDP }'), ['CPU', 'VDP']);
await rejects('graphviz syntax error', () => graphviz('digraph { -> }'));
const lite = '{ "data": { "values": [ { "a": "fetch", "b": 3 } ] }, "mark": "bar", "encoding": { "x": { "field": "a", "type": "nominal" }, "y": { "field": "b", "type": "quantitative" } } }';
await check('vega-lite', () => vega(lite, true, 'file:///'), ['fetch']);
await check('vega', () => vega('{ "width": 50, "height": 20, "marks": [ { "type": "text", "encode": { "enter": { "text": { "value": "hello" } } } } ] }', false, 'file:///'), ['hello']);
await rejects('vega bad json', () => vega('{ not json', false, 'file:///'));
await check('nomnoml', () => nomnoml('[Document] -> [Renderer]'), ['Document', 'Renderer']);
await check('bytefield', () => bytefield('(draw-column-headers)\n(draw-box "Address" {:span 4})\n(draw-bottom)'), ['Address']);
await rejects('bytefield bad dsl', () => bytefield('(draw-box'));

if (failures) {
  console.log(`\n${failures} failure(s)`);
  process.exit(1);
}
