// Bath accessories (Decor/Bath Accessories): towel bar and ring, grab bar,
// toilet paper holder, robe hook, medicine cabinet, vanity mirror and a
// shower curtain with its rod. Wall items mount at their usual heights
// (towel bar 48", grab bar 34" to the bar's centre, paper holder 26").

import { defineItem } from '../define';
import { FOLDS } from '../mesh';
import { FILL, LINE } from '../pen';

const CAT = 'Decor/Bath Accessories';
const OUT = { fill: FILL, stroke: LINE.outline };
const CHROME = { metal: 'metal-chrome' };

/** Two round wall flanges and posts at x = ±a, the bar's axis at height y, z out from the wall. */
function posts(m: import('../mesh').Model, a: number, y: number, z: number, r: number): void {
  const D2 = m.D / 2;
  for (const sx of [-1, 1]) {
    m.cyl('metal', r * 1.9, r * 1.9, 0.4, sx * a, y - 0.2, -D2 + 0.2, 20, { rx: Math.PI / 2 });
    m.rod('metal', [sx * a, y, -D2 + 0.3], [sx * a, y, z], r * 0.75, 12);
  }
}

defineItem({
  id: 'furn-towel-bar',
  name: 'Towel Bar 24" with Towel',
  category: CAT,
  width: 26,
  depth: 4,
  height: 22,
  elevation: 27,
  mount: 'wall',
  slots: { ...CHROME, towel: 'fabric-white' },
  keywords: ['towel bar', 'towel', 'bath', 'bathroom', 'accessory', 'rail'],
  front: 'wall',
  fit: true,
  build: (m) => {
    const { W, D, H } = m;
    const y = H - 1;
    const z = -D / 2 + 2.6;
    posts(m, W / 2 - 1.1, y, z, 0.45);
    m.rod('metal', [-W / 2 + 1.1, y, z], [W / 2 - 1.1, y, z], 0.38, 12);
    // A folded towel over the bar (front and back halves).
    const tw = W - 6;
    m.box('towel', tw, H - 1.5, 0.35, 0, 0, z + 0.62);
    m.box('towel', tw, H * 0.72, 0.35, 0, H - 1.5 - H * 0.72, z - 0.62);
    m.rod('towel', [-tw / 2, y, z], [tw / 2, y, z], 0.8, 10);
  },
  draw: (s) => {
    s.rect(-s.W / 2 + 0.5, -s.D / 2, s.W / 2 - 0.5, -s.D / 2 + 3.2, OUT);
    s.rect(-s.W / 2 + 3, -s.D / 2 + 1.6, s.W / 2 - 3, s.D / 2, { stroke: LINE.fine });
  },
});

defineItem({
  id: 'furn-grab-bar',
  name: 'Grab Bar 36"',
  category: CAT,
  width: 38,
  depth: 3.25,
  height: 3,
  elevation: 33,
  mount: 'wall',
  slots: { metal: 'metal-stainless' },
  keywords: ['grab bar', 'ada', 'accessible', 'safety', 'bath', 'shower', 'toilet'],
  front: 'wall',
  fit: true,
  build: (m) => {
    const { W, D, H } = m;
    const y = H / 2;
    const z = -D / 2 + 2.4;
    for (const sx of [-1, 1]) {
      m.cyl('metal', 1.5, 1.5, 0.35, sx * (W / 2 - 1.5), y - 0.175, -D / 2 + 0.18, 24, { rx: Math.PI / 2 });
      m.rod('metal', [sx * (W / 2 - 1.5), y, -D / 2 + 0.3], [sx * (W / 2 - 1.5), y, z], 0.75, 14);
      m.sphere('metal', 0.75, sx * (W / 2 - 1.5), y, z, [1, 1, 1], 14);
    }
    m.rod('metal', [-W / 2 + 1.5, y, z], [W / 2 - 1.5, y, z], 0.75, 16);
  },
  draw: (s) => {
    s.line(-s.W / 2 + 2.3, s.D / 2 - 0.85, s.W / 2 - 2.3, s.D / 2 - 0.85, LINE.outline);
    for (const sx of [-1, 1]) s.rect(sx * (s.W / 2 - 1.5) - 0.75, -s.D / 2, sx * (s.W / 2 - 1.5) + 0.75, s.D / 2 - 0.85, OUT);
  },
});

