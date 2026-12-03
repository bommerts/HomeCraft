// Chief Architect edit handles (X18 Reference Manual, "Edit Handles"):
// - Move: a square at the centre of the object, wall or group; 4-arrow pointer.
// - Resize/Reshape: squares on edges and corners; 2-headed arrow pointer,
//   turned to the direction the handle works in. Not shown for multi-selections.
// - Rotate: a triangle by the object's front; circular-arrow pointer.
// - Line-based objects (walls): end handles + a middle handle that moves the
//   line perpendicular to itself, with "S" / "E" start and end indicators.
// - Special handles (a door's Change Swing/Hinge handle) use the Secondary
//   Handle Fill.
// Handles do not scale with zoom and hide when they would stack.
//
// Feature entity types supply their own handles (registerEntityType); this
// module adds what Chief shows on top of them (the centre move handle, the
// handles of doors and windows) and decides the pointer shapes. The pure
// helpers are unit-tested.

import type { App } from './app';
import type { EntityRef } from './drawing';
import { add, dist, dot, norm, perp, scale, sub, teePoints, v, type Vec2 } from './geometry';
import { clampOpening, isNonHistoryKey, wallDir, wallLength, type PlanData } from './model';
import { entityTypes, type DragSession, type Handle } from './registry';

/** A handle as the editor draws it: Chief's role decides its shape and pointer. */
export interface PlanHandle extends Handle {
  /** Special handle drawn with the Secondary Handle Fill. */
  secondary?: boolean;
}

export type HandleProvider = (app: App, id: string) => PlanHandle[];

/** Extra handles per entity type, added to the type's own handles when it is the only selection. */
export const handleProviders = new Map<string, HandleProvider>();

// ---------------------------------------------------------------------------
// Pure helpers

/** The resize pointer for a handle that works along screen direction (dx, dy). */
export function resizeCursor(dx: number, dy: number): 'ew-resize' | 'ns-resize' | 'nwse-resize' | 'nesw-resize' {
  if (Math.hypot(dx, dy) < 1e-9) return 'ew-resize';
  // Angle folded to 0..180 (a 2-headed arrow points both ways), y down.
  let a = (Math.atan2(dy, dx) * 180) / Math.PI;
  if (a < 0) a += 180;
  if (a >= 180) a -= 180;
  if (a < 22.5 || a >= 157.5) return 'ew-resize';
  if (a < 67.5) return 'nwse-resize';
  if (a < 112.5) return 'ns-resize';
  return 'nesw-resize';
}

/** Draw/keep priority: rotate handles always show; then move, special, resize. */
export function handlePriority(h: Pick<PlanHandle, 'kind' | 'secondary'>): number {
  if (h.kind === 'rotate') return 0;
  if (h.kind === 'move') return 1;
  if (h.secondary) return 2;
  if (h.kind === 'corner') return 3;
  return 4;
}

/**
 * Handles that would stack on screen are hidden (Chief): walking the handles
 * in priority order, a handle closer than `px` to one already kept is dropped.
 * Returns the kept handles in their original order.
 */
export function hideStacked<T extends Pick<PlanHandle, 'kind' | 'secondary'>>(items: { h: T; s: Vec2 }[], px: number): { h: T; s: Vec2 }[] {
  const order = items.map((it, i) => ({ it, i })).sort((a, b) => handlePriority(a.it.h) - handlePriority(b.it.h) || a.i - b.i);
  const kept: { it: { h: T; s: Vec2 }; i: number }[] = [];
  for (const o of order) {
    // Rotate handles always show and never hide the others (they sit outside the object).
    if (o.it.h.kind !== 'rotate' && kept.some((k) => k.it.h.kind !== 'rotate' && dist(k.it.s, o.it.s) < px)) continue;
    kept.push(o);
  }
  return kept.sort((a, b) => a.i - b.i).map((k) => k.it);
}

/**
 * Resize an opening by dragging one end along its wall: the other end stays.
 * `s` is the dragged end's distance from wall end a; `fixed` the other end's.
 * Keeps at least `minWidth`, stays inside [lo, hi] (the wall less its end
 * margins and the neighbouring openings). Returns the new centre offset and width.
 */
