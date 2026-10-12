// Skylights and Roof Holes [M p.865-868]: drag a rectangle inside a roof
// plane to size one, or click for a 2'x2' one; rectangle, circle or oval.
// A skylight cuts an opening in its plane (plane.holes) and shows in plan as
// its outline with an X, in 3D as a curb, frame and glass; with Create Shaft
// to Room Below, drywall shaft sides run down to the ceiling of the room
// below, which gets a matching hole. A Roof Hole is the opening alone.

import type * as THREE from 'three';
import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { add, dist, dot, scale, sub, type Vec2 } from '../../core/geometry';
import { newId, type PlanData } from '../../core/model';
import { materialDefs, registerBuilder3D, registerDrawer, registerEntityType, registerFeature, registerMaterial, registerProps, registerTool, type Field, type PropSection } from '../../core/registry';
import { roofHeightAt, type RoofPlane } from '../../core/shared';
import { ceilingHoleSources } from '../ceilings/build';
import { ROOF_LAYER } from './build3d';
import { alongOf, hostPlaneAt, secantOf, skylightOutline, skylightShape } from './geom';
import { GeoBuilder, add3, at, norm3, scale3, v3, type V3 } from './mesh';
import { pitchText, roofSettings, type Skylight, type SkylightShape } from './types';

for (const m of [
  { id: 'window-frame-bronze', name: 'Window Frame Bronze', category: 'Windows', color: '#4b4036', roughness: 0.45, metalness: 0.3 },
  { id: 'glass-tinted', name: 'Tinted Glass', category: 'Glass', color: '#5d7385', roughness: 0.04, metalness: 0.25, opacity: 0.6, doubleSided: true },
]) {
  if (!materialDefs.get(m.id)) registerMaterial(m);
}

const findSky = (d: PlanData, id: string): Skylight | undefined => (d.skylights ?? []).find((s) => s.id === id);
const hostOf = (d: PlanData, s: Skylight): RoofPlane | null => hostPlaneAt(d.roofPlanes ?? [], s.levelId, s.center, s.planeId);

/** Chief: a click places a 2'x2' skylight [M p.825]. */
export const SKYLIGHT_DEFAULT = { width: 24, length: 24, curb: 5 };

const SHAPES: { value: SkylightShape; label: string }[] = [
  { value: 'rect', label: 'Rectangle' },
  { value: 'circle', label: 'Circle' },
  { value: 'oval', label: 'Oval' },
];

registerEntityType({
  id: 'skylight',
  title: (app, id) => (findSky(app.store.data, id)?.hole ? 'Roof Hole' : 'Skylight'),
  exists: (app, id) => !!findSky(app.store.data, id),
  levelOf: (app, id) => findSky(app.store.data, id)?.levelId,
  remove(d, id) {
    d.skylights = (d.skylights ?? []).filter((s) => s.id !== id);
  },
  translate(d, id, delta) {
    const s = findSky(d, id);
    if (s) s.center = add(s.center, delta);
  },
  copy(app, id) {
    const s = findSky(app.store.data, id);
    return s ? { ...s } : null;
  },
  paste(d, data, levelId, delta) {
    const src = data as Skylight;
    if (!src?.center) return null;
    const id = newId('sk');
    d.skylights = [...(d.skylights ?? []), { ...src, id, levelId, center: add(src.center, delta) }];
    return id;
  },
});

