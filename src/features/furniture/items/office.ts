// Furniture/Office: desks, office chair, file cabinets, bookshelf.

import { defineItem, propOf } from '../define';
import { clamp, type Model } from '../mesh';
import { case3d, caseSymbol, type CaseOpts } from '../parts';
import { FILL, LINE } from '../pen';
import { bookcase3d, bookcaseSymbol, shelvesField } from './living';

const CAT = 'Furniture/Office';
const OUT = { fill: FILL, stroke: LINE.outline };

function pedestal(h: number, d: number): CaseOpts {
  return { w: 16, d, h, rows: [{ h: 1, kind: 'drawer' }, { h: 1, kind: 'drawer' }, { h: 1.7, kind: 'drawer' }], base: 'plinth', baseH: 2.5, topT: 0, pull: 'bar', reveal: 0.3 };
}

function desk3d(m: Model): void {
  const { W, D, H } = m;
  const topT = 1.25;
  const under = H - topT;
  m.rbox('top', W, topT, D, 0, under, 0, 0.3);
  const pw = clamp(W * 0.27, 12, 18);
  const pd = D - 2;
  case3d(m, { ...pedestal(under, pd), w: pw, x: -W / 2 + pw / 2 + 0.5, z: -1 });
  m.box('body', 1.25, under, pd, W / 2 - 1.5, 0, -1);
  m.box('body', W - pw - 3, under * 0.55, 0.75, (pw - 2.5) / 2 + 0.5, under * 0.45, -D / 2 + 2);
}

defineItem({
  id: 'furn-desk',
  name: 'Desk',
  category: CAT,
  width: 60,
  depth: 30,
  height: 30,
  slots: { top: 'wood-white-oak', body: 'wood-white-oak', pulls: 'metal-black' },
  keywords: ['writing desk', 'computer desk', 'pedestal desk', 'work', 'study'],
  build: desk3d,
  draw: (s) => {
    const { W, D } = s;
    const pw = clamp(W * 0.27, 12, 18);
    s.rect(-W / 2, -D / 2, W / 2, D / 2, OUT);
    s.rect(-W / 2 + 0.5, -D / 2, -W / 2 + 0.5 + pw, D / 2 - 2, { stroke: LINE.hidden });
    s.line(W / 2 - 2.1, -D / 2 + 0.5, W / 2 - 2.1, D / 2 - 2, LINE.hidden);
    s.line(-W / 2 + 0.8, D / 2 - 0.8, W / 2 - 0.8, D / 2 - 0.8, LINE.fine);
  },
});

defineItem({
  id: 'furn-l-desk',
  name: 'L-Shaped Desk',
  category: CAT,
  width: 66,
  depth: 66,
  height: 30,
  slots: { top: 'wood-white-oak', body: 'metal-black', pulls: 'metal-chrome' },
  keywords: ['corner desk', 'l desk', 'computer desk', 'workstation', 'office'],
  build: (m) => {
    const { W, D, H } = m;
    const topT = 1.25;
    const under = H - topT;
    const a = clamp(Math.min(W, D) * 0.36, 18, 30);
    m.rbox('top', W, topT, a, 0, under, -D / 2 + a / 2, 0.3);
    m.rbox('top', a, topT, D - a + 0.2, -W / 2 + a / 2, under, (-D / 2 + a - 0.2 + D / 2) / 2, 0.3);
    // Panel legs and modesty panels
    m.box('body', 1.25, under, a - 2, W / 2 - 1.5, 0, -D / 2 + a / 2);
    m.box('body', a - 2, under, 1.25, -W / 2 + a / 2, 0, D / 2 - 1.5);
    m.box('body', W - a - 2, under * 0.5, 0.75, (a - 2) / 2, under * 0.5, -D / 2 + 1);
    m.box('body', 0.75, under * 0.5, D - 2, -W / 2 + 1, under * 0.5, 0);
    // Drawer pedestal under the return, facing into the corner (+x)
    const pd = a - 2;
    m.at(-W / 2 + 1 + pd / 2, 0, D / 2 - 3 - 8, Math.PI / 2, () => case3d(m, { ...pedestal(under, pd), w: 16 }));
  },
  draw: (s) => {
    const { W, D } = s;
    const a = clamp(Math.min(W, D) * 0.36, 18, 30);
    s.poly(
      [
        [-W / 2, -D / 2],
        [W / 2, -D / 2],
        [W / 2, -D / 2 + a],
        [-W / 2 + a, -D / 2 + a],
        [-W / 2 + a, D / 2],
        [-W / 2, D / 2],
      ],
      OUT,
    );
    s.rect(-W / 2 + 1, D / 2 - 19, -W / 2 + a - 1, D / 2 - 3, { stroke: LINE.hidden });
    s.line(-W / 2 + a - 0.8, -D / 2 + a + 0.8, -W / 2 + a - 0.8, D / 2 - 0.8, LINE.fine);
    s.line(-W / 2 + a + 0.8, -D / 2 + a - 0.8, W / 2 - 0.8, -D / 2 + a - 0.8, LINE.fine);
  },
});