export function resizeSpan(fixed: number, s: number, lo: number, hi: number, minWidth = 12): { offset: number; width: number } {
  const dir = s >= fixed ? 1 : -1;
  const avail = Math.max(0, dir > 0 ? hi - fixed : fixed - lo);
  const minW = Math.min(minWidth, avail);
  let end = Math.round(s);
  if (dir > 0) end = Math.min(hi, Math.max(fixed + minW, end));
  else end = Math.max(lo, Math.min(fixed - minW, end));
  const width = Math.max(minW, Math.abs(end - fixed));
  return { offset: (end + fixed) / 2, width };
}

/** Chief's Change Swing/Hinge handle: hinge at the end and swing to the side the pointer is on. */
export function swingFromPoint(u: Vec2, n: Vec2, center: Vec2, p: Vec2): { hingeAtB: boolean; swingRight: boolean } {
  const d = sub(p, center);
  return { hingeAtB: dot(d, u) > 0, swingRight: dot(d, n) < 0 };
}

// ---------------------------------------------------------------------------
// Pointer shapes

const svgCursor = (svg: string, x: number, y: number, fallback: string): string =>
  `url("data:image/svg+xml;utf8,${encodeURIComponent(svg)}") ${x} ${y}, ${fallback}`;

/** Circular arrow (rotate). */
export const ROTATE_CURSOR = svgCursor(
  '<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24"><g fill="none" stroke-linecap="round" stroke-linejoin="round">' +
    '<path d="M18.5 12a6.5 6.5 0 1 1-2.2-4.9" stroke="#fff" stroke-width="4"/><path d="M18.5 12a6.5 6.5 0 1 1-2.2-4.9" stroke="#000" stroke-width="1.6"/>' +
    '<path d="M17.8 3.2v4.6h-4.6" stroke="#fff" stroke-width="4"/><path d="M17.8 3.2v4.6h-4.6" stroke="#000" stroke-width="1.6"/></g></svg>',
  12,
  12,
  'alias',
);

const cursorCache = new Map<string, string>();

/**
 * Chief's drawing-tool pointer: a small cross with the tool's icon beside it.
 * `icon` is the tool's SVG markup (currentColor is drawn black).
 */
export function toolCursor(icon: string | undefined): string {
  const key = icon ?? '';
  const hit = cursorCache.get(key);
  if (hit) return hit;
  const cross =
    '<path d="M8 1v14M1 8h14" stroke="#fff" stroke-width="3"/><path d="M8 1v14M1 8h14" stroke="#000" stroke-width="1"/>';
  let glyph = '';
  const m = icon ? /^\s*<svg([^>]*)>([\s\S]*)$/i.exec(icon) : null;
  if (m) {
    const attrs = m[1].replace(/\s(width|height|x|y|class|style)="[^"]*"/gi, '');
    const viewBox = /viewBox=/i.test(attrs) ? '' : ' viewBox="0 0 16 16"';
    const inner = `<svg x="14" y="14" width="16" height="16"${viewBox}${attrs}>${m[2]}`;
    glyph = `<rect x="13" y="13" width="18" height="18" rx="2" fill="#fff" fill-opacity="0.85"/><g color="#000">${inner}</g>`;
  }
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" shape-rendering="crispEdges">${cross}${glyph}</svg>`;
  const out = svgCursor(svg, 8, 8, 'crosshair');
  cursorCache.set(key, out);
  return out;
}

/** The pointer over a handle: 4-arrow (move), 2-headed arrow along its direction (resize), circular arrow (rotate). */
export function handleCursor(h: PlanHandle, screen: Vec2, center: Vec2 | null): string {
  if (h.kind === 'move') return 'move';
  if (h.kind === 'rotate') return ROTATE_CURSOR;
  if (h.secondary) return 'pointer';
  if (h.cursor && h.cursor !== 'ew-resize' && h.cursor !== 'crosshair' && h.cursor !== 'pointer' && h.cursor !== 'grab') return h.cursor;
  if (!center) return h.cursor ?? 'pointer';
  return resizeCursor(screen.x - center.x, screen.y - center.y);
}

// ---------------------------------------------------------------------------
// Doors and windows: an end handle at each jamb resizes the width along the
// wall; doors also get the Change Swing/Hinge handle.

const OPENING_GAP = 2;

/**
 * How far an opening's jambs may go along its wall (`lo`..`hi`, from end a),
 * and the stretch of the wall it keeps to (`s0`..`s1`: between the wall's
 * ends and the T-junctions around it).
 */
