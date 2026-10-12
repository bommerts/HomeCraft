// Gable/Roof Lines [M p.861-864]: Build > Roof > Gable/Roof Line draws a line
// outside an exterior wall, parallel to it; the automatic roof then builds a
// gable over the wall along the line's length (generate.ts: gableBumps). The
// Gable Over Door/Window edit button makes one over selected openings
// (12" past each side; openings within 30" share one gable). Lines are drawn
// on the "Roofs, Gable Lines" layer, selected and edited like CAD lines, and
// opened in the Gable Line Specification dialog (pitch, overhang).

import type { App } from '../../core/app';
import type { DrawingBuilder, EntityRef } from '../../core/drawing';
import { registerEditTool } from '../../core/edit-tools';
import { add, dist, dot, norm, perp, pointInPolygon, scale, sub, type Vec2 } from '../../core/geometry';
import { newId, type PlanData, type Wall } from '../../core/model';
import { registerDrawer, registerEntityType, registerLayer, registerProps, registerTool, type Field, type PropSection, type ToolPointer } from '../../core/registry';
import { formatLength } from '../../core/units';
import { distToSegment } from './poly';
import { pitchField, roofSettings, type GableLine } from './types';

export const GABLE_LINE_LAYER = 'roof-gable-lines';
const COLOR = '#b5562b';
const PREVIEW = '#2f7de1';

registerLayer({ id: GABLE_LINE_LAYER, name: 'Roofs, Gable Lines', group: 'Architectural', order: 63, has3d: false });

const findLine = (d: PlanData, id: string): GableLine | undefined => (d.gableLines ?? []).find((g) => g.id === id);

function rebuildHint(app: App): void {
  if (!roofSettings(app.store.data.settings).autoRoof) app.ui.toast('Gable/Roof Lines take effect when the roof is built (Build > Roof > Build Roof, Build Roof Planes).');
}

const round3 = (p: Vec2): Vec2 => ({ x: Math.round(p.x * 1000) / 1000, y: Math.round(p.y * 1000) / 1000 });

registerEntityType({
  id: 'gableLine',
  title: (app, id) => (findLine(app.store.data, id)?.openingId ? 'Gable Over Door/Window' : 'Gable/Roof Line'),
  exists: (app, id) => !!findLine(app.store.data, id),
  levelOf: (app, id) => findLine(app.store.data, id)?.levelId,
  remove(d, id) {
    d.gableLines = (d.gableLines ?? []).filter((g) => g.id !== id);
  },
  translate(d, id, delta) {
    const g = findLine(d, id);
    if (!g) return;
    g.a = round3(add(g.a, delta));
    g.b = round3(add(g.b, delta));
  },
  rotate(d, id, angle, about) {
    const g = findLine(d, id);
    if (!g) return;
    const c = Math.cos(angle);
    const s = Math.sin(angle);
    const rot = (p: Vec2): Vec2 => round3({ x: about.x + (p.x - about.x) * c - (p.y - about.y) * s, y: about.y + (p.x - about.x) * s + (p.y - about.y) * c });
    g.a = rot(g.a);
    g.b = rot(g.b);
  },
  copy(app, id) {
    const g = findLine(app.store.data, id);
    return g ? { ...g } : null;
  },
  paste(d, data, levelId, delta) {
    const src = data as GableLine;
    if (!src?.a || !src?.b) return null;
    const id = newId('gl');
    const copy: GableLine = { ...src, id, levelId, a: add(src.a, delta), b: add(src.b, delta) };
    delete copy.openingId;
    d.gableLines = [...(d.gableLines ?? []), copy];
    return id;
  },
  handles(app, id) {
    const g = findLine(app.store.data, id);
    if (!g) return [];
    return (['a', 'b'] as const).map((end) => ({
      p: { ...g[end] },
      kind: 'corner' as const,
      cursor: 'crosshair',
      drag: (a: App) => ({
        move(_pt: Vec2, e: ToolPointer) {
          const x = findLine(a.store.data, id);
          if (!x) return;
          const other = end === 'a' ? x.b : x.a;
          x[end] = round3(alongOwnLine(other, end === 'a' ? x.a : x.b, e.snap({ from: other, free: e.shift }).point));
        },
      }),
    }));
  },
  open(app) {
    app.ui.showPanel('properties');
  },
});

