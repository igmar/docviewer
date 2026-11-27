// STL 3D models (ASCII or binary) as an interactive view: drag to rotate,
// double-click to reset. A small canvas renderer (flat shading, painter's
// sort), so no 3D library is bundled.

export interface Mesh {
  /** x, y, z per vertex; three vertices per triangle. */
  vertices: Float32Array;
  triangles: number;
}

export function parse(data: string | ArrayBuffer): Mesh {
  if (typeof data !== 'string') {
    const bytes = new Uint8Array(data);
    const head = new TextDecoder().decode(bytes.subarray(0, Math.min(bytes.length, 512)));
    // Binary files may also start with "solid"; trust the size check first.
    if (!isBinary(data) && /^\s*solid/.test(head)) return parseAscii(new TextDecoder().decode(bytes));
    return parseBinary(data);
  }
  return parseAscii(data);
}

function isBinary(buf: ArrayBuffer): boolean {
  if (buf.byteLength < 84) return false;
  const n = new DataView(buf).getUint32(80, true);
  return 84 + n * 50 === buf.byteLength;
}

function parseAscii(text: string): Mesh {
  const re = /vertex\s+(\S+)\s+(\S+)\s+(\S+)/g;
  const out: number[] = [];
  for (let m = re.exec(text); m; m = re.exec(text)) out.push(Number(m[1]), Number(m[2]), Number(m[3]));
  if (out.length === 0 || out.length % 9 !== 0 || out.some((v) => !Number.isFinite(v))) {
    throw new Error('not an STL model (expected "facet … vertex x y z …")');
  }
  return { vertices: Float32Array.from(out), triangles: out.length / 9 };
}

function parseBinary(buf: ArrayBuffer): Mesh {
  if (!isBinary(buf)) throw new Error('not an STL model (bad binary size)');
  const dv = new DataView(buf);
  const n = dv.getUint32(80, true);
  const v = new Float32Array(n * 9);
  for (let i = 0; i < n; i++) {
    const base = 84 + i * 50 + 12; // skip the normal
    for (let k = 0; k < 9; k++) v[i * 9 + k] = dv.getFloat32(base + k * 4, true);
  }
  return { vertices: v, triangles: n };
}

const WIDTH = 560;
const HEIGHT = 380;

/** An interactive view of the mesh. */
export function viewer(mesh: Mesh, label: string): HTMLElement {
  const wrap = document.createElement('div');
  wrap.className = 'vw-stl';
  const canvas = document.createElement('canvas');
  const dpr = Math.max(1, window.devicePixelRatio || 1);
  canvas.width = WIDTH * dpr;
  canvas.height = HEIGHT * dpr;
  canvas.style.width = `${WIDTH}px`;
  canvas.style.maxWidth = '100%';
  canvas.setAttribute('role', 'img');
  canvas.setAttribute('aria-label', label);
  const caption = document.createElement('div');
  caption.className = 'vw-stl-caption';
  caption.textContent = `${mesh.triangles.toLocaleString()} triangles · drag to rotate, double-click to reset`;
  wrap.append(canvas, caption);

  const v = normalise(mesh.vertices);
  const start = { yaw: -0.6, pitch: 0.5 };
  const view = { ...start };
  const ctx = canvas.getContext('2d')!;
  const draw = () => paint(ctx, v, mesh.triangles, view.yaw, view.pitch, canvas.width, canvas.height);

  let drag: { x: number; y: number; yaw: number; pitch: number } | null = null;
  canvas.addEventListener('pointerdown', (e) => {
    drag = { x: e.clientX, y: e.clientY, yaw: view.yaw, pitch: view.pitch };
    canvas.setPointerCapture(e.pointerId);
  });
  canvas.addEventListener('pointermove', (e) => {
    if (!drag) return;
    view.yaw = drag.yaw + (e.clientX - drag.x) * 0.01;
    view.pitch = Math.max(-1.55, Math.min(1.55, drag.pitch + (e.clientY - drag.y) * 0.01));
    requestAnimationFrame(draw);
  });
  const end = () => (drag = null);
  canvas.addEventListener('pointerup', end);
  canvas.addEventListener('pointercancel', end);
  canvas.addEventListener('dblclick', () => {
    Object.assign(view, start);
    draw();
  });
  draw();
  return wrap;
}