function openingLimits(d: PlanData, id: string): { lo: number; hi: number; s0: number; s1: number } | null {
  const o = d.openings.find((x) => x.id === id);
  const w = o && d.walls.find((x) => x.id === o.wallId);
  if (!o || !w) return null;
  // Not past a T-junction (another wall ending on this one's middle): stop as at the end of a piece split there.
  let s0 = 0;
  let s1 = wallLength(w);
  const u = wallDir(w);
  for (const p of teePoints(d.walls.filter((x) => x.levelId === w.levelId)).get(w.id) ?? []) {
    const s = dot(sub(p, w.a), u);
    if (s < o.offset) s0 = Math.max(s0, s);
    else s1 = Math.min(s1, s);
  }
  const margin = Math.min(w.thickness / 2 + 1, (s1 - s0) / 4);
  let lo = s0 + margin;
  let hi = s1 - margin;
  for (const q of d.openings) {
    if (q.wallId !== w.id || q.id === id) continue;
    const q0 = q.offset - q.width / 2 - OPENING_GAP;
    const q1 = q.offset + q.width / 2 + OPENING_GAP;
    if (q1 <= o.offset) lo = Math.max(lo, q1);
    else if (q0 >= o.offset) hi = Math.min(hi, q0);
  }
  return { lo, hi, s0, s1 };
}

handleProviders.set('opening', (app, id) => {
  const o = app.store.opening(id);
  const w = o && app.store.wall(o.wallId);
  if (!o || !w) return [];
  const u = wallDir(w);
  const n = perp(u);
  const at = (s: number): Vec2 => add(w.a, scale(u, s));
  const out: PlanHandle[] = [];
  for (const sign of [-1, 1] as const) {
    out.push({
      p: at(o.offset + (sign * o.width) / 2),
      kind: 'edge',
      drag: (a) => {
        const o0 = a.store.opening(id)!;
        const fixed = o0.offset - (sign * o0.width) / 2;
        // Walls and neighbor openings stay static during a single opening resize drag: compute limits once.
        const lim = openingLimits(a.store.data, id);
        return {
          move(p) {
            const d = a.store.data;
            const x = d.openings.find((q) => q.id === id);
            const xw = x && d.walls.find((q) => q.id === x.wallId);
            if (!x || !xw || !lim) return;
            const s = dot(sub(p, xw.a), norm(sub(xw.b, xw.a)));
            // Whole inches from the stretch's start (a T-junction), as from the end of a piece split there.
            const r = resizeSpan(fixed - lim.s0, s - lim.s0, lim.lo - lim.s0, lim.hi - lim.s0);
            x.offset = r.offset + lim.s0;
            x.width = r.width;
            clampOpening(xw, x, { s0: lim.s0, s1: lim.s1 });
          },
        };
      },
    });
  }
  if (o.kind === 'door') {
    const side = o.swingRight ? -1 : 1;
    const hinge = o.hingeAtB ? 1 : -1;
    const center = at(o.offset);
    const reach = w.thickness / 2 + Math.min(o.width * 0.45, 14 / Math.max(app.editor.zoom, 0.05) + o.width * 0.15);
    out.push({
      p: add(add(center, scale(n, side * reach)), scale(u, hinge * o.width * 0.18)),
      kind: 'corner',
      secondary: true,
      drag: (a) => ({
        move(p) {
          const d = a.store.data;
          const x = d.openings.find((q) => q.id === id);
          const xw = x && d.walls.find((q) => q.id === x.wallId);
          if (!x || !xw) return;
          const xu = wallDir(xw);
          const r = swingFromPoint(xu, perp(xu), add(xw.a, scale(xu, x.offset)), p);
          x.hingeAtB = r.hingeAtB;
          x.swingRight = r.swingRight;
        },
      }),
    });
  }
  return out;
});

/**
 * Resize a box from one corner: the opposite corner `fixed` stays, `p` is the
 * dragged point, (ux, uy) the box axes and (sx, sy) the corner's signs.
 * Returns the new centre and size (whole inches, at least 1").
 */
