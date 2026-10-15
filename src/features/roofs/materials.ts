// Fallback roofing materials (the canonical ids from docs/MATERIAL-IDS.md) so
// roofs look right on their own; the Materials feature replaces these with
// its own versions in its init(). Roof surfaces carry their own UVs (u along
// the eave, v up the slope, in inches), so the course lines of these
// textures always run parallel to the eaves.

import { seededRandom } from '../../core/materials';
import { materialDefs, registerMaterial, registerTextureGenerator, type MaterialDef } from '../../core/registry';

function canvas(w: number, h: number): [HTMLCanvasElement, CanvasRenderingContext2D] {
  const c = document.createElement('canvas');
  c.width = w;
  c.height = h;
  return [c, c.getContext('2d')!];
}

/** Asphalt shingle courses: staggered tabs, granule speckle and a shadow line under each course. */
registerTextureGenerator({
  id: 'roofs-shingles',
  generate(params) {
    const [c, g] = canvas(256, 256);
    const rnd = seededRandom(Number(params.seed ?? 5));
    const courses = Number(params.courses ?? 6);
    const tabs = Number(params.tabs ?? 3);
    const ch = c.height / courses;
    const tw = c.width / tabs;
    for (let i = 0; i < courses; i++) {
      const shift = (i % 2) * (tw / 2) + rnd() * 6;
      for (let k = -1; k <= tabs; k++) {
        const v = 190 + rnd() * 50;
        g.fillStyle = `rgb(${v},${v},${v})`;
        g.fillRect(k * tw + shift, i * ch, tw, ch);
        g.fillStyle = 'rgba(0,0,0,0.35)';
        g.fillRect(k * tw + shift, i * ch, 1.5, ch);
      }
      // Shadow along each course's butt edge (the lower edge in texture space).
      const grad = g.createLinearGradient(0, (i + 1) * ch - 5, 0, (i + 1) * ch);
      grad.addColorStop(0, 'rgba(0,0,0,0)');
      grad.addColorStop(1, 'rgba(0,0,0,0.45)');
      g.fillStyle = grad;
      g.fillRect(0, (i + 1) * ch - 5, c.width, 5);
    }
    for (let n = 0; n < 9000; n++) {
      const v = rnd();
      g.fillStyle = v < 0.5 ? `rgba(0,0,0,${rnd() * 0.25})` : `rgba(255,255,255,${rnd() * 0.18})`;
      g.fillRect(rnd() * c.width, rnd() * c.height, 1.2, 1.2);
    }
    return c;
  },
});

/** Standing-seam metal: ribs running up the slope. */
registerTextureGenerator({
  id: 'roofs-seams',
  generate() {
    const [c, g] = canvas(128, 256);
    g.fillStyle = 'rgb(225,225,225)';
    g.fillRect(0, 0, c.width, c.height);
    const grad = g.createLinearGradient(0, 0, c.width, 0);
    grad.addColorStop(0, 'rgba(255,255,255,0.5)');
    grad.addColorStop(0.06, 'rgba(0,0,0,0.25)');
    grad.addColorStop(0.12, 'rgba(0,0,0,0)');
    grad.addColorStop(1, 'rgba(0,0,0,0.05)');
    g.fillStyle = grad;
    g.fillRect(0, 0, c.width, c.height);
    return c;
  },
});

/** Barrel clay tile rows. */
registerTextureGenerator({
  id: 'roofs-tiles',
  generate(params) {
    const [c, g] = canvas(256, 256);
    const rnd = seededRandom(Number(params.seed ?? 9));
    const rows = 4;
    const cols = 4;
    const rh = c.height / rows;
    const cw = c.width / cols;
    for (let i = 0; i < rows; i++) {
      for (let k = 0; k < cols; k++) {
        const x = k * cw;
        const grad = g.createLinearGradient(x, 0, x + cw, 0);
        const v = 200 + rnd() * 40;
        grad.addColorStop(0, `rgb(${v - 70},${v - 70},${v - 70})`);
        grad.addColorStop(0.5, `rgb(${v},${v},${v})`);
        grad.addColorStop(1, `rgb(${v - 70},${v - 70},${v - 70})`);
        g.fillStyle = grad;
        g.fillRect(x, i * rh, cw, rh);
      }
      g.fillStyle = 'rgba(0,0,0,0.4)';
      g.fillRect(0, (i + 1) * rh - 4, c.width, 4);
    }
    return c;
  },
});

const shingle = (id: string, name: string, color: string, seed: number): MaterialDef => ({
  id,
  name,
  category: 'Roofing',
  color,
  roughness: 0.95,
  texture: 'roofs-shingles',
  textureParams: { seed },
  tile: [36, 30],
  bump: 0.6,
});
const metal = (id: string, name: string, color: string, metalness = 0.35): MaterialDef => ({
  id,
  name,
  category: 'Roofing',
  color,
  roughness: 0.45,
  metalness,
  texture: 'roofs-seams',
  tile: [16, 48],
});

const FALLBACKS: MaterialDef[] = [
  shingle('roof-shingle-charcoal', 'Asphalt Shingles, Charcoal', '#55575b', 5),
  shingle('roof-shingle-weathered', 'Asphalt Shingles, Weathered Wood', '#7a7266', 6),
  shingle('roof-shingle-brown', 'Asphalt Shingles, Brown', '#6a5442', 7),
  shingle('roof-shingle-black', 'Asphalt Shingles, Black', '#36373a', 8),
  metal('roof-metal-black', 'Standing Seam Metal, Black', '#2f3134'),
  metal('roof-metal-red', 'Standing Seam Metal, Red', '#8e3027'),
  metal('roof-metal-galvalume', 'Standing Seam Metal, Galvalume', '#b4b8ba', 0.75),
  metal('roof-metal-green', 'Standing Seam Metal, Green', '#335c43'),
  { id: 'roof-tile-clay', name: 'Clay Barrel Tile', category: 'Roofing', color: '#b8653f', roughness: 0.85, texture: 'roofs-tiles', tile: [36, 36], bump: 0.8 },
  { ...shingle('roof-slate', 'Slate', '#556170', 11), tile: [24, 20] },
  { ...shingle('roof-shake-cedar', 'Cedar Shakes', '#8d6c4a', 12), tile: [30, 20] },
  // Low-slope roofing (flat roofs); plain colours here, textured by the Materials feature.
  { id: 'roof-membrane-white', name: 'White Roof Membrane (TPO)', category: 'Roofing', color: '#eeeeea', roughness: 0.6 },
  { id: 'roof-membrane-black', name: 'Black Rubber Membrane (EPDM)', category: 'Roofing', color: '#2c2d2f', roughness: 0.85 },
  { id: 'roof-gravel', name: 'Built-Up Roof with Gravel', category: 'Roofing', color: '#a49d90', roughness: 0.95 },
];

// Only fill ids nobody registered yet (the Materials feature may load first or later).
for (const m of FALLBACKS) if (!materialDefs.get(m.id)) registerMaterial(m);
