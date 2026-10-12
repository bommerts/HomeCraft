// Electrical plan symbols in the usual architectural conventions: duplex
// receptacle (circle with two lines from the wall), GFI / WP / USB tags,
// 240 V (triangle), floor box, jacks (triangles), switches (S, S3, S4, SD),
// ceiling fixtures (circle with rays), recessed cans (double circle), fans,
// detectors (SD / CO circles), panelboard (half-filled rectangle)...
//
// Symbols are drawn in the object's local frame (see CatalogItem.symbol):
// x across the width, y from the back (-depth/2, the wall face for wall
// devices) toward the front (into the room). Sizes are plan inches, so they
// print at a true scale like a CAD block; text stays upright.

import type { DrawingBuilder, Stroke } from '../../core/drawing';
import type { Vec2 } from '../../core/geometry';
import type { PlacedObject } from '../../core/model';

export const INK = '#1e1d1b';
const FILL = '#ffffff';
const thin: Stroke = { color: INK, width: 0.6 };
const med: Stroke = { color: INK, width: 0.9 };
const heavy: Stroke = { color: INK, width: 1.3 };

export type Local = (p: Vec2) => Vec2;
type Sym = (d: DrawingBuilder, o: PlacedObject, L: Local) => void;

const P = (x: number, y: number): Vec2 => ({ x, y });
/** The wall face (back of the object) in local y. */
const face = (o: PlacedObject): number => -o.depth / 2;

/** Receptacle circle radius and its centre's distance from the wall face. */
export const REC_R = 3.6;
const REC_OFF = 2.2 + REC_R;

/** Where wires attach and labels centre, in the object's local frame. */
export function anchorLocal(o: PlacedObject, wallMounted: boolean): Vec2 {
  return wallMounted ? P(0, face(o) + REC_OFF) : P(0, 0);
}

function text(d: DrawingBuilder, at: Vec2, s: string, size = 5.5, bold = false): void {
  d.text(at, s, { size, color: INK, bold, align: 'center', baseline: 'middle' });
}

/**
 * Invisible zero-length marks that widen the symbol's extent to cover a text
 * tag, so library thumbnails (fitted to the non-text primitives) include it.
 */
function extent(d: DrawingBuilder, L: Local, c: Vec2, s: string, size: number): void {
  const hw = (s.length * size * 0.62) / 2 + 0.5;
  const hh = size * 0.7;
  for (const p of [P(c.x - hw, c.y - hh), P(c.x + hw, c.y + hh)]) d.line(L(p), L(p), { color: 'rgba(0,0,0,0)', width: 0.1 });
}

/** A text tag in the local frame that also counts toward the symbol's extent. */
function tag(d: DrawingBuilder, L: Local, c: Vec2, s: string, size: number): void {
  extent(d, L, c, s, size);
  text(d, L(c), s, size, true);
}

/**
 * How far beyond `from` (along the device's front) an upright text tag must
 * be centred so it clears the symbol: text stays horizontal on screen, so a
 * device facing sideways needs room for half the text's width.
 */
function tagGap(o: PlacedObject, s: string, size: number): number {
  const hw = (s.length * size * 0.62) / 2;
  const hh = size * 0.6;
  return 1.2 + Math.abs(Math.sin(o.rotation)) * hw + Math.abs(Math.cos(o.rotation)) * hh;
}

function circle(d: DrawingBuilder, c: Vec2, r: number, stroke: Stroke = med, fill: string | undefined = FILL): void {
  d.circle(c, r, { stroke, fill });
}

function poly(d: DrawingBuilder, L: Local, pts: Vec2[], stroke: Stroke = med, fill?: string): void {
  d.polygon(pts.map(L), { stroke, fill });
}

function line(d: DrawingBuilder, L: Local, a: Vec2, b: Vec2, stroke: Stroke = med): void {
  d.line(L(a), L(b), stroke);
}

/** Short rays around a circle (the conventional "light" mark). */
function rays(d: DrawingBuilder, L: Local, c: Vec2, r0: number, r1: number, n = 8, phase = Math.PI / 8): void {
  for (let i = 0; i < n; i++) {
    const a = phase + (i * 2 * Math.PI) / n;
    line(d, L, P(c.x + Math.cos(a) * r0, c.y + Math.sin(a) * r0), P(c.x + Math.cos(a) * r1, c.y + Math.sin(a) * r1), thin);
  }
}

