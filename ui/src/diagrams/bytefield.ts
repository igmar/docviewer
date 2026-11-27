// bytefield-svg (EPL-2.0): packet and register layouts from a Clojure DSL.
// Its interpreter (SCI) probes `new Function` for a JIT; the CSP forbids
// that, so turn the probe off before the library loads.
(globalThis as any).SCI_DISABLE_JIT = true;
import type { RenderedDiagram } from './types.ts';

export async function render(source: string): Promise<RenderedDiagram> {
  const { default: generate } = await import('bytefield-svg');
  return { svg: String(generate(source)) };
}
