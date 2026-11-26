// Link routing: in-page fragments scroll here; everything else goes to Rust
// (`open_link`), which opens local documents in the viewer and web/mail
// links in the system apps.
import { invoke } from '@tauri-apps/api/core';
import type { LinkOutcome } from '../types.ts';

export function scrollToFragment(doc: HTMLElement, fragment: string): boolean {
  let id = fragment;
  try {
    id = decodeURIComponent(fragment);
  } catch {
    /* keep as written */
  }
  const target = doc.querySelector<HTMLElement>(`[id="${CSS.escape(id)}"], a[name="${CSS.escape(id)}"]`);
  target?.scrollIntoView({ block: 'start' });
  return target != null;
}

export function routeLinks(doc: HTMLElement, notify: (message: string) => void) {
  doc.addEventListener('click', async (e) => {
    if (e.defaultPrevented || e.button !== 0) return;
    const a = (e.target as Element).closest?.('a[href]');
    if (!a || !doc.contains(a)) return;
    e.preventDefault();
    const href = a.getAttribute('href') ?? '';
    if (href.startsWith('#')) {
      if (!scrollToFragment(doc, href.slice(1))) notify(`No target for ${href}`);
      return;
    }
    const outcome = await invoke<LinkOutcome>('open_link', { href });
    if (outcome.status === 'external') notify(`Opened ${href} in the system browser`);
    else if (outcome.status === 'error') notify(outcome.message);
  });
}