/** Keep a dragged end on the line's own direction (so it stays parallel to its wall). */
function alongOwnLine(fixed: Vec2, moving: Vec2, p: Vec2): Vec2 {
  const L = dist(fixed, moving);
  if (L < 1e-6) return p;
  const u = scale(sub(moving, fixed), 1 / L);
  return add(fixed, scale(u, Math.max(6, dot(sub(p, fixed), u))));
}

registerProps({
  id: 'gableLine',
  type: 'gableLine',
  order: 0,
  sections(app, ref): PropSection[] | null {
    const g = findLine(app.store.data, ref.id);
    if (!g) return null;
    const rs = roofSettings(app.store.data.settings);
    const edit = (fn: (x: GableLine) => void): void =>
      app.store.commit((d) => {
        const x = findLine(d, g.id);
        if (x) fn(x);
      });
    const fields: Field[] = [
      pitchField('Pitch', g.pitch ?? rs.roofPitch, rs.pitchDegrees, (v) => edit((x) => (x.pitch = v))),
      { kind: 'length', label: 'Overhang', value: g.overhang ?? rs.gableOverhang, min: 0, max: 120, set: (v) => edit((x) => (x.overhang = v)) },
      { kind: 'info', label: 'Length', value: formatLength(dist(g.a, g.b)) },
    ];
    if (g.pitch !== undefined || g.overhang !== undefined) {
      fields.push({
        kind: 'button',
        label: 'Use Build Roof Defaults',
        run: () =>
          edit((x) => {
            delete x.pitch;
            delete x.overhang;
          }),
      });
    }
    if (!rs.autoRoof) fields.push({ kind: 'button', label: 'Rebuild Roof', run: () => app.runCommand('roofs.rebuild') });
    return [{ title: 'Gable Line', order: 0, panel: 'General', fields }];
  },
});

// ---------------------------------------------------------------------------
// Plan

function drawLine(d: DrawingBuilder, g: GableLine, zoom: number): void {
  const L = dist(g.a, g.b);
  if (L < 1) return;
  d.line(g.a, g.b, { color: COLOR, width: 1.5, dash: [10, 3, 3, 3] });
  // A small gable peak at the middle.
  const u = scale(sub(g.b, g.a), 1 / L);
  const n = perp(u);
  const m = scale(add(g.a, g.b), 0.5);
  const s = Math.min(L / 4, 10 / Math.max(zoom, 0.05));
  d.poly([add(m, scale(u, -s)), add(m, scale(n, s * 0.6)), add(m, scale(u, s))], { stroke: { color: COLOR, width: 1 } });
}

registerDrawer({
  id: 'gable-lines',
  order: 61,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    const lines = (app.store.data.gableLines ?? []).filter((g) => g.levelId === level.id);
    if (!lines.length) return;
    d.with({ layer: GABLE_LINE_LAYER }, () => {
      for (const g of lines) {
        d.with({ ref: { type: 'gableLine', id: g.id }, pick: 1.5 }, () => {
          if (!opts.print) d.line(g.a, g.b, { color: 'rgba(0,0,0,0)', width: 6 });
          drawLine(d, g, opts.zoom);
        });
      }
    });
  },
});

// ---------------------------------------------------------------------------
// Tool

/** The direction of the outer wall face nearest p (to keep the line parallel to it), or null. */
function nearestFaceDir(app: App, p: Vec2): Vec2 | null {
  let best: Vec2 | null = null;
  let bestD = 160;
  for (const poly of app.store.footprints(app.levelId)) {
    for (let i = 0; i < poly.length; i++) {
      const a = poly[i];
      const b = poly[(i + 1) % poly.length];
      const dd = distToSegment(p, a, b);
      if (dd < bestD && dist(a, b) > 1) {
        bestD = dd;
        best = norm(sub(b, a));
      }
    }
  }
  return best;
}

