// Custom Countertops, Custom Counter Holes and Custom Backsplashes
// (Build > Cabinet, [M p.646-647, 651-652, 688-690]).
//
// - A Custom Countertop is a closed polyline (drag a rectangle, or click for
//   a 2' x 2' one; edit its corners like any polyline). Cabinets under it
//   lose their automatic countertop; its height and thickness come from the
//   tallest cabinet below (or the Base Cabinet Defaults) unless set; sinks in
//   the cabinets below cut holes in it. Any edge can have a waterfall down to
//   the floor (islands, peninsulas).
// - A Custom Counter Hole is a polyline inside a custom countertop that is
//   cut out of it (Hole in Countertop).
// - A Custom Backsplash is a panel on a wall face: drag along a wall in plan
//   (or click for 2'); its height, thickness and material are editable.

import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { add, closestOnSegment, dist, dot, norm, perp, pointInPolygon, polygonArea, scale, sub, type Vec2 } from '../../core/geometry';
import { clone, newId, type PlanData } from '../../core/model';
import { registerEditTool } from '../../core/edit-tools';
import {
  registerBuilder3D,
  registerDrawer,
  registerEntityType,
  registerMigration,
  registerNormalizer,
  registerProps,
  registerTool,
  wallKindOf,
  type DragSession,
  type Field,
  type Handle,
  type PropSection,
  type Tool,
  type ToolPointer,
} from '../../core/registry';
import { formatArea, formatLength } from '../../core/units';
import { lengthDimension } from '../walls/index';
import { findObj, runsFor, wallPolys, type CustomBacksplash, type CustomCountertop } from './context';
import { counterHoles, planFootprint } from './shapes';
import { COUNTER_EDGES, familyValue, hasCountertop, isCabinet, kindOf, materialOf, opt, slotDefault, STD, type CounterEdge } from './spec';
import { counterGeometry } from './edges';
import * as THREE from 'three';
import { INK } from './symbols';

const TOP_TYPE = 'countertop';
const SPLASH_TYPE = 'backsplash';

// ---------------------------------------------------------------------------
// Data helpers

const tops = (d: PlanData): CustomCountertop[] => (d.countertops ??= []);
const splashes = (d: PlanData): CustomBacksplash[] => (d.backsplashes ??= []);
const findTop = (d: PlanData, id: string): CustomCountertop | undefined => d.countertops?.find((t) => t.id === id);
const findSplash = (d: PlanData, id: string): CustomBacksplash | undefined => d.backsplashes?.find((t) => t.id === id);

function centroid(pts: Vec2[]): Vec2 {
  return pts.reduce((a, p) => add(a, scale(p, 1 / pts.length)), { x: 0, y: 0 });
}

/** Counter-clockwise copy of a polygon (x/y algebra), so edges have consistent outward normals. */
export function ccw(pts: Vec2[]): Vec2[] {
  return polygonArea(pts) < 0 ? [...pts].reverse() : pts;
}

/** The cabinets under a custom countertop (centre inside it, carrying a countertop). */
export function cabinetsUnder(plan: PlanData, t: CustomCountertop): PlanData['objects'] {
  return plan.objects.filter((o) => {
    if (o.levelId !== t.levelId || !hasCountertop(plan, o)) return false;
    return pointInPolygon(centroid(planFootprint(o).pts), t.pts);
  });
}

/** Height of the countertop's bottom above the floor, and its thickness (from the cabinet below, else the base defaults). */
export function countertopLevels(plan: PlanData, t: CustomCountertop): { bottom: number; thickness: number } {
  const under = cabinetsUnder(plan, t);
  let bottom = familyValue(plan, 'base', 'height');
  let thickness = familyValue(plan, 'base', 'counterThickness');
  if (under.length) {
    // The cabinet with the greatest overall height [M p.652].
    const top = under.reduce((a, b) => (b.elevation + b.height > a.elevation + a.height ? b : a));
    bottom = top.elevation + top.height;
    thickness = opt(plan, top, 'counterThickness');
  }
  return { bottom: t.bottom ?? bottom, thickness: Math.max(0.25, t.thickness ?? thickness) };
}

/** Material of a custom countertop: its own, the cabinet below's countertop, else the base default. */
export function countertopMaterial(plan: PlanData, t: CustomCountertop): string {
  if (t.material) return t.material;
  const under = cabinetsUnder(plan, t);
  if (under.length) return materialOf(plan, under[0], 'countertop');
  const base = plan.settings.cabinets?.base?.mat?.countertop ?? plan.settings.cabinets?.mat?.countertop;
  return base ?? slotDefault(plan, { id: '', levelId: '', catalogId: 'cab-base', x: 0, y: 0, rotation: 0, width: 1, depth: 1, height: 1, elevation: 0 }, 'countertop');
}

