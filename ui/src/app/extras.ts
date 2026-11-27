// Document features that need a little DOM work after rendering, shared by
// all formats:
//  * tab groups (`.vw-tabs > .vw-tab[data-title]`) get a tab bar;
//  * `nav.vw-toc` markers ([TOC], [[_TOC_]]) get the heading list;
//  * light/dark image variants (GitHub's `<picture>` with
//    prefers-color-scheme sources and `#gh-dark-mode-only` /
//    `#gh-light-mode-only` images) follow the app's theme, not the OS.

export function applyExtras(doc: HTMLElement) {
  themedImages(doc);
  asciidocTabs(doc);
  tabs(doc);
  tocs(doc);
}

/**
 * asciidoctor-tabs syntax, `[tabs]` on an example block holding a dlist
 * (marked `vw-tabs-src` by the converter): each term is a tab title, its
 * description the tab content.
 */
function asciidocTabs(doc: HTMLElement) {
  for (const ex of doc.querySelectorAll<HTMLElement>('.exampleblock.vw-tabs-src')) {
    const dl = ex.querySelector(':scope > .content > .dlist > dl');
    if (!dl) continue;
    const group = document.createElement('div');
    group.className = 'vw-tabs';
    if (ex.id) group.id = ex.id;
    const title = ex.querySelector(':scope > .title');
    if (title) group.append(title);
    let panel: HTMLElement | null = null;
    for (const child of Array.from(dl.children)) {
      if (child.tagName === 'DT') {
        panel = document.createElement('div');
        panel.className = 'vw-tab';
        panel.dataset.title = (child.textContent ?? '').trim();
        group.append(panel);
      } else if (child.tagName === 'DD' && panel) {
        panel.append(...Array.from(child.childNodes));
      }
    }
    ex.replaceWith(group);
  }
}

function tabs(doc: HTMLElement) {
  for (const group of doc.querySelectorAll<HTMLElement>('.vw-tabs')) {
    const panels = Array.from(group.children).filter((c): c is HTMLElement => c.classList.contains('vw-tab'));
    if (panels.length === 0 || group.querySelector(':scope > .vw-tabbar')) continue;
    const bar = document.createElement('div');
    bar.className = 'vw-tabbar';
    bar.setAttribute('role', 'tablist');
    const buttons = panels.map((panel, i) => {
      const b = document.createElement('button');
      b.type = 'button';
      b.setAttribute('role', 'tab');
      b.textContent = panel.dataset.title || `Tab ${i + 1}`;
      b.addEventListener('click', () => select(i));
      panel.setAttribute('role', 'tabpanel');
      return b;
    });
    const select = (n: number) => {
      panels.forEach((p, i) => p.classList.toggle('vw-active', i === n));
      buttons.forEach((b, i) => b.setAttribute('aria-selected', String(i === n)));
    };
    bar.append(...buttons);
    group.prepend(bar);
    group.classList.add('vw-tabs-ready');
    select(0);
  }
}

function tocs(doc: HTMLElement) {
  const navs = doc.querySelectorAll<HTMLElement>('nav.vw-toc');
  if (navs.length === 0) return;
  const headings = Array.from(doc.querySelectorAll<HTMLElement>('h1[id], h2[id], h3[id], h4[id], h5[id], h6[id]')).filter(
    (h) => !h.closest('nav.vw-toc, .vw-frontmatter'),
  );
  for (const nav of navs) {
    const root = document.createElement('ul');
    const stack: { level: number; list: HTMLUListElement }[] = [{ level: 0, list: root }];
    for (const h of headings) {
      const level = Number(h.tagName[1]);
      while (stack.length > 1 && stack[stack.length - 1].level >= level) stack.pop();
      const li = document.createElement('li');
      const a = document.createElement('a');
      a.href = `#${h.id}`;
      a.textContent = h.textContent?.trim() ?? '';
      li.append(a);
      stack[stack.length - 1].list.append(li);
      const sub = document.createElement('ul');
      li.append(sub);
      stack.push({ level, list: sub });
    }
    for (const empty of root.querySelectorAll('ul:empty')) empty.remove();
    nav.replaceChildren(root);
  }
}

const DARK = /prefers-color-scheme\s*:\s*dark/i;
const LIGHT = /prefers-color-scheme\s*:\s*light/i;

/** First URL of a srcset ("a.png 1x, b.png 2x" → "a.png"). */
function firstSrc(srcset: string | null): string | null {
  const first = srcset?.split(',')[0]?.trim().split(/\s+/)[0];
  return first || null;
}

function themedImages(doc: HTMLElement) {
  for (const pic of doc.querySelectorAll('picture')) {
    const img = pic.querySelector('img');
    const sources = Array.from(pic.querySelectorAll('source'));
    const dark = firstSrc(sources.find((s) => DARK.test(s.media))?.getAttribute('srcset') ?? null);
    const light = firstSrc(sources.find((s) => LIGHT.test(s.media))?.getAttribute('srcset') ?? null);
    if (!img) {
      pic.remove();
      continue;
    }
    const fallback = img.getAttribute('src') ?? firstSrc(img.getAttribute('srcset'));
    img.removeAttribute('srcset');
    const out: HTMLImageElement[] = [];
    if (dark) {
      const d = img.cloneNode() as HTMLImageElement;
      d.setAttribute('src', dark);
      d.classList.add('vw-dark-only');
      out.push(d);
      img.classList.add('vw-light-only');
    }
    if (light || fallback) img.setAttribute('src', (light ?? fallback)!);
    out.unshift(img);
    pic.replaceWith(...out);
  }
  for (const img of doc.querySelectorAll<HTMLImageElement>('img')) {
    const src = img.getAttribute('src') ?? '';
    if (/#gh-dark-mode-only$/.test(src)) img.classList.add('vw-dark-only');
    else if (/#gh-light-mode-only$/.test(src)) img.classList.add('vw-light-only');
    // srcset would resolve against the app, not the document; use one URL.
    if (img.hasAttribute('srcset')) {
      if (!img.getAttribute('src')) {
        const s = firstSrc(img.getAttribute('srcset'));
        if (s) img.setAttribute('src', s);
      }
      img.removeAttribute('srcset');
    }
  }
}
