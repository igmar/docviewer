// Diagram kind names (dependency-free: imported by the AsciiDoc worker).
// Keep in sync with crates/core (Markdown fences) and crates/rst (directives).

/** Rendered offline, bundled. */
export const RENDERED = [
  'wavedrom', 'mermaid', 'graphviz', 'svgbob', 'ditaa', 'pikchr', 'vega', 'vegalite', 'bytefield', 'nomnoml',
  'geojson', 'topojson', 'stl', 'drawio', 'excalidraw',
] as const;

/** Need an external tool or service (Tier C): shown as source until enabled. */
export const NOT_ENABLED = [
  'plantuml', 'd2', 'structurizr', 'tikz', 'blockdiag', 'seqdiag', 'nwdiag', 'actdiag', 'packetdiag', 'rackdiag',
  'erd', 'gnuplot', 'lilypond', 'umlet', 'bpmn', 'dbml', 'symbolator', 'smcat', 'wireviz', 'a2s',
  'kroki', 'meme', 'msc', 'syntrax',
] as const;

/** Alternative names → canonical kind. */
export const ALIASES: Record<string, string> = {
  dot: 'graphviz',
  'vega-lite': 'vegalite',
  uml: 'plantuml',
  dio: 'drawio',
};

/** Every name a document may use for a diagram block. */
export const ALL_NAMES: string[] = [...RENDERED, ...NOT_ENABLED, ...Object.keys(ALIASES)];

export function canonical(kind: string): string {
  const k = kind.toLowerCase();
  return ALIASES[k] ?? k;
}