/** Holes of a custom countertop: counter holes inside it and sinks of the cabinets below. */
export function countertopHoles(plan: PlanData, t: CustomCountertop): Vec2[][] {
  const out: Vec2[][] = [];
  for (const h of plan.countertops ?? []) {
    if (!h.hole || h.levelId !== t.levelId || h.pts.length < 3) continue;
    if (pointInPolygon(centroid(h.pts), t.pts)) out.push(h.pts);
  }
  for (const o of cabinetsUnder(plan, t)) {
    for (const h of counterHoles(o)) if (pointInPolygon(centroid(h), t.pts)) out.push(h);
  }
  return out;
}

/** Waterfall slabs of a custom countertop: one per marked edge, inside the edge, down to the floor. */
export function waterfalls(t: CustomCountertop, thickness: number): Vec2[][] {
  const pts = t.pts;
  const n = pts.length;
  // Interior on the left of each edge for a counter-clockwise outline (x/y algebra), on the right otherwise.
  const side = polygonArea(pts) >= 0 ? 1 : -1;
  const out: Vec2[][] = [];
  for (const i of t.waterfall ?? []) {
    if (i < 0 || i >= n) continue;
    const a = pts[i];
    const b = pts[(i + 1) % n];
    const L = dist(a, b);
    if (L < 0.5) continue;
    const u = scale(sub(b, a), 1 / L);
    const inward = { x: -u.y * side, y: u.x * side };
    out.push(ccw([a, b, add(b, scale(inward, thickness)), add(a, scale(inward, thickness))]));
  }
  return out;
}

// ---------------------------------------------------------------------------
// Polyline handles (corners move; edge midpoints add a corner)

function polyHandles(app: App, pts: Vec2[], live: (d: PlanData) => Vec2[] | undefined, onInsert?: (d: PlanData, edge: number) => void): Handle[] {
  const out: Handle[] = [];
  const vertexDrag = (index: number): DragSession => ({
    move(_p: Vec2, e: ToolPointer) {
      const arr = live(app.store.data);
      if (!arr || !arr[index]) return;
      const anchor = arr[(index - 1 + arr.length) % arr.length];
      const target = e.snap({ from: anchor ?? null, free: e.shift, ignore: [arr[index]] }).point;
      arr[index] = { x: target.x, y: target.y };
    },
  });
  pts.forEach((p, i) => out.push({ p: { ...p }, kind: 'corner', cursor: 'crosshair', drag: () => vertexDrag(i) }));
  for (let i = 0; i < pts.length; i++) {
    const a = pts[i];
    const b = pts[(i + 1) % pts.length];
    if (dist(a, b) * app.editor.zoom < 28) continue;
    out.push({
      p: { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 },
      kind: 'edge',
      cursor: 'copy',
      drag: () => {
        const arr = live(app.store.data);
        if (arr) {
          arr.splice(i + 1, 0, { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 });
          onInsert?.(app.store.data, i);
        }
        return vertexDrag(i + 1);
      },
    });
  }
  return out;
}

function rotatePoint(p: Vec2, about: Vec2, angle: number): Vec2 {
  const c = Math.cos(angle);
  const s = Math.sin(angle);
  const dx = p.x - about.x;
  const dy = p.y - about.y;
  return { x: about.x + dx * c - dy * s, y: about.y + dx * s + dy * c };
}

// ---------------------------------------------------------------------------
// Entity types