export function resizeFromCorner(fixed: Vec2, p: Vec2, ux: Vec2, uy: Vec2, sx: 1 | -1, sy: 1 | -1): { center: Vec2; width: number; depth: number } {
  const d = sub(p, fixed);
  const width = Math.max(1, Math.round(sx * dot(d, ux)));
  const depth = Math.max(1, Math.round(sy * dot(d, uy)));
  const center = add(add(fixed, scale(ux, (sx * width) / 2)), scale(uy, (sy * depth) / 2));
  return { center, width, depth };
}

// Library objects (box objects): Chief adds corner resize handles to the edge
// handles, rotate handle and move handle.
handleProviders.set('object', (app, id) => {
  const o = app.store.object(id);
  if (!o) return [];
  const c = Math.cos(o.rotation);
  const s = Math.sin(o.rotation);
  const ux = { x: c, y: s };
  const uy = { x: -s, y: c };
  const out: PlanHandle[] = [];
  for (const sx of [-1, 1] as const) {
    for (const sy of [-1, 1] as const) {
      const corner = add(add({ x: o.x, y: o.y }, scale(ux, (sx * o.width) / 2)), scale(uy, (sy * o.depth) / 2));
      out.push({
        p: corner,
        kind: 'corner',
        drag: (a) => {
          const o0 = a.store.object(id)!;
          const fixed = add(add({ x: o0.x, y: o0.y }, scale(ux, (-sx * o0.width) / 2)), scale(uy, (-sy * o0.depth) / 2));
          return {
            move(p) {
              const x = a.store.data.objects.find((q) => q.id === id);
              if (!x) return;
              const r = resizeFromCorner(fixed, p, ux, uy, sx, sy);
              x.width = r.width;
              x.depth = r.depth;
              x.x = r.center.x;
              x.y = r.center.y;
            },
          };
        },
      });
    }
  }
  return out;
});

/** Where an entity's centre move handle goes (null: use its drawn bounds). */
export function entityCenter(app: App, type: string, id: string): Vec2 | null {
  if (type === 'wall') {
    const w = app.store.wall(id);
    return w ? scale(add(w.a, w.b), 0.5) : null;
  }
  if (type === 'opening') {
    const o = app.store.opening(id);
    const w = o && app.store.wall(o.wallId);
    return o && w ? add(w.a, scale(wallDir(w), o.offset)) : null;
  }
  if (type === 'object') {
    const o = app.store.object(id);
    return o ? { x: o.x, y: o.y } : null;
  }
  return null;
}

/**
 * The Move handle's drag of a selection (or a drag on it) that has no drag
 * of its own: `refs` (followers included) move by the pointer's travel
 * from `start` in Snap Grid steps (Ctrl: freely), inside the open store
 * preview. Every move starts again from the plan as the drag found it (the
 * plan keys the last move changed are put back first), so where the
 * objects land depends only on where the pointer is, never on the way it
 * went: walls the selection passes over are not picked up, and a drag back
 * to its start changes nothing. `delta` is the move shown now.
 */
export function translateDrag(app: App, refs: EntityRef[], start: Vec2): DragSession & { readonly delta: Vec2 } {
  const store = app.store;
  const since = store.revision;
  const base = new Map<string, string>();
  for (const [k, val] of Object.entries(store.data)) {
    if (isNonHistoryKey(k)) continue;
    const json = JSON.stringify(val);
    if (json !== undefined) base.set(k, json);
  }
  const grid = Number(app.prefs.get('grid')) || 1;
  let delta = v(0, 0);
  return {
    get delta(): Vec2 {
      return delta;
    },
    move: (p, e) => {
      const raw = sub(p, start);
      // Ctrl: unrestricted movement, off the grid (Chief).
      const next = e?.ctrl ? raw : v(Math.round(raw.x / grid) * grid, Math.round(raw.y / grid) * grid);
      if (next.x === delta.x && next.y === delta.y) return;
      const d = store.data as unknown as Record<string, unknown>;
      const changed = store.changedKeysSince(since);
      const keys = changed === 'all' ? new Set([...base.keys(), ...Object.keys(d)]) : changed;
      for (const k of keys) {
        if (isNonHistoryKey(k)) continue;
        const json = base.get(k);
        if (json === undefined) delete d[k];
        else if (changed !== 'all' || JSON.stringify(d[k]) !== json) d[k] = JSON.parse(json);
      }
      delta = next;
      if (!delta.x && !delta.y) return;
      for (const r of refs) entityTypes.get(r.type)?.translate?.(store.data, r.id, delta, refs);
    },
  };
}
