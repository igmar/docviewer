// Collect third-party components that ship in the app, with their licence
// texts, for the About box: npm production dependencies and the app's
// normal (non-build, non-dev) Rust dependencies on Linux.
//   node scripts/licenses.ts            (run by `npm run build` / `npm run dev`)
// Writes src/generated/licenses.json (git-ignored).
import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { createHash } from 'node:crypto';

interface Component {
  name: string;
  version: string;
  license: string;
  repository?: string;
  ecosystem: 'npm' | 'cargo' | 'vendored';
  /** Indexes into `texts`. */
  texts: number[];
}

const ui = join(import.meta.dirname, '..');
const root = join(ui, '..');
const texts: string[] = [];
const textIndex = new Map<string, number>();

function addText(t: string): number {
  const norm = t.replace(/\r\n/g, '\n').trim();
  const key = createHash('sha256').update(norm).digest('hex');
  let i = textIndex.get(key);
  if (i === undefined) {
    i = texts.push(norm) - 1;
    textIndex.set(key, i);
  }
  return i;
}

const LICENSE_FILE = /^(licen[sc]e|copying|notice|copyright)([-._].*)?$/i;

function licenseTexts(dir: string): number[] {
  if (!existsSync(dir)) return [];
  return readdirSync(dir)
    .filter((f) => LICENSE_FILE.test(f))
    .sort()
    .map((f) => addText(readFileSync(join(dir, f), 'utf8')));
}

function repoUrl(r: unknown): string | undefined {
  const u = typeof r === 'string' ? r : (r as { url?: string } | undefined)?.url;
  if (!u) return undefined;
  return u.replace(/^git\+/, '').replace(/\.git$/, '').replace(/^git:\/\//, 'https://').replace(/^github:/, 'https://github.com/');
}

const components: Component[] = [];

// npm: production packages from the lockfile.
const lock = JSON.parse(readFileSync(join(ui, 'package-lock.json'), 'utf8'));
// Not in the app: pdf.js's optional canvas for running under Node.
const NOT_BUNDLED = /(^|\/)node_modules\/@napi-rs\//;
// pdf.js: the fonts, CMaps and decoders the app bundles (app/pdf.ts) carry
// their own licences (Liberation Sans and the scripting engine are not bundled).
const PDFJS_EXTRA = [
  'cmaps/LICENSE',
  'standard_fonts/LICENSE_FOXIT',
  'wasm/LICENSE_OPENJPEG',
  'wasm/LICENSE_PDFJS_OPENJPEG',
  'wasm/LICENSE_JBIG2',
  'wasm/LICENSE_PDFJS_JBIG2',
  'wasm/LICENSE_QCMS',
  'wasm/LICENSE_PDFJS_QCMS',
];
for (const [path, info] of Object.entries<any>(lock.packages)) {
  if (!path || info.dev || NOT_BUNDLED.test(path)) continue;
  const dir = join(ui, path);
  let pkg: any = {};
  try {
    pkg = JSON.parse(readFileSync(join(dir, 'package.json'), 'utf8'));
  } catch {
    /* optional dependency not installed on this platform */
    continue;
  }
  const pdfjs = pkg.name === 'pdfjs-dist';
  components.push({
    name: pkg.name ?? path.replace(/^.*node_modules\//, ''),
    version: pkg.version ?? info.version ?? '',
    license: pdfjs ? 'Apache-2.0 AND BSD-3-Clause AND BSD-2-Clause AND MIT' : String(pkg.license ?? info.license ?? 'see licence text'),
    repository: repoUrl(pkg.repository) ?? pkg.homepage,
    ecosystem: 'npm',
    texts: [...licenseTexts(dir), ...(pdfjs ? PDFJS_EXTRA.map((f) => addText(readFileSync(join(dir, f), 'utf8'))) : [])],
  });
}

// Rust: normal dependencies of the app crate, for Linux.
const meta = JSON.parse(
  execFileSync('cargo', ['metadata', '--format-version', '1', '--filter-platform', 'x86_64-unknown-linux-gnu'], {
    cwd: root,
    encoding: 'utf8',
    maxBuffer: 256 * 1024 * 1024,
  }),
);
const pkgs = new Map<string, any>(meta.packages.map((p: any) => [p.id, p]));
const nodes = new Map<string, any>(meta.resolve.nodes.map((n: any) => [n.id, n]));
const app = meta.packages.find((p: any) => p.name === 'docview');
const seen = new Set<string>();
const stack = [app.id];
while (stack.length) {
  const id = stack.pop()!;
  if (seen.has(id)) continue;
  seen.add(id);
  for (const d of nodes.get(id)?.deps ?? []) {
    if (d.dep_kinds.some((k: any) => k.kind === null)) stack.push(d.pkg);
  }
}
for (const id of seen) {
  const p = pkgs.get(id);
  if (!p.source) continue; // our own crates
  components.push({
    name: p.name,
    version: p.version,
    license: p.license ?? 'see licence text',
    repository: p.repository ?? undefined,
    ecosystem: 'cargo',
    texts: licenseTexts(dirname(p.manifest_path)),
  });
}

// Vendored code (ui/vendor/<name>/VENDOR.json + LICENSE).
for (const name of readdirSync(join(ui, 'vendor'))) {
  const dir = join(ui, 'vendor', name);
  const meta = JSON.parse(readFileSync(join(dir, 'VENDOR.json'), 'utf8'));
  components.push({
    name: meta.name,
    version: meta.version,
    license: meta.license,
    repository: meta.repository,
    ecosystem: 'vendored',
    texts: licenseTexts(dir),
  });
}

components.sort((a, b) => a.name.localeCompare(b.name) || a.ecosystem.localeCompare(b.ecosystem));
const out = join(ui, 'src/generated/licenses.json');
mkdirSync(dirname(out), { recursive: true });
writeFileSync(out, JSON.stringify({ components, texts }));
const missing = components.filter((c) => !c.texts.length).length;
console.log(`licenses: ${components.length} components, ${texts.length} distinct texts, ${missing} without a licence file`);