registerEntityType({
  id: TOP_TYPE,
  title: (app, id) => (findTop(app.store.data, id)?.hole ? 'Custom Counter Hole' : 'Custom Countertop'),
  exists: (app, id) => !!findTop(app.store.data, id),
  levelOf: (app, id) => findTop(app.store.data, id)?.levelId,
  remove(d, id) {
    if (d.countertops) d.countertops = d.countertops.filter((t) => t.id !== id);
  },
  translate(d, id, delta) {
    const t = findTop(d, id);
    if (t) t.pts = t.pts.map((p) => add(p, delta));
  },
  rotate(d, id, angle, about) {
    const t = findTop(d, id);
    if (t) t.pts = t.pts.map((p) => rotatePoint(p, about, angle));
  },
  reflect(d, id, a, b) {
    const t = findTop(d, id);
    if (!t) return;
    const u = norm(sub(b, a));
    t.pts = t.pts.map((p) => {
      const v = sub(p, a);
      const along = scale(u, dot(v, u));
      return add(a, sub(scale(along, 2), v));
    });
  },
  copy: (app, id) => findTop(app.store.data, id) ?? null,
  paste(d, data, levelId, delta) {
    const src = data as CustomCountertop;
    if (!src || !Array.isArray(src.pts)) return null;
    const t: CustomCountertop = { ...clone(src), id: newId('ctop'), levelId, pts: src.pts.map((p) => add(p, delta)) };
    tops(d).push(t);
    return t.id;
  },
  handles(app, id) {
    const t = findTop(app.store.data, id);
    if (!t) return [];
    // A new corner splits edge i: waterfall edges after it shift by one (a split waterfall edge stays one on both halves).
    return polyHandles(app, t.pts, (d) => findTop(d, id)?.pts, (d, i) => {
      const x = findTop(d, id);
      if (!x?.waterfall) return;
      const out: number[] = [];
      for (const e of x.waterfall) {
        if (e < i) out.push(e);
        else if (e === i) out.push(i, i + 1);
        else out.push(e + 1);
      }
      x.waterfall = out;
    });
  },
  overlay(app, id, d) {
    const t = findTop(app.store.data, id);
    if (!t) return;
    const pts = ccw(t.pts);
    for (let i = 0; i < pts.length; i++) lengthDimension(app, d, pts[i], pts[(i + 1) % pts.length], 0);
  },
  bounds(app, id) {
    const t = findTop(app.store.data, id);
    if (!t?.pts.length) return null;
    return {
      minX: Math.min(...t.pts.map((p) => p.x)),
      minY: Math.min(...t.pts.map((p) => p.y)),
      maxX: Math.max(...t.pts.map((p) => p.x)),
      maxY: Math.max(...t.pts.map((p) => p.y)),
    };
  },
  layerOf: () => 'cabinets',
});

registerEntityType({
  id: SPLASH_TYPE,
  title: () => 'Custom Backsplash',
  exists: (app, id) => !!findSplash(app.store.data, id),
  levelOf: (app, id) => findSplash(app.store.data, id)?.levelId,
  remove(d, id) {
    if (d.backsplashes) d.backsplashes = d.backsplashes.filter((t) => t.id !== id);
  },
  translate(d, id, delta) {
    const s = findSplash(d, id);
    if (!s) return;
    // Slide along the wall only.
    const u = norm(sub(s.b, s.a));
    const along = scale(u, dot(delta, u));
    s.a = add(s.a, along);
    s.b = add(s.b, along);
  },
  copy: (app, id) => findSplash(app.store.data, id) ?? null,
  paste(d, data, levelId, delta) {
    const src = data as CustomBacksplash;
    if (!src || !src.a || !src.b) return null;
    const s: CustomBacksplash = { ...clone(src), id: newId('bspl'), levelId, a: add(src.a, delta), b: add(src.b, delta) };
    splashes(d).push(s);
    return s.id;
  },
  handles(app, id) {
    const s = findSplash(app.store.data, id);
    if (!s) return [];
    const end = (which: 'a' | 'b'): Handle => ({
      p: { ...s[which] },
      kind: 'edge',
      cursor: 'ew-resize',
      drag: () => ({
        move(p) {
          const x = findSplash(app.store.data, id);
          if (!x) return;
          const u = norm(sub(x.b, x.a));
          const other = which === 'a' ? x.b : x.a;
          const t = Math.round(dot(sub(p, other), u));
          const q = add(other, scale(u, t));
          if (Math.abs(t) >= 1) x[which] = q;
        },
      }),
    });
    return [end('a'), end('b')];
  },
  overlay(app, id, d) {
    const s = findSplash(app.store.data, id);
    if (s) lengthDimension(app, d, s.a, s.b, 0);
  },
  layerOf: () => 'cabinets',
});

// ---------------------------------------------------------------------------
// Plan drawing

