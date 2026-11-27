// GeoJSON / TopoJSON maps, drawn offline as SVG shapes in Web Mercator.
// There are no map tiles: nothing is fetched. Features honour the
// simplestyle properties GitHub supports (stroke, fill, marker-color, ...).
import type { Feature, FeatureCollection, Geometry, GeoJsonProperties, Position } from 'geojson';
import type { RenderedDiagram } from './types.ts';

const MAX_W = 640;
const MAX_H = 440;
const PAD = 18;

export async function render(source: string, topo: boolean): Promise<RenderedDiagram> {
  const data = JSON.parse(source);
  const features = topo ? await fromTopo(data) : collect(data);
  if (features.length === 0) throw new Error('no features');
  return { svg: draw(features) };
}

async function fromTopo(topology: { type?: string; objects?: Record<string, unknown> }): Promise<Feature[]> {
  if (topology?.type !== 'Topology' || !topology.objects) throw new Error('not a TopoJSON Topology');
  const { feature } = await import('topojson-client');
  return Object.values(topology.objects).flatMap((obj) =>
    collect(feature(topology as never, obj as never) as unknown as Feature | FeatureCollection),
  );
}

function collect(g: unknown): Feature[] {
  const o = g as { type?: string; features?: unknown[]; geometry?: Geometry; properties?: GeoJsonProperties };
  switch (o?.type) {
    case 'FeatureCollection':
      return (o.features ?? []).flatMap(collect);
    case 'Feature':
      return o.geometry ? [o as Feature] : [];
    case 'Point':
    case 'MultiPoint':
    case 'LineString':
    case 'MultiLineString':
    case 'Polygon':
    case 'MultiPolygon':
    case 'GeometryCollection':
      return [{ type: 'Feature', geometry: o as unknown as Geometry, properties: {} }];
    default:
      throw new Error(`unexpected GeoJSON type "${o?.type}"`);
  }
}

/** Web Mercator in degrees-equivalent units; y grows upwards. */
function project([lon, lat]: Position): [number, number] {
  const phi = (Math.max(-85, Math.min(85, lat)) * Math.PI) / 180;
  return [lon, (Math.log(Math.tan(Math.PI / 4 + phi / 2)) * 180) / Math.PI];
}

function positions(g: Geometry): Position[] {
  switch (g.type) {
    case 'Point':
      return [g.coordinates];
    case 'MultiPoint':
    case 'LineString':
      return g.coordinates;
    case 'MultiLineString':
    case 'Polygon':
      return g.coordinates.flat();
    case 'MultiPolygon':
      return g.coordinates.flat(2);
    case 'GeometryCollection':
      return g.geometries.flatMap(positions);
  }
}