defineItem({
  id: 'furn-tp-holder',
  name: 'Toilet Paper Holder',
  category: CAT,
  width: 7,
  depth: 5,
  height: 4.6,
  elevation: 23.7,
  mount: 'wall',
  slots: { ...CHROME, paper: 'fabric-white' },
  keywords: ['toilet paper', 'tissue', 'roll holder', 'bath', 'bathroom', 'accessory'],
  front: 'wall',
  fit: true,
  build: (m) => {
    const { W, D, H } = m;
    const r = Math.min(H, D) * 0.47;
    const y = H / 2;
    const z = D / 2 - r;
    m.cyl('metal', 1, 1, 0.4, -W / 2 + 1, y - 0.2, -D / 2 + 0.2, 20, { rx: Math.PI / 2 });
    m.rod('metal', [-W / 2 + 1, y, -D / 2 + 0.3], [-W / 2 + 1, y, z], 0.35, 10);
    m.rod('metal', [-W / 2 + 1, y, z], [W / 2 - 0.4, y, z], 0.3, 10);
    // The roll, hanging on the arm.
    m.rod('paper', [-W / 2 + 1.8, y, z], [W / 2 - 0.6, y, z], r, 24);
  },
  draw: (s) => {
    s.rect(-s.W / 2 + 1.8, -s.D / 2 + 0.6, s.W / 2 - 0.6, s.D / 2, OUT);
    s.line(-s.W / 2 + 1, -s.D / 2, -s.W / 2 + 1, 0, LINE.detail);
  },
});

defineItem({
  id: 'furn-towel-ring',
  name: 'Towel Ring',
  category: CAT,
  width: 7.5,
  depth: 3,
  height: 8,
  elevation: 46,
  mount: 'wall',
  slots: CHROME,
  keywords: ['towel ring', 'hand towel', 'bath', 'bathroom', 'accessory'],
  front: 'wall',
  fit: true,
  build: (m) => {
    const { W, D, H } = m;
    m.cyl('metal', 1, 1, 0.4, 0, H - 1.2 - 0.2, -D / 2 + 0.2, 20, { rx: Math.PI / 2 });
    m.rod('metal', [0, H - 1.2, -D / 2 + 0.3], [0, H - 1.2, D / 2 - 1.4], 0.35, 10);
    // A vertical ring hanging from the post.
    const R = Math.min(W / 2 - 0.3, (H - 1.2) / 2);
    m.torus('metal', R, 0.28, 0, H - 1.2 - R, D / 2 - 1.4, 32, 8, Math.PI * 2, { rx: Math.PI / 2 });
  },
  draw: (s) => {
    s.line(-s.W / 2 + 0.3, s.D / 2 - 1.4, s.W / 2 - 0.3, s.D / 2 - 1.4, LINE.outline);
    s.rect(-0.9, -s.D / 2, 0.9, s.D / 2 - 1.4, OUT);
  },
});

defineItem({
  id: 'furn-robe-hook',
  name: 'Robe Hook',
  category: CAT,
  width: 2,
  depth: 3,
  height: 3.5,
  elevation: 64,
  mount: 'wall',
  slots: CHROME,
  keywords: ['robe hook', 'hook', 'towel hook', 'bath', 'bathroom', 'accessory'],
  front: 'wall',
  fit: true,
  build: (m) => {
    const { W, D, H } = m;
    m.rbox('metal', W, H, 0.4, 0, 0, -D / 2 + 0.2, 0.3);
    m.rod('metal', [0, H * 0.45, -D / 2 + 0.3], [0, H * 0.3, D / 2 - 0.5], 0.3, 10);
    m.sphere('metal', 0.5, 0, H * 0.42, D / 2 - 0.5);
  },
  draw: (s) => s.rect(-s.W / 2, -s.D / 2, s.W / 2, s.D / 2, OUT),
});

