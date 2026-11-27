// Kinds rendered in Rust (crates/core/src/diagrams.rs): svgbob, ditaa
// (approximated by svgbob), pikchr. Only available inside the app.
import { invoke } from '@tauri-apps/api/core';
import type { RenderedDiagram } from './types.ts';

export async function render(kind: string, source: string): Promise<RenderedDiagram> {
  if (!('__TAURI_INTERNALS__' in window)) throw new Error(`${kind} is rendered by the app (not available in the browser preview)`);
  return { svg: await invoke<string>('render_diagram', { kind, source }) };
}