function drawTops(app: App, d: DrawingBuilder, levelId: string): void {
  const plan = app.store.data;
  for (const t of plan.countertops ?? []) {
    if (t.levelId !== levelId || t.pts.length < 3) continue;
    d.with({ layer: 'cabinets', ref: { type: TOP_TYPE, id: t.id }, pick: 1 }, () => {
      if (t.hole) {
        d.polygon(t.pts, { stroke: { color: INK, width: 0.8, dash: [4, 2] }, fill: 'rgba(255,255,255,0.01)' });
        return;
      }
      d.polygon(t.pts, { fill: 'rgba(236,232,224,0.6)', stroke: { color: INK, width: 1.15 } });
      const { thickness } = countertopLevels(plan, t);
      for (const w of waterfalls(t, thickness)) d.polygon(w, { stroke: { color: INK, width: 0.7 }, fill: 'rgba(205,198,186,0.7)' });
      for (const h of countertopHoles(plan, t)) d.polygon(h, { stroke: { color: INK, width: 0.6 } });
    });
  }
  for (const s of plan.backsplashes ?? []) {
    if (s.levelId !== levelId) continue;
    const pts = [s.a, s.b, add(s.b, scale(s.n, s.thickness)), add(s.a, scale(s.n, s.thickness))];
    d.with({ layer: 'cabinets', ref: { type: SPLASH_TYPE, id: s.id }, pick: 2 }, () => {
      d.polygon(pts, { stroke: { color: INK, width: 0.9 }, fill: 'rgba(214,208,196,0.9)' });
    });
  }
}

registerDrawer({
  id: 'cabinet-custom-countertops',
  order: 49.5,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    drawTops(app, d, level.id);
  },
});

// ---------------------------------------------------------------------------
// 3D

registerBuilder3D({
  id: 'cabinet-custom-countertops',
  order: 52,
  build(ctx) {
    const plan = ctx.plan;
    for (const t of plan.countertops ?? []) {
      if (t.hole || t.pts.length < 3) continue;
      const elev = ctx.elevation(t.levelId);
      const { bottom, thickness } = countertopLevels(plan, t);
      const surface = `${t.id}:countertop`;
      const mat = ctx.mat(surface, countertopMaterial(plan, t));
      const meta = { layer: 'cabinets', ref: { type: TOP_TYPE, id: t.id }, levelId: t.levelId, surface };
      const geo = counterGeometry(ccw(t.pts), elev + bottom, elev + bottom + thickness, countertopHoles(plan, t), t.edge ?? familyValue(plan, 'base', 'counterEdge'));
      if (geo) ctx.add(new THREE.Mesh(geo, mat), meta);
      for (const w of waterfalls(t, thickness)) {
        ctx.prism(w, elev, elev + bottom, mat, meta);
        ctx.addBlocker({ a: w[0], b: w[1], thickness, y0: elev, y1: elev + bottom });
      }
    }
    for (const s of plan.backsplashes ?? []) {
      const elev = ctx.elevation(s.levelId);
      const surface = `${s.id}:backsplash`;
      const mat = ctx.mat(surface, s.material ?? familyMat(plan, 'backsplash'));
      const pts = ccw([s.a, s.b, add(s.b, scale(s.n, s.thickness)), add(s.a, scale(s.n, s.thickness))]);
      ctx.prism(pts, elev + s.bottom, elev + Math.max(s.bottom + 0.25, s.top), mat, { layer: 'cabinets', ref: { type: SPLASH_TYPE, id: s.id }, levelId: s.levelId, surface });
    }
  },
});

function familyMat(plan: PlanData, slot: 'backsplash' | 'countertop'): string {
  return plan.settings.cabinets?.base?.mat?.[slot] ?? plan.settings.cabinets?.mat?.[slot] ?? (slot === 'backsplash' ? 'tile-subway-white' : 'counter-quartz-white');
}

// ---------------------------------------------------------------------------
// Specification

