// Cabinet fronts: which doors, drawers, false fronts, panels and appliances
// sit on which face of a cabinet. Shared by the 3D model (which builds them),
// the plan symbol (open doors, closed fronts) and the Front/Sides/Back panel
// (the face item editor). Pure.
//
// A face runs along a footprint edge, seen from outside: x runs from 0 at the
// viewer's left to `length` at the right; y is the height above the cabinet's
// bottom (local inches).
//
// A cabinet's front is either automatic (laid out from its kind and options:
// drawers, doors, sinks...) or a custom list of face rows (CabinetProps.face)
// edited on the Front/Sides/Back panel. Blind portions (a front partly hidden
// by a cabinet butting into it at a corner [M p.667]) get a blank panel and
// the items are laid out on the rest.

import { dist, sub, type Vec2 } from '../../core/geometry';
import type { PlacedObject } from '../../core/model';
import { angledCut, cornerLeg, localFootprint, sinkLayout } from './shapes';
import {
  cornerTypeOf,
  doorCount,
  doorStyleOf,
  drawersOf,
  hasEditableFront,
  kindOf,
  propsOf,
  seatingOf,
  STD,
  toeHeightOf,
  type DoorStyle,
  type FaceItemType,
  type FaceRow,
  type PlanLike,
  type SideType,
} from './spec';

export type ItemKind = 'door' | 'drawer' | 'false' | 'panel' | 'oven' | 'apron' | 'opening' | 'appliance';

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
  /** Panels: a door-style end panel (Paneled sides) rather than a flat blank. */
  styled?: boolean;
  /** Custom fronts: the face row this item came from (for the face item editor). */
  row?: number;
  /** The item's own door or drawer style (custom fronts); else the cabinet's. */
  style?: DoorStyle;
}

export interface Face {
  /** Face ends in local plan coordinates, from the viewer's left (a) to right (b). */
  a: Vec2;
  b: Vec2;
  length: number;
  items: FrontItem[];
  /** Which side of the cabinet the face is on. */
  side?: 'front' | 'back' | 'left' | 'right';
}

/** Plan-dependent extras: how much of the front is hidden at each end by a cabinet butting into it. */
export interface FrontContext {
  blind?: { left: number; right: number };
  /** Exposed ends (for Auto Paneled sides). */
  exposure?: { left: boolean; right: boolean; back?: boolean };
}

/** Height of the toe kick (0 when there is none). */
export function toeOf(plan: PlanLike | undefined, o: PlacedObject): number {
  return toeHeightOf(plan, o);
}

/** Face along a counter-clockwise footprint edge a->b (outward on its right): seen from outside it runs b -> a. */
function faceOnEdge(a: Vec2, b: Vec2, items: FrontItem[]): Face {
  return { a: b, b: a, length: dist(a, b), items };
}