/** Rays only on the room side of a wall-mounted light. */
function halfRays(d: DrawingBuilder, L: Local, c: Vec2, r0: number, r1: number, n = 5): void {
  for (let i = 0; i < n; i++) {
    const a = (Math.PI * (i + 0.5)) / n;
    line(d, L, P(c.x + Math.cos(a) * r0, c.y + Math.sin(a) * r0), P(c.x + Math.cos(a) * r1, c.y + Math.sin(a) * r1), thin);
  }
}

// ---------------------------------------------------------------------------
// Receptacles

interface RecOpts {
  lines?: number;
  tag?: string;
  triangle?: boolean;
}

function receptacle(d: DrawingBuilder, o: PlacedObject, L: Local, opts: RecOpts = {}): void {
  const y0 = face(o);
  const cy = y0 + REC_OFF;
  const c = P(0, cy);
  circle(d, L(c), REC_R);
  if (opts.triangle) {
    // 240 V: a triangle in the circle, one lead to the wall.
    line(d, L, P(0, y0), P(0, cy - REC_R));
    const r = REC_R * 0.78;
    const tri = [0, 1, 2].map((i) => {
      const a = Math.PI / 2 + (i * 2 * Math.PI) / 3;
      return P(Math.cos(a) * r, cy + Math.sin(a) * r);
    });
    poly(d, L, tri, med, INK);
  } else {
    const n = opts.lines ?? 2;
    const gap = 1.35;
    for (let i = 0; i < n; i++) {
      const x = (i - (n - 1) / 2) * gap;
      line(d, L, P(x, y0), P(x, cy + REC_R + 2));
    }
  }
  if (opts.tag) tag(d, L, P(0, cy + REC_R + 2 + tagGap(o, opts.tag, 4.6)), opts.tag, 4.6);
}

