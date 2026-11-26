// WaveDrom: timing diagrams, bitfield/register (`reg`) and `assign` schematics.
// Pure function (no DOM), so it also runs in the Node corpus benchmark.
//
// Only `renderAny` is used. The package entry also bundles wavedrom's browser
// helper `processAll`, which `eval`s sources; it is never called, and the CSP
// (no 'unsafe-eval') blocks it regardless.
import JSON5 from 'json5';
import wavedrom from 'wavedrom';
import darkSkin from 'wavedrom/skins/dark.js';
import type { RenderedDiagram } from './types.ts';

const skins = { ...wavedrom.waveSkin, ...darkSkin };

/**
 * Render WaveJSON source to an SVG string. WaveDrom sources are JavaScript
 * object literals (unquoted keys, single quotes, trailing commas), so they are
 * parsed with JSON5 rather than evaluated.
 */
export function renderWavedrom(source: string, index: number): RenderedDiagram {
  const json = JSON5.parse(source);
  let svg = wavedrom.onml.stringify(wavedrom.renderAny(index, json, skins));
  const dark = json?.config?.skin === 'dark';
  if (dark) {
    // insert-svg-template.js always paints a white background rect, which
    // leaves the dark skin's white text unreadable; let the card show through.
    svg = svg.replace('style="stroke:none;fill:white"', 'style="stroke:none;fill:none"');
  }
  return { svg, dark };
}
