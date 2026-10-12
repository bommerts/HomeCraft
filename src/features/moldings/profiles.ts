// Molding profiles: closed 2D cross-sections in (x = out from the wall,
// y = up) inches. Base and chair rail profiles start at y = 0 and rise;
// crown profiles hang from the ceiling (y = 0) down to y = -size. Each
// profile includes its back faces against the wall (and the ceiling), so it
// sweeps into a closed solid.

import type { Vec2 } from '../../core/geometry';

/** A profile's shape family: base and chair rail rise from y = 0, crown hangs from the ceiling, boards are flat stock. */
export type MoldingKind = 'base' | 'crown' | 'chair' | 'board';

export interface MoldingProfile {
  id: string;
  kind: MoldingKind;
  /** Library folder it is listed in (Moldings library). */
  folder: string;
  /** "Colonial 5 1/4"" */
  label: string;
  /** Nominal height (crown: vertical drop) in inches. */
  size: number;
  /** Projection from the wall. */
  depth: number;
  /** Closed outline, counter-clockwise in x/y algebra. */
  pts: Vec2[];
  /** Default price per linear foot for estimates. */
  unitCost: number;
}

const P = (x: number, y: number): Vec2 => ({ x, y });

/** Points along an elliptical arc centred at c with radii rx, ry from angle a0 to a1 (radians). */
function arc(c: Vec2, rx: number, ry: number, a0: number, a1: number, steps: number): Vec2[] {
  const out: Vec2[] = [];
  for (let i = 0; i <= steps; i++) {
    const a = a0 + ((a1 - a0) * i) / steps;
    out.push(P(c.x + rx * Math.cos(a), c.y + ry * Math.sin(a)));
  }
  return out;
}

/**
 * An S-curve (cyma) from a to b: the half nearer `a` bulges away from the
 * wall/ceiling corner (convex), the half nearer `b` toward it (concave).
 */
function cyma(a: Vec2, b: Vec2, amp: number, steps: number): Vec2[] {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const L = Math.hypot(dx, dy);
  // Normal of the chord pointing toward the corner at the origin.
  let nx = -dy / L;
  let ny = dx / L;
  const mx = (a.x + b.x) / 2;
  const my = (a.y + b.y) / 2;
  if (nx * -mx + ny * -my < 0) {
    nx = -nx;
    ny = -ny;
  }
  const out: Vec2[] = [];
  for (let i = 0; i <= steps; i++) {
    const t = i / steps;
    const off = -amp * Math.sin(2 * Math.PI * t);
    out.push(P(a.x + dx * t + nx * off, a.y + dy * t + ny * off));
  }
  return out;
}

function ccw(pts: Vec2[]): Vec2[] {
  let a = 0;
  for (let i = 0; i < pts.length; i++) {
    const p = pts[i];
    const q = pts[(i + 1) % pts.length];
    a += p.x * q.y - q.x * p.y;
  }
  return a >= 0 ? pts : pts.slice().reverse();
}

function dedupe(pts: Vec2[]): Vec2[] {
  const out: Vec2[] = [];
  for (const p of pts) {
    const last = out[out.length - 1];
    if (!last || Math.hypot(last.x - p.x, last.y - p.y) > 1e-4) out.push(p);
  }
  if (out.length > 2 && Math.hypot(out[0].x - out[out.length - 1].x, out[0].y - out[out.length - 1].y) < 1e-4) out.pop();
  return out;
}

const FOLDER: Record<MoldingKind, string> = { base: 'Base Moldings', crown: 'Crown Moldings', chair: 'Chair Rails', board: 'Boards' };

const profile = (p: Omit<MoldingProfile, 'pts' | 'folder' | 'depth'> & { pts: Vec2[]; depth?: number; folder?: string }): MoldingProfile => {
  const pts = ccw(dedupe(p.pts));
  return { ...p, folder: p.folder ?? FOLDER[p.kind], depth: Math.max(...pts.map((q) => q.x)), pts };
};

/** A copy of a profile scaled uniformly (another size of the same shape). */
function scaledProfile(src: MoldingProfile, id: string, label: string, size: number, unitCost: number): MoldingProfile {
  const k = size / src.size;
  return profile({ id, kind: src.kind, label, size, unitCost, pts: src.pts.map((q) => P(q.x * k, q.y * k)) });
}

/** Flat stock: a board `thick` deep and `size` tall with a slightly eased top front edge. */
function board(id: string, label: string, size: number, thick: number, unitCost: number): MoldingProfile {
  return profile({
    id,
    kind: 'board',
    label,
    size,
    unitCost,
    pts: [P(0, 0), P(thick, 0), P(thick, size - 0.06), P(thick - 0.06, size), P(0, size)],
  });
}