/** Centre on the origin and scale into the unit sphere. */
function normalise(src: Float32Array): Float32Array {
  const min = [Infinity, Infinity, Infinity];
  const max = [-Infinity, -Infinity, -Infinity];
  for (let i = 0; i < src.length; i += 3) {
    for (let k = 0; k < 3; k++) {
      min[k] = Math.min(min[k], src[i + k]);
      max[k] = Math.max(max[k], src[i + k]);
    }
  }
  const c = min.map((m, k) => (m + max[k]) / 2);
  let r = 0;
  for (let i = 0; i < src.length; i += 3) {
    r = Math.max(r, Math.hypot(src[i] - c[0], src[i + 1] - c[1], src[i + 2] - c[2]));
  }
  r = r || 1;
  const out = new Float32Array(src.length);
  // STL is usually Z-up; the view is Y-up.
  for (let i = 0; i < src.length; i += 3) {
    out[i] = (src[i] - c[0]) / r;
    out[i + 1] = (src[i + 2] - c[2]) / r;
    out[i + 2] = -(src[i + 1] - c[1]) / r;
  }
  return out;
}

function paint(ctx: CanvasRenderingContext2D, v: Float32Array, n: number, yaw: number, pitch: number, w: number, h: number) {
  const [cy, sy, cp, sp] = [Math.cos(yaw), Math.sin(yaw), Math.cos(pitch), Math.sin(pitch)];
  const r = new Float32Array(v.length);
  for (let i = 0; i < v.length; i += 3) {
    const x = v[i] * cy + v[i + 2] * sy;
    const z0 = -v[i] * sy + v[i + 2] * cy;
    const y = v[i + 1] * cp - z0 * sp;
    const z = v[i + 1] * sp + z0 * cp;
    r[i] = x;
    r[i + 1] = y;
    r[i + 2] = z;
  }
  const order = new Uint32Array(n);
  const depth = new Float32Array(n);
  for (let t = 0; t < n; t++) {
    order[t] = t;
    depth[t] = r[t * 9 + 2] + r[t * 9 + 5] + r[t * 9 + 8];
  }
  order.sort((a, b) => depth[a] - depth[b]); // far (more negative z) first
  const scale = Math.min(w, h) * 0.44;
  const ox = w / 2;
  const oy = h / 2;
  ctx.clearRect(0, 0, w, h);
  ctx.fillStyle = '#f4f6f9';
  ctx.fillRect(0, 0, w, h);
  ctx.lineJoin = 'round';
  ctx.lineWidth = 0.6;
  const light = [0.35, 0.6, 0.72];
  for (const t of order) {
    const i = t * 9;
    const ax = r[i + 3] - r[i], ay = r[i + 4] - r[i + 1], az = r[i + 5] - r[i + 2];
    const bx = r[i + 6] - r[i], by = r[i + 7] - r[i + 1], bz = r[i + 8] - r[i + 2];
    let nx = ay * bz - az * by, ny = az * bx - ax * bz, nz = ax * by - ay * bx;
    const len = Math.hypot(nx, ny, nz) || 1;
    nx /= len;
    ny /= len;
    nz /= len;
    // Two-sided: models with inconsistent winding still shade sensibly.
    const lambert = Math.abs(nx * light[0] + ny * light[1] + nz * light[2]);
    const k = 0.25 + 0.75 * lambert;
    const color = `rgb(${Math.round(70 * k + 20)},${Math.round(120 * k + 25)},${Math.round(200 * k + 30)})`;
    ctx.beginPath();
    ctx.moveTo(ox + r[i] * scale, oy - r[i + 1] * scale);
    ctx.lineTo(ox + r[i + 3] * scale, oy - r[i + 4] * scale);
    ctx.lineTo(ox + r[i + 6] * scale, oy - r[i + 7] * scale);
    ctx.closePath();
    ctx.fillStyle = color;
    ctx.strokeStyle = color; // hides hairline gaps between triangles
    ctx.fill();
    ctx.stroke();
  }
}