registerProps({
  id: 'skylight',
  type: 'skylight',
  order: 0,
  sections(app, ref): PropSection[] | null {
    const s = findSky(app.store.data, ref.id);
    if (!s) return null;
    const host = hostOf(app.store.data, s);
    const deg = roofSettings(app.store.data.settings).pitchDegrees;
    const edit = (fn: (x: Skylight) => void): void =>
      app.store.commit((d) => {
        const x = findSky(d, s.id);
        if (x) fn(x);
      });
    const round = s.shape === 'circle';
    const fields: Field[] = [
      { kind: 'select', label: 'Shape', value: s.shape ?? 'rect', options: SHAPES, set: (v) => edit((x) => (x.shape = v === 'circle' || v === 'oval' ? v : undefined)) },
      {
        kind: 'length',
        label: round ? 'Diameter' : 'Width',
        value: s.width,
        min: 8,
        max: 240,
        set: (v) =>
          edit((x) => {
            x.width = v;
            if (x.shape === 'circle') x.length = v;
          }),
      },
    ];
    if (!round) fields.push({ kind: 'length', label: 'Length (on slope)', value: s.length, min: 8, max: 360, set: (v) => edit((x) => (x.length = v)) });
    if (!s.hole) fields.push({ kind: 'length', label: 'Curb Height', value: s.curb ?? SKYLIGHT_DEFAULT.curb, min: 1, max: 24, set: (v) => edit((x) => (x.curb = v)) });
    fields.push({ kind: 'checkbox', label: 'Create Shaft to Room Below', value: !!s.shaft, set: (v) => edit((x) => (x.shaft = v || undefined)) });
    fields.push({ kind: 'info', label: 'Roof', value: host ? `${pitchText(host.pitch, deg)} plane` : 'Not on a roof plane — move it onto one' });
    const sections: PropSection[] = [{ title: s.hole ? 'Roof Hole' : 'Skylight', order: 0, panel: 'General', fields }];
    if (!s.hole) {
      sections.push({
        title: 'Materials',
        order: 1,
        panel: 'Materials',
        fields: [
          {
            kind: 'material',
            label: 'Frame',
            value: app.store.data.materials[`${s.id}:frame`] ?? 'window-frame-bronze',
            set: (v) => app.store.commit((d) => (v ? (d.materials[`${s.id}:frame`] = v) : delete d.materials[`${s.id}:frame`])),
          },
          {
            kind: 'material',
            label: 'Glass',
            value: app.store.data.materials[`${s.id}:glass`] ?? 'glass-tinted',
            set: (v) => app.store.commit((d) => (v ? (d.materials[`${s.id}:glass`] = v) : delete d.materials[`${s.id}:glass`])),
          },
        ],
      });
    }
    return sections;
  },
});

// ---------------------------------------------------------------------------
// Plan

const SKY_LINE = '#3d4a63';

function drawSkylight(d: DrawingBuilder, s: Skylight, outline: Vec2[], orphan: boolean): void {
  const color = orphan ? '#c0392b' : SKY_LINE;
  d.polygon(outline, { fill: s.hole ? 'rgba(0,0,0,0.04)' : 'rgba(160,200,235,0.28)', stroke: { color, width: 1, dash: s.hole ? [6, 3] : undefined } });
  if (s.hole) return;
  // The X across the opening (corner to corner, or across the round shape's box).
  const n = outline.length;
  const q = n === 4 ? outline : [outline[Math.round(n * 0.125) % n], outline[Math.round(n * 0.375) % n], outline[Math.round(n * 0.625) % n], outline[Math.round(n * 0.875) % n]];
  d.line(q[0], q[2], { color, width: 0.6 });
  d.line(q[1], q[3], { color, width: 0.6 });
}

function outlineOf(data: PlanData, s: Skylight): { outline: Vec2[]; host: RoofPlane | null } {
  const host = hostOf(data, s);
  if (host) return { outline: skylightOutline(s, host), host };
  return { outline: skylightShape(s).map((q) => add(s.center, q)), host: null };
}

registerDrawer({
  id: 'skylights',
  order: 61,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    const data = app.store.data;
    for (const s of data.skylights ?? []) {
      if (s.levelId !== level.id) continue;
      const { outline, host } = outlineOf(data, s);
      d.with({ layer: 'roof', ref: { type: 'skylight', id: s.id }, pick: 2 }, () => drawSkylight(d, s, outline, !host));
    }
  },
});

// ---------------------------------------------------------------------------
// 3D