registerProps({
  id: 'cabinets-countertop',
  type: TOP_TYPE,
  order: 0,
  sections(app, ref) {
    const t = findTop(app.store.data, ref.id);
    if (!t) return null;
    const plan = app.store.data;
    const edit = (fn: (x: CustomCountertop) => void): void =>
      app.store.commit((d) => {
        const x = findTop(d, t.id);
        if (x) fn(x);
      });
    const lv = countertopLevels(plan, { ...t, thickness: undefined, bottom: undefined });
    const cur = countertopLevels(plan, t);
    const out: PropSection[] = [];
    const g: Field[] = [
      {
        kind: 'checkbox',
        label: 'Hole in Countertop',
        value: !!t.hole,
        set: (v) => edit((x) => (v ? (x.hole = true) : delete x.hole)),
      },
    ];
    if (!t.hole) {
      g.push({ kind: 'checkbox', label: 'Set Thickness From Cabinet', value: t.thickness === undefined, set: (v) => edit((x) => (v ? delete x.thickness : (x.thickness = lv.thickness))) });
      if (t.thickness !== undefined) g.push({ kind: 'length', label: 'Thickness', value: t.thickness, min: 0.25, max: 12, set: (v) => edit((x) => (x.thickness = Math.max(0.25, v))) });
      else g.push({ kind: 'info', label: 'Thickness', value: formatLength(cur.thickness) });
      g.push({
        kind: 'select',
        label: 'Edge Profile',
        value: t.edge ?? '',
        options: [{ value: '', label: `Default (${COUNTER_EDGES.find((e) => e.value === familyValue(plan, 'base', 'counterEdge'))?.label ?? 'Square'})` }, ...COUNTER_EDGES],
        set: (v) => edit((x) => (v ? (x.edge = v as CounterEdge) : delete x.edge)),
      });
      g.push({ kind: 'checkbox', label: 'Set Height From Cabinet', value: t.bottom === undefined, set: (v) => edit((x) => (v ? delete x.bottom : (x.bottom = lv.bottom))) });
      if (t.bottom !== undefined) {
        g.push({ kind: 'length', label: 'Height to Bottom', value: t.bottom, min: 0, max: 120, set: (v) => edit((x) => (x.bottom = Math.max(0, v))) });
        g.push({ kind: 'info', label: 'Height to Top', value: formatLength(t.bottom + cur.thickness) });
      } else g.push({ kind: 'info', label: 'Height to Top', value: formatLength(cur.bottom + cur.thickness) });
    }
    out.push({ title: t.hole ? 'Custom Counter Hole' : 'Custom Countertop', order: 0, panel: 'General', fields: g });
    if (!t.hole) {
      const pts = t.pts;
      const wf: Field[] = [];
      for (let i = 0; i < pts.length; i++) {
        const L = dist(pts[i], pts[(i + 1) % pts.length]);
        wf.push({
          kind: 'checkbox',
          label: `Edge ${i + 1} (${formatLength(L)})`,
          value: !!t.waterfall?.includes(i),
          set: (v) =>
            edit((x) => {
              const s = new Set(x.waterfall ?? []);
              if (v) s.add(i);
              else s.delete(i);
              x.waterfall = [...s].sort((a, b) => a - b);
              if (!x.waterfall.length) delete x.waterfall;
            }),
        });
      }
      wf.push({ kind: 'info', label: '', value: 'A waterfall runs down from the edge to the floor (islands, peninsulas).' });
      out.push({ title: 'Waterfall Edges', order: 1, panel: 'General', fields: wf });
      out.push({
        title: 'Materials',
        order: 3,
        panel: 'Materials',
        fields: [{ kind: 'material', label: 'Countertop', value: t.material ?? null, set: (v) => edit((x) => (v ? (x.material = v) : delete x.material)) }],
      });
    }
    let perim = 0;
    for (let i = 0; i < t.pts.length; i++) perim += dist(t.pts[i], t.pts[(i + 1) % t.pts.length]);
    out.push({
      title: 'Polyline',
      order: 2,
      panel: 'Polyline',
      fields: [
        { kind: 'info', label: 'Perimeter', value: formatLength(perim) },
        { kind: 'info', label: 'Area', value: formatArea(Math.abs(polygonArea(t.pts)) - (t.hole ? 0 : countertopHoles(plan, t).reduce((s, h) => s + Math.abs(polygonArea(h)), 0))) },
        { kind: 'info', label: 'Number of Lines', value: String(t.pts.length) },
      ],
    });
    out.push({
      title: 'Label',
      order: 4,
      panel: 'Label',
      fields: [{ kind: 'text', label: 'Label', value: t.label ?? '', set: (v) => edit((x) => (v.trim() ? (x.label = v.trim()) : delete x.label)) }],
    });
    return out;
  },
});

registerProps({
  id: 'cabinets-backsplash',
  type: SPLASH_TYPE,
  order: 0,
  sections(app, ref) {
    const s = findSplash(app.store.data, ref.id);
    if (!s) return null;
    const edit = (fn: (x: CustomBacksplash) => void): void =>
      app.store.commit((d) => {
        const x = findSplash(d, s.id);
        if (x) fn(x);
      });
    return [
      {
        title: 'Custom Backsplash',
        order: 0,
        panel: 'General',
        fields: [
          { kind: 'info', label: 'Length', value: formatLength(dist(s.a, s.b)) },
          { kind: 'length', label: 'Height to Bottom', value: s.bottom, min: 0, max: 144, set: (v) => edit((x) => (x.bottom = Math.max(0, v))) },
          { kind: 'length', label: 'Height to Top', value: s.top, min: 1, max: 144, set: (v) => edit((x) => (x.top = Math.max(x.bottom + 0.25, v))) },
          { kind: 'length', label: 'Thickness', value: s.thickness, min: 0.125, max: 6, set: (v) => edit((x) => (x.thickness = Math.max(0.125, v))) },
        ],
      },
      {
        title: 'Materials',
        order: 1,
        panel: 'Materials',
        fields: [{ kind: 'material', label: 'Backsplash', value: s.material ?? null, set: (v) => edit((x) => (v ? (x.material = v) : delete x.material)) }],
      },
    ];
  },
});