const CORE_PROFILES: MoldingProfile[] = [
  // ------------------------------------------------------------- base
  profile({
    id: 'base-flat',
    kind: 'base',
    label: 'Flat 3 1/2"',
    size: 3.5,
    depth: 0.5,
    unitCost: 1.15,
    pts: [P(0, 0), P(0.5, 0), P(0.5, 3.28), ...arc(P(0.3, 3.28), 0.2, 0.22, 0, Math.PI / 2, 3), P(0, 3.5)],
  }),
  profile({
    id: 'base-colonial',
    kind: 'base',
    label: 'Colonial 5 1/4"',
    size: 5.25,
    depth: 0.625,
    unitCost: 1.85,
    pts: [
      P(0, 0),
      P(0.625, 0),
      P(0.625, 3.9),
      // quirk, then a cove and an ogee to the thin top edge
      P(0.56, 3.98),
      ...arc(P(0.56, 4.28), 0.12, 0.3, -Math.PI / 2, -Math.PI, 3).map((p) => P(p.x + 0.0, p.y)),
      ...cyma(P(0.44, 4.36), P(0.18, 5.2), 0.09, 6),
      P(0, 5.25),
    ],
  }),
  profile({
    id: 'base-craftsman',
    kind: 'base',
    label: 'Craftsman 7 1/4"',
    size: 7.25,
    depth: 1.0,
    unitCost: 3.1,
    pts: [
      P(0, 0),
      P(0.75, 0),
      P(0.75, 6.25),
      // cap: a small rounded ledge over the flat board
      P(0.98, 6.3),
      ...arc(P(0.92, 6.62), 0.08, 0.3, -Math.PI / 2, Math.PI / 2, 4),
      P(0.78, 6.98),
      ...arc(P(0.55, 6.98), 0.23, 0.27, 0, Math.PI / 2, 3),
      P(0, 7.25),
    ],
  }),
  // ------------------------------------------------------------- crown
  profile({
    id: 'crown-cove',
    kind: 'crown',
    label: 'Cove 3 1/2"',
    size: 3.5,
    depth: 3.0,
    unitCost: 1.6,
    pts: [
      P(0, -3.5),
      P(0.22, -3.5),
      P(0.25, -3.32),
      // concave quarter-ellipse toward the wall/ceiling corner
      ...arc(P(3.0, -3.32), 2.75, 3.08, Math.PI, Math.PI / 2, 10),
      P(3.0, -0.24),
      P(3.0, 0),
      P(0, 0),
    ],
  }),
  profile({
    id: 'crown-classic',
    kind: 'crown',
    label: 'Crown 5 1/4"',
    size: 5.25,
    depth: 4.0,
    unitCost: 2.75,
    pts: [
      P(0, -5.25),
      P(0.32, -5.25),
      ...arc(P(0.32, -5.07), 0.16, 0.18, -Math.PI / 2, 0, 3),
      P(0.5, -4.88),
      ...cyma(P(0.5, -4.88), P(3.72, -0.42), 0.42, 14),
      P(3.78, -0.36),
      P(4.0, -0.36),
      P(4.0, 0),
      P(0, 0),
    ],
  }),
  profile({
    id: 'crown-ornate',
    kind: 'crown',
    label: 'Ornate 7"',
    size: 7,
    depth: 5.25,
    unitCost: 4.5,
    pts: [
      P(0, -7),
      P(0.4, -7),
      // bead
      ...arc(P(0.4, -6.68), 0.32, 0.32, -Math.PI / 2, Math.PI / 2, 6),
      P(0.62, -6.28),
      // ovolo rising to a fillet
      ...arc(P(0.62, -4.5), 1.75, 1.78, -Math.PI / 2, -0.12, 7),
      P(2.45, -4.5),
      P(2.62, -4.38),
      P(2.62, -4.12),
      // large cove up to the ceiling fillet
      ...arc(P(5.0, -4.12), 2.38, 3.62, Math.PI, Math.PI / 2, 10),
      P(5.0, -0.5),
      P(5.25, -0.42),
      P(5.25, 0),
      P(0, 0),
    ],
  }),
  // ------------------------------------------------------------- chair rail
  profile({
    id: 'chair-rail',
    kind: 'chair',
    label: 'Chair Rail 2 1/2"',
    size: 2.5,
    depth: 1.0,
    unitCost: 1.9,
    pts: [
      P(0, 0),
      P(0.45, 0),
      ...arc(P(0.45, 0.42), 0.32, 0.42, -Math.PI / 2, 0, 3),
      P(0.82, 0.62),
      ...arc(P(0.82, 1.25), 0.18, 0.63, -Math.PI / 2, Math.PI / 2, 6),
      P(0.77, 1.88),
      ...arc(P(0.45, 2.1), 0.32, 0.4, 0, Math.PI / 2, 3),
      P(0, 2.5),
    ],
  }),
];

const core = (id: string): MoldingProfile => CORE_PROFILES.find((p) => p.id === id)!;

