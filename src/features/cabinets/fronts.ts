// Cabinet fronts: which doors, drawers, false fronts, panels and appliances
// sit on which face of a cabinet. Shared by the 3D model (which builds them)
// and the plan symbol (door swing hints). Pure.
//
// A face runs along a footprint edge, seen from outside: x runs from 0 at the
// viewer's left to `length` at the right; y is the height above the cabinet's
// bottom (local inches).

import { dist, sub, type Vec2 } from '../../core/geometry';
import type { PlacedObject } from '../../core/model';
import { angledCut, cornerLeg, localFootprint, sinkLayout } from './shapes';
import {
  cornerTypeOf,
  doorCount,
  doorStyleOf,
  drawersOf,
  hasToeKick,
  kindOf,
  propsOf,
  seatingOf,
  STD,
  type PlanLike,
} from './spec';

export type ItemKind = 'door' | 'drawer' | 'false' | 'panel' | 'oven' | 'apron';

export interface FrontItem {
  kind: ItemKind;
  x0: number;
  x1: number;
  y0: number;
  y1: number;
  /** Doors: hinge side as seen from the front. */
  hinge?: 'left' | 'right';
  /** Doors: where the pull goes vertically. */
  pull?: 'top' | 'bottom';
}

export interface Face {
  /** Face ends in local plan coordinates, from the viewer's left (a) to right (b). */
  a: Vec2;
  b: Vec2;
  length: number;
  items: FrontItem[];
}

/** Height of the toe kick (0 when there is none). */
export function toeOf(plan: PlanLike | undefined, o: PlacedObject): number {
  return hasToeKick(plan, o) ? STD.toeHeight : 0;
}

/** Face along a counter-clockwise footprint edge a->b (outward on its right): seen from outside it runs b -> a. */
function faceOnEdge(a: Vec2, b: Vec2, items: FrontItem[]): Face {
  return { a: b, b: a, length: dist(a, b), items };
}

function doors(o: PlacedObject, x0: number, x1: number, y0: number, y1: number, pull: 'top' | 'bottom', single?: 'left' | 'right'): FrontItem[] {
  const n = doorCount(o, x1 - x0);
  if (n === 1) {
    const hinge = single ?? propsOf(o).hinge ?? 'right';
    return [{ kind: 'door', x0, x1, y0, y1, hinge, pull }];
  }
  const m = (x0 + x1) / 2;
  return [
    { kind: 'door', x0, x1: m, y0, y1, hinge: 'left', pull },
    { kind: 'door', x0: m, x1, y0, y1, hinge: 'right', pull },
  ];
}

/** Drawer heights from the top for a drawer bank of n drawers filling height H. */
export function drawerHeights(n: number, H: number): number[] {
  if (n <= 0) return [];
  if (n === 1) return [H];
  const top = Math.min(6.5, H / n);
  if (n === 2) return [H / 2, H / 2];
  if (n === 3) {
    const mid = Math.min(11, (H - top) / 2);
    return [top, mid, H - top - mid];
  }
  const rest = H - top;
  const a = rest * 0.28;
  const b = rest * 0.33;
  return [top, a, b, rest - a - b];
}

/** A stack of drawers from the top of [y0, y1]. */
function drawerStack(x0: number, x1: number, y0: number, y1: number, n: number): FrontItem[] {
  const hs = drawerHeights(n, y1 - y0);
  const out: FrontItem[] = [];
  let top = y1;
  for (const h of hs) {
    out.push({ kind: 'drawer', x0, x1, y0: top - h, y1: top });
    top -= h;
  }
  return out;
}

/** Standard base-cabinet front: top drawer(s) then doors, or a drawer bank. */
function baseFront(o: PlacedObject, x0: number, x1: number, y0: number, y1: number, drawers: number, topKind: ItemKind = 'drawer'): FrontItem[] {
  const H = y1 - y0;
  const w = x1 - x0;
  if (drawers <= 0) return doors(o, x0, x1, y0, y1, 'top');
  if (drawers === 1 || topKind !== 'drawer') {
    const dh = Math.min(6, H / 3);
    const out: FrontItem[] = [];
    if (topKind === 'drawer' && w >= 30 && doorCount(o, w) === 2) {
      const m = (x0 + x1) / 2;
      out.push({ kind: 'drawer', x0, x1: m, y0: y1 - dh, y1 }, { kind: 'drawer', x0: m, x1, y0: y1 - dh, y1 });
    } else out.push({ kind: topKind, x0, x1, y0: y1 - dh, y1 });
    out.push(...doors(o, x0, x1, y0, y1 - dh, 'top'));
    return out;
  }
  // Several drawers: a full drawer bank when the space below would be too small for doors.
  const stackH = Math.min(H, drawers * 6.5);
  if (H - stackH < 12) return drawerStack(x0, x1, y0, y1, drawers);
  const out: FrontItem[] = [];
  let top = y1;
  for (let i = 0; i < drawers; i++) {
    out.push({ kind: 'drawer', x0, x1, y0: top - 6.5, y1: top });
    top -= 6.5;
  }
  out.push(...doors(o, x0, x1, y0, top, 'top'));
  return out;
}