/** A frame on a plane at p: x along the eave, y up the slope, z out of the roof (world inches). */
export function planeFrame(plane: RoofPlane, p: Vec2): (x: number, y: number, z: number) => V3 {
  const a = alongOf(plane);
  const k = plane.pitch / 12;
  let X: V3 = v3(a.x, 0, a.y);
  const Y = norm3(v3(plane.up.x, k, plane.up.y));
  let N = norm3({ x: X.y * Y.z - X.z * Y.y, y: X.z * Y.x - X.x * Y.z, z: X.x * Y.y - X.y * Y.x });
  if (N.y < 0) {
    X = scale3(X, -1);
    N = scale3(N, -1);
  }
  const O = v3(p.x, roofHeightAt(plane, p), p.y);
  return (x, y, z) => add3(add3(add3(O, scale3(X, x)), scale3(Y, y)), scale3(N, z));
}

/** A ring (extruded band) around a closed shape in a plane frame: inner `pts`, outward by `t`, between z0 and z1. */
function ring(gb: GeoBuilder, mat: THREE.Material, key: string, to3: (x: number, y: number, z: number) => V3, pts: Vec2[], t: number, z0: number, z1: number): void {
  const n = pts.length;
  const outer = pts.map((p, i) => {
    const prev = pts[(i - 1 + n) % n];
    const next = pts[(i + 1) % n];
    const e1 = { x: p.x - prev.x, y: p.y - prev.y };
    const e2 = { x: next.x - p.x, y: next.y - p.y };
    const n1 = norm2({ x: e1.y, y: -e1.x });
    const n2 = norm2({ x: e2.y, y: -e2.x });
    const m = norm2({ x: n1.x + n2.x, y: n1.y + n2.y });
    const c = Math.max(0.3, m.x * n1.x + m.y * n1.y);
    return { x: p.x + (m.x * t) / c, y: p.y + (m.y * t) / c };
  });
  const P = (q: Vec2, z: number): V3 => to3(q.x, q.y, z);
  const centre = to3(0, 0, (z0 + z1) / 2);
  for (let i = 0; i < n; i++) {
    const j = (i + 1) % n;
    const wantOut = (a: V3, b: V3): V3 => ({ x: (a.x + b.x) / 2 - centre.x, y: 0, z: (a.z + b.z) / 2 - centre.z });
    gb.quad(mat, key, P(outer[i], z0), P(outer[j], z0), P(outer[j], z1), P(outer[i], z1), wantOut(P(outer[i], z0), P(outer[j], z0)));
    const ins = wantOut(P(pts[i], z0), P(pts[j], z0));
    gb.quad(mat, key, P(pts[i], z0), P(pts[j], z0), P(pts[j], z1), P(pts[i], z1), { x: -ins.x, y: -ins.y, z: -ins.z });
    gb.quad(mat, key, P(pts[i], z1), P(pts[j], z1), P(outer[j], z1), P(outer[i], z1), sub3v(to3(0, 0, 1), to3(0, 0, 0)));
  }
}

const norm2 = (v: Vec2): Vec2 => {
  const l = Math.hypot(v.x, v.y);
  return l > 1e-12 ? { x: v.x / l, y: v.y / l } : { x: 0, y: 0 };
};
const sub3v = (a: V3, b: V3): V3 => ({ x: a.x - b.x, y: a.y - b.y, z: a.z - b.z });

