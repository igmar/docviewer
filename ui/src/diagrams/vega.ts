// Vega and Vega-Lite, rendered headless to SVG. Expressions run through
// vega-interpreter (the default code generator needs eval, which the CSP
// forbids). Data URLs resolve against the document's directory (doc://).
import JSON5 from 'json5';
import * as vega from 'vega';
import { compile } from 'vega-lite';
import { expressionInterpreter } from 'vega-interpreter';
import type { RenderedDiagram } from './types.ts';

export async function render(source: string, lite: boolean, baseUrl: string): Promise<RenderedDiagram> {
  const spec = JSON5.parse(source);
  const vgSpec = lite ? compile(spec).spec : spec;
  const view = new vega.View(vega.parse(vgSpec, undefined, { ast: true }), {
    renderer: 'none',
    expr: expressionInterpreter,
    loader: vega.loader({ baseURL: baseUrl }),
  });
  try {
    await view.runAsync();
    return { svg: await view.toSVG() };
  } finally {
    view.finalize();
  }
}
