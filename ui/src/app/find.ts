// Find in page. A match may span element boundaries ("q <= q" across
// syntax-highlighting spans). Matches are painted with the CSS Custom
// Highlight API where available (no DOM changes); WebKitGTK ships with it
// disabled, so there <mark> elements are wrapped around the matched text
// and removed again when the search changes or closes.

const SKIP = '.vw-diagram, script, style, mjx-container';

interface Painter {
  paint(ranges: Range[], current: number): void;
  /** Move the "current" emphasis; returns the element to scroll to. */
  setCurrent(current: number): void;
  clear(): void;
  currentRect(): DOMRect | undefined;
  currentElement(): Element | null;
}

class HighlightPainter implements Painter {
  private ranges: Range[] = [];
  private current = -1;
  paint(ranges: Range[], current: number) {
    this.ranges = ranges;
    CSS.highlights.set('vw-find', new Highlight(...ranges));
    this.setCurrent(current);
  }
  setCurrent(current: number) {
    this.current = current;
    CSS.highlights.set('vw-find-current', new Highlight(this.ranges[current]));
  }
  clear() {
    this.ranges = [];
    CSS.highlights.delete('vw-find');
    CSS.highlights.delete('vw-find-current');
  }
  currentRect() {
    return this.ranges[this.current]?.getBoundingClientRect();
  }
  currentElement() {
    return this.ranges[this.current]?.startContainer.parentElement ?? null;
  }
}

class MarkPainter implements Painter {
  private marks: HTMLElement[][] = [];
  private current = -1;
  paint(ranges: Range[], current: number) {
    // Wrap from the last match backwards so earlier ranges stay valid.
    this.marks = new Array(ranges.length);
    for (let i = ranges.length - 1; i >= 0; i--) this.marks[i] = wrap(ranges[i]);
    this.setCurrent(current);
  }
  setCurrent(current: number) {
    this.marks[this.current]?.forEach((m) => m.classList.remove('vw-find-current'));
    this.current = current;
    this.marks[current]?.forEach((m) => m.classList.add('vw-find-current'));
  }
  clear() {
    const parents = new Set<Node>();
    for (const group of this.marks) {
      for (const m of group ?? []) {
        const parent = m.parentNode;
        if (!parent) continue; // document was re-rendered
        while (m.firstChild) parent.insertBefore(m.firstChild, m);
        parent.removeChild(m);
        parents.add(parent);
      }
    }
    parents.forEach((p) => p.normalize());
    this.marks = [];
    this.current = -1;
  }
  currentRect() {
    return this.marks[this.current]?.[0]?.getBoundingClientRect();
  }
  currentElement() {
    return this.marks[this.current]?.[0] ?? null;
  }
}

/** Wrap each text-node piece of `r` in <mark class="vw-find">. Ranges from
 * `findRanges` always start and end inside text nodes. */
function wrap(r: Range): HTMLElement[] {
  const pieces: [Text, number, number][] = [];
  const common = r.commonAncestorContainer;
  const walker = document.createTreeWalker(common.nodeType === Node.TEXT_NODE ? common.parentNode! : common, NodeFilter.SHOW_TEXT);
  walker.currentNode = r.startContainer;
  for (let node: Node | null = r.startContainer; node; node = walker.nextNode()) {
    const t = node as Text;
    const from = t === r.startContainer ? r.startOffset : 0;
    const to = t === r.endContainer ? r.endOffset : t.length;
    if (to > from) pieces.push([t, from, to]);
    if (t === r.endContainer) break;
  }
  return pieces.map(([t, from, to]) => {
    const target = from > 0 ? t.splitText(from) : t;
    if (to - from < target.length) target.splitText(to - from);
    const mark = document.createElement('mark');
    mark.className = 'vw-find';
    target.parentNode!.insertBefore(mark, target);
    mark.append(target);
    return mark;
  });
}

function useHighlightApi(): boolean {
  // Dev-only switch to exercise the <mark> fallback in a browser.
  if (import.meta.env.DEV && new URLSearchParams(location.search).get('find') === 'marks') return false;
  return 'highlights' in CSS;
}

export class Find {
  private ranges: Range[] = [];
  private current = -1;
  private query = '';
  private readonly painter: Painter = useHighlightApi() ? new HighlightPainter() : new MarkPainter();

  constructor(
    private readonly bar: HTMLElement,
    private readonly input: HTMLInputElement,
    private readonly count: HTMLElement,
    private readonly doc: HTMLElement,
  ) {
    input.addEventListener('input', () => this.search(true));
    input.addEventListener('keydown', (e) => {
      if (e.key === 'Enter') {
        e.preventDefault();
        this.step(e.shiftKey ? -1 : 1);
      } else if (e.key === 'Escape') {
        e.preventDefault();
        this.close();
      }
    });
    bar.querySelector('[data-find=prev]')?.addEventListener('click', () => this.step(-1));
    bar.querySelector('[data-find=next]')?.addEventListener('click', () => this.step(1));
    bar.querySelector('[data-find=close]')?.addEventListener('click', () => this.close());
  }