/** Appliance (oven) heights for a tall oven cabinet. */
export function ovenSlots(y0: number, y1: number): { drawer: [number, number]; ovens: [number, number][]; upper: [number, number] } {
  const H = y1 - y0;
  const drawer = Math.min(10, H * 0.12);
  const oven = Math.max(12, Math.min(28.5, (H - drawer - 12) / 2));
  const o1: [number, number] = [y0 + drawer, y0 + drawer + oven];
  const o2: [number, number] = [o1[1], o1[1] + oven];
  return { drawer: [y0, y0 + drawer], ovens: [o1, o2], upper: [o2[1], y1] };
}

/** Bridge cabinet height above a refrigerator. */
export function fridgeBridge(o: PlacedObject): number {
  return Math.max(12, Math.min(18, o.height - 66));
}

/** Panel thickness of a refrigerator surround. */
export function fridgePanel(o: PlacedObject): number {
  const p = (o.props as { panel?: number } | undefined)?.panel ?? 1.5;
  return Math.max(0.5, Math.min(3, p, o.width / 4));
}

/** The faces of a cabinet with their front items. */
export function cabinetFaces(plan: PlanLike | undefined, o: PlacedObject): Face[] {
  const k = kindOf(o);
  if (!k) return [];
  const style = doorStyleOf(plan, o);
  const w = o.width;
  const h = o.height;
  const d2 = o.depth / 2;
  const toe = toeOf(plan, o);
  const front = (items: FrontItem[]): Face => ({ a: { x: -w / 2, y: d2 }, b: { x: w / 2, y: d2 }, length: w, items });
  const open = style === 'open';
  switch (k.type) {
    case 'base':
      return [front(open ? [] : baseFront(o, 0, w, toe, h, drawersOf(o)))];
    case 'drawer':
      return [front(drawerStack(0, w, toe, h, Math.max(1, drawersOf(o))))];
    case 'sink': {
      const s = sinkLayout(o);
      if (s?.type === 'farmhouse' && s.bowls.length) {
        const b = s.bowls[0];
        const ax0 = w / 2 + b.cx - b.w / 2;
        const ax1 = w / 2 + b.cx + b.w / 2;
        const apronH = 9;
        const items: FrontItem[] = [{ kind: 'apron', x0: ax0, x1: ax1, y0: h - apronH, y1: h }];
        if (ax0 > 0.5) items.push({ kind: 'false', x0: 0, x1: ax0, y0: h - apronH, y1: h });
        if (w - ax1 > 0.5) items.push({ kind: 'false', x0: ax1, x1: w, y0: h - apronH, y1: h });
        items.push(...doors(o, 0, w, toe, h - apronH, 'top'));
        return [front(items)];
      }
      return [front(open ? [] : baseFront(o, 0, w, toe, h, 1, 'false'))];
    }
    case 'corner': {
      if (cornerTypeOf(o) === 'blind') {
        const blind = Math.min(cornerLeg(o), w - 9);
        const items: FrontItem[] = [{ kind: 'panel', x0: 0, x1: blind, y0: toe, y1: h }];
        items.push(...baseFront(o, blind, w, toe, h, 1).map((it) => (it.kind === 'door' && doorCount(o, w - blind) === 1 ? { ...it, hinge: 'right' as const } : it)));
        return [front(items)];
      }
      const fp = localFootprint(o);
      const faces: Face[] = [];
      fp.roles.forEach((r, i) => {
        if (r !== 'front') return;
        const a = fp.pts[i];
        const b = fp.pts[(i + 1) % fp.pts.length];
        const L = dist(a, b);
        // Bifold lazy-susan doors: hinged at the outer ends, meeting in the inside corner.
        const face = faceOnEdge(a, b, []);
        const inner = { x: -w / 2 + cornerLeg(o), y: -o.depth / 2 + cornerLeg(o) };
        const hingeAtLeft = dist(face.b, inner) < dist(face.a, inner);
        face.items = [{ kind: 'door', x0: 0, x1: L, y0: toe, y1: h, hinge: hingeAtLeft ? 'left' : 'right', pull: 'top' }];
        faces.push(face);
      });
      return faces;
    }
    case 'end': {
      const fp = localFootprint(o);
      const faces: Face[] = [];
      const c = angledCut(o);
      fp.roles.forEach((r, i) => {
        if (r !== 'front') return;
        const a = fp.pts[i];
        const b = fp.pts[(i + 1) % fp.pts.length];
        const L = dist(a, b);
        const angled = Math.abs(sub(b, a).x) > 0.01 && Math.abs(sub(b, a).y) > 0.01;
        // Where the angled face meets the attached side at 45°, start the door a door-thickness in so it stays inside.
        const start = o.width - c > 0.01 ? 0 : STD.doorT;
        const items: FrontItem[] = angled
          ? [{ kind: 'door', x0: start, x1: L, y0: toe, y1: h, hinge: 'left', pull: 'top' }]
          : [{ kind: 'panel', x0: 0, x1: L, y0: toe, y1: h }];
        if (L > 0.5 && c > 0) faces.push(faceOnEdge(a, b, open ? [] : items));
      });
      return faces;
    }
    case 'shelf-end':
      return [];
    case 'wall':
    case 'wall-glass':
    case 'wall-microwave':
      return [front(open ? [] : doors(o, 0, w, 0, h, 'bottom'))];
    case 'wall-open':
      return [];
    case 'wall-corner': {
      const fp = localFootprint(o);
      const i = fp.roles.indexOf('front');
      if (i < 0) return [];
      const a = fp.pts[i];
      const b = fp.pts[(i + 1) % fp.pts.length];
      const L = dist(a, b);
      return [faceOnEdge(a, b, open ? [] : doors(o, 0, L, 0, h, 'bottom'))];
    }
    case 'pantry':
    case 'linen': {
      if (open) return [front([])];
      const H = h - toe;
      if (k.type === 'linen') {
        const lowTop = toe + Math.min(30, H * 0.4);
        return [
          front([
            ...doors(o, 0, w, toe, lowTop, 'top'),
            { kind: 'drawer', x0: 0, x1: w, y0: lowTop, y1: lowTop + 6 },
            ...doors(o, 0, w, lowTop + 6, h, 'bottom'),
          ]),
        ];
      }
      const split = toe + Math.round(H * 0.56);
      return [front([...doors(o, 0, w, toe, split, 'top'), ...doors(o, 0, w, split, h, 'bottom')])];
    }
    case 'oven': {
      const s = ovenSlots(toe, h);
      const items: FrontItem[] = [{ kind: 'drawer', x0: 0, x1: w, y0: s.drawer[0], y1: s.drawer[1] }];
      for (const [y0, y1] of s.ovens) items.push({ kind: 'oven', x0: 0, x1: w, y0, y1 });
      if (s.upper[1] - s.upper[0] > 4) items.push(...doors(o, 0, w, s.upper[0], s.upper[1], 'bottom'));
      return [front(items)];
    }
    case 'fridge': {
      const p = fridgePanel(o);
      const bh = fridgeBridge(o);
      return [front(open ? [] : doors(o, p, w - p, h - bh, h, 'bottom'))];
    }
    case 'vanity': {
      if (open) return [front([])];
      return [front(baseFront(o, 0, w, toe, h, 1, 'false'))];
    }
    case 'vanity-double': {
      if (open) return [front([])];
      const bank = Math.min(18, Math.max(12, w * 0.22));
      const side = (w - bank) / 2;
      return [
        front([
          ...baseFront(o, 0, side, toe, h, 1, 'false'),
          ...drawerStack(side, side + bank, toe, h, 3),
          ...baseFront(o, side + bank, w, toe, h, 1, 'false'),
        ]),
      ];
    }
    case 'island': {
      if (open) return [front([])];
      const items: FrontItem[] = [];
      const fixture = (o.props as { fixture?: string } | undefined)?.fixture ?? 'none';
      // Modules of at most 36": a sink or cooktop module in the middle, ordinary modules either side.
      const modules = (x0: number, x1: number): void => {
        const n = Math.max(1, Math.ceil((x1 - x0) / 36 - 1e-6));
        const mw = (x1 - x0) / n;
        for (let i = 0; i < n; i++) items.push(...baseFront(o, x0 + i * mw, x0 + (i + 1) * mw, toe, h, drawersOf(o)));
      };
      if (fixture === 'sink' || fixture === 'cooktop') {
        const cw = Math.min(36, w);
        const c0 = (w - cw) / 2;
        if (c0 > 1) modules(0, c0);
        if (fixture === 'sink') items.push(...baseFront(o, c0, c0 + cw, toe, h, 1, 'false'));
        else items.push(...drawerStack(c0, c0 + cw, toe, h, 3));
        if (c0 > 1) modules(c0 + cw, w);
      } else modules(0, w);
      return [front(items)];
    }
  }
  return [];
}

/** Depth of an island's cabinet box (its depth minus the seating overhang). */
export function islandBoxDepth(o: PlacedObject): number {
  return o.depth - seatingOf(o);
}
