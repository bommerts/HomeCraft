// Furniture/Storage & Laundry: closet shelf and rod (single and double
// hang), wire shelving, storage cabinet.

import { defineItem, type Sym } from '../define';
import { clamp, rng, type Model } from '../mesh';
import { case3d, caseSymbol, type CaseOpts } from '../parts';
import { FILL, LINE } from '../pen';

const CAT = 'Furniture/Storage & Laundry';
const OUT = { fill: FILL, stroke: LINE.outline };

/** Distance of a closet rod's centreline from the wall. */
function rodZ(D: number): number {
  return -D / 2 + clamp(D * 0.8, 3, 11);
}

/** Shelf with a rod under it; the shelf's top is at `top`, brackets reach down to `top - drop`. */
function shelfAndRod(m: Model, top: number, drop: number, shelf = true): void {
  const { W, D } = m;
  const t = 0.75;
  const zr = rodZ(D);
  const ry = top - t - Math.min(1.6, drop * 0.45);
  if (shelf) m.box('shelf', W, t, D, 0, top - t, 0);
  m.rod('rod', [-W / 2 + 0.3, ry, zr], [W / 2 - 0.3, ry, zr], 0.625, 12);
  const n = Math.max(2, Math.ceil(W / 32) + 1);
  for (let i = 0; i < n; i++) {
    const x = -W / 2 + 1 + ((W - 2) * i) / (n - 1);
    m.box('hardware', 0.9, top - t - (top - drop), 0.2, x, top - drop, -D / 2 + 0.1);
    m.beam('hardware', [x, top - drop + 0.2, -D / 2 + 0.25], [x, top - t, Math.min(D / 2 - 1, zr + 1)], 0.9, 0.2, [1, 0, 0]);
    m.torus('hardware', 0.8, 0.12, x, ry, zr, 10, 4, Math.PI * 2, { rz: Math.PI / 2 });
  }
}

function closetSymbol(s: Sym, double: boolean): void {
  const { W, D } = s;
  s.rect(-W / 2, -D / 2, W / 2, D / 2, OUT);
  s.line(-W / 2 + 0.3, rodZ(D), W / 2 - 0.3, rodZ(D), LINE.center);
  if (double) s.line(-W / 2 + 0.3, rodZ(D) - 1.2, W / 2 - 0.3, rodZ(D) - 1.2, LINE.hidden);
}

defineItem({
  id: 'furn-closet-shelf-rod',
  name: 'Closet Shelf and Rod',
  category: CAT,
  width: 48,
  depth: 12,
  height: 4,
  elevation: 64,
  mount: 'wall',
  slots: { shelf: 'paint-white', rod: 'metal-chrome', hardware: 'metal-chrome' },
  keywords: ['closet', 'shelf', 'rod', 'hanging', 'clothes', 'wardrobe', 'pole'],
  front: 'wall',
  build: (m) => shelfAndRod(m, m.H, m.H),
  draw: (s) => closetSymbol(s, false),
});

defineItem({
  id: 'furn-closet-double-rod',
  name: 'Closet Shelf and Double Rod',
  category: CAT,
  width: 48,
  depth: 12,
  height: 44,
  elevation: 38,
  mount: 'wall',
  slots: { shelf: 'paint-white', rod: 'metal-chrome', hardware: 'metal-chrome' },
  keywords: ['closet', 'shelf', 'rod', 'double hang', 'clothes', 'wardrobe'],
  front: 'wall',
  build: (m) => {
    const { W, D, H } = m;
    shelfAndRod(m, H, 4);
    shelfAndRod(m, 3, 3, false);
    // Wall standards carrying both rods
    for (const x of [-W / 2 + 1, W / 2 - 1]) m.box('hardware', 1, H, 0.4, x, 0, -D / 2 + 0.2);
  },
  draw: (s) => closetSymbol(s, true),
});

defineItem({
  id: 'furn-shelving-unit',
  name: 'Wire Shelving Unit',
  category: CAT,
  width: 48,
  depth: 18,
  height: 72,
  slots: { frame: 'metal-chrome', bins: 'plastic-white', boxes: 'furn-cardboard' },
  keywords: ['shelves', 'wire shelf', 'pantry', 'laundry', 'garage', 'utility', 'rack'],
  build: (m) => {
    const { W, D, H } = m;
    const pr = 0.5;
    for (const sx of [-1, 1]) for (const sz of [-1, 1]) m.cyl('frame', pr, pr, H, sx * (W / 2 - pr), 0, sz * (D / 2 - pr), 10);
    const n = 5;
    const rnd = rng(17);
    for (let i = 0; i < n; i++) {
      const y = 4 + ((H - 5.5) * i) / (n - 1);
      for (const sz of [-1, 1]) m.box('frame', W - 2 * pr, 1, 0.2, 0, y, sz * (D / 2 - pr));
      for (const sx of [-1, 1]) m.box('frame', 0.2, 1, D - 2 * pr, sx * (W / 2 - pr), y, 0);
      const wires = Math.max(4, Math.round((W - 2) / 1.1));
      for (let k = 0; k < wires; k++) m.box('frame', 0.16, 0.16, D - 2 * pr, -W / 2 + 1 + ((W - 2) * k) / (wires - 1), y + 0.84, 0);
      if (i === n - 1) continue;
      // Contents: a bin or two and a carton
      let x = -W / 2 + 2;
      while (x < W / 2 - 12) {
        const w = 10 + rnd() * 6;
        const h = Math.min((H - 5.5) / (n - 1) - 3, 7 + rnd() * 5);
        if (rnd() < 0.55) m.rbox('bins', w, h, D - 4, x + w / 2, y + 1, 0, 0.6, { seg: 1 });
        else m.box('boxes', w, h, D - 5, x + w / 2, y + 1, -0.5);
        x += w + 1.5 + rnd() * 4;
      }
    }
  },
  draw: (s) => {
    const { W, D } = s;
    s.rect(-W / 2, -D / 2, W / 2, D / 2, OUT);
    const wires = Math.max(4, Math.round((W - 2) / 3));
    for (let k = 1; k < wires; k++) {
      const x = -W / 2 + (W * k) / wires;
      s.line(x, -D / 2 + 0.5, x, D / 2 - 0.5, LINE.fine);
    }
    for (const sx of [-1, 1]) for (const sz of [-1, 1]) s.circle(sx * (W / 2 - 0.5), sz * (D / 2 - 0.5), 0.5, OUT);
  },
});

function STORAGE(w: number, d: number, h: number): CaseOpts {
  return { w, d, h, rows: [{ h: 1, cols: 2, kind: 'door' }], base: 'plinth', baseH: 3, topT: 0.75, pull: 'bar', shaker: true };
}
defineItem({
  id: 'furn-storage-cabinet',
  name: 'Storage Cabinet',
  category: CAT,
  width: 36,
  depth: 18,
  height: 72,
  slots: { body: 'cabinet-white', pulls: 'metal-brushed' },
  keywords: ['utility cabinet', 'pantry cabinet', 'linen cabinet', 'tall cabinet', 'laundry'],
  front: 'wall',
  build: (m) => case3d(m, STORAGE(m.W, m.D, m.H)),
  draw: (s) => caseSymbol(s, s.W, s.D, STORAGE(s.W, s.D, s.H)),
});