  /** Smoke-test hook: search `query`, report what was painted, close. */
  selfTest(query: string): { query: string; matches: number; painted: number; restored: boolean } {
    const before = this.doc.innerHTML;
    this.open();
    this.input.value = query;
    this.search(false);
    const painted = this.doc.querySelectorAll('mark.vw-find').length || (CSS.highlights?.get('vw-find')?.size ?? 0);
    const matches = this.ranges.length;
    this.close();
    return { query, matches, painted, restored: this.doc.innerHTML === before };
  }

  get isOpen(): boolean {
    return !this.bar.hidden;
  }

  open() {
    this.bar.hidden = false;
    // Start from the current selection, like most viewers.
    const sel = window.getSelection()?.toString().trim();
    if (sel && !sel.includes('\n') && sel.length < 200) this.input.value = sel;
    this.input.focus();
    this.input.select();
    this.search(true);
  }

  close() {
    this.bar.hidden = true;
    this.clear();
    this.doc.focus({ preventScroll: true });
  }

  /** Re-run after the document re-rendered (live reload). */
  refresh() {
    if (this.isOpen) this.search(false);
  }

  /** Menu / F3: next or previous match (opens the bar if needed). */
  step(dir: 1 | -1) {
    if (!this.isOpen) return this.open();
    if (!this.ranges.length) return;
    this.current = (this.current + dir + this.ranges.length) % this.ranges.length;
    this.painter.setCurrent(this.current);
    this.showCurrent(true);
  }

  private clear() {
    this.painter.clear();
    this.ranges = [];
    this.current = -1;
    this.count.textContent = '';
  }

  private search(scroll: boolean) {
    const query = this.input.value;
    const keep = query === this.query ? this.current : -1;
    this.query = query;
    this.clear();
    if (!query) return;
    this.ranges = findRanges(this.doc, query);
    if (!this.ranges.length) {
      this.count.textContent = 'No matches';
      this.bar.dataset.state = 'none';
      return;
    }
    delete this.bar.dataset.state;
    this.current = keep >= 0 && keep < this.ranges.length ? keep : this.firstVisible();
    this.painter.paint(this.ranges, this.current);
    this.showCurrent(scroll);
  }

  /** The first match at or below the top of the view. */
  private firstVisible(): number {
    const top = this.doc.parentElement!.getBoundingClientRect().top;
    const i = this.ranges.findIndex((r) => r.getBoundingClientRect().bottom >= top);
    return i < 0 ? 0 : i;
  }

  private showCurrent(scroll: boolean) {
    this.count.textContent = `${this.current + 1} of ${this.ranges.length}`;
    const rect = this.painter.currentRect();
    const el = this.painter.currentElement();
    if (scroll && rect && el) scrollIntoViewRect(rect, el);
  }
}

/** All case-insensitive occurrences of `query` in the visible text of `root`. */
export function findRanges(root: HTMLElement, query: string): Range[] {
  const nodes: Text[] = [];
  const starts: number[] = [];
  let text = '';
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
    acceptNode(n) {
      const el = n.parentElement;
      if (!el || el.closest(SKIP)) return NodeFilter.FILTER_REJECT;
      if (typeof el.checkVisibility === 'function' && !el.checkVisibility()) return NodeFilter.FILTER_REJECT;
      return NodeFilter.FILTER_ACCEPT;
    },
  });
  for (let n = walker.nextNode() as Text | null; n; n = walker.nextNode() as Text | null) {
    nodes.push(n);
    starts.push(text.length);
    text += n.data;
  }
  // Lowercasing must not change lengths, or offsets would drift; fall back
  // to exact matching for the rare characters where it does.
  const lower = text.toLowerCase();
  const q = query.toLowerCase();
  const haystack = lower.length === text.length && q.length === query.length ? lower : text;
  const needle = haystack === lower ? q : query;

  const ranges: Range[] = [];
  const locate = (pos: number): [Text, number] => {
    // last node starting at or before pos
    let lo = 0;
    let hi = starts.length - 1;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if (starts[mid] <= pos) lo = mid;
      else hi = mid - 1;
    }
    return [nodes[lo], pos - starts[lo]];
  };
  for (let at = haystack.indexOf(needle); at >= 0 && ranges.length < 10_000; at = haystack.indexOf(needle, at + needle.length)) {
    const [sn, so] = locate(at);
    const [en, eo] = locate(at + needle.length - 1);
    const r = document.createRange();
    r.setStart(sn, so);
    r.setEnd(en, eo + 1);
    ranges.push(r);
  }
  return ranges;
}

function scrollIntoViewRect(box: DOMRect, el: Element) {
  const scroller = el.closest('#vw-content') as HTMLElement | null;
  if (!scroller) return el.scrollIntoView({ block: 'center' });
  const view = scroller.getBoundingClientRect();
  if (box.top < view.top + 40 || box.bottom > view.bottom - 40) {
    scroller.scrollTop += box.top - view.top - view.height / 3;
  }
  if (box.left < view.left || box.right > view.right) {
    el.scrollIntoView({ block: 'nearest', inline: 'center' });
  }
}
