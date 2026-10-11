// Dormers: click on a roof plane to add one (gable, shed or hip). A dormer
// has a front wall with a window, two cheek walls, its own little roof
// (real roof planes in plan.roofPlanes, tagged with dormerId and rebuilt from
// the dormer) and cuts an opening in the plane it sits on.

import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { add, scale, type Vec2 } from '../../core/geometry';
import { newId, type PlanData } from '../../core/model';
import { registerBuilder3D, registerDrawer, registerEntityType, registerProps, registerTool, type Field, type PropSection } from '../../core/registry';
import type { RoofPlane } from '../../core/shared';
import { ROOF_LAYER, exteriorMaterialId } from './build3d';
import { dormerGeometry, hostPlaneAt, WALL_T, type DormerGeom } from './geom';
import { GeoBuilder, at } from './mesh';
import { roofSettings, type Dormer, type DormerType } from './types';

const findDormer = (d: PlanData, id: string): Dormer | undefined => (d.dormers ?? []).find((x) => x.id === id);
const hostOf = (d: PlanData, m: Dormer): RoofPlane | null => hostPlaneAt(d.roofPlanes ?? [], m.levelId, m.at, m.planeId);

const TYPE_LABEL: Record<DormerType, string> = { gable: 'Gable', shed: 'Shed', hip: 'Hip' };
const DEFAULT_PITCH: Record<DormerType, number> = { gable: 8, shed: 3, hip: 8 };

export const DORMER_DEFAULTS = { type: 'gable' as DormerType, width: 66, wallHeight: 48, overhang: 6, windowWidth: 36, windowHeight: 30 };

function geometryOf(d: PlanData, m: Dormer): DormerGeom | null {
  const host = hostOf(d, m);
  return host ? dormerGeometry(m, host, roofSettings(d.settings)) : null;
}

registerEntityType({
  id: 'dormer',
  title: (app, id) => `${TYPE_LABEL[findDormer(app.store.data, id)?.type ?? 'gable']} Dormer`,
  exists: (app, id) => !!findDormer(app.store.data, id),
  levelOf: (app, id) => findDormer(app.store.data, id)?.levelId,
  remove(d, id) {
    d.dormers = (d.dormers ?? []).filter((x) => x.id !== id);
    d.roofPlanes = (d.roofPlanes ?? []).filter((p) => p.dormerId !== id);
  },
  translate(d, id, delta) {
    const m = findDormer(d, id);
    if (m) m.at = add(m.at, delta);
  },
  copy(app, id) {
    const m = findDormer(app.store.data, id);
    return m ? { ...m } : null;
  },
  paste(d, data, levelId, delta) {
    const src = data as Dormer;
    if (!src?.at) return null;
    const id = newId('dm');
    d.dormers = [...(d.dormers ?? []), { ...src, id, levelId, at: add(src.at, delta) }];
    return id;
  },
});

registerProps({
  id: 'dormer',
  type: 'dormer',
  order: 0,
  sections(app, ref): PropSection[] | null {
    const m = findDormer(app.store.data, ref.id);
    if (!m) return null;
    const host = hostOf(app.store.data, m);
    const edit = (fn: (x: Dormer) => void): void =>
      app.store.commit((d) => {
        const x = findDormer(d, m.id);
        if (x) fn(x);
      });
    const fields: Field[] = [
      {
        kind: 'select',
        label: 'Type',
        value: m.type,
        options: (['gable', 'shed', 'hip'] as DormerType[]).map((t) => ({ value: t, label: TYPE_LABEL[t] })),
        set: (v) =>
          edit((x) => {
            const t = v as DormerType;
            if (x.pitch === DEFAULT_PITCH[x.type]) x.pitch = DEFAULT_PITCH[t];
            x.type = t;
          }),
      },
      { kind: 'length', label: 'Width', value: m.width, min: 24, max: 360, set: (v) => edit((x) => (x.width = v)) },
      { kind: 'length', label: 'Front wall height', value: m.wallHeight, min: 18, max: 144, set: (v) => edit((x) => (x.wallHeight = v)) },
      { kind: 'number', label: 'Roof pitch', value: m.pitch, min: 0.5, max: 24, step: 0.5, unit: '/12', set: (v) => edit((x) => (x.pitch = v)) },
      { kind: 'length', label: 'Overhang', value: m.overhang, min: 0, max: 36, set: (v) => edit((x) => (x.overhang = v)) },
      { kind: 'length', label: 'Window width', value: m.windowWidth, min: 0, max: 240, set: (v) => edit((x) => (x.windowWidth = v)) },
      { kind: 'length', label: 'Window height', value: m.windowHeight, min: 0, max: 120, set: (v) => edit((x) => (x.windowHeight = v)) },
      {
        kind: 'material',
        label: 'Walls',
        value: app.store.data.materials[`${m.id}:walls`] ?? null,
        set: (v) => app.store.commit((d) => (v ? (d.materials[`${m.id}:walls`] = v) : delete d.materials[`${m.id}:walls`])),
      },
    ];
    if (!host) fields.push({ kind: 'info', label: 'Roof', value: 'Not on a roof plane — move it onto one' });
    else if (host.pitch < 2) fields.push({ kind: 'info', label: 'Roof', value: 'The roof is too flat for a dormer' });
    else if (m.type === 'shed' && m.pitch >= host.pitch - 1) fields.push({ kind: 'info', label: 'Note', value: 'A shed dormer needs a lower pitch than its roof' });
    fields.push({ kind: 'button', label: 'Delete dormer', danger: true, run: () => app.editor.deleteSelection() });
    return [{ title: 'Dormer', order: 0, fields }];
  },
});