defineItem({
  id: 'furn-medicine-cabinet',
  name: 'Medicine Cabinet, Mirrored',
  category: CAT,
  width: 16,
  depth: 5,
  height: 26,
  elevation: 46,
  mount: 'wall',
  slots: { frame: 'cabinet-white', mirror: 'mirror', shelf: 'glass-tinted' },
  keywords: ['medicine cabinet', 'mirror', 'mirrored cabinet', 'bath', 'bathroom', 'vanity', 'storage'],
  front: 'wall',
  fit: true,
  build: (m) => {
    const { W, D, H } = m;
    m.span('frame', -W / 2, 0, -D / 2, W / 2, H, D / 2 - 0.8);
    // Mirror door with a thin frame, hinged on the left.
    m.span('frame', -W / 2, 0, D / 2 - 0.8, W / 2, H, D / 2 - 0.1);
    m.span('mirror', -W / 2 + 0.6, 0.6, D / 2 - 0.1, W / 2 - 0.6, H - 0.6, D / 2);
  },
  draw: (s) => {
    s.rect(-s.W / 2, -s.D / 2, s.W / 2, s.D / 2, OUT);
    s.line(-s.W / 2, s.D / 2 - 0.8, s.W / 2, s.D / 2 - 0.8, LINE.detail);
  },
});

defineItem({
  id: 'furn-vanity-mirror',
  name: 'Vanity Mirror, Framed',
  category: CAT,
  width: 30,
  depth: 1.25,
  height: 36,
  elevation: 40,
  mount: 'wall',
  slots: { frame: 'wood-walnut', mirror: 'mirror' },
  keywords: ['mirror', 'vanity mirror', 'bath', 'bathroom', 'framed'],
  front: 'wall',
  fit: true,
  build: (m) => {
    const { W, D, H } = m;
    const f = Math.min(2, W * 0.08, H * 0.08);
    m.span('frame', -W / 2, 0, -D / 2, W / 2, f, D / 2);
    m.span('frame', -W / 2, H - f, -D / 2, W / 2, H, D / 2);
    m.span('frame', -W / 2, f, -D / 2, -W / 2 + f, H - f, D / 2);
    m.span('frame', W / 2 - f, f, -D / 2, W / 2, H - f, D / 2);
    m.span('mirror', -W / 2 + f, f, -D / 2, W / 2 - f, H - f, D / 2 - 0.35);
  },
  draw: (s) => {
    s.rect(-s.W / 2, -s.D / 2, s.W / 2, s.D / 2, OUT);
    s.line(-s.W / 2 + 1, s.D / 2 - 0.35, s.W / 2 - 1, s.D / 2 - 0.35, LINE.fine);
  },
});

defineItem({
  id: 'furn-shower-curtain',
  name: 'Shower Curtain and Rod',
  category: CAT,
  width: 60,
  depth: 3,
  height: 74,
  elevation: 6,
  slots: { curtain: 'fabric-white', metal: 'metal-chrome' },
  keywords: ['shower curtain', 'curtain rod', 'tub', 'bathtub', 'shower', 'bath'],
  surface: false,
  fit: true,
  build: (m) => {
    const { W, D, H } = m;
    const y = H - 0.6;
    m.rod('metal', [-W / 2, y, 0], [W / 2, y, 0], 0.5, 12);
    for (const sx of [-1, 1]) m.cyl('metal', 1.4, 1.4, 0.4, sx * (W / 2 - 0.2), y - 0.2, 0, 16, { rz: Math.PI / 2 });
    // Gathered curtain drawn three-quarters across.
    const n = Math.max(6, Math.round((W * 0.78) / 3));
    const pts: [number, number][] = [];
    const back: [number, number][] = [];
    for (let i = 0; i <= n * 6; i++) {
      const x = -W / 2 + 1 + ((W * 0.78) * i) / (n * 6);
      const z = Math.sin((i / 6) * Math.PI * 2) * (D / 2 - 0.3);
      pts.push([x, z + 0.08]);
      back.push([x, z - 0.08]);
    }
    m.prismXZ('curtain', [...pts, ...back.reverse()], 0, y - 0.8, 0, FOLDS);
    for (let i = 0; i <= n; i++) m.torus('metal', 0.7, 0.08, -W / 2 + 1 + ((W * 0.78) * i) / n, y, 0, 10, 4, Math.PI * 2, { rz: Math.PI / 2 });
  },
  draw: (s) => {
    s.line(-s.W / 2, 0, s.W / 2, 0, LINE.center);
    s.rect(-s.W / 2 + 1, -s.D / 2 + 0.2, -s.W / 2 + 1 + s.W * 0.78, s.D / 2 - 0.2, OUT);
  },
});