registerBuilder3D({
  id: 'skylights',
  order: 41,
  build(ctx) {
    for (const s of ctx.plan.skylights ?? []) {
      const host = hostOf(ctx.plan, s);
      if (!host) continue;
      if (!s.hole) {
        const to3 = planeFrame(host, s.center);
        const frame = ctx.mat(`${s.id}:frame`, 'window-frame-bronze');
        const glass = ctx.mat(`${s.id}:glass`, 'glass-tinted');
        const gb = new GeoBuilder();
        const curb = s.curb ?? SKYLIGHT_DEFAULT.curb;
        const z0 = -host.thickness / secantOf(host) + 0.5;
        const pts = skylightShape(s);
        // Curb walls around the opening, then the cladding frame on top, overhanging the curb.
        ring(gb, frame, `${s.id}:frame`, to3, pts, 1.5, z0, curb);
        const inset = pts.map((p) => {
          const l = Math.hypot(p.x, p.y);
          return l > 1 ? { x: p.x * (1 - 1 / l), y: p.y * (1 - 1 / l) } : p;
        });
        ring(gb, frame, `${s.id}:frame`, to3, inset, 3.25, curb, curb + 1.5);
        gb.polygon(glass, `${s.id}:glass`, inset, [], (q) => to3(q.x, q.y, curb + 0.9), sub3v(to3(0, 0, 1), to3(0, 0, 0)));
        const mesh = gb.mesh();
        if (mesh) {
          // The preview looks down at the skylight from its downslope side.
          mesh.userData.previewDir = { x: -host.up.x * 0.7, y: 1, z: -host.up.y * 0.7 };
          ctx.add(mesh, { layer: ROOF_LAYER, ref: { type: 'skylight', id: s.id }, levelId: s.levelId });
        }
      }
      if (s.shaft) {
        // Drywall shaft from the roof's underside down to the ceiling of the room below.
        const outline = skylightOutline(s, host);
        const level = ctx.store.level(s.levelId);
        if (!level) continue;
        const bottom = level.elevation + level.height;
        const under = (q: Vec2): number => roofHeightAt(host, q) - host.thickness;
        const mat = ctx.mat(`${s.id}:shaft`, roofSettings(ctx.plan.settings).ceilingMaterial);
        const gb = new GeoBuilder();
        const c = outline.reduce((acc, q) => add(acc, scale(q, 1 / outline.length)), { x: 0, y: 0 });
        for (let i = 0; i < outline.length; i++) {
          const p = outline[i];
          const q = outline[(i + 1) % outline.length];
          if (dist(p, q) < 1e-6 || under(p) <= bottom || under(q) <= bottom) continue;
          const mid = scale(add(p, q), 0.5);
          const inward = sub(c, mid);
          gb.quad(mat, `${s.id}:shaft`, at(p, bottom), at(q, bottom), at(q, under(q)), at(p, under(p)), v3(inward.x, 0, inward.y));
        }
        const mesh = gb.mesh();
        if (mesh) ctx.add(mesh, { layer: 'ceilings', ref: { type: 'skylight', id: s.id }, levelId: s.levelId, shadows: false });
      }
    }
  },
});

/** Ceiling holes under skylight shafts (the ceilings feature cuts them from the room's ceiling). */
function shaftHoles(plan: PlanData, levelId: string): Vec2[][] {
  const out: Vec2[][] = [];
  for (const s of plan.skylights ?? []) {
    if (!s.shaft || s.levelId !== levelId) continue;
    const host = hostOf(plan, s);
    if (host) out.push(skylightOutline(s, host));
  }
  return out;
}

registerFeature({
  id: 'roofs-skylight-shafts',
  init() {
    ceilingHoleSources.push((ctx, levelId) => shaftHoles(ctx.plan, levelId));
  },
});

// ---------------------------------------------------------------------------
// Tools: Skylight and Roof Hole

interface SkyToolState {
  start: Vec2 | null;
  plane: RoofPlane | null;
  cursor: Vec2 | null;
}

const newSky = { shape: 'rect' as SkylightShape, shaft: false };

/** The skylight a drag from `a` to `b` on a plane makes (a click: Chief's 2'x2'). */
export function draftSkylight(plane: RoofPlane, a: Vec2, b: Vec2 | null, shape: SkylightShape): Pick<Skylight, 'center' | 'width' | 'length' | 'shape'> {
  if (!b || dist(a, b) < 6) return { center: a, width: SKYLIGHT_DEFAULT.width, length: SKYLIGHT_DEFAULT.length, shape };
  const al = alongOf(plane);
  const dx = Math.abs(dot(sub(b, a), al));
  const dy = Math.abs(dot(sub(b, a), plane.up)) * secantOf(plane);
  const width = Math.max(8, Math.round(dx));
  const length = shape === 'circle' ? width : Math.max(8, Math.round(dy));
  return { center: scale(add(a, b), 0.5), width, length, shape };
}

