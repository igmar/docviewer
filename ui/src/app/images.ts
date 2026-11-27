// Document images: local references load through the sandboxed doc://
// protocol (resolved against the document's directory URL); remote images
// are not fetched.

export interface ImageStats {
  count: number;
  failed: number;
  remote: number;
}

const SCHEME = /^[a-z][a-z0-9+.-]*:/i;

/** `baseUrl`: the document's directory, with trailing slash. */
export async function loadImages(doc: HTMLElement, baseUrl: string): Promise<ImageStats> {
  const imgs = Array.from(doc.querySelectorAll<HTMLImageElement>('img')).filter((i) => !i.closest('.vw-diagram'));
  let remote = 0;
  const loading: Promise<boolean>[] = [];
  for (const img of imgs) {
    const src = img.getAttribute('src') ?? '';
    if (src.startsWith('data:')) continue;
    if (/^(https?:)?\/\//i.test(src)) {
      remote++;
      img.replaceWith(remotePlaceholder(img, src));
      continue;
    }
    if (SCHEME.test(src) && !/^[a-z]:[\\/]/i.test(src)) {
      img.replaceWith(remotePlaceholder(img, src));
      continue;
    }
    let url: string;
    try {
      url = new URL(src, baseUrl).href;
    } catch {
      img.removeAttribute('src');
      loading.push(settled(img));
      continue;
    }
    if (/\.stl([?#].*)?$/i.test(src)) {
      loading.push(stlModel(img, url));
      continue;
    }
    img.src = url;
    loading.push(settled(img));
  }
  const results = await Promise.all(loading);
  return { count: loading.length, failed: results.filter((ok) => !ok).length, remote };
}

/** Resolves true when loaded, false when broken (marked for styling). */
function settled(img: HTMLImageElement): Promise<boolean> {
  const done = (ok: boolean) => {
    if (!ok) {
      img.classList.add('vw-broken-image');
      img.title = `Image not found: ${img.getAttribute('src') ?? ''}`;
    }
    return ok;
  };
  if (img.complete && img.src) return Promise.resolve(done(img.naturalWidth > 0));
  return new Promise((resolve) => {
    img.addEventListener('load', () => resolve(done(true)), { once: true });
    img.addEventListener('error', () => resolve(done(false)), { once: true });
  });
}

/** An image reference to an STL model becomes the interactive 3D view. */
async function stlModel(img: HTMLImageElement, url: string): Promise<boolean> {
  try {
    const res = await fetch(url);
    if (!res.ok) throw new Error(`${res.status}`);
    const stl = await import('../diagrams/stl.ts');
    const view = stl.viewer(stl.parse(await res.arrayBuffer()), img.alt || 'STL model');
    img.replaceWith(view);
    return true;
  } catch {
    img.removeAttribute('src');
    img.classList.add('vw-broken-image');
    img.title = `Model not found or not STL: ${url}`;
    return false;
  }
}

function remotePlaceholder(img: HTMLImageElement, src: string): HTMLElement {
  const span = document.createElement('span');
  span.className = 'vw-remote-image';
  // Keep light/dark variants (GitHub READMEs) showing one placeholder.
  for (const c of img.classList) if (c === 'vw-dark-only' || c === 'vw-light-only') span.classList.add(c);
  span.textContent = `Remote image not loaded${img.alt ? `: ${img.alt}` : ''}`;
  span.title = src;
  return span;
}
