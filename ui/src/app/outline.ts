// Outline sidebar: built from the rendered headings, highlights the section
// currently at the top of the view.

const SKIP = '#toc, .vw-diagram, .vw-frontmatter, nav';

export class Outline {
  private headings: HTMLElement[] = [];
  private links = new Map<HTMLElement, HTMLAnchorElement>();
  private active: HTMLAnchorElement | null = null;
  private frame = 0;
  /** Set while a clicked entry scrolls into view, so tracking doesn't override it. */
  private pinnedUntil = 0;

  constructor(
    private readonly nav: HTMLElement,
    private readonly scroller: HTMLElement,
    private readonly doc: HTMLElement,
  ) {
    scroller.addEventListener('scroll', () => {
      if (performance.now() < this.pinnedUntil) return;
      cancelAnimationFrame(this.frame);
      this.frame = requestAnimationFrame(() => this.track());
    });
  }

  rebuild() {
    this.headings = Array.from(this.doc.querySelectorAll<HTMLElement>('h1, h2, h3, h4, h5, h6')).filter(
      (h) => !h.closest(SKIP) && h.textContent?.trim(),
    );
    this.links.clear();
    this.active = null;
    const list = document.createElement('ul');
    const minLevel = Math.min(...this.headings.map(level), 6);
    for (const [i, h] of this.headings.entries()) {
      // RST puts the id on the enclosing <section>; link to that, not a copy.
      const id = h.id || sectionId(h) || (h.id = `vw-h-${i}`);
      const li = document.createElement('li');
      li.style.setProperty('--depth', String(level(h) - minLevel));
      const a = document.createElement('a');
      a.href = `#${id}`;
      a.textContent = headingText(h);
      a.title = a.textContent;
      a.addEventListener('click', (e) => {
        e.preventDefault();
        // Near the end of a document the heading may not reach the top;
        // keep the clicked entry highlighted anyway.
        this.pinnedUntil = performance.now() + 250;
        h.scrollIntoView({ block: 'start' });
        this.setActive(a);
      });
      li.append(a);
      list.append(li);
      this.links.set(h, a);
    }
    this.nav.replaceChildren(list);
    this.nav.classList.toggle('vw-empty-outline', this.headings.length === 0);
    this.track();
  }

  private track() {
    const top = this.scroller.getBoundingClientRect().top + 24;
    let current: HTMLElement | undefined;
    for (const h of this.headings) {
      if (h.getBoundingClientRect().top <= top) current = h;
      else break;
    }
    this.setActive(current ? this.links.get(current) ?? null : null);
  }

  private setActive(link: HTMLAnchorElement | null) {
    if (link === this.active) return;
    this.active?.classList.remove('vw-active');
    link?.classList.add('vw-active');
    link?.scrollIntoView({ block: 'nearest' });
    this.active = link;
  }
}

const level = (h: HTMLElement) => Number(h.tagName[1]);

function sectionId(h: HTMLElement): string | undefined {
  const s = h.parentElement;
  return s?.tagName === 'SECTION' && s.firstElementChild === h && s.id ? s.id : undefined;
}

/** Heading text without permalink anchors and similar decorations. */
function headingText(h: HTMLElement): string {
  const clone = h.cloneNode(true) as HTMLElement;
  clone.querySelectorAll('a.anchor, a.link, .anchor').forEach((a) => {
    if (!a.textContent?.trim()) a.remove();
  });
  return (clone.textContent ?? '').replace(/\s+/g, ' ').trim();
}