// ---------------------------------------------------------------------------
// Plan: front and cheek walls (the dormer's roof lines come from the roof drawer).

const WALL_FILL = '#6d7080';

function drawDormer(d: DrawingBuilder, g: DormerGeom, m: Dormer): void {
  const { toPlan } = g.frame;
  const w2 = Math.max(12, m.width) / 2;
  const rect = (x0: number, y0: number, x1: number, y1: number): Vec2[] => [toPlan(x0, y0), toPlan(x1, y0), toPlan(x1, y1), toPlan(x0, y1)];
  const cheekEnd = Math.max(...g.cheek.map((p) => p.x));
  d.polygon(rect(-w2, 0, w2, WALL_T), { fill: WALL_FILL });
  d.polygon(rect(-w2, 0, -w2 + WALL_T, cheekEnd), { fill: WALL_FILL });
  d.polygon(rect(w2 - WALL_T, 0, w2, cheekEnd), { fill: WALL_FILL });
  if (g.window) {
    const ww = g.window[1].x;
    d.polygon(rect(-ww, 0, ww, WALL_T), { fill: '#ffffff', stroke: { color: '#3d4a63', width: 0.75 } });
    d.line(toPlan(-ww, WALL_T / 2), toPlan(ww, WALL_T / 2), { color: '#3d4a63', width: 0.75 });
  }
}

registerDrawer({
  id: 'dormers',
  order: 62,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    const data = app.store.data;
    for (const m of data.dormers ?? []) {
      if (m.levelId !== level.id) continue;
      const g = geometryOf(data, m);
      d.with({ layer: 'roof', ref: { type: 'dormer', id: m.id }, pick: 2 }, () => {
        if (g) drawDormer(d, g, m);
        else d.circle(m.at, 8, { stroke: { color: '#c0392b', width: 1.5 } });
      });
    }
  },
});

// ---------------------------------------------------------------------------
// 3D: walls and window (the roof planes are built with the other roofs).

registerBuilder3D({
  id: 'dormers',
  order: 42,
  build(ctx) {
    for (const m of ctx.plan.dormers ?? []) {
      const g = geometryOf(ctx.plan, m);
      if (!g) continue;
      const { O, a, u, toPlan } = g.frame;
      const w2 = Math.max(12, m.width) / 2;
      const outside = ctx.mat(`${m.id}:walls`, exteriorMaterialId(ctx, m.levelId));
      const inside = ctx.mat(null, 'paint-white');
      const gb = new GeoBuilder();
      const key = `${m.id}:walls`;
      gb.verticalSolid(outside, key, O, a, u, g.front, g.window ? [g.window] : [], WALL_T, inside);
      gb.verticalSolid(outside, key, toPlan(-w2, 0), u, a, g.cheek, [], WALL_T, inside);
      gb.verticalSolid(outside, key, toPlan(w2, 0), u, scale(a, -1), g.cheek, [], WALL_T, inside);
      if (g.window) {
        const frame = ctx.mat(`${m.id}:frame`, 'window-frame-white');
        const glass = ctx.mat(`${m.id}:glass`, 'glass-clear');
        const trim = ctx.mat(`${m.id}:trim`, 'trim-white');
        const to3 = (x: number, y: number, z: number) => at(add(add(O, scale(a, x)), scale(u, z)), y);
        const [p0, , p2] = g.window;
        const x0 = p0.x;
        const x1 = p2.x;
        const y0 = p0.y;
        const y1 = p2.y;
        const fw = 2;
        // Frame in the wall opening, glass in the middle, casing outside.
        gb.box(frame, `${m.id}:frame`, to3, x0, x0 + fw, y0, y1, 0.5, 3);
        gb.box(frame, `${m.id}:frame`, to3, x1 - fw, x1, y0, y1, 0.5, 3);
        gb.box(frame, `${m.id}:frame`, to3, x0 + fw, x1 - fw, y0, y0 + fw, 0.5, 3);
        gb.box(frame, `${m.id}:frame`, to3, x0 + fw, x1 - fw, y1 - fw, y1, 0.5, 3);
        gb.box(frame, `${m.id}:frame`, to3, x0 + fw, x1 - fw, (y0 + y1) / 2 - 0.75, (y0 + y1) / 2 + 0.75, 0.3, 2.5);
        gb.box(glass, `${m.id}:glass`, to3, x0 + fw, x1 - fw, y0 + fw, y1 - fw, 1.6, 1.85);
        const cw = 3;
        gb.box(trim, `${m.id}:trim`, to3, x0 - cw, x0, y0 - 1, y1 + cw, -0.75, 0);
        gb.box(trim, `${m.id}:trim`, to3, x1, x1 + cw, y0 - 1, y1 + cw, -0.75, 0);
        gb.box(trim, `${m.id}:trim`, to3, x0, x1, y1, y1 + cw, -0.75, 0);
        gb.box(trim, `${m.id}:trim`, to3, x0 - cw - 1, x1 + cw + 1, y0 - 1.5, y0, -1.75, 1);
      }
      const mesh = gb.mesh();
      if (mesh) ctx.add(mesh, { layer: ROOF_LAYER, ref: { type: 'dormer', id: m.id }, levelId: m.levelId });
    }
  },
});

