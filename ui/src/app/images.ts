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
    // A PDF figure: one page drawn into the image (`#page=N`, default 1).
    const pdf = /\.pdf(?:#page=(\d+))?$/i.exec(src.replace(/\?[^#]*/, ''));
    if (pdf) {
      loading.push(pdfFigure(img, url.replace(/#.*$/, ''), Number(pdf[1] ?? 1)));
      continue;
    }
    // draw.io and Excalidraw source files (exported .drawio.svg / .png load as images).
    const drawing = /\.(drawio|dio|drawio\.xml|excalidraw|excalidraw\.json)([?#].*)?$/i.exec(src)?.[1].toLowerCase();
    if (drawing) {
      loading.push(drawingFile(img, url, drawing.startsWith('excalidraw') ? 'excalidraw' : 'drawio'));
      continue;
    }
    img.src = url;
    loading.push(settled(img));
  }
  loadMedia(doc, baseUrl);
  const results = await Promise.all(loading);
  return { count: loading.length, failed: results.filter((ok) => !ok).length, remote };
}

/** Object URLs of the previous document's media, released on the next render. */
let mediaUrls: string[] = [];
let mediaLoading: Promise<unknown> = Promise.resolve();

/** Settles when the current document's local media has been fetched. */
export function mediaReady(): Promise<unknown> {
  return mediaLoading;
}

/**
 * Local video and audio: fetched through doc:// and played from a blob:
 * URL (WebKitGTK's media player cannot load custom URI schemes). Remote
 * media is not loaded and becomes a link instead.
 */
function loadMedia(doc: HTMLElement, baseUrl: string) {
  mediaUrls.forEach((u) => URL.revokeObjectURL(u));
  mediaUrls = [];
  const jobs: Promise<unknown>[] = [];
  for (const media of doc.querySelectorAll<HTMLMediaElement>('video, audio')) {
    const srcs = [media, ...Array.from(media.querySelectorAll('source'))].filter((e) => e.hasAttribute('src'));
    const remote = srcs.map((e) => e.getAttribute('src') ?? '').find((s) => SCHEME.test(s) || s.startsWith('//'));
    if (remote) {
      media.replaceWith(mediaLink(remote, 'opens in the browser'));
      continue;
    }
    const poster = media.getAttribute('poster');
    if (poster && !SCHEME.test(poster)) media.setAttribute('poster', new URL(poster, baseUrl).href);
    else if (poster) media.removeAttribute('poster');
    for (const e of srcs) {
      let url: string;
      try {
        url = new URL(e.getAttribute('src')!, baseUrl).href;
      } catch {
        e.removeAttribute('src');
        continue;
      }
      e.removeAttribute('src');
      jobs.push(
        fetch(url)
          .then((res) => {
            if (!res.ok) throw new Error(res.status === 413 ? 'too large to play here' : `HTTP ${res.status}`);
            return res.blob();
          })
          .then((blob) => {
            const obj = URL.createObjectURL(blob);
            mediaUrls.push(obj);
            e.setAttribute('src', obj);
            if (e !== media) media.load();
          })
          .catch((err: Error) => {
            media.classList.add('vw-media-failed');
            media.title = `${decodeURIComponent(new URL(url).pathname)}: ${err.message}`;
          }),
      );
    }
    media.preload = 'metadata';
  }
  mediaLoading = Promise.all(jobs);
}

function mediaLink(href: string, note: string): HTMLAnchorElement {
  const a = document.createElement('a');
  a.className = 'vw-video-link';
  a.href = href;
  a.append(
    Object.assign(document.createElement('span'), { className: 'vw-video-play', textContent: '▶' }),
    ` ${href} `,
    Object.assign(document.createElement('span'), { className: 'vw-video-note', textContent: note }),
  );
  return a;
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

/** An image reference to a .drawio or .excalidraw file: rendered in place. */
async function drawingFile(img: HTMLImageElement, url: string, kind: 'drawio' | 'excalidraw'): Promise<boolean> {
  try {
    const res = await fetch(url);
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    const source = await res.text();
    const out = kind === 'drawio' ? await (await import('../diagrams/drawio.ts')).render(source) : (await import('../diagrams/excalidraw.ts')).render(source);
    const box = document.createElement('span');
    box.className = `vw-diagram vw-rendered vw-light vw-drawing`;
    box.dataset.kind = kind;
    if (out.element) box.append(out.element);
    else {
      const { withIntrinsicSize } = await import('../diagrams/registry.ts');
      const sized = withIntrinsicSize(out.svg ?? '');
      const pic = document.createElement('img');
      pic.alt = img.alt || `${kind} drawing`;
      pic.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(sized.svg)}`;
      const scale = img.getAttribute('width') && sized.width ? Number.parseFloat(img.getAttribute('width')!) / sized.width : 1;
      if (sized.width && sized.height) {
        pic.width = Math.round(sized.width * (scale || 1));
        pic.height = Math.round(sized.height * (scale || 1));
      }
      box.append(pic);
    }
    img.replaceWith(box);
    return true;
  } catch (e) {
    img.removeAttribute('src');
    img.classList.add('vw-broken-image');
    img.title = `${kind} file ${decodeURIComponent(new URL(url).pathname)}: ${(e as Error).message}`;
    return false;
  }
}

/** An image reference to an STL model becomes the interactive 3D view. */
/** An image reference to a PDF: its page drawn in place, keeping the <img>. */
async function pdfFigure(img: HTMLImageElement, url: string, page: number): Promise<boolean> {
  try {
    const out = await (await import('./pdf.ts')).pdfFigure(url, page);
    if (!img.getAttribute('width') && !img.getAttribute('height')) {
      img.width = out.width;
      img.height = out.height;
    }
    img.classList.add('vw-pdf-figure');
    img.src = out.src;
    return true;
  } catch (e) {
    img.removeAttribute('src');
    img.classList.add('vw-broken-image');
    img.title = `PDF figure not shown: ${url} (${(e as Error).message})`;
    return false;
  }
}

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
