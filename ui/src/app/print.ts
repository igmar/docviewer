// Print and PDF export: prepare the page (expand collapsed sections), run
// the job in Rust, restore. Styling lives in print.css.
import { invoke } from '@tauri-apps/api/core';

/** Mark external links whose text is not already the URL, so print.css can
 *  print the URL after them. Called after each render. */
export function annotateLinksForPrint(doc: HTMLElement) {
  for (const a of doc.querySelectorAll<HTMLAnchorElement>('a[href]')) {
    const href = a.getAttribute('href') ?? '';
    if (!/^(https?:|mailto:)/i.test(href) || a.querySelector('img')) continue;
    const shown = href.replace(/^mailto:/i, '');
    const text = (a.textContent ?? '').trim();
    if (text && text !== href && text !== shown && !shown.endsWith(text)) a.dataset.printUrl = shown;
  }
}

/** Open collapsed <details> for printing; returns a function that restores them. */
function expand(doc: HTMLElement): () => void {
  const closed = Array.from(doc.querySelectorAll<HTMLDetailsElement>('details:not([open])'));
  closed.forEach((d) => (d.open = true));
  return () => closed.forEach((d) => (d.open = false));
}

/** Let layout settle after DOM changes before WebKit paginates. */
const settle = () => new Promise((r) => setTimeout(r, 50));

export async function printDocument(doc: HTMLElement) {
  const restore = expand(doc);
  // A PDF draws its pages as they scroll into view: draw them all first.
  if (doc.querySelector('.vw-pdf')) await (await import('./pdf.ts')).drawAllPagesForPrint();
  await settle();
  await invoke('print_document');
  // The native dialog gives no completion signal and WebKit paginates after
  // it closes, so restore on the next interaction instead of right away.
  const once = () => {
    restore();
    window.removeEventListener('pointerdown', once, true);
    window.removeEventListener('keydown', once, true);
  };
  window.addEventListener('pointerdown', once, true);
  window.addEventListener('keydown', once, true);
}

/** Export as PDF (asks where to save unless `path` is given). Returns the
 *  written path, or null if the user cancelled. */
export async function exportPdf(doc: HTMLElement, path?: string): Promise<string | null> {
  const restore = expand(doc);
  try {
    await settle();
    return await invoke<string | null>('export_pdf', { path: path ?? null });
  } finally {
    restore();
  }
}
