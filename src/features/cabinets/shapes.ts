// Cabinet outlines in plan: box footprints (for symbols, snapping and
// neighbour tests), countertop footprints with edge roles (for countertop
// runs), and sink / cooktop layouts shared by the 2D symbols, the countertop
// holes and the 3D models. Pure geometry.
//
// Local coordinates (as for every library object): x runs across the width
// (-w/2..w/2), y across the depth with the back at -d/2 and the front at +d/2.

import { frame } from '../../core/drawing';
import { polygonArea, type Vec2 } from '../../core/geometry';
import type { PlacedObject } from '../../core/model';
import { cornerTypeOf, kindOf, seatingOf, sinkOf, vanitySinkOf, type SinkType, type VanitySink } from './spec';

/** How an edge of a countertop footprint behaves: front edges always overhang; back and side edges only when exposed; cut edges never. */
export type EdgeRole = 'front' | 'back' | 'side' | 'cut';

export interface TaggedPoly {
  pts: Vec2[];
  /** Role of edge pts[i] -> pts[i+1]. */
  roles: EdgeRole[];
}

const V = (x: number, y: number): Vec2 => ({ x, y });

/** Leg depth of corner cabinets (the depth of the runs they join). */
export function cornerLeg(o: PlacedObject): number {
  const k = kindOf(o);
  if (k?.type === 'wall-corner') return Math.min(12, o.width / 2, o.depth / 2);
  return Math.min(24, o.width - 6, o.depth - 6);
}

/** Inset of the angled face of an angled end cabinet (45°). */
export function angledCut(o: PlacedObject): number {
  return Math.max(1, Math.min(o.width, o.depth - 3));
}

/** Points of the quarter-ellipse front of an open shelf (radius) end, from the back-right corner round to the front-left corner. */
export function radiusArc(o: PlacedObject, inset = 0, segments = 10): Vec2[] {
  const w = o.width;
  const d = o.depth;
  const cx = -w / 2;
  const cy = -d / 2;
  const rx = Math.max(0.5, w - inset);
  const ry = Math.max(0.5, d - inset);
  const out: Vec2[] = [];
  for (let i = 0; i <= segments; i++) {
    const t = (i / segments) * (Math.PI / 2);
    out.push(V(cx + rx * Math.cos(t), cy + ry * Math.sin(t)));
  }
  return out;
}

/** The cabinet box footprint in local coordinates with edge roles (counter-clockwise in x/y algebra). */
export function localFootprint(o: PlacedObject): TaggedPoly {
  const k = kindOf(o);
  const w = o.width / 2;
  const d = o.depth / 2;
  const rect: TaggedPoly = { pts: [V(-w, -d), V(w, -d), V(w, d), V(-w, d)], roles: ['back', 'side', 'front', 'side'] };
  if (!k) return rect;
  switch (k.type) {
    case 'corner': {
      if (cornerTypeOf(o) === 'blind') return rect;
      const L = cornerLeg(o);
      return {
        pts: [V(-w, -d), V(w, -d), V(w, -d + L), V(-w + L, -d + L), V(-w + L, d), V(-w, d)],
        roles: ['back', 'side', 'front', 'front', 'side', 'back'],
      };
    }
    case 'wall-corner': {
      const L = cornerLeg(o);
      return {
        pts: [V(-w, -d), V(w, -d), V(w, -d + L), V(-w + L, d), V(-w, d)],
        roles: ['back', 'side', 'front', 'side', 'back'],
      };
    }
    case 'end': {
      const c = angledCut(o);
      const pts = [V(-w, -d), V(w, -d), V(w, d - c), V(w - c, d)];
      const roles: EdgeRole[] = ['back', 'side', 'front'];
      if (o.width - c > 0.01) {
        pts.push(V(-w, d));
        roles.push('front');
      }
      roles.push('side');
      return { pts, roles };
    }
    case 'shelf-end': {
      const arc = radiusArc(o);
      const pts = [V(-w, -d), ...arc];
      const roles: EdgeRole[] = ['back', ...arc.slice(1).map(() => 'front' as const), 'side'];
      return { pts, roles };
    }
    default:
      return rect;
  }
}