/** The Moldings library: the core profiles plus more sizes, shoe and cap moldings, picture rail and flat stock. */
export const PROFILES: MoldingProfile[] = [
  ...CORE_PROFILES,
  // ------------------------------------------------------------- base
  profile({
    id: 'base-ranch',
    kind: 'base',
    label: 'Ranch 3 1/4"',
    size: 3.25,
    unitCost: 1.25,
    pts: [P(0, 0), P(0.5625, 0), P(0.5625, 2.2), ...arc(P(0.1, 2.2), 0.4625, 1.05, 0, Math.PI / 2, 8), P(0, 3.25)],
  }),
  profile({
    id: 'base-square',
    kind: 'base',
    label: 'Square Edge 5 1/2"',
    size: 5.5,
    unitCost: 1.7,
    pts: [P(0, 0), P(0.75, 0), P(0.75, 5.375), ...arc(P(0.625, 5.375), 0.125, 0.125, 0, Math.PI / 2, 3), P(0, 5.5)],
  }),
  profile({
    id: 'base-shoe',
    kind: 'base',
    label: 'Base Shoe 3/4"',
    size: 0.75,
    unitCost: 0.65,
    pts: [P(0, 0), ...arc(P(0, 0), 0.5, 0.75, 0, Math.PI / 2, 8)],
  }),
  profile({
    id: 'base-cap',
    kind: 'base',
    label: 'Base Cap 1 1/8"',
    size: 1.125,
    unitCost: 0.95,
    pts: [P(0, 0), ...arc(P(0.3, 0.55), 0.3875, 0.55, -Math.PI / 2, Math.PI / 2, 10), P(0.15, 1.125), P(0, 1.125)],
  }),
  // ------------------------------------------------------------- crown
  scaledProfile(core('crown-classic'), 'crown-small', 'Crown 3 5/8"', 3.625, 2.1),
  scaledProfile(core('crown-classic'), 'crown-large', 'Crown 7 1/4"', 7.25, 3.6),
  scaledProfile(core('crown-cove'), 'bed-mold', 'Bed Mold 2 1/4"', 2.25, 1.2),
  // ------------------------------------------------------------- chair rail
  scaledProfile(core('chair-rail'), 'chair-colonial', 'Chair Rail 3"', 3, 2.3),
  profile({
    id: 'picture-rail',
    kind: 'chair',
    label: 'Picture Rail 1 3/4"',
    size: 1.75,
    unitCost: 1.6,
    pts: [P(0, 0), P(0.25, 0), ...arc(P(0.25, 0.875), 0.55, 0.875, -Math.PI / 2, Math.PI / 2, 10), P(0, 1.75)],
  }),
  profile({
    id: 'wainscot-cap',
    kind: 'chair',
    label: 'Wainscot Cap 1 1/4"',
    size: 1.25,
    unitCost: 1.4,
    pts: [P(0, 0), P(0.75, 0), ...arc(P(0.75, 0.625), 0.4, 0.625, -Math.PI / 2, Math.PI / 2, 8), P(0, 1.25)],
  }),
  // ------------------------------------------------------------- boards
  board('board-1x4', '1x4 Board 3 1/2"', 3.5, 0.75, 0.9),
  board('board-1x6', '1x6 Board 5 1/2"', 5.5, 0.75, 1.35),
  board('board-1x8', '1x8 Board 7 1/4"', 7.25, 0.75, 1.8),
];

const byId = new Map(PROFILES.map((p) => [p.id, p]));

export function profileById(id: string | undefined): MoldingProfile | undefined {
  return id ? byId.get(id) : undefined;
}

export function profilesOf(kind: MoldingKind): MoldingProfile[] {
  return PROFILES.filter((p) => p.kind === kind);
}

/** Library folders in order, with their profiles. */
export function profileFolders(): { folder: string; profiles: MoldingProfile[] }[] {
  const order = ['Base Moldings', 'Crown Moldings', 'Chair Rails', 'Boards'];
  return order.map((folder) => ({ folder, profiles: PROFILES.filter((p) => p.folder === folder) })).filter((f) => f.profiles.length);
}

/** Default profile per kind. */
export const DEFAULT_PROFILE: Record<MoldingKind, string> = { base: 'base-colonial', crown: 'crown-classic', chair: 'chair-rail', board: 'board-1x4' };

/**
 * A profile's outline sized for a molding: base, chair rail and board
 * profiles stretch vertically to `height` (same thickness), crown scales
 * uniformly to a `height` drop. `width` (optional) sets the projection.
 */
export function sizedOutline(p: MoldingProfile, height: number, width?: number): Vec2[] {
  const yk = height > 0 ? height / p.size : 1;
  let xk = p.kind === 'crown' ? yk : 1;
  if (width !== undefined && width > 0 && p.depth > 0) xk = width / p.depth;
  if (Math.abs(yk - 1) < 1e-9 && Math.abs(xk - 1) < 1e-9) return p.pts;
  return p.pts.map((q) => P(q.x * xk, q.y * yk));
}

/** Vertical extent [y0, y1] (relative to the reference: floor for base/chair, ceiling for crown) and projection of a sized profile. */
export function sizedExtent(p: MoldingProfile, height: number, width?: number): { y0: number; y1: number; depth: number } {
  const pts = sizedOutline(p, height, width);
  let y0 = Infinity;
  let y1 = -Infinity;
  let depth = 0;
  for (const q of pts) {
    y0 = Math.min(y0, q.y);
    y1 = Math.max(y1, q.y);
    depth = Math.max(depth, q.x);
  }
  return { y0, y1, depth };
}