// ---------------------------------------------------------------------------
// Tools

const ICONS = {
  countertop:
    '<svg viewBox="0 0 16 16" width="16" height="16"><path d="M1.5 5.5h13v2.5h-13z" fill="currentColor" fill-opacity=".22" stroke="currentColor" stroke-width="1.1"/><path d="M3 8v5.5M13 8v5.5" stroke="currentColor" stroke-width="1"/></svg>',
  hole: '<svg viewBox="0 0 16 16" width="16" height="16"><path d="M1.5 3.5h13v9h-13z" fill="none" stroke="currentColor" stroke-width="1.1"/><rect x="4.5" y="6" width="7" height="4" rx="1" fill="none" stroke="currentColor" stroke-width="1" stroke-dasharray="2 1.2"/></svg>',
  splash: '<svg viewBox="0 0 16 16" width="16" height="16"><path d="M2 2.5h12" stroke="currentColor" stroke-width="1.6"/><path d="M2.5 4h11v6h-11z" fill="currentColor" fill-opacity=".18" stroke="currentColor" stroke-width="1"/><path d="M5 4v6M8 4v6M11 4v6M2.5 7h11" stroke="currentColor" stroke-width=".6"/></svg>',
};

/** Rectangle tools: drag a rectangle, or click for a 2' x 2' one. */
function rectTool(spec: { id: string; label: string; order: number; icon: string; hole: boolean; description: string }): Tool {
  const st: { start: Vec2 | null; cur: Vec2 | null; down: Vec2 | null } = { start: null, cur: null, down: null };
  const rect = (a: Vec2, b: Vec2): Vec2[] => [a, { x: b.x, y: a.y }, b, { x: a.x, y: b.y }];
  const finish = (app: App, pts: Vec2[]): void => {
    const level = app.levelId;
    const poly = ccw(pts.map((p) => ({ x: Math.round(p.x * 1000) / 1000, y: Math.round(p.y * 1000) / 1000 })));
    if (spec.hole) {
      const host = (app.store.data.countertops ?? []).find((t) => !t.hole && t.levelId === level && pointInPolygon(centroid(poly), t.pts));
      if (!host) {
        app.ui.toast('A Custom Counter Hole must be drawn inside a Custom Countertop.', 'error');
        return;
      }
    }
    const t: CustomCountertop = { id: newId(spec.hole ? 'chole' : 'ctop'), levelId: level, pts: poly };
    if (spec.hole) t.hole = true;
    app.store.commit((d) => tops(d).push(t));
  };
  return {
    id: spec.id,
    label: spec.label,
    group: 'cabinets',
    menu: 'Interior/Cabinets',
    order: spec.order,
    icon: spec.icon,
    description: spec.description,
    cursor: 'crosshair',
    hint: () =>
      st.start
        ? 'Release (or click) at the opposite corner. Esc cancels.'
        : `${spec.hole ? 'Inside a Custom Countertop, drag' : 'Drag'} a rectangle, or click to place a 2' × 2' ${spec.hole ? 'hole' : 'countertop'}; edit its corners afterwards.`,
    activate() {
      st.start = st.cur = st.down = null;
    },
    deactivate() {
      st.start = st.cur = st.down = null;
    },
    pointerDown(app, e) {
      if (e.button !== 0) {
        app.setTool('select');
        return;
      }
      const p = e.snap({ free: e.shift }).point;
      if (!st.start) {
        st.start = p;
        st.cur = p;
        st.down = e.screen;
        return;
      }
      // Second click (click-click style): finish.
      const a = st.start;
      st.start = null;
      if (dist(a, p) < 1) finish(app, rect({ x: p.x - 12, y: p.y - 12 }, { x: p.x + 12, y: p.y + 12 }));
      else if (Math.abs(a.x - p.x) >= 1 && Math.abs(a.y - p.y) >= 1) finish(app, rect(a, p));
    },
    pointerMove(_app, e) {
      if (st.start) st.cur = e.snap({ free: e.shift }).point;
    },
    pointerUp(app, e) {
      if (!st.start || !st.down) return;
      const moved = Math.hypot(e.screen.x - st.down.x, e.screen.y - st.down.y);
      st.down = null;
      if (moved < 4) {
        // A click without dragging: a 2' x 2' one centred on it.
        const c = st.start;
        st.start = null;
        finish(app, rect({ x: c.x - 12, y: c.y - 12 }, { x: c.x + 12, y: c.y + 12 }));
        return;
      }
      const a = st.start;
      const b = e.snap({ free: e.shift }).point;
      st.start = null;
      if (Math.abs(a.x - b.x) >= 1 && Math.abs(a.y - b.y) >= 1) finish(app, rect(a, b));
    },
    keyDown(app, e) {
      if (e.key === 'Escape') {
        if (st.start) st.start = null;
        else app.setTool('select');
        return true;
      }
      return false;
    },
    overlay(app, d) {
      if (!st.start || !st.cur) return;
      const pts = rect(st.start, st.cur);
      d.polygon(pts, { fill: spec.hole ? 'rgba(194,65,45,0.08)' : 'rgba(47,125,225,0.10)', stroke: { color: '#2f7de1', width: 1.2, dash: [5, 3] } });
      lengthDimension(app, d, pts[0], pts[1], 0);
      lengthDimension(app, d, pts[1], pts[2], 0);
    },
  };
}