function draw(features: Feature[]): string {
  let [x0, y0, x1, y1] = [Infinity, Infinity, -Infinity, -Infinity];
  for (const f of features) {
    for (const p of positions(f.geometry)) {
      const [x, y] = project(p);
      x0 = Math.min(x0, x);
      x1 = Math.max(x1, x);
      y0 = Math.min(y0, y);
      y1 = Math.max(y1, y);
    }
  }
  if (!Number.isFinite(x0)) throw new Error('no coordinates');
  // A lone point (or a vertical/horizontal line) still gets some area.
  const span = Math.max(x1 - x0, y1 - y0, 0.01);
  const cx = (x0 + x1) / 2;
  const cy = (y0 + y1) / 2;
  const w = Math.max(x1 - x0, span * 0.25);
  const h = Math.max(y1 - y0, span * 0.25);
  const scale = Math.min((MAX_W - 2 * PAD) / w, (MAX_H - 2 * PAD) / h);
  const width = Math.round(w * scale + 2 * PAD);
  const height = Math.round(h * scale + 2 * PAD);
  const pt = (p: Position) => {
    const [x, y] = project(p);
    return `${((x - cx) * scale + width / 2).toFixed(1)},${(height / 2 - (y - cy) * scale).toFixed(1)}`;
  };

  const shapes: string[] = [];
  const points: string[] = [];
  for (const f of features) {
    const style = styleOf(f.properties);
    const title = label(f.properties);
    const wrap = (s: string) => (title ? `<g><title>${esc(title)}</title>${s}</g>` : s);
    const geoms = f.geometry.type === 'GeometryCollection' ? f.geometry.geometries : [f.geometry];
    for (const g of geoms) {
      switch (g.type) {
        case 'Point':
        case 'MultiPoint': {
          const ps = g.type === 'Point' ? [g.coordinates] : g.coordinates;
          for (const p of ps) {
            const [x, y] = pt(p).split(',');
            points.push(wrap(`<circle cx="${x}" cy="${y}" r="${style.radius}" fill="${style.marker}" stroke="#fff" stroke-width="1.5"/>`));
          }
          break;
        }
        case 'LineString':
        case 'MultiLineString': {
          const lines = g.type === 'LineString' ? [g.coordinates] : g.coordinates;
          const d = lines.map((l) => `M${l.map(pt).join('L')}`).join('');
          shapes.push(wrap(`<path d="${d}" fill="none" stroke="${style.stroke}" stroke-width="${style.strokeWidth}" stroke-opacity="${style.strokeOpacity}" stroke-linejoin="round" stroke-linecap="round"/>`));
          break;
        }
        case 'Polygon':
        case 'MultiPolygon': {
          const polys = g.type === 'Polygon' ? [g.coordinates] : g.coordinates;
          const d = polys.flatMap((rings) => rings.map((r) => `M${r.map(pt).join('L')}Z`)).join('');
          shapes.push(wrap(`<path d="${d}" fill="${style.fill}" fill-opacity="${style.fillOpacity}" fill-rule="evenodd" stroke="${style.stroke}" stroke-width="${style.strokeWidth}" stroke-opacity="${style.strokeOpacity}" stroke-linejoin="round"/>`));
          break;
        }
      }
    }
  }
  const extent = `${coord(x0, 'E', 'W')} – ${coord(x1, 'E', 'W')}, ${coord(unproject(y0), 'N', 'S')} – ${coord(unproject(y1), 'N', 'S')}`;
  return (
    `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height + 16}" viewBox="0 0 ${width} ${height + 16}">` +
    `<rect x="0.5" y="0.5" width="${width - 1}" height="${height - 1}" fill="#eef3f8" stroke="#c9d3de"/>` +
    shapes.join('') +
    points.join('') +
    `<text x="${width - 2}" y="${height + 12}" font-family="sans-serif" font-size="10" fill="#6b7280" text-anchor="end">${esc(extent)} · offline map, no base layer</text>` +
    `</svg>`
  );
}

function unproject(y: number): number {
  return (Math.atan(Math.sinh((y * Math.PI) / 180)) * 180) / Math.PI;
}

function coord(v: number, pos: string, neg: string): string {
  return `${Math.abs(v).toFixed(2)}°${v >= 0 ? pos : neg}`;
}

const COLOR = /^(#[0-9a-f]{3,8}|[a-z]{3,20}|rgba?\([\d\s.,%]+\))$/i;

function styleOf(p: GeoJsonProperties) {
  const s = (k: string, d: string) => {
    const v = p?.[k];
    if (typeof v !== 'string') return d;
    const c = v.startsWith('#') || COLOR.test(v) ? v : `#${v}`;
    return COLOR.test(c) ? c : d;
  };
  const n = (k: string, d: number, max: number) => {
    const v = Number(p?.[k]);
    return Number.isFinite(v) && v >= 0 ? Math.min(v, max) : d;
  };
  const size = p?.['marker-size'];
  return {
    stroke: s('stroke', '#2f6fd1'),
    strokeWidth: n('stroke-width', 2, 20),
    strokeOpacity: n('stroke-opacity', 1, 1),
    fill: s('fill', '#5b8def'),
    fillOpacity: n('fill-opacity', 0.3, 1),
    marker: s('marker-color', '#d1495b'),
    radius: size === 'small' ? 4 : size === 'large' ? 8 : 6,
  };
}

function label(p: GeoJsonProperties): string {
  const v = p?.title ?? p?.name ?? p?.NAME;
  return typeof v === 'string' || typeof v === 'number' ? String(v) : '';
}

function esc(s: string): string {
  return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
}
