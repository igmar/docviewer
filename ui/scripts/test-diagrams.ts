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
import { render as geo } from '../src/diagrams/geo.ts';
import { parse as parseStl } from '../src/diagrams/stl.ts';
import { render as excalidraw } from '../src/diagrams/excalidraw.ts';
import type { RenderedDiagram } from '../src/diagrams/types.ts';

let failures = 0;
async function check(name: string, run: () => Promise<RenderedDiagram> | RenderedDiagram, expect: string[]) {
  try {
    const svg = (await run()).svg ?? '';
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
const point = '{ "type": "Feature", "properties": { "name": "Utrecht" }, "geometry": { "type": "Point", "coordinates": [5.12, 52.09] } }';
await check('geojson', () => geo(point, false), ['<circle', 'Utrecht']);
const topo = '{ "type": "Topology", "objects": { "a": { "type": "Polygon", "arcs": [[0]], "properties": { "name": "Box" } } }, "arcs": [[[0, 0], [1, 0], [1, 1], [0, 0]]] }';
await check('topojson', () => geo(topo, true), ['<path', 'Box']);
await rejects('geojson bad type', () => geo('{ "type": "Nope" }', false));
const tetra = 'solid t\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid t\n';
if (parseStl(tetra).triangles === 1) console.log('ok    stl ascii parse');
else {
  failures++;
  console.log('FAIL  stl ascii parse');
}
await rejects('stl garbage', () => parseStl('not a model'));
const scene = JSON.stringify({
  type: 'excalidraw',
  elements: [
    { id: 'r', type: 'rectangle', x: 0, y: 0, width: 100, height: 50, seed: 1, backgroundColor: '#a5d8ff', fillStyle: 'hachure', roundness: { type: 3 } },
    { id: 't', type: 'text', x: 10, y: 10, width: 80, height: 25, text: 'Box <1>', fontSize: 20, fontFamily: 5, seed: 2 },
    { id: 'a', type: 'arrow', x: 100, y: 25, width: 80, height: 0, points: [[0, 0], [80, 0]], endArrowhead: 'triangle', seed: 3 },
    { id: 'gone', type: 'rectangle', x: 900, y: 900, width: 10, height: 10, isDeleted: true },
  ],
});
await check('excalidraw', () => excalidraw(scene), ['<path', 'Box &lt;1&gt;', 'width="219"']);
await rejects('excalidraw not json', () => excalidraw('nope'));
await rejects('excalidraw empty', () => excalidraw('{"type":"excalidraw","elements":[]}'));

if (failures) {
  console.log(`\n${failures} failure(s)`);
  process.exit(1);
}