registerTool(rectTool({ id: 'custom-countertop', label: 'Custom Countertop', order: 30, icon: ICONS.countertop, hole: false, description: 'Draw a countertop polyline (islands, peninsulas, waterfall ends); it replaces the automatic countertops of the cabinets under it.' }));
registerTool(rectTool({ id: 'counter-hole', label: 'Custom Counter Hole', order: 31, icon: ICONS.hole, hole: true, description: 'Cut a hole in a Custom Countertop.' }));

/** The nearest wall face to p on a level: the face line, its inward normal and the projection of p. */
function wallFaceAt(app: App, p: Vec2): { wallId: string; a: Vec2; b: Vec2; n: Vec2; t: number } | null {
  let best: { wallId: string; a: Vec2; b: Vec2; n: Vec2; t: number; d: number } | null = null;
  for (const w of app.store.wallsOn(app.levelId)) {
    if (wallKindOf(w).snapsObjects === false) continue;
    const c = closestOnSegment(p, w.a, w.b);
    const u = norm(sub(w.b, w.a));
    const n = perp(u);
    const off = dot(sub(p, c.point), n);
    const side = off >= 0 ? 1 : -1;
    const face = Math.abs(off) - w.thickness / 2;
    if (face > 30) continue;
    if (!best || face < best.d) {
      const nn = scale(n, side);
      const shift = scale(nn, w.thickness / 2);
      best = { wallId: w.id, a: add(w.a, shift), b: add(w.b, shift), n: nn, t: dot(sub(p, w.a), u), d: face };
    }
  }
  return best;
}

{
  const st: { start: Vec2 | null; cur: Vec2 | null; down: Vec2 | null } = { start: null, cur: null, down: null };
  const make = (app: App, p0: Vec2, p1: Vec2 | null): CustomBacksplash | null => {
    const f = wallFaceAt(app, p0);
    if (!f) return null;
    const u = norm(sub(f.b, f.a));
    const L = dist(f.a, f.b);
    let t0 = dot(sub(p0, f.a), u);
    let t1 = p1 ? dot(sub(p1, f.a), u) : t0;
    if (!p1 || Math.abs(t1 - t0) < 1) {
      t0 -= 12;
      t1 = t0 + 24;
    }
    const lo = Math.max(0, Math.min(t0, t1));
    const hi = Math.min(L, Math.max(t0, t1));
    if (hi - lo < 1) return null;
    // Default height: from the counter top to the bottom of the wall cabinets (base defaults).
    const plan = app.store.data;
    const counterTop = familyValue(plan, 'base', 'height') + familyValue(plan, 'base', 'counterThickness');
    const wallBottom = familyValue(plan, 'wall', 'bottom');
    return {
      id: newId('bspl'),
      levelId: app.levelId,
      a: add(f.a, scale(u, Math.round(lo))),
      b: add(f.a, scale(u, Math.round(hi))),
      n: f.n,
      bottom: counterTop,
      top: Math.max(counterTop + 4, wallBottom),
      thickness: STD.splashThickness,
      wallId: f.wallId,
    };
  };
  registerTool({
    id: 'custom-backsplash',
    label: 'Custom Backsplash',
    group: 'cabinets',
    menu: 'Interior/Cabinets',
    order: 32,
    icon: ICONS.splash,
    description: 'Drag along a wall to place a backsplash panel on its face.',
    cursor: 'crosshair',
    hint: () => (st.start ? 'Release along the wall where the backsplash ends. Esc cancels.' : 'Drag along a wall to place a backsplash on its face, or click for a 2\' one. Its height runs from the counter to the wall cabinets.'),
    activate() {
      st.start = st.cur = st.down = null;
    },
    deactivate() {
      st.start = st.cur = st.down = null;
    },
    pointerDown(app, e) {
      if (e.button !== 0) {
        app.setTool('select');
        return;
      }
      st.start = e.snap({ free: true }).point;
      st.cur = st.start;
      st.down = e.screen;
    },
    pointerMove(_app, e) {
      if (st.start) st.cur = e.snap({ free: true }).point;
    },
    pointerUp(app, e) {
      if (!st.start) return;
      const moved = st.down ? Math.hypot(e.screen.x - st.down.x, e.screen.y - st.down.y) : 0;
      const s = make(app, st.start, moved < 4 ? null : e.snap({ free: true }).point);
      st.start = st.cur = st.down = null;
      if (!s) {
        app.ui.toast('Place a Custom Backsplash along a wall.', 'error');
        return;
      }
      app.store.commit((d) => splashes(d).push(s));
    },
    keyDown(app, e) {
      if (e.key === 'Escape') {
        if (st.start) st.start = null;
        else app.setTool('select');
        return true;
      }
      return false;
    },
    overlay(app, d) {
      if (!st.start || !st.cur) return;
      const s = make(app, st.start, st.cur);
      if (!s) return;
      d.polygon([s.a, s.b, add(s.b, scale(s.n, 2)), add(s.a, scale(s.n, 2))], { fill: 'rgba(47,125,225,0.15)', stroke: { color: '#2f7de1', width: 1.2, dash: [5, 3] } });
      lengthDimension(app, d, s.a, s.b, 0);
    },
  });
}