const st = { a: null as Vec2 | null, cursor: null as Vec2 | null, dragging: false };

function endPoint(app: App, e: ToolPointer): Vec2 {
  const p = e.snap({ from: st.a, free: e.shift }).point;
  if (!st.a) return p;
  const u = nearestFaceDir(app, st.a);
  if (!u || e.ctrl) return p;
  // Parallel to the wall (Chief: the line must be exactly parallel to the exterior wall).
  return round3(add(st.a, scale(u, dot(sub(p, st.a), u))));
}

function finishLine(app: App, b: Vec2): void {
  const a = st.a;
  st.a = null;
  st.dragging = false;
  if (!a || dist(a, b) < 12) return;
  const id = newId('gl');
  app.store.commit((d) => {
    d.gableLines = [...(d.gableLines ?? []), { id, levelId: app.levelId, a: round3(a), b: round3(b) }];
  });
  rebuildHint(app);
  app.editor.updateStatus();
}

registerTool({
  id: 'roof.gableLine',
  label: 'Gable/Roof Line',
  group: 'roof',
  menu: 'Build/Roof',
  order: 34,
  description: 'Draw a line outside an exterior wall, parallel to it, to build a gable over the wall along its length when the roof is built.',
  icon: '<svg viewBox="0 0 16 16"><path d="M2 13h12M4 13l4-7 4 7" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round"/><path d="M2 15h12" stroke="currentColor" stroke-width="1" stroke-dasharray="3 1.5"/></svg>',
  hint: () =>
    !st.a ? 'Click and drag a line outside an exterior wall, parallel to it (within 10′), the width of the gable.' : 'Click the end of the gable line (it stays parallel to the wall; Ctrl: any angle). Esc cancels.',
  deactivate() {
    st.a = null;
    st.cursor = null;
    st.dragging = false;
  },
  pointerDown(app, e) {
    if (e.button === 2) {
      st.a = null;
      return;
    }
    if (e.button !== 0) return;
    if (!st.a) {
      st.a = e.snap({ free: e.shift }).point;
      st.dragging = true;
      app.editor.updateStatus();
      return;
    }
    finishLine(app, endPoint(app, e));
  },
  pointerUp(app, e) {
    if (!st.dragging || !st.a) return;
    st.dragging = false;
    const b = endPoint(app, e);
    if (dist(st.a, b) >= 12) finishLine(app, b);
  },
  pointerMove(app, e) {
    st.cursor = st.a ? endPoint(app, e) : e.snap({ free: e.shift }).point;
  },
  keyDown(app, e) {
    if (e.key === 'Escape' && st.a) {
      st.a = null;
      app.editor.updateStatus();
      return true;
    }
    return false;
  },
  overlay(app, d) {
    const c = st.cursor;
    if (c) d.circle(c, 3 / Math.max(app.editor.zoom, 0.02), { stroke: { color: PREVIEW, width: 1 } });
    if (st.a && c) d.line(st.a, c, { color: PREVIEW, width: 2, dash: [10, 3, 3, 3] });
  },
});

// ---------------------------------------------------------------------------
// Gable Over Door/Window and Delete Gable Over Opening (Edit Toolbar)

