// Mermaid (flowcharts, sequence, state, class, gantt, ER, ...).
import mermaid from 'mermaid';
import type { RenderedDiagram } from './types.ts';

mermaid.initialize({
  startOnLoad: false,
  securityLevel: 'strict',
  theme: 'default',
  // Plain SVG text: labels must render when the SVG is shown as an <img>.
  htmlLabels: false,
  suppressErrorRendering: true,
});

let seq = 0;

export async function render(source: string): Promise<RenderedDiagram> {
  const id = `vw-mermaid-${seq++}`;
  try {
    const { svg } = await mermaid.render(id, source);
    return { svg };
  } finally {
    // mermaid leaves its scratch element behind on errors
    document.getElementById(id)?.remove();
    document.getElementById(`d${id}`)?.remove();
  }
}
