// nomnoml: lightweight UML from a text DSL.
import { renderSvg } from 'nomnoml';
import type { RenderedDiagram } from './types.ts';

export function render(source: string): RenderedDiagram {
  return { svg: renderSvg(source) };
}