/** An opening's wall, if it is an exterior wall, with its outward normal. */
function exteriorHost(app: App, openingId: string): { wall: Wall; out: Vec2; u: Vec2 } | null {
  if (typeof app.store?.exteriorWalls !== 'function') return null;
  const o = app.store.data.openings.find((x) => x.id === openingId);
  if (!o) return null;
  const wall = app.store.data.walls.find((x) => x.id === o.wallId);
  if (!wall || !app.store.exteriorWalls(wall.levelId).some((w) => w.id === wall.id)) return null;
  if (wall.roof?.gable) return null; // not over a Full Gable Wall [M p.862]
  const L = dist(wall.a, wall.b);
  if (L < 1) return null;
  const u = scale(sub(wall.b, wall.a), 1 / L);
  const n = perp(u);
  const mid = scale(add(wall.a, wall.b), 0.5);
  const rooms = app.store.rooms(wall.levelId);
  const leftInside = rooms.some((r) => pointInPolygon(add(mid, scale(n, wall.thickness / 2 + 3)), r.center));
  return { wall, u, out: leftInside ? scale(n, -1) : n };
}

const openingRefs = (app: App, refs: EntityRef[]): string[] => (refs.every((r) => r.type === 'opening') ? refs.map((r) => r.id).filter((id) => !!exteriorHost(app, id)) : []);

/** Gable lines for openings: 12" past each side, openings within 30" on the same wall share one. */
export function gableLinesForOpenings(app: App, ids: string[]): GableLine[] {
  const byWall = new Map<string, { s0: number; s1: number; ids: string[] }[]>();
  for (const id of ids) {
    const o = app.store.data.openings.find((x) => x.id === id)!;
    const list = byWall.get(o.wallId) ?? [];
    list.push({ s0: o.offset - o.width / 2 - 12, s1: o.offset + o.width / 2 + 12, ids: [id] });
    byWall.set(o.wallId, list);
  }
  const out: GableLine[] = [];
  for (const spans of byWall.values()) {
    const host = exteriorHost(app, spans[0].ids[0])!;
    spans.sort((p, q) => p.s0 - q.s0);
    const merged: typeof spans = [];
    for (const sp of spans) {
      const last = merged[merged.length - 1];
      // The gap between the openings themselves (without the 12" each side).
      if (last && sp.s0 + 12 - (last.s1 - 12) <= 30) {
        last.s1 = Math.max(last.s1, sp.s1);
        last.ids.push(...sp.ids);
      } else merged.push({ ...sp, ids: [...sp.ids] });
    }
    const w = host.wall;
    const off = scale(host.out, w.thickness / 2 + 1);
    for (const sp of merged) {
      out.push({
        id: newId('gl'),
        levelId: w.levelId,
        a: round3(add(add(w.a, scale(host.u, sp.s0)), off)),
        b: round3(add(add(w.a, scale(host.u, sp.s1)), off)),
        openingId: sp.ids[0],
      });
    }
  }
  return out;
}

registerEditTool({
  id: 'roofs.gableOverOpening',
  label: 'Gable Over Door/Window',
  icon: 'roof.gableLine',
  order: 330,
  types: ['opening'],
  views: ['plan', '3d'],
  appliesTo: (app, refs) => openingRefs(app, refs).length > 0,
  description: 'Build a gable over the selected doors or windows the next time the roof is built.',
  run(app, refs) {
    const ids = openingRefs(app, refs);
    if (!ids.length) return;
    const lines = gableLinesForOpenings(app, ids);
    const covered = new Set(ids);
    app.store.commit((d) => {
      d.gableLines = [...(d.gableLines ?? []).filter((g) => !g.openingId || !covered.has(g.openingId)), ...lines];
    });
    rebuildHint(app);
  },
});

registerEditTool({
  id: 'roofs.deleteGableOverOpening',
  label: 'Delete Gable Over Opening',
  order: 331,
  types: ['opening'],
  views: ['plan', '3d'],
  appliesTo: (app, refs) => refs.every((r) => r.type === 'opening') && (app.store.data.gableLines ?? []).some((g) => g.openingId && refs.some((r) => r.id === g.openingId)),
  description: 'Remove the gable made over the selected doors or windows.',
  run(app, refs) {
    const ids = new Set(refs.map((r) => r.id));
    app.store.commit((d) => {
      d.gableLines = (d.gableLines ?? []).filter((g) => !g.openingId || !ids.has(g.openingId));
    });
    rebuildHint(app);
  },
});