// Office chair: five-star base on casters, gas lift, seat, back and arms.
function officeChair3d(m: Model): void {
  const { W, D, H } = m;
  const R = Math.min(W, D) / 2 - 1.1;
  const seatH = clamp(H * 0.47, 15, 22);
  for (let i = 0; i < 5; i++) {
    const a = (i / 5) * Math.PI * 2;
    const ex = Math.sin(a) * R;
    const ez = Math.cos(a) * R;
    m.beam('base', [Math.sin(a) * 1.2, 3.6, Math.cos(a) * 1.2], [ex, 2.4, ez], 1.6, 1.1, [Math.cos(a), 0, -Math.sin(a)]);
    m.sphere('casters', 1.05, ex, 1.05, ez, [0.8, 1, 1.05], 10);
  }
  m.cyl('base', 1.8, 2.2, 1.4, 0, 2.6, 0, 16);
  m.cyl('metal', 1, 1, seatH - 6, 0, 3.6, 0, 12);
  m.box('base', W * 0.42, 1.4, D * 0.42, 0, seatH - 3.6, 0.5);
  m.rbox('fabric', W * 0.74, 3.4, D * 0.7, 0, seatH - 2.6, 1.2, 1.5, { puff: 0.45 });
  // Back on a spine
  const bz = -D / 2 + 2.6;
  m.beam('base', [0, seatH - 2.4, -D * 0.28], [0, seatH + 6, bz + 0.6], 2.2, 1, [1, 0, 0]);
  m.rbox('fabric', W * 0.66, H - seatH - 2.5, 3, 0, seatH + 2, bz, 1.4, { rx: -0.12, puff: 0.5 });
  // Arms
  for (const sx of [-1, 1]) {
    const x = sx * (W / 2 - 1.6);
    m.beam('base', [sx * W * 0.3, seatH - 1.5, -1], [x, seatH + 6, -1.5], 1.2, 1.8, [0, 0, 1]);
    m.rbox('base', 2.4, 1.2, 10, x, seatH + 6, -0.5, 0.5);
  }
}

defineItem({
  id: 'furn-office-chair',
  name: 'Office Chair',
  category: CAT,
  width: 26,
  depth: 26,
  height: 40,
  slots: { fabric: 'fabric-charcoal', base: 'plastic-black', metal: 'metal-chrome', casters: 'rubber-black' },
  keywords: ['task chair', 'desk chair', 'swivel', 'computer chair', 'seating'],
  front: 'back',
  build: officeChair3d,
  draw: (s) => {
    const { W, D } = s;
    const R = Math.min(W, D) / 2 - 1.1;
    for (let i = 0; i < 5; i++) {
      const a = (i / 5) * Math.PI * 2;
      s.line(0, 0, Math.sin(a) * R, Math.cos(a) * R, LINE.detail);
      s.circle(Math.sin(a) * R, Math.cos(a) * R, 1, { fill: FILL, stroke: LINE.fine });
    }
    s.rrect(-W * 0.37, -D * 0.35 + 1.2, W * 0.37, D * 0.35 + 1.2, 1.5, OUT);
    s.rrect(-W * 0.33, -D / 2 + 1.1, W * 0.33, -D / 2 + 4.1, 1.4, OUT);
    for (const sx of [-1, 1]) s.rrect(sx * (W / 2 - 1.6) - 1.2, -5.5, sx * (W / 2 - 1.6) + 1.2, 4.5, 0.5, OUT);
  },
});

// File cabinets
function fileCase(w: number, d: number, h: number, drawers: number): CaseOpts {
  return { w, d, h, rows: Array.from({ length: drawers }, () => ({ h: 1, kind: 'drawer' as const })), base: 'plinth', baseH: 2, topT: 0.75, pull: 'bar', reveal: 0.4 };
}
defineItem({
  id: 'furn-filing-cabinet',
  name: 'Filing Cabinet (4 Drawer)',
  category: CAT,
  width: 15,
  depth: 26,
  height: 52,
  slots: { body: 'metal-black', pulls: 'metal-chrome' },
  keywords: ['file cabinet', 'vertical file', 'storage', 'drawers'],
  front: 'wall',
  build: (m) => case3d(m, fileCase(m.W, m.D, m.H, 4)),
  draw: (s) => caseSymbol(s, s.W, s.D, fileCase(s.W, s.D, s.H, 4)),
});
defineItem({
  id: 'furn-lateral-file',
  name: 'Lateral File (2 Drawer)',
  category: CAT,
  width: 36,
  depth: 20,
  height: 28,
  slots: { body: 'metal-black', pulls: 'metal-chrome' },
  keywords: ['file cabinet', 'lateral', 'storage', 'credenza', 'drawers'],
  front: 'wall',
  build: (m) => case3d(m, fileCase(m.W, m.D, m.H, 2)),
  draw: (s) => caseSymbol(s, s.W, s.D, fileCase(s.W, s.D, s.H, 2)),
});

defineItem({
  id: 'furn-bookshelf',
  name: 'Bookshelf (Low)',
  category: CAT,
  width: 30,
  depth: 12,
  height: 48,
  slots: { body: 'wood-walnut', books: 'fabric-green', books2: 'fabric-mustard', books3: 'fabric-white' },
  defaultProps: { shelves: 2, books: true },
  keywords: ['bookcase', 'shelves', 'shelving', 'library'],
  front: 'wall',
  build: (m) => bookcase3d(m, m.prop('shelves', 2), m.prop('books', true), 11),
  draw: bookcaseSymbol,
  props: (app, o) => shelvesField(app, o, propOf(o, 'shelves', 2)),
});