function doors(o: PlacedObject, plan: PlanLike | undefined, x0: number, x1: number, y0: number, y1: number, pull: 'top' | 'bottom', single?: 'left' | 'right'): FrontItem[] {
  const n = doorCount(o, x1 - x0, plan);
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
function baseFront(o: PlacedObject, plan: PlanLike | undefined, x0: number, x1: number, y0: number, y1: number, drawers: number, topKind: ItemKind = 'drawer'): FrontItem[] {
  const H = y1 - y0;
  const w = x1 - x0;
  if (drawers <= 0) return doors(o, plan, x0, x1, y0, y1, 'top');
  if (drawers === 1 || topKind !== 'drawer') {
    const dh = Math.min(6, H / 3);
    const out: FrontItem[] = [];
    if (topKind === 'drawer' && w >= 30 && doorCount(o, w, plan) === 2) {
      const m = (x0 + x1) / 2;
      out.push({ kind: 'drawer', x0, x1: m, y0: y1 - dh, y1 }, { kind: 'drawer', x0: m, x1, y0: y1 - dh, y1 });
    } else out.push({ kind: topKind, x0, x1, y0: y1 - dh, y1 });
    out.push(...doors(o, plan, x0, x1, y0, y1 - dh, 'top'));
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
  out.push(...doors(o, plan, x0, x1, y0, top, 'top'));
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

// ---------------------------------------------------------------------------
// Custom fronts (face rows)

/** Vertical extent of a cabinet's main front (below a sink apron / above a toe kick...). */
function frontSpan(plan: PlanLike | undefined, o: PlacedObject): [number, number] {
  const k = kindOf(o);
  const toe = toeOf(plan, o);
  if (k?.family === 'wall') return [0, o.height];
  return [toe, o.height];
}

/** Opening heights of face rows filling H (rows without a height share what is left; too-tall rows shrink). */
export function rowHeights(rows: FaceRow[], H: number): number[] {
  if (!rows.length) return [];
  const fixed = rows.map((r) => (r.h !== undefined && r.h > 0 ? r.h : null));
  let free = fixed.filter((x) => x === null).length;
  if (!free) {
    // Every row has a height: the last one takes up the difference.
    fixed[fixed.length - 1] = null;
    free = 1;
  }
  const used = fixed.reduce<number>((s, x) => s + (x ?? 0), 0);
  const left = H - used;
  if (left >= free * 1) return fixed.map((x) => x ?? left / free);
  // Not enough room: scale the fixed rows down, keeping 1" for each flexible row.
  const room = Math.max(0, H - free);
  const k = used > 0 ? room / used : 0;
  return fixed.map((x) => (x === null ? 1 : x * k));
}

function rowItems(o: PlacedObject, plan: PlanLike | undefined, row: FaceRow, x0: number, x1: number, y0: number, y1: number, index: number, pullAtBottom: boolean): FrontItem[] {
  const n = Math.max(1, Math.min(6, Math.round(row.n ?? 1)));
  const w = (x1 - x0) / n;
  const out: FrontItem[] = [];
  const pull = pullAtBottom ? 'bottom' : 'top';
  for (let i = 0; i < n; i++) {
    const a = x0 + i * w;
    const b = a + w;
    const kindOfType: Record<FaceItemType, ItemKind | null> = {
      drawer: 'drawer',
      'false-drawer': 'false',
      door: 'door',
      'door-left': 'door',
      'door-right': 'door',
      'double-door': 'door',
      opening: 'opening',
      blank: 'panel',
      appliance: 'appliance',
    };
    const kind = kindOfType[row.type];
    if (!kind) continue;
    if (row.type === 'door') {
      const single = n > 1 ? (i === 0 ? 'left' : i === n - 1 ? 'right' : row.hinge) : row.hinge;
      const auto = doors(o, plan, a, b, y0, y1, pull, single ?? undefined);
      out.push(...auto.map((it) => ({ ...it, row: index })));
    } else if (row.type === 'door-left' || row.type === 'door-right') {
      out.push({ kind: 'door', x0: a, x1: b, y0, y1, hinge: row.type === 'door-left' ? 'left' : 'right', pull, row: index });
    } else if (row.type === 'double-door') {
      const m = (a + b) / 2;
      out.push({ kind: 'door', x0: a, x1: m, y0, y1, hinge: 'left', pull, row: index }, { kind: 'door', x0: m, x1: b, y0, y1, hinge: 'right', pull, row: index });
    } else out.push({ kind, x0: a, x1: b, y0, y1, row: index });
  }
  if (row.style && row.style !== 'open') for (const it of out) if (it.kind === 'door' || it.kind === 'drawer' || it.kind === 'false') it.style = row.style;
  return out;
}

/** Front items of a list of face rows over [x0, x1] x [y0, y1]. */
export function rowsToItems(o: PlacedObject, plan: PlanLike | undefined, rows: FaceRow[], x0: number, x1: number, y0: number, y1: number): FrontItem[] {
  const hs = rowHeights(rows, y1 - y0);
  const out: FrontItem[] = [];
  let top = y1;
  const wall = kindOf(o)?.family === 'wall';
  rows.forEach((r, i) => {
    const h = hs[i];
    if (h > 0.05) out.push(...rowItems(o, plan, r, x0, x1, top - h, top, i, wall || top - h > 40));
    top -= h;
  });
  return out;
}

const ITEM_TO_ROW: Record<ItemKind, FaceItemType> = {
  door: 'door',
  drawer: 'drawer',
  false: 'false-drawer',
  panel: 'blank',
  oven: 'appliance',
  apron: 'blank',
  opening: 'opening',
  appliance: 'appliance',
};

/** Face rows equivalent to a list of front items (the automatic front, for the face item editor). */
export function itemsToRows(o: PlacedObject, plan: PlanLike | undefined, items: FrontItem[]): FaceRow[] {
  const bands = new Map<string, FrontItem[]>();
  for (const it of items) {
    const key = `${it.y1.toFixed(2)}|${it.y0.toFixed(2)}`;
    bands.set(key, [...(bands.get(key) ?? []), it]);
  }
  const sorted = [...bands.values()].sort((a, b) => b[0].y1 - a[0].y1);
  const rows: FaceRow[] = [];
  sorted.forEach((band, i) => {
    const first = band[0];
    const h = Math.round((first.y1 - first.y0) * 16) / 16;
    const last = i === sorted.length - 1;
    const doorsOnly = band.every((b) => b.kind === 'door');
    if (doorsOnly) {
      const w = band.reduce((s, b) => s + (b.x1 - b.x0), 0);
      const cells = band.length;
      // Auto doors in one opening, or several openings with their own doors.
      const auto = doorCount(o, w, plan);
      if (cells === auto) rows.push({ type: 'door', h: last ? undefined : h, hinge: cells === 1 ? band[0].hinge : undefined });
      else if (cells === 2) rows.push({ type: 'double-door', h: last ? undefined : h });
      else rows.push({ type: 'door', h: last ? undefined : h, n: Math.max(1, Math.round(cells / 2)) });
      return;
    }
    const type = ITEM_TO_ROW[first.kind];
    rows.push({ type, h: last ? undefined : h, n: band.length > 1 ? band.length : undefined });
  });
  return rows.length ? rows : [{ type: 'door' }];
}

/** The automatic front of a cabinet as face rows (what the face item editor starts from). */
export function autoRows(plan: PlanLike | undefined, o: PlacedObject): FaceRow[] {
  const auto: PlacedObject = { ...o, props: { ...(o.props ?? {}), face: undefined } };
  const face = cabinetFaces(plan, auto).find((f) => (f.side ?? 'front') === 'front');
  const apron = face?.items.find((i) => i.kind === 'apron');
  // A farmhouse apron (and the false fronts beside it) is not a row.
  return itemsToRows(o, plan, face?.items.filter((i) => !apron || i.y1 <= apron.y0 + 0.01) ?? []);
}

/** The face rows in effect: the custom ones, else the automatic ones. */
export function faceRowsOf(plan: PlanLike | undefined, o: PlacedObject): FaceRow[] {
  const own = propsOf(o).face;
  return own && own.length ? own : autoRows(plan, o);
}

// ---------------------------------------------------------------------------
// Blind fronts

/** Lay items out on the visible part of [x0, x1] and cover the hidden ends with blank panels. */
function blinded(items: (x0: number, x1: number) => FrontItem[], x0: number, x1: number, y0: number, y1: number, blind?: { left: number; right: number }): FrontItem[] {
  const L = Math.max(0, Math.min(blind?.left ?? 0, x1 - x0));
  const R = Math.max(0, Math.min(blind?.right ?? 0, x1 - x0 - L));
  const a = x0 + L;
  const b = x1 - R;
  const out: FrontItem[] = [];
  if (L > 0.05) out.push({ kind: 'panel', x0, x1: a, y0, y1 });
  if (b - a > 3) out.push(...items(a, b));
  else if (b - a > 0.05) out.push({ kind: 'panel', x0: a, x1: b, y0, y1 });
  if (R > 0.05) out.push({ kind: 'panel', x0: b, x1, y0, y1 });
  return out;
}

// ---------------------------------------------------------------------------
// Faces

/** The side type in effect for a side (Use Default: islands get finished backs). */
export function sideTypeOf(o: PlacedObject, side: 'left' | 'right' | 'back'): SideType {
  const s = propsOf(o).sides?.[side];
  return s && s !== 'default' ? s : 'default';
}

/** The faces of a cabinet with their front items. */
export function cabinetFaces(plan: PlanLike | undefined, o: PlacedObject, ctx: FrontContext = {}): Face[] {
  const faces = frontFaces(plan, o, ctx);
  const k = kindOf(o);
  if (!k || !hasEditableFront(k)) return faces;
  // Sides set to Match Front (peninsulas: doors on the back) or Paneled.
  const w = o.width;
  const d2 = o.depth / 2;
  const front = faces.find((f) => (f.side ?? 'front') === 'front');
  const backD = k.type === 'island' ? -d2 + seatingOf(o) : -d2;
  const extra: Face[] = [];
  const [y0, y1] = frontSpan(plan, o);
  for (const side of ['back', 'left', 'right'] as const) {
    const t = sideTypeOf(o, side);
    const exposed = side === 'back' ? ctx.exposure?.back ?? true : ctx.exposure?.[side] ?? true;
    const a: Vec2 = side === 'back' ? { x: w / 2, y: backD } : side === 'left' ? { x: -w / 2, y: backD } : { x: w / 2, y: d2 };
    const b: Vec2 = side === 'back' ? { x: -w / 2, y: backD } : side === 'left' ? { x: -w / 2, y: d2 } : { x: w / 2, y: backD };
    const L = dist(a, b);
    if (t === 'match-front' && front) {
      const scale = L / Math.max(1e-6, front.length);
      extra.push({ a, b, length: L, side, items: front.items.map((it) => ({ ...it, x0: it.x0 * scale, x1: it.x1 * scale })) });
    } else if (t === 'paneled' || (t === 'auto-paneled' && exposed)) {
      extra.push({ a, b, length: L, side, items: [{ kind: 'panel', x0: 0, x1: L, y0, y1, styled: true }] });
    }
  }
  return [...faces, ...extra];
}

/** Front faces from the kind (or the custom face rows). */
function frontFaces(plan: PlanLike | undefined, o: PlacedObject, ctx: FrontContext): Face[] {
  const k = kindOf(o);
  if (!k) return [];
  const style = doorStyleOf(plan, o);
  const w = o.width;
  const h = o.height;
  const d2 = o.depth / 2;
  const toe = toeOf(plan, o);
  const front = (items: FrontItem[]): Face => ({ a: { x: -w / 2, y: d2 }, b: { x: w / 2, y: d2 }, length: w, items, side: 'front' });
  const open = style === 'open';
  const custom = propsOf(o).face;
  const blind = ctx.blind;
  if (custom && custom.length && hasEditableFront(k)) {
    const [y0, y1] = frontSpan(plan, o);
    const items: FrontItem[] = [];
    let top = y1;
    const s = sinkLayout(o);
    if (s?.type === 'farmhouse' && s.bowls.length) {
      // A farmhouse apron keeps the top 9" of the front; the rows fill the rest below it.
      const b = s.bowls[0];
      const ax0 = w / 2 + b.cx - b.w / 2;
      const ax1 = w / 2 + b.cx + b.w / 2;
      top = h - 9;
      items.push({ kind: 'apron', x0: ax0, x1: ax1, y0: top, y1: h });
      if (ax0 > 0.5) items.push({ kind: 'false', x0: 0, x1: ax0, y0: top, y1: h });
      if (w - ax1 > 0.5) items.push({ kind: 'false', x0: ax1, x1: w, y0: top, y1: h });
    }
    items.push(...blinded((a, b) => rowsToItems(o, plan, custom, a, b, y0, top), 0, w, y0, top, blind));
    return [front(items)];
  }
  switch (k.type) {
    case 'base':
      return [front(open ? [] : blinded((a, b) => baseFront(o, plan, a, b, toe, h, drawersOf(o)), 0, w, toe, h, blind))];
    case 'drawer':
      return [front(blinded((a, b) => drawerStack(a, b, toe, h, Math.max(1, drawersOf(o))), 0, w, toe, h, blind))];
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
        items.push(...doors(o, plan, 0, w, toe, h - apronH, 'top'));
        return [front(items)];
      }
      return [front(open ? [] : blinded((a, b) => baseFront(o, plan, a, b, toe, h, 1, 'false'), 0, w, toe, h, blind))];
    }
    case 'corner': {
      if (cornerTypeOf(o) === 'blind') {
        const blindW = Math.min(cornerLeg(o), w - 9);
        const items: FrontItem[] = [{ kind: 'panel', x0: 0, x1: blindW, y0: toe, y1: h }];
        items.push(...baseFront(o, plan, blindW, w, toe, h, 1).map((it) => (it.kind === 'door' && doorCount(o, w - blindW, plan) === 1 ? { ...it, hinge: 'right' as const } : it)));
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
        face.side = 'front';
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
        if (L > 0.5 && c > 0) faces.push({ ...faceOnEdge(a, b, open ? [] : items), side: 'front' });
      });
      return faces;
    }
    case 'shelf-end':
    case 'shelf':
    case 'partition':
      return [];
    case 'filler': {
      // A filler is one blank front surface [M p.649].
      const y0 = k.family === 'wall' ? 0 : toe;
      return [front([{ kind: 'panel', x0: 0, x1: w, y0, y1: h }])];
    }
    case 'wall':
    case 'wall-glass':
    case 'wall-microwave':
      return [front(open ? [] : blinded((a, b) => doors(o, plan, a, b, 0, h, 'bottom'), 0, w, 0, h, blind))];
    case 'wall-open':
      return [];
    case 'wall-corner': {
      const fp = localFootprint(o);
      const i = fp.roles.indexOf('front');
      if (i < 0) return [];
      const a = fp.pts[i];
      const b = fp.pts[(i + 1) % fp.pts.length];
      const L = dist(a, b);
      return [{ ...faceOnEdge(a, b, open ? [] : doors(o, plan, 0, L, 0, h, 'bottom')), side: 'front' }];
    }
    case 'pantry':
    case 'linen': {
      if (open) return [front([])];
      const H = h - toe;
      if (k.type === 'linen') {
        const lowTop = toe + Math.min(30, H * 0.4);
        return [
          front([
            ...doors(o, plan, 0, w, toe, lowTop, 'top'),
            { kind: 'drawer', x0: 0, x1: w, y0: lowTop, y1: lowTop + 6 },
            ...doors(o, plan, 0, w, lowTop + 6, h, 'bottom'),
          ]),
        ];
      }
      const split = toe + Math.round(H * 0.56);
      return [front(blinded((a, b) => [...doors(o, plan, a, b, toe, split, 'top'), ...doors(o, plan, a, b, split, h, 'bottom')], 0, w, toe, h, blind))];
    }
    case 'oven': {
      const s = ovenSlots(toe, h);
      const items: FrontItem[] = [{ kind: 'drawer', x0: 0, x1: w, y0: s.drawer[0], y1: s.drawer[1] }];
      for (const [y0, y1] of s.ovens) items.push({ kind: 'oven', x0: 0, x1: w, y0, y1 });
      if (s.upper[1] - s.upper[0] > 4) items.push(...doors(o, plan, 0, w, s.upper[0], s.upper[1], 'bottom'));
      return [front(items)];
    }
    case 'fridge': {
      const p = fridgePanel(o);
      const bh = fridgeBridge(o);
      return [front(open ? [] : doors(o, plan, p, w - p, h - bh, h, 'bottom'))];
    }
    case 'vanity': {
      if (open) return [front([])];
      return [front(baseFront(o, plan, 0, w, toe, h, 1, 'false'))];
    }
    case 'vanity-double': {
      if (open) return [front([])];
      const bank = Math.min(18, Math.max(12, w * 0.22));
      const side = (w - bank) / 2;
      return [
        front([
          ...baseFront(o, plan, 0, side, toe, h, 1, 'false'),
          ...drawerStack(side, side + bank, toe, h, 3),
          ...baseFront(o, plan, side + bank, w, toe, h, 1, 'false'),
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
        for (let i = 0; i < n; i++) items.push(...baseFront(o, plan, x0 + i * mw, x0 + (i + 1) * mw, toe, h, drawersOf(o)));
      };
      if (fixture === 'sink' || fixture === 'cooktop') {
        const cw = Math.min(36, w);
        const c0 = (w - cw) / 2;
        if (c0 > 1) modules(0, c0);
        if (fixture === 'sink') items.push(...baseFront(o, plan, c0, c0 + cw, toe, h, 1, 'false'));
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
