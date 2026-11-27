// BibTeX parsing and formatting (no DOM needed for these parts).
//   node scripts/test-bibtex.ts
import { formatEntry, latexToText, parseBibtex, parseNames, styleFamily } from '../src/app/bibtex.ts';

let failures = 0;
function eq(name: string, got: unknown, want: unknown) {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) failures++;
  console.log(`${ok ? 'ok  ' : 'FAIL'}  ${name}${ok ? '' : `\n      got  ${JSON.stringify(got)}\n      want ${JSON.stringify(want)}`}`);
}

const bib = parseBibtex(`
@string{acm = "Communications of the ACM"}
@comment{ignored @book{x, title={no}} }
@article{lamport1978, author = {Lamport, Leslie}, title = "Time, Clocks", journal = acm,
  volume = 21, number = {7}, pages = {558--565}, month = jul, year = 1978}
@book(knuth1984, author = {Donald E. Knuth}, title = {The {\\TeX}book}, publisher = {Addison-Wesley}, year = {1984})
@misc{broken, title = {unterminated
`);
eq('entries', bib.map((e) => e.key), ['lamport1978', 'knuth1984', 'broken']);
eq('string macro', bib[0].fields.journal, 'Communications of the ACM');
eq('month macro', bib[0].fields.month, 'July');
eq('latex', latexToText('G{\\"o}del --- {\\v{C}}apek \\& M{\\\'e}ndez~Jr.'), 'Gödel — Čapek & Méndez Jr.');
eq('names', parseNames('van der Berg, Jan and Ana M{\\\'e}ndez and {IEEE Standards Association}'), [
  { last: 'van der Berg', first: 'Jan' },
  { first: 'Ana', last: 'Méndez' },
  { first: '', last: 'IEEE Standards Association' },
]);
eq('ieee article', formatEntry(bib[0], 'numeric'),
  'L. Lamport, “Time, Clocks,” <em>Communications of the ACM</em>, vol. 21, no. 7, pp. 558–565, July 1978.');
eq('ieee book', formatEntry(bib[1], 'numeric'), 'D. E. Knuth, <em>The TeXbook</em>, Addison-Wesley, 1984.');
eq('apa article', formatEntry(bib[0], 'author-date'),
  'Lamport, L. (1978). Time, Clocks. <em>Communications of the ACM</em>, <em>21</em>(7), 558–565.');
eq('styles', [styleFamily(undefined), styleFamily('ieee'), styleFamily('apa'), styleFamily('chicago-author-date')],
  ['numeric', 'numeric', 'author-date', 'author-date']);

if (failures) {
  console.log(`\n${failures} failure(s)`);
  process.exit(1);
}