/** The countertop footprint in local coordinates (the box footprint, notched for a farmhouse sink). */
export function localCounterFootprint(o: PlacedObject): TaggedPoly {
  const base = localFootprint(o);
  const sink = sinkLayout(o);
  if (!sink || sink.type !== 'farmhouse' || !sink.bowls.length) return base;
  const b = sink.bowls[0];
  const w = o.width / 2;
  const d = o.depth / 2;
  const x0 = b.cx - b.w / 2;
  const x1 = b.cx + b.w / 2;
  const y0 = b.cy - b.l / 2;
  return {
    pts: [V(-w, -d), V(w, -d), V(w, d), V(x1, d), V(x1, y0), V(x0, y0), V(x0, d), V(-w, d)],
    roles: ['back', 'side', 'front', 'cut', 'cut', 'cut', 'front', 'side'],
  };
}

/** Map a local tagged polygon to plan coordinates, keeping it counter-clockwise (x/y algebra). */
export function toPlan(o: PlacedObject, poly: TaggedPoly): TaggedPoly {
  const f = frame({ x: o.x, y: o.y }, o.rotation, !!o.mirrored);
  const pts = poly.pts.map(f);
  if (polygonArea(pts) >= 0) return { pts, roles: [...poly.roles] };
  // Mirroring reversed the winding: reverse points and remap edge roles.
  const n = pts.length;
  const rp = [...pts].reverse();
  const roles: EdgeRole[] = [];
  for (let i = 0; i < n; i++) {
    // Reversed edge i runs rp[i] -> rp[i+1] = pts[n-1-i] -> pts[n-2-i], i.e. original edge n-2-i.
    roles.push(poly.roles[(((n - 2 - i) % n) + n) % n]);
  }
  return { pts: rp, roles };
}

export function planFootprint(o: PlacedObject): TaggedPoly {
  return toPlan(o, localFootprint(o));
}

export function planCounterFootprint(o: PlacedObject): TaggedPoly {
  return toPlan(o, localCounterFootprint(o));
}

// ---------------------------------------------------------------------------
// Sinks and cooktops

export interface Bowl {
  /** Centre in local plan coordinates. */
  cx: number;
  cy: number;
  /** Size across the width (x) and front-to-back (y). */
  w: number;
  l: number;
  /** Corner radius; ovals ignore it. */
  r: number;
  oval: boolean;
  /** Depth of the bowl below the counter top. */
  depth: number;
}

export interface SinkLayout {
  kind: 'kitchen' | 'vanity';
  type: SinkType | VanitySink;
  bowls: Bowl[];
  /** Faucet position (local), or null. */
  faucets: Vec2[];
}

