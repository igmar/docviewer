// Excalidraw scenes (`.excalidraw` files, ```excalidraw blocks) as SVG.
// Shapes are drawn with roughjs (as Excalidraw itself does) using each
// element's seed, so the hand-drawn strokes match the editor. Excalidraw's
// own hand-writing fonts are not bundled (an SVG shown as an image can only
// use system fonts): text falls back to similar ones, else sans-serif.
import rough from 'roughjs';
import type { Drawable, Options } from 'roughjs/bin/core.js';
import type { RenderedDiagram } from './types.ts';

interface Element {
  type: string;
  id: string;
  x: number;
  y: number;
  width: number;
  height: number;
  angle?: number;
  strokeColor?: string;
  backgroundColor?: string;
  fillStyle?: string;
  strokeWidth?: number;
  strokeStyle?: string;
  roughness?: number;
  opacity?: number;
  seed?: number;
  roundness?: { type: number; value?: number } | null;
  isDeleted?: boolean;
  points?: [number, number][];
  startArrowhead?: string | null;
  endArrowhead?: string | null;
  elbowed?: boolean;
  text?: string;
  fontSize?: number;
  fontFamily?: number;
  textAlign?: string;
  verticalAlign?: string;
  lineHeight?: number;
  fileId?: string;
  name?: string | null;
}

interface Scene {
  type?: string;
  elements?: Element[];
  appState?: { viewBackgroundColor?: string };
  files?: Record<string, { dataURL?: string; mimeType?: string }>;
}