function skyTool(hole: boolean): Parameters<typeof registerTool>[0] {
  const st: SkyToolState = { start: null, plane: null, cursor: null };
  const planeAt = (app: App, p: Vec2): RoofPlane | null => hostPlaneAt(app.store.data.roofPlanes ?? [], app.levelId, p);
  const name = hole ? 'roof hole' : 'skylight';
  return {
    id: hole ? 'roof.hole' : 'skylight',
    label: hole ? 'Roof Hole' : 'Skylight',
    group: 'roof',
    menu: 'Build/Roof',
    order: hole ? 31.5 : 31,
    icon: hole
      ? '<svg viewBox="0 0 16 16"><path d="M1.5 13.5h13L11 3.5H5z" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/><rect x="6" y="6.5" width="4" height="4.5" fill="none" stroke="currentColor" stroke-width="1" stroke-dasharray="1.5 1"/></svg>'
      : '<svg viewBox="0 0 16 16"><path d="M1.5 13.5h13L11 3.5H5z" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/><rect x="6" y="6.5" width="4" height="4.5" fill="currentColor" opacity=".35" stroke="currentColor" stroke-width="1"/></svg>',
    hint: () => (st.start ? `Drag to size the ${name}; release to place it.` : `Drag a rectangle inside a roof plane to size a ${name}, or click for a 2′×2′ one.`),
    deactivate() {
      st.start = null;
      st.plane = null;
      st.cursor = null;
    },
    pointerMove(_app, e) {
      st.cursor = e.snap({ joints: false, walls: false }).point;
    },
    pointerDown(app, e) {
      if (e.button !== 0) return;
      const p = e.snap({ joints: false, walls: false }).point;
      const plane = planeAt(app, p);
      if (!plane) {
        app.ui.toast(`Click inside a roof plane on this floor to place a ${name}.`, 'info');
        return;
      }
      st.start = p;
      st.plane = plane;
      app.editor.updateStatus();
    },
    pointerUp(app, e) {
      const start = st.start;
      const plane = st.plane;
      st.start = null;
      st.plane = null;
      if (!start || !plane) return;
      const end = e.snap({ joints: false, walls: false }).point;
      const draft = draftSkylight(plane, start, end, newSky.shape);
      const id = newId('sk');
      const sky: Skylight = { id, levelId: app.levelId, planeId: plane.id, center: draft.center, width: draft.width, length: draft.length };
      if (newSky.shape !== 'rect') sky.shape = newSky.shape;
      if (hole) sky.hole = true;
      else sky.curb = SKYLIGHT_DEFAULT.curb;
      if (newSky.shaft) sky.shaft = true;
      app.store.commit((d) => {
        d.skylights = [...(d.skylights ?? []), sky];
      });
      app.editor.updateStatus();
    },
    overlay(app, d) {
      const c = st.cursor;
      if (!c) return;
      const plane = st.plane ?? planeAt(app, c);
      if (!plane) return;
      const draft = draftSkylight(plane, st.start ?? c, st.start ? c : null, newSky.shape);
      d.polygon(skylightOutline(draft, plane), { fill: 'rgba(47,125,225,0.18)', stroke: { color: '#2f7de1', width: 1.25 } });
    },
    idleProps(): PropSection[] {
      return [
        {
          title: hole ? 'New roof holes' : 'New skylights',
          fields: [
            { kind: 'select', label: 'Shape', value: newSky.shape, options: SHAPES, set: (v) => (newSky.shape = v === 'circle' || v === 'oval' ? v : 'rect') },
            { kind: 'checkbox', label: 'Create Shaft to Room Below', value: newSky.shaft, set: (v) => (newSky.shaft = v) },
          ],
        },
      ];
    },
  };
}

registerTool(skyTool(false));
registerTool(skyTool(true));