// ---------------------------------------------------------------------------
// Tool

const newDormer = { type: DORMER_DEFAULTS.type as DormerType, width: null as number | null };
const hover = { p: null as Vec2 | null };

function dormerDraft(app: App, p: Vec2): Dormer | null {
  const host = hostPlaneAt(app.store.data.roofPlanes ?? [], app.levelId, p);
  if (!host) return null;
  return {
    id: '',
    levelId: app.levelId,
    planeId: host.id,
    at: p,
    type: newDormer.type,
    width: newDormer.width ?? DORMER_DEFAULTS.width,
    wallHeight: DORMER_DEFAULTS.wallHeight,
    pitch: DEFAULT_PITCH[newDormer.type],
    overhang: DORMER_DEFAULTS.overhang,
    windowWidth: DORMER_DEFAULTS.windowWidth,
    windowHeight: DORMER_DEFAULTS.windowHeight,
  };
}

registerTool({
  id: 'dormer',
  label: 'Dormer',
  group: 'roof',
  menu: 'Build/Roof',
  order: 32,
  icon: '<svg viewBox="0 0 16 16"><path d="M1 14h14L11.5 5h-7z" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/><path d="M5.5 11.5V8.5L8 6.5l2.5 2v3" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/></svg>',
  hint: () => 'Click on a roof plane where the dormer’s front wall should stand.',
  deactivate() {
    hover.p = null;
  },
  pointerMove(_app, e) {
    hover.p = e.snap({ joints: false, walls: false }).point;
  },
  pointerDown(app, e) {
    if (e.button !== 0) return;
    const draft = dormerDraft(app, e.snap({ joints: false, walls: false }).point);
    if (!draft) {
      app.ui.toast('Click on a roof plane on this floor to place a dormer.', 'info');
      return;
    }
    const host = hostPlaneAt(app.store.data.roofPlanes ?? [], app.levelId, draft.at);
    if (host && host.pitch < 2) {
      app.ui.toast('That roof is too flat for a dormer.', 'info');
      return;
    }
    const id = newId('dm');
    app.store.commit((d) => {
      d.dormers = [...(d.dormers ?? []), { ...draft, id }];
    });
    app.setTool('select');
    app.select({ type: 'dormer', id });
  },
  overlay(app, d) {
    if (!hover.p) return;
    const draft = dormerDraft(app, hover.p);
    if (!draft) return;
    const host = hostOf(app.store.data, draft);
    const g = host ? dormerGeometry(draft, host, roofSettings(app.store.data.settings)) : null;
    if (!g) return;
    for (const p of g.planes) d.polygon(p.outline, { fill: 'rgba(47,125,225,0.14)', stroke: { color: '#2f7de1', width: 1 } });
  },
  idleProps(): PropSection[] {
    return [
      {
        title: 'New dormers',
        fields: [
          {
            kind: 'select',
            label: 'Type',
            value: newDormer.type,
            options: (['gable', 'shed', 'hip'] as DormerType[]).map((t) => ({ value: t, label: TYPE_LABEL[t] })),
            set: (v) => (newDormer.type = v as DormerType),
          },
          { kind: 'length', label: 'Width', value: newDormer.width ?? DORMER_DEFAULTS.width, min: 24, max: 360, set: (v) => (newDormer.width = v) },
        ],
      },
    ];
  },
});