export const sym = {
  duplex: ((d, o, L) => receptacle(d, o, L)) as Sym,
  gfci: ((d, o, L) => receptacle(d, o, L, { tag: 'GFI' })) as Sym,
  usb: ((d, o, L) => receptacle(d, o, L, { tag: 'USB' })) as Sym,
  weatherproof: ((d, o, L) => receptacle(d, o, L, { tag: 'WP' })) as Sym,
  range: ((d, o, L) => receptacle(d, o, L, { triangle: true, tag: 'R' })) as Sym,
  dryer: ((d, o, L) => receptacle(d, o, L, { triangle: true, tag: 'D' })) as Sym,

  floorOutlet: ((d, _o, L) => {
    const s = 5;
    poly(d, L, [P(-s, -s), P(s, -s), P(s, s), P(-s, s)], med, FILL);
    circle(d, L(P(0, 0)), 3.4);
    for (const x of [-1.2, 1.2]) line(d, L, P(x, -4.4), P(x, 4.4), thin);
  }) as Sym,

  /** Ceiling outlet: a duplex receptacle circle in a round ceiling box. */
  ceilingOutlet: ((d, _o, L) => {
    circle(d, L(P(0, 0)), 4.4, thin);
    circle(d, L(P(0, 0)), 3.2, med);
    for (const x of [-1.1, 1.1]) line(d, L, P(x, -2.6), P(x, 2.6), thin);
    tag(d, L, P(0, 8), 'C', 4.4);
  }) as Sym,

  // -------------------------------------------------------------------------
  // Jacks: a triangle on a short lead.
  jack: (label: string, filled: boolean): Sym => (d, o, L) => {
    const y0 = face(o);
    line(d, L, P(0, y0), P(0, y0 + 1.6));
    poly(d, L, [P(-3.4, y0 + 1.6), P(3.4, y0 + 1.6), P(0, y0 + 7.4)], med, filled ? INK : FILL);
    if (label) tag(d, L, P(0, y0 + 7.4 + tagGap(o, label, 4.4)), label, 4.4);
  },

  // -------------------------------------------------------------------------
  // Switches: S with a subscript, on a short lead from the wall.
  switch: (label: () => string): Sym => (d, o, L) => {
    const y0 = face(o);
    line(d, L, P(0, y0), P(0, y0 + 2.6));
    const t = label();
    extent(d, L, P(0, y0 + 7.4), t, 7);
    text(d, L(P(0, y0 + 7.4)), t, 7, false);
  },

  // -------------------------------------------------------------------------
  // Ceiling fixtures

  ceiling: ((d, o, L) => {
    const r = Math.max(4, Math.min(9, o.width / 2));
    circle(d, L(P(0, 0)), r, med);
    rays(d, L, P(0, 0), r + 1, r + 3.6);
  }) as Sym,

  semiFlush: ((d, o, L) => {
    const r = Math.max(4, Math.min(9, o.width / 2));
    circle(d, L(P(0, 0)), r, med);
    circle(d, L(P(0, 0)), r * 0.45, thin, undefined);
    rays(d, L, P(0, 0), r + 1, r + 3.6);
  }) as Sym,

  recessed: ((d, o, L) => {
    const r = Math.max(2.5, o.width / 2);
    circle(d, L(P(0, 0)), r, med);
    circle(d, L(P(0, 0)), r * 0.62, thin, undefined);
    // Quarter hatch: the conventional "recessed" mark.
    line(d, L, P(-r * 0.44, -r * 0.44), P(r * 0.44, r * 0.44), thin);
  }) as Sym,

  pendant: ((d, o, L) => {
    const r = Math.max(4, Math.min(9, o.width / 2));
    circle(d, L(P(0, 0)), r, med);
    circle(d, L(P(0, 0)), Math.max(0.8, r * 0.22), thin, INK);
    rays(d, L, P(0, 0), r + 1, r + 3.2, 8, 0);
  }) as Sym,

  chandelier: ((d, o, L) => {
    const R = Math.max(6, o.width / 2 - 1.5);
    const arms = 6;
    for (let i = 0; i < arms; i++) {
      const a = (i * 2 * Math.PI) / arms;
      const p = P(Math.cos(a) * R, Math.sin(a) * R);
      line(d, L, P(Math.cos(a) * 2.6, Math.sin(a) * 2.6), p, thin);
      circle(d, L(p), 1.7, thin);
    }
    circle(d, L(P(0, 0)), 2.6, med);
    circle(d, L(P(0, 0)), 0.9, thin, INK);
  }) as Sym,

  island: ((d, o, L) => {
    const w = o.width / 2;
    const h = Math.max(2.5, o.depth / 2);
    poly(d, L, [P(-w, -h), P(w, -h), P(w, h), P(-w, h)], med, FILL);
    const n = 3;
    for (let i = 0; i < n; i++) {
      const x = -w + ((2 * i + 1) * o.width) / (2 * n);
      circle(d, L(P(x, 0)), Math.min(h * 0.6, 2), thin);
    }
    for (const x of [-w * 0.75, w * 0.75]) {
      line(d, L, P(x, -h - 1), P(x, -h - 3.5), thin);
      line(d, L, P(x, h + 1), P(x, h + 3.5), thin);
    }
  }) as Sym,

  track: ((d, o, L) => {
    const w = o.width / 2;
    line(d, L, P(-w, 0), P(w, 0), heavy);
    line(d, L, P(-w, -0.9), P(-w, 0.9), med);
    line(d, L, P(w, -0.9), P(w, 0.9), med);
    const heads = 3;
    for (let i = 0; i < heads; i++) {
      const x = -w + ((2 * i + 1) * o.width) / (2 * heads);
      poly(d, L, [P(x - 1.4, 0.6), P(x + 1.4, 0.6), P(x + 2.2, 5), P(x - 2.2, 5)], thin, FILL);
    }
  }) as Sym,

  fan: ((d, o, L) => {
    const R = Math.max(10, o.width / 2);
    const blades = 5;
    for (let i = 0; i < blades; i++) {
      const a = Math.PI / 2 + (i * 2 * Math.PI) / blades;
      const u = P(Math.cos(a), Math.sin(a));
      const v = P(-u.y, u.x);
      const at = (along: number, across: number): Vec2 => P(u.x * along + v.x * across, u.y * along + v.y * across);
      poly(d, L, [at(5, -1.6), at(R * 0.35, -2.6), at(R, -2.4), at(R + 0.6, 0), at(R, 2.4), at(R * 0.35, 2.6), at(5, 1.6)], thin, FILL);
    }
    circle(d, L(P(0, 0)), 4.8, med);
    circle(d, L(P(0, 0)), 2.4, thin);
    rays(d, L, P(0, 0), 2.4, 4.2, 8, 0);
  }) as Sym,

  panelLight: ((d, o, L) => {
    const w = o.width / 2;
    const h = o.depth / 2;
    poly(d, L, [P(-w, -h), P(w, -h), P(w, h), P(-w, h)], med, FILL);
    poly(d, L, [P(-w + 1.5, -h + 1.5), P(w - 1.5, -h + 1.5), P(w - 1.5, h - 1.5), P(-w + 1.5, h - 1.5)], thin);
    line(d, L, P(-w + 1.5, -h + 1.5), P(w - 1.5, h - 1.5), thin);
    line(d, L, P(w - 1.5, -h + 1.5), P(-w + 1.5, h - 1.5), thin);
  }) as Sym,

  // -------------------------------------------------------------------------
  // Wall fixtures: a half circle on the wall with rays into the room.

  sconce: ((d, o, L) => {
    const y0 = face(o);
    const r = 3.8;
    const pts: Vec2[] = [];
    for (let i = 0; i <= 16; i++) {
      const a = (Math.PI * i) / 16;
      pts.push(P(Math.cos(a) * r, y0 + Math.sin(a) * r));
    }
    poly(d, L, pts, med, FILL);
    halfRays(d, L, P(0, y0), r + 1, r + 3.4);
  }) as Sym,

  lantern: ((d, o, L) => {
    const y0 = face(o);
    const r = 3.8;
    const pts: Vec2[] = [];
    for (let i = 0; i <= 16; i++) {
      const a = (Math.PI * i) / 16;
      pts.push(P(Math.cos(a) * r, y0 + Math.sin(a) * r));
    }
    poly(d, L, pts, med, FILL);
    poly(d, L, [P(-1.4, y0 + 0.6), P(1.4, y0 + 0.6), P(1.4, y0 + 2.8), P(-1.4, y0 + 2.8)], thin, INK);
    halfRays(d, L, P(0, y0), r + 1, r + 3.4);
  }) as Sym,

  vanity: ((d, o, L) => {
    const y0 = face(o);
    const w = o.width / 2;
    poly(d, L, [P(-w, y0), P(w, y0), P(w, y0 + 3.2), P(-w, y0 + 3.2)], med, FILL);
    const n = 3;
    for (let i = 0; i < n; i++) {
      const x = -w + ((2 * i + 1) * o.width) / (2 * n);
      circle(d, L(P(x, y0 + 4.6)), 2.2, thin);
      halfRays(d, L, P(x, y0 + 4.6), 2.8, 4.4, 3);
    }
  }) as Sym,

  flood: ((d, o, L) => {
    const y0 = face(o);
    poly(d, L, [P(-1.8, y0), P(1.8, y0), P(1.8, y0 + 1.6), P(-1.8, y0 + 1.6)], med, FILL);
    for (const s of [-1, 1]) {
      // Two heads splayed out from the box, with their beams dashed.
      const ang = s * 0.6;
      const u = P(Math.sin(ang), Math.cos(ang));
      const v = P(u.y, -u.x);
      const base = P(s * 1.1, y0 + 1.6);
      const at = (a: number, c: number): Vec2 => P(base.x + u.x * a + v.x * c, base.y + u.y * a + v.y * c);
      poly(d, L, [at(0.5, -1.1), at(0.5, 1.1), at(3.8, 2), at(3.8, -2)], thin, FILL);
      line(d, L, at(4.6, 0), at(8.4, 0), { ...thin, dash: [1.5, 1.5] });
    }
  }) as Sym,

  underCabinet: ((d, o, L) => {
    // The strip sits near the front of the wall cabinet above.
    const y = o.depth / 2 - 1.5;
    const w = o.width / 2;
    poly(d, L, [P(-w, y - 0.8), P(w, y - 0.8), P(w, y + 0.8), P(-w, y + 0.8)], { ...med, dash: [4, 2] }, FILL);
    tag(d, L, P(0, y - 4), 'UC', 4);
  }) as Sym,

  /** Added Light: a light-source star with a cross (no fixture). */
  addedLight: ((d, _o, L) => {
    circle(d, L(P(0, 0)), 2.4, med);
    line(d, L, P(-1.6, 0), P(1.6, 0), thin);
    line(d, L, P(0, -1.6), P(0, 1.6), thin);
    rays(d, L, P(0, 0), 3.2, 5.6, 8, 0);
  }) as Sym,

  // -------------------------------------------------------------------------
  // Exterior

  path: ((d, _o, L) => {
    circle(d, L(P(0, 0)), 2.6, med);
    circle(d, L(P(0, 0)), 0.8, thin, INK);
    rays(d, L, P(0, 0), 3.4, 5.4, 6, 0);
  }) as Sym,

  post: ((d, o, L) => {
    const s = Math.max(3, o.width / 2 - 1);
    poly(d, L, [P(-s, -s), P(s, -s), P(s, s), P(-s, s)], med, FILL);
    circle(d, L(P(0, 0)), s * 0.55, thin);
    rays(d, L, P(0, 0), s + 1, s + 3.4, 8, Math.PI / 8);
  }) as Sym,

  // -------------------------------------------------------------------------
  // Devices

  detector: (tag: string): Sym => (d, o, L) => {
    const r = Math.max(3.6, o.width / 2 + 0.6);
    circle(d, L(P(0, 0)), r, med);
    text(d, L(P(0, 0)), tag, 3.6, true);
  },

  doorbell: ((d, o, L) => {
    const y0 = face(o);
    line(d, L, P(0, y0), P(0, y0 + 1.6));
    poly(d, L, [P(-2, y0 + 1.6), P(2, y0 + 1.6), P(2, y0 + 5.6), P(-2, y0 + 5.6)], med, FILL);
    circle(d, L(P(0, y0 + 3.6)), 0.9, thin, INK);
    tag(d, L, P(0, y0 + 5.6 + tagGap(o, 'DB', 3.8)), 'DB', 3.8);
  }) as Sym,

  thermostat: ((d, o, L) => {
    const y0 = face(o);
    line(d, L, P(0, y0), P(0, y0 + 1.6));
    circle(d, L(P(0, y0 + 4.8)), 3.2, med);
    text(d, L(P(0, y0 + 4.8)), 'T', 4.2, true);
  }) as Sym,

  panel: ((d, o, L) => {
    const y0 = face(o);
    const w = o.width / 2;
    const y1 = y0 + Math.max(3, o.depth);
    poly(d, L, [P(-w, y0), P(w, y0), P(w, y1), P(-w, y1)], heavy, FILL);
    poly(d, L, [P(-w, y0), P(w, y0), P(w, y1)], thin, INK);
    tag(d, L, P(0, y1 + tagGap(o, 'PANEL', 3.6)), 'PANEL', 3.6);
  }) as Sym,

  meter: ((d, o, L) => {
    const y0 = face(o);
    line(d, L, P(0, y0), P(0, y0 + 1.6));
    circle(d, L(P(0, y0 + 5.4)), 3.8, med);
    text(d, L(P(0, y0 + 5.4)), 'M', 4.4, true);
  }) as Sym,

  bathFan: ((d, o, L) => {
    const s = o.width / 2;
    poly(d, L, [P(-s, -s), P(s, -s), P(s, s), P(-s, s)], med, FILL);
    circle(d, L(P(0, 0)), s * 0.68, thin);
    for (let i = 0; i < 4; i++) {
      const a = Math.PI / 4 + (i * Math.PI) / 2;
      line(d, L, P(Math.cos(a) * s * 0.18, Math.sin(a) * s * 0.18), P(Math.cos(a + 0.5) * s * 0.62, Math.sin(a + 0.5) * s * 0.62), thin);
    }
    tag(d, L, P(0, s + 3.4), 'EF', 3.8);
  }) as Sym,

  speaker: ((d, o, L) => {
    const r = Math.max(3.5, o.width / 2);
    circle(d, L(P(0, 0)), r, med);
    circle(d, L(P(0, 0)), r * 0.45, thin);
    poly(d, L, [P(-1.2, -0.9), P(-0.2, -0.9), P(1.1, -2), P(1.1, 2), P(-0.2, 0.9), P(-1.2, 0.9)], thin, INK);
  }) as Sym,
};
