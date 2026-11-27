// Bibliographies from BibTeX, in the asciidoctor-bibtex syntax:
//   :bibtex-file: refs.bib        (default: the first .bib next to the document)
//   :bibtex-style: ieee | apa | chicago-author-date | harvard  (default ieee)
//   :bibtex-order: appearance | alphabetical                  (default appearance)
//   cite:[knuth1984]  cite:[knuth1984(42), lamport1994]  citenp:[knuth1984]
//   bibliography::[]
// asciidoctor leaves these macros as text; this pass replaces them in the
// rendered page. Two families of styles: numeric ([1]) and author–date.

export interface BibEntry {
  type: string;
  key: string;
  fields: Record<string, string>;
}

const MONTHS: Record<string, string> = {
  jan: 'January', feb: 'February', mar: 'March', apr: 'April', may: 'May', jun: 'June',
  jul: 'July', aug: 'August', sep: 'September', oct: 'October', nov: 'November', dec: 'December',
};

/** Parse BibTeX text. Lenient: a malformed entry is skipped, not fatal. */
export function parseBibtex(text: string): BibEntry[] {
  const strings: Record<string, string> = { ...MONTHS };
  const entries: BibEntry[] = [];
  let i = 0;
  const ws = () => {
    while (i < text.length && /\s/.test(text[i])) i++;
  };
  const ident = () => {
    const m = /^[^\s,={}()"#%]+/.exec(text.slice(i));
    if (!m) return '';
    i += m[0].length;
    return m[0];
  };
  const braced = (): string => {
    // at '{' or '('
    const open = text[i];
    const close = open === '(' ? ')' : '}';
    let depth = 0;
    const start = ++i;
    for (; i < text.length; i++) {
      const c = text[i];
      if (c === '\\') {
        i++;
        continue;
      }
      if (c === '{') depth++;
      else if (c === '}' && depth > 0) depth--;
      else if (c === close && depth === 0) break;
    }
    return text.slice(start, i++);
  };
  const quoted = (): string => {
    let depth = 0;
    const start = ++i;
    for (; i < text.length; i++) {
      const c = text[i];
      if (c === '\\') {
        i++;
        continue;
      }
      if (c === '{') depth++;
      else if (c === '}') depth--;
      else if (c === '"' && depth === 0) break;
    }
    return text.slice(start, i++);
  };
  const value = (): string => {
    let out = '';
    for (;;) {
      ws();
      const c = text[i];
      if (c === '{') out += braced();
      else if (c === '"') out += quoted();
      else {
        const id = ident();
        if (!id) break;
        out += /^\d+$/.test(id) ? id : strings[id.toLowerCase()] ?? id;
      }
      ws();
      if (text[i] !== '#') break;
      i++;
    }
    return out;
  };

  while (i < text.length) {
    const at = text.indexOf('@', i);
    if (at < 0) break;
    i = at + 1;
    const type = ident().toLowerCase();
    ws();
    if (text[i] !== '{' && text[i] !== '(') continue;
    if (type === 'comment' || type === 'preamble') {
      braced();
      continue;
    }
    const close = text[i] === '(' ? ')' : '}';
    i++;
    ws();
    if (type === 'string') {
      const name = ident();
      ws();
      if (text[i] === '=') {
        i++;
        strings[name.toLowerCase()] = value();
      }
      ws();
      if (text[i] === close) i++;
      continue;
    }
    const key = ident();
    ws();
    const fields: Record<string, string> = {};
    while (i < text.length && text[i] === ',') {
      i++;
      ws();
      if (text[i] === close) break;
      const name = ident().toLowerCase();
      ws();
      if (!name || text[i] !== '=') break;
      i++;
      fields[name] = value();
      ws();
    }
    while (i < text.length && text[i] !== close && text[i] !== '@') i++;
    if (text[i] === close) i++;
    if (key) entries.push({ type, key, fields });
  }
  return entries;
}

const ACCENTS: Record<string, Record<string, string>> = {
  '"': { a: 'ä', o: 'ö', u: 'ü', e: 'ë', i: 'ï', A: 'Ä', O: 'Ö', U: 'Ü', y: 'ÿ' },
  "'": { a: 'á', e: 'é', i: 'í', o: 'ó', u: 'ú', y: 'ý', c: 'ć', n: 'ń', s: 'ś', z: 'ź', E: 'É', A: 'Á' },
  '`': { a: 'à', e: 'è', i: 'ì', o: 'ò', u: 'ù', A: 'À', E: 'È' },
  '^': { a: 'â', e: 'ê', i: 'î', o: 'ô', u: 'û' },
  '~': { a: 'ã', n: 'ñ', o: 'õ', N: 'Ñ' },
  c: { c: 'ç', C: 'Ç', s: 'ş' },
  v: { c: 'č', s: 'š', z: 'ž', r: 'ř', e: 'ě', C: 'Č', S: 'Š', Z: 'Ž' },
  '=': { a: 'ā', e: 'ē', o: 'ō' },
  '.': { z: 'ż' },
  H: { o: 'ő', u: 'ű' },
  r: { a: 'å', A: 'Å' },
};
const SYMBOLS: Record<string, string> = {
  ss: 'ß', o: 'ø', O: 'Ø', ae: 'æ', AE: 'Æ', aa: 'å', AA: 'Å', l: 'ł', L: 'Ł', i: 'ı', oe: 'œ', OE: 'Œ',
  '&': '&', '%': '%', $: '$', '#': '#', _: '_', textendash: '–', textemdash: '—', LaTeX: 'LaTeX', TeX: 'TeX',
};

/** LaTeX-ish field text → plain text. */
export function latexToText(s: string): string {
  return s
    .replace(/\\([`'^"~=.]|[cvHr](?=[\s{]))\s*\{?\s*\\?([A-Za-z])\}?/g, (m, acc: string, ch: string) => ACCENTS[acc]?.[ch] ?? ch)
    .replace(/\\(ss|o|O|ae|AE|aa|AA|l|L|i|oe|OE|textendash|textemdash|LaTeX|TeX)(?![A-Za-z])\s?/g, (_, n: string) => SYMBOLS[n])
    .replace(/\\([&%$#_])/g, '$1')
    .replace(/\\(emph|textit|textbf|textsc|texttt|url|mbox)\s*/g, '')
    .replace(/---/g, '—')
    .replace(/--/g, '–')
    .replace(/~/g, ' ')
    .replace(/[{}]/g, '')
    .replace(/[ \t\r\n]+/g, ' ')
    .trim();
}

interface Name {
  first: string;
  last: string;
}

/** "Knuth, Donald E. and Leslie Lamport" → names (braced groups kept whole). */
export function parseNames(raw: string): Name[] {
  const parts: string[] = [];
  let depth = 0;
  let cur = '';
  const words = raw.split(/(\s+and\s+|[{}])/);
  for (const w of words) {
    if (w === '{') depth++;
    if (w === '}') depth--;
    if (depth === 0 && /^\s+and\s+$/.test(w)) {
      parts.push(cur);
      cur = '';
    } else cur += w;
  }
  parts.push(cur);
  return parts
    .map((p) => p.trim())
    .filter(Boolean)
    .map((p) => {
      if (/^\{.*\}$/.test(p)) return { first: '', last: latexToText(p) }; // corporate author
      const comma = splitTop(p, ',');
      if (comma.length >= 2) return { last: latexToText(comma[0]), first: latexToText(comma.slice(1).join(' ')) };
      const toks = splitTop(p, ' ');
      // "von" particles stay with the last name.
      let k = toks.length - 1;
      while (k > 0 && /^[a-z]/.test(toks[k - 1])) k--;
      return { first: latexToText(toks.slice(0, k).join(' ')), last: latexToText(toks.slice(k).join(' ')) };
    });
}

function splitTop(s: string, sep: string): string[] {
  const out: string[] = [];
  let depth = 0;
  let cur = '';
  for (const c of s) {
    if (c === '{') depth++;
    if (c === '}') depth--;
    if (c === sep && depth === 0) {
      if (cur.trim()) out.push(cur.trim());
      cur = '';
    } else cur += c;
  }
  if (cur.trim()) out.push(cur.trim());
  return out;
}

const initials = (first: string) =>
  first
    .split(/[\s]+/)
    .filter(Boolean)
    .map((w) => w.split('-').map((p) => `${p[0]}.`).join('-'))
    .join(' ');

function joinNames(names: string[], and: string): string {
  if (names.length <= 1) return names.join('');
  if (names.length === 2) return `${names[0]} ${and} ${names[1]}`;
  return `${names.slice(0, -1).join(', ')}, ${and} ${names[names.length - 1]}`;
}

type Style = 'numeric' | 'author-date';

export function styleFamily(name: string | undefined): Style {
  return /apa|chicago-author|harvard|author-date|mla/i.test(name ?? '') ? 'author-date' : 'numeric';
}

const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');

function field(e: BibEntry, name: string): string {
  return e.fields[name] ? latexToText(e.fields[name]) : '';
}

function year(e: BibEntry): string {
  return field(e, 'year') || (field(e, 'date').match(/\d{4}/)?.[0] ?? 'n.d.');
}

function authorNames(e: BibEntry): Name[] {
  return parseNames(e.fields.author ?? e.fields.editor ?? '');
}

/** Short author label for author–date citations. */
function citeLabel(e: BibEntry): string {
  const n = authorNames(e);
  if (n.length === 0) return field(e, 'title') || e.key;
  if (n.length === 1) return n[0].last;
  if (n.length === 2) return `${n[0].last} and ${n[1].last}`;
  return `${n[0].last} et al.`;
}

/** One reference list entry as HTML (no number). */
export function formatEntry(e: BibEntry, style: Style): string {
  const names = authorNames(e);
  const editors = !e.fields.author && e.fields.editor;
  const title = field(e, 'title');
  const container = field(e, 'journal') || field(e, 'booktitle') || field(e, 'series');
  const vol = field(e, 'volume');
  const num = field(e, 'number');
  const pages = field(e, 'pages').replace(/-+/g, '–');
  const publisher = field(e, 'publisher') || field(e, 'institution') || field(e, 'school') || field(e, 'organization');
  const address = field(e, 'address');
  const how = field(e, 'howpublished') || field(e, 'note');
  const month = field(e, 'month');
  const doi = field(e, 'doi');
  const url = field(e, 'url') || (doi ? `https://doi.org/${doi.replace(/^https?:\/\/doi\.org\//, '')}` : '');
  const isBook = /^(book|booklet|manual|phdthesis|mastersthesis|techreport|proceedings)$/.test(e.type);
  const link = url ? ` <a href="${esc(url)}">${esc(doi ? `doi:${doi}` : url)}</a>` : '';
  const parts: string[] = [];

  if (style === 'numeric') {
    const who = joinNames(names.map((n) => [initials(n.first), n.last].filter(Boolean).join(' ')), 'and');
    if (who) parts.push(esc(who) + (editors ? ', Ed' + (names.length > 1 ? 's' : '') + '.' : ''));
    if (title) parts.push(isBook ? `<em>${esc(title)}</em>` : `“${esc(title)}”`);
    if (container) parts.push(`${e.type === 'inproceedings' ? 'in ' : ''}<em>${esc(container)}</em>`);
    if (vol) parts.push(`vol. ${esc(vol)}`);
    if (num) parts.push(`no. ${esc(num)}`);
    if (pages) parts.push(`${pages.includes('–') ? 'pp.' : 'p.'} ${esc(pages)}`);
    if (e.type === 'phdthesis') parts.push('Ph.D. dissertation');
    if (e.type === 'mastersthesis') parts.push("Master's thesis");
    if (publisher) parts.push(esc(address ? `${address}: ${publisher}` : publisher));
    if (how) parts.push(esc(how));
    parts.push(esc([month, year(e)].filter(Boolean).join(' ')));
    // IEEE: the comma after a quoted title goes inside the quotes.
    return `${parts.join(', ').replace(/”, /g, ',” ')}.${link}`;
  }

  const who = joinNames(names.map((n) => [n.last, initials(n.first)].filter(Boolean).join(', ')), '&');
  let out = who ? `${esc(who)}${editors ? ' (Ed' + (names.length > 1 ? 's' : '') + '.)' : ''} (${esc(year(e))}). ` : '';
  if (title) out += isBook ? `<em>${esc(title)}</em>. ` : `${esc(title)}. `;
  if (!who) out += `(${esc(year(e))}). `;
  if (container) {
    out += `${e.type === 'inproceedings' ? 'In ' : ''}<em>${esc(container)}</em>`;
    if (vol) out += `, <em>${esc(vol)}</em>`;
    if (num) out += `(${esc(num)})`;
    if (pages) out += `, ${esc(pages)}`;
    out += '. ';
  }
  if (publisher) out += `${esc(publisher)}. `;
  if (how) out += `${esc(how)}. `;
  return (out.trim() + link).trim();
}

const CITE = /\b(citenp|cite):\[([^\]]*)\]/g;

export interface BibOptions {
  /** BibTeX source text. */
  bib: string;
  style?: string;
  order?: string;
}

export interface BibResult {
  citations: number;
  missing: string[];
}

/**
 * Replace citation macros and `bibliography::[]` in the rendered page.
 * Only cited entries are listed, as asciidoctor-bibtex does.
 */
export function applyBibliography(doc: HTMLElement, opts: BibOptions): BibResult {
  const entries = new Map(parseBibtex(opts.bib).map((e) => [e.key, e]));
  const style = styleFamily(opts.style);
  const order: string[] = [];
  const missing = new Set<string>();
  let citations = 0;

  const walker = document.createTreeWalker(doc, NodeFilter.SHOW_TEXT, {
    acceptNode: (n) =>
      n.parentElement?.closest('pre, code, .vw-diagram') ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT,
  });
  const nodes: Text[] = [];
  for (let n = walker.nextNode(); n; n = walker.nextNode()) if (/cite(np)?:\[/.test(n.nodeValue ?? '')) nodes.push(n as Text);

  // First pass: numbering in order of appearance.
  for (const node of nodes) {
    for (const m of (node.nodeValue ?? '').matchAll(CITE)) {
      for (const { key } of citeItems(m[2])) if (!order.includes(key)) order.push(key);
    }
  }
  const listed = order.filter((k) => entries.has(k));
  if (opts.order === 'alphabetical') {
    listed.sort((a, b) => citeLabel(entries.get(a)!).localeCompare(citeLabel(entries.get(b)!)) || year(entries.get(a)!).localeCompare(year(entries.get(b)!)));
  }
  const number = new Map(listed.map((k, i) => [k, i + 1]));

  for (const node of nodes) {
    const text = node.nodeValue ?? '';
    const frag = document.createDocumentFragment();
    let last = 0;
    for (const m of text.matchAll(CITE)) {
      frag.append(text.slice(last, m.index));
      last = m.index! + m[0].length;
      citations++;
      const np = m[1] === 'citenp';
      const items = citeItems(m[2]).map(({ key, locator }) => {
        const e = entries.get(key);
        const a = document.createElement('a');
        a.className = 'vw-cite';
        if (!e) {
          missing.add(key);
          a.classList.add('vw-cite-missing');
          a.textContent = `${key}?`;
          a.title = `No entry "${key}" in the bibliography`;
          return a;
        }
        a.href = `#_bibliography_${key}`;
        const loc = locator ? `, ${/^\d/.test(locator) ? (/[-–]/.test(locator) ? 'pp. ' : 'p. ') : ''}${locator}` : '';
        a.textContent = style === 'numeric' ? `${number.get(key)}${loc}` : np ? `${citeLabel(e)} (${year(e)}${loc})` : `${citeLabel(e)}, ${year(e)}${loc}`;
        a.title = latexToText(e.fields.title ?? key);
        return a;
      });
      const [open, close, sep] = style === 'numeric' ? (np ? ['', '', ', '] : ['[', ']', ', ']) : np ? ['', '', '; '] : ['(', ')', '; '];
      frag.append(open);
      items.forEach((a, i) => frag.append(...(i ? [sep, a] : [a])));
      frag.append(close);
    }
    frag.append(text.slice(last));
    node.replaceWith(frag);
  }

  for (const p of doc.querySelectorAll('p')) {
    if ((p.textContent ?? '').trim() !== 'bibliography::[]') continue;
    const list = document.createElement('div');
    list.className = `vw-bibliography vw-bib-${style}`;
    for (const key of listed) {
      const e = entries.get(key)!;
      const item = document.createElement('p');
      item.id = `_bibliography_${key}`;
      item.innerHTML = (style === 'numeric' ? `<span class="vw-bib-num">[${number.get(key)}]</span> ` : '') + formatEntry(e, style);
      list.append(item);
    }
    (p.closest('.paragraph') ?? p).replaceWith(list);
  }
  return { citations, missing: [...missing] };
}

/** "a(12), b" → [{key:a, locator:12}, {key:b}] */
function citeItems(spec: string): { key: string; locator?: string }[] {
  return spec
    .split(',')
    .map((s) => s.trim())
    .filter(Boolean)
    .map((s) => {
      const m = /^([^()\s]+)\s*(?:\((.*)\))?$/.exec(s);
      return m ? { key: m[1], locator: m[2]?.trim() || undefined } : { key: s };
    });
}