const gen = rough.generator();
const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
const transparent = (c?: string) => !c || c === 'transparent' || /^#[0-9a-f]{6}00$/i.test(c);
const color = (c: string | undefined, fallback: string) =>
  c && /^(#[0-9a-f]{3,8}|[a-z]{3,20}|rgba?\([\d\s.,%]+\)|transparent)$/i.test(c) ? c : fallback;

const FONTS: Record<number, string> = {
  1: 'Virgil, Excalifont, "Comic Neue", "Comic Sans MS", "Segoe Print", sans-serif',
  2: 'Helvetica, Arial, sans-serif',
  3: '"Cascadia Code", "Cascadia Mono", monospace',
  5: 'Excalifont, Virgil, "Comic Neue", "Comic Sans MS", "Segoe Print", sans-serif',
  6: 'Nunito, "Segoe UI", sans-serif',
  7: '"Lilita One", "Arial Black", sans-serif',
  8: '"Comic Shanns", "Comic Mono", monospace',
};

function roughOptions(e: Element): Options {
  const sw = e.strokeWidth ?? 2;
  const style = e.strokeStyle ?? 'solid';
  return {
    seed: e.seed ?? 1,
    roughness: e.roughness ?? 1,
    stroke: color(e.strokeColor, '#1e1e1e'),
    strokeWidth: style === 'solid' ? sw : sw + 0.5,
    strokeLineDash: style === 'dashed' ? [8, 8 + sw] : style === 'dotted' ? [1.5, 6 + sw] : undefined,
    disableMultiStroke: style !== 'solid',
    fillWeight: sw / 2,
    hachureGap: sw * 4,
    preserveVertices: (e.roughness ?? 1) < 2,
  };
}

function withFill(e: Element, o: Options): Options {
  return transparent(e.backgroundColor) ? o : { ...o, fill: color(e.backgroundColor, '#ffffff'), fillStyle: e.fillStyle ?? 'hachure' };
}

/** A roughjs drawable as SVG paths (as roughjs' own SVG renderer does). */
function paths(d: Drawable): string {
  const o = d.options;
  let out = '';
  for (const set of d.sets) {
    const path = gen.opsToPath(set);
    if (set.type === 'path') {
      const dash = o.strokeLineDash ? ` stroke-dasharray="${o.strokeLineDash.join(' ')}"` : '';
      out += `<path d="${path}" stroke="${esc(o.stroke)}" stroke-width="${o.strokeWidth}" fill="none"${dash} stroke-linecap="round" stroke-linejoin="round"/>`;
    } else if (set.type === 'fillPath') {
      out += `<path d="${path}" fill="${esc(o.fill ?? 'none')}" stroke="none"/>`;
    } else {
      out += `<path d="${path}" stroke="${esc(o.fill ?? 'none')}" stroke-width="${o.fillWeight}" fill="none"/>`;
    }
  }
  return out;
}

function roundedRect(w: number, h: number, r: number): string {
  return `M ${r} 0 L ${w - r} 0 Q ${w} 0, ${w} ${r} L ${w} ${h - r} Q ${w} ${h}, ${w - r} ${h} L ${r} ${h} Q 0 ${h}, 0 ${h - r} L 0 ${r} Q 0 0, ${r} 0`;
}

/** Corner radius: proportional (legacy) or adaptive (current Excalidraw). */
function radius(e: Element, w: number, h: number): number {
  if (!e.roundness) return 0;
  const m = Math.min(Math.abs(w), Math.abs(h));
  if (e.roundness.type === 3) {
    const fixed = e.roundness.value ?? 32;
    return m / 4 < fixed ? m / 4 : fixed;
  }
  return m * 0.25;
}

function arrowhead(kind: string, tip: [number, number], from: [number, number], o: Options): string {
  const [tx, ty] = tip;
  const angle = Math.atan2(ty - from[1], tx - from[0]);
  const segment = Math.hypot(tx - from[0], ty - from[1]);
  const size = Math.min(kind === 'bar' ? 15 : 25, Math.max(segment * 0.5, 6));
  const at = (a: number, len = size): [number, number] => [tx - len * Math.cos(angle + a), ty - len * Math.sin(angle + a)];
  const spread = (20 * Math.PI) / 180;
  const solid = { ...o, fill: o.stroke, fillStyle: 'solid', strokeLineDash: undefined };
  switch (kind) {
    case 'triangle':
    case 'triangle_outline':
      return paths(gen.polygon([tip, at(spread), at(-spread)], kind === 'triangle' ? solid : { ...o, strokeLineDash: undefined }));
    case 'bar': {
      const p1: [number, number] = [tx + size * Math.cos(angle + Math.PI / 2) * 0.5, ty + size * Math.sin(angle + Math.PI / 2) * 0.5];
      const p2: [number, number] = [tx - size * Math.cos(angle + Math.PI / 2) * 0.5, ty - size * Math.sin(angle + Math.PI / 2) * 0.5];
      return paths(gen.line(p1[0], p1[1], p2[0], p2[1], { ...o, strokeLineDash: undefined }));
    }
    case 'dot':
    case 'circle':
    case 'circle_outline': {
      const d = Math.max(size * 0.5, 6);
      const [cx, cy] = at(0, d / 2);
      return paths(gen.circle(cx, cy, d, kind === 'circle_outline' ? { ...o, strokeLineDash: undefined } : solid));
    }
    case 'diamond':
    case 'diamond_outline': {
      const back = at(0, size);
      const mid = at(0, size / 2);
      const side = (s: number): [number, number] => [mid[0] + (size / 4) * Math.cos(angle + s), mid[1] + (size / 4) * Math.sin(angle + s)];
      return paths(gen.polygon([tip, side(Math.PI / 2), back, side(-Math.PI / 2)], kind === 'diamond' ? solid : { ...o, strokeLineDash: undefined }));
    }
    default: {
      const a = at(spread);
      const b = at(-spread);
      const plain = { ...o, strokeLineDash: undefined };
      return paths(gen.line(a[0], a[1], tx, ty, plain)) + paths(gen.line(b[0], b[1], tx, ty, plain));
    }
  }
}

function linear(e: Element, o: Options): string {
  const pts = (e.points ?? []).map(([x, y]) => [x, y] as [number, number]);
  if (pts.length < 2) return '';
  const closed = e.type === 'line' && pts.length > 2 && Math.hypot(pts[0][0] - pts[pts.length - 1][0], pts[0][1] - pts[pts.length - 1][1]) < 8;
  let out = '';
  if (closed) out += paths(gen.polygon(pts, withFill(e, o)));
  else if (e.roundness && !e.elbowed && pts.length > 2) out += paths(gen.curve(pts, o));
  else out += paths(gen.linearPath(pts, o));
  if (e.type === 'arrow') {
    if (e.endArrowhead) out += arrowhead(e.endArrowhead, pts[pts.length - 1], pts[pts.length - 2], o);
    if (e.startArrowhead) out += arrowhead(e.startArrowhead, pts[0], pts[1], o);
  }
  return out;
}

function freedraw(e: Element): string {
  const pts = e.points ?? [];
  if (pts.length === 0) return '';
  // Midpoint quadratic smoothing; Excalidraw's pressure outline is not reproduced.
  let d = `M ${pts[0][0]} ${pts[0][1]}`;
  for (let i = 1; i < pts.length - 1; i++) {
    const mx = (pts[i][0] + pts[i + 1][0]) / 2;
    const my = (pts[i][1] + pts[i + 1][1]) / 2;
    d += ` Q ${pts[i][0]} ${pts[i][1]} ${mx} ${my}`;
  }
  const last = pts[pts.length - 1];
  d += ` L ${last[0]} ${last[1]}`;
  const sw = (e.strokeWidth ?? 2) * 1.5;
  return `<path d="${d}" fill="none" stroke="${esc(color(e.strokeColor, '#1e1e1e'))}" stroke-width="${sw}" stroke-linecap="round" stroke-linejoin="round"/>`;
}

function text(e: Element): string {
  const size = e.fontSize ?? 20;
  const lh = size * (e.lineHeight ?? 1.25);
  const lines = (e.text ?? '').split('\n');
  const anchor = e.textAlign === 'center' ? 'middle' : e.textAlign === 'right' ? 'end' : 'start';
  const x = e.textAlign === 'center' ? e.width / 2 : e.textAlign === 'right' ? e.width : 0;
  const family = FONTS[e.fontFamily ?? 1] ?? FONTS[1];
  const spans = lines.map((l, i) => `<tspan x="${x}" y="${(i + 0.5) * lh}">${esc(l) || ' '}</tspan>`).join('');
  return `<text font-family="${esc(family)}" font-size="${size}" fill="${esc(color(e.strokeColor, '#1e1e1e'))}" text-anchor="${anchor}" dominant-baseline="central" xml:space="preserve">${spans}</text>`;
}

function shape(e: Element, scene: Scene): string {
  const o = roughOptions(e);
  const w = e.width;
  const h = e.height;
  switch (e.type) {
    case 'rectangle': {
      const r = radius(e, w, h);
      return paths(r ? gen.path(roundedRect(w, h, r), withFill(e, o)) : gen.rectangle(0, 0, w, h, withFill(e, o)));
    }
    case 'diamond':
      return paths(gen.polygon([[w / 2, 0], [w, h / 2], [w / 2, h], [0, h / 2]], withFill(e, o)));
    case 'ellipse':
      return paths(gen.ellipse(w / 2, h / 2, w, h, { ...withFill(e, o), curveFitting: 1 }));
    case 'line':
    case 'arrow':
      return linear(e, o);
    case 'freedraw':
      return freedraw(e);
    case 'text':
      return text(e);
    case 'image': {
      const file = e.fileId ? scene.files?.[e.fileId] : undefined;
      const url = file?.dataURL ?? '';
      if (!/^data:image\/(png|jpeg|gif|webp|svg\+xml);/.test(url)) {
        return `<rect width="${w}" height="${h}" fill="#f1f3f5" stroke="#adb5bd" stroke-dasharray="4 4"/>`;
      }
      return `<image href="${esc(url)}" width="${w}" height="${h}" preserveAspectRatio="none"/>`;
    }
    case 'frame':
    case 'magicframe': {
      const label = e.name ?? 'Frame';
      return `<rect width="${w}" height="${h}" rx="8" fill="none" stroke="#bbb" stroke-width="1"/><text x="0" y="-6" font-family="${esc(FONTS[2])}" font-size="14" fill="#999">${esc(label)}</text>`;
    }
    default:
      return '';
  }
}

/** Bounding box of an element in scene coordinates (ignoring rotation). */
function bounds(e: Element): [number, number, number, number] {
  if (e.points?.length) {
    const xs = e.points.map((p) => e.x + p[0]);
    const ys = e.points.map((p) => e.y + p[1]);
    return [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
  }
  const top = e.type === 'frame' || e.type === 'magicframe' ? e.y - 22 : e.y;
  return [Math.min(e.x, e.x + e.width), Math.min(top, e.y + e.height), Math.max(e.x, e.x + e.width), Math.max(e.y, e.y + e.height)];
}

export function renderScene(scene: Scene): string {
  const elements = (scene.elements ?? []).filter((e) => !e.isDeleted && typeof e.x === 'number');
  if (elements.length === 0) throw new Error('the scene has no elements');
  let [x0, y0, x1, y1] = [Infinity, Infinity, -Infinity, -Infinity];
  for (const e of elements) {
    const [a, b, c, d] = bounds(e);
    const pad = (e.strokeWidth ?? 2) + (e.type === 'arrow' ? 15 : 0);
    x0 = Math.min(x0, a - pad);
    y0 = Math.min(y0, b - pad);
    x1 = Math.max(x1, c + pad);
    y1 = Math.max(y1, d + pad);
  }
  const margin = 10;
  const width = Math.ceil(x1 - x0 + 2 * margin);
  const height = Math.ceil(y1 - y0 + 2 * margin);
  const bg = color(scene.appState?.viewBackgroundColor, '#ffffff');
  const body = elements
    .map((e) => {
      const cx = e.width / 2;
      const cy = e.height / 2;
      const rot = e.angle && e.type !== 'line' && e.type !== 'arrow' && e.type !== 'freedraw' ? ` rotate(${(e.angle * 180) / Math.PI} ${cx} ${cy})` : '';
      const op = e.opacity != null && e.opacity < 100 ? ` opacity="${Math.max(0, e.opacity) / 100}"` : '';
      return `<g transform="translate(${e.x - x0 + margin} ${e.y - y0 + margin})${rot}"${op}>${shape(e, scene)}</g>`;
    })
    .join('');
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}">` +
    (transparent(bg) ? '' : `<rect width="${width}" height="${height}" fill="${esc(bg)}"/>`) +
    body +
    `</svg>`
  );
}

export function render(source: string): RenderedDiagram {
  let scene: Scene;
  try {
    scene = JSON.parse(source);
  } catch (e) {
    throw new Error(`not Excalidraw JSON: ${(e as Error).message}`);
  }
  if (scene.type && scene.type !== 'excalidraw' && scene.type !== 'excalidraw/clipboard') {
    throw new Error(`not an Excalidraw scene (type "${scene.type}")`);
  }
  return { svg: renderScene(scene) };
}
