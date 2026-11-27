// Graphviz via @viz-js/viz (the dot engine compiled to WebAssembly).
import { instance, type Viz } from '@viz-js/viz';
import type { RenderedDiagram } from './types.ts';

let viz: Promise<Viz> | undefined;

export async function render(source: string): Promise<RenderedDiagram> {
  viz ??= instance();
  const v = await viz;
  const result = v.render(source, { format: 'svg' });
  if (result.status !== 'success') {
    throw new Error(result.errors.map((e) => e.message.trim()).join('; ') || 'Graphviz failed');
  }
  return { svg: result.output };
}