// ---------------------------------------------------------------------------
// Edit tools: Generate Custom Countertop [M p.651]

registerEditTool({
  id: 'cabinets.generateCountertop',
  label: 'Generate Custom Countertop',
  order: 260,
  types: ['object'],
  icon: ICONS.countertop,
  description: 'Replace the automatic countertop of the selected base cabinets with a Custom Countertop you can reshape.',
  appliesTo: (app, refs) =>
    refs.every((r) => {
      const o = app.store.object(r.id);
      return !!o && isCabinet(o) && hasCountertop(app.store.data, o) && kindOf(o)?.family !== 'shelf';
    }),
  run(app, refs) {
    const plan = app.store.data;
    const made: CustomCountertop[] = [];
    const done = new Set<string>();
    for (const r of refs) {
      const o = findObj(plan, r.id);
      if (!o || done.has(o.id)) continue;
      const run = runsFor(app, o.levelId).find((x) => x.members.includes(o.id));
      if (!run) continue;
      run.members.forEach((m) => done.add(m));
      for (const s of run.shapes) {
        const t: CustomCountertop = { id: newId('ctop'), levelId: o.levelId, pts: s.outer.map((p) => ({ x: Math.round(p.x * 1000) / 1000, y: Math.round(p.y * 1000) / 1000 })) };
        if (run.material) t.material = run.material;
        made.push(t);
      }
    }
    if (!made.length) {
      app.ui.toast('The selected cabinets have no automatic countertop to convert.', 'error');
      return;
    }
    app.store.commit((d) => tops(d).push(...made));
    app.editor.setSelection(made.map((t) => ({ type: TOP_TYPE, id: t.id })));
  },
});

// ---------------------------------------------------------------------------
// Data upkeep

registerMigration((d) => {
  if (d.countertops !== undefined && !Array.isArray(d.countertops)) delete d.countertops;
  if (d.backsplashes !== undefined && !Array.isArray(d.backsplashes)) delete d.backsplashes;
});

registerNormalizer((d) => {
  const levels = new Set(d.levels.map((l) => l.id));
  if (d.countertops) {
    d.countertops = d.countertops.filter((t) => levels.has(t.levelId) && Array.isArray(t.pts) && t.pts.length >= 3);
    for (const t of d.countertops) {
      const n = t.pts.length;
      if (t.waterfall) {
        t.waterfall = t.waterfall.filter((i) => i >= 0 && i < n);
        if (!t.waterfall.length) delete t.waterfall;
      }
    }
    if (!d.countertops.length) delete d.countertops;
  }
  if (d.backsplashes) {
    d.backsplashes = d.backsplashes.filter((s) => levels.has(s.levelId) && dist(s.a, s.b) >= 0.5);
    if (!d.backsplashes.length) delete d.backsplashes;
  }
});

/** For tests and other modules. */
export { wallPolys };