/** Sink bowls and faucets of a cabinet, or null if it has none. */
export function sinkLayout(o: PlacedObject): SinkLayout | null {
  const k = kindOf(o);
  if (!k) return null;
  const d = o.depth / 2;
  const w = o.width;
  const faucetOn = (o.props as { faucet?: boolean } | undefined)?.faucet !== false;
  if (k.type === 'sink' || k.type === 'island') {
    const type = sinkOf(o);
    if (type === 'none') return null;
    // Islands: the cabinet box is the front part; the seating overhang is behind it.
    const boxBack = k.type === 'island' ? -d + seatingOf(o) : -d;
    const front = d;
    const boxDepth = front - boxBack;
    const bowls: Bowl[] = [];
    if (type === 'farmhouse') {
      const bw = Math.max(8, Math.min(w - 4, 33));
      const l = Math.min(19, boxDepth - 4);
      bowls.push({ cx: 0, cy: front - l / 2, w: bw, l, r: 1, oval: false, depth: 10 });
    } else if (type === 'double') {
      const total = Math.max(14, Math.min(w - 6, 33));
      const each = (total - 2) / 2;
      const l = Math.min(16, boxDepth - 8);
      for (const s of [-1, 1]) bowls.push({ cx: s * (each / 2 + 1), cy: front - 3 - l / 2, w: each, l, r: 1.5, oval: false, depth: 9 });
    } else {
      const bw = Math.max(8, Math.min(w - 6, type === 'undermount' ? 30 : 30));
      const l = Math.min(16, boxDepth - 8);
      bowls.push({ cx: 0, cy: front - 3 - l / 2, w: bw, l, r: type === 'undermount' ? 1 : 1.5, oval: false, depth: 9 });
    }
    const back = Math.min(...bowls.map((b) => b.cy - b.l / 2));
    const fy = Math.max(boxBack + 1.5, back - 2.5);
    return { kind: 'kitchen', type, bowls, faucets: faucetOn ? [V(0, fy)] : [] };
  }
  if (k.family === 'vanity') {
    const type = vanitySinkOf(o);
    if (type === 'none') return null;
    const centers = k.type === 'vanity-double' ? [-(w / 4 + 1), w / 4 + 1] : [0];
    const room = k.type === 'vanity-double' ? w / 2 - 4 : w - 6;
    const bowls: Bowl[] = [];
    const faucets: Vec2[] = [];
    for (const cx of centers) {
      if (type === 'vessel') {
        const r = Math.min(8, room / 2);
        const cy = d - 4 - r;
        bowls.push({ cx, cy, w: r * 2, l: r * 2, r, oval: true, depth: 5.5 });
        faucets.push(V(cx, cy - r - 2));
      } else {
        const bw = Math.max(8, Math.min(type === 'integrated' ? 18 : 17, room));
        const l = Math.min(type === 'integrated' ? 13 : 14, o.depth - 7);
        const cy = d - 3 - l / 2;
        bowls.push({ cx, cy, w: bw, l, r: 3, oval: type !== 'integrated', depth: 6 });
        faucets.push(V(cx, Math.max(-d + 1.5, cy - l / 2 - 2.25)));
      }
    }
    return { kind: 'vanity', type, bowls, faucets: faucetOn ? faucets : [] };
  }
  return null;
}

/** Cooktop rectangle (local) of an island with a cooktop. */
export function cooktopRect(o: PlacedObject): { cx: number; cy: number; w: number; l: number } | null {
  const k = kindOf(o);
  if (k?.type !== 'island' || (o.props as { fixture?: string } | undefined)?.fixture !== 'cooktop') return null;
  const boxBack = -o.depth / 2 + seatingOf(o);
  const front = o.depth / 2;
  const w = Math.min(30, o.width - 8);
  const l = Math.min(21, front - boxBack - 2);
  return { cx: 0, cy: (boxBack + front) / 2, w, l };
}

/** Outline of a bowl (local), as a closed polygon. */
export function bowlOutline(b: Bowl, grow = 0, segments = 24): Vec2[] {
  const hw = b.w / 2 + grow;
  const hl = b.l / 2 + grow;
  const out: Vec2[] = [];
  if (b.oval) {
    for (let i = 0; i < segments; i++) {
      const t = (i / segments) * Math.PI * 2;
      out.push(V(b.cx + hw * Math.cos(t), b.cy + hl * Math.sin(t)));
    }
    return out;
  }
  const r = Math.max(0, Math.min(b.r + grow, hw - 0.01, hl - 0.01));
  const corners: [number, number, number][] = [
    [b.cx + hw - r, b.cy - hl + r, -Math.PI / 2],
    [b.cx + hw - r, b.cy + hl - r, 0],
    [b.cx - hw + r, b.cy + hl - r, Math.PI / 2],
    [b.cx - hw + r, b.cy - hl + r, Math.PI],
  ];
  const steps = r > 0.05 ? 4 : 1;
  for (const [cx, cy, a0] of corners) {
    for (let i = 0; i < steps; i++) {
      const a = a0 + (i / Math.max(1, steps - 1)) * (Math.PI / 2);
      out.push(V(cx + r * Math.cos(a), cy + r * Math.sin(a)));
    }
  }
  return out;
}

/** Holes a cabinet cuts in its countertop (plan coordinates). */
export function counterHoles(o: PlacedObject): Vec2[][] {
  const s = sinkLayout(o);
  if (!s) return [];
  if (s.type === 'farmhouse' || s.type === 'vessel') return [];
  const f = frame({ x: o.x, y: o.y }, o.rotation, !!o.mirrored);
  const grow = s.type === 'single' || s.type === 'double' ? 0.25 : 0;
  return s.bowls.map((b) => bowlOutline(b, grow).map(f));
}
