// Skylights: click inside a roof plane to set a 2'x4' skylight aligned with
// the slope. It cuts an opening in the plane (plane.holes), shows in the plan
// as a rectangle with an X and in 3D as a curb, frame and glass.

import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { add, type Vec2 } from '../../core/geometry';
import { newId, type PlanData } from '../../core/model';
import { registerBuilder3D, registerDrawer, registerEntityType, registerMaterial, materialDefs, registerProps, registerTool, type PropSection } from '../../core/registry';
import { roofHeightAt, type RoofPlane } from '../../core/shared';
import { alongOf, hostPlaneAt, secantOf, skylightRect } from './geom';
import { GeoBuilder, add3, norm3, scale3, v3, type V3 } from './mesh';
import { ROOF_LAYER } from './build3d';
import { pitchText, type Skylight } from './types';

for (const m of [
  { id: 'window-frame-bronze', name: 'Window Frame Bronze', category: 'Windows', color: '#4b4036', roughness: 0.45, metalness: 0.3 },
  { id: 'glass-tinted', name: 'Tinted Glass', category: 'Glass', color: '#5d7385', roughness: 0.04, metalness: 0.25, opacity: 0.6, doubleSided: true },
]) {
  if (!materialDefs.get(m.id)) registerMaterial(m);
}

const findSky = (d: PlanData, id: string): Skylight | undefined => (d.skylights ?? []).find((s) => s.id === id);
const hostOf = (d: PlanData, s: Skylight): RoofPlane | null => hostPlaneAt(d.roofPlanes ?? [], s.levelId, s.center, s.planeId);

export const SKYLIGHT_DEFAULT = { width: 24, length: 48, curb: 5 };

registerEntityType({
  id: 'skylight',
  title: () => 'Skylight',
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
    const edit = (fn: (x: Skylight) => void): void =>
      app.store.commit((d) => {
        const x = findSky(d, s.id);
        if (x) fn(x);
      });
    return [
      {
        title: 'Skylight',
        order: 0,
        fields: [
          { kind: 'length', label: 'Width', value: s.width, min: 8, max: 144, set: (v) => edit((x) => (x.width = v)) },
          { kind: 'length', label: 'Length (on slope)', value: s.length, min: 8, max: 240, set: (v) => edit((x) => (x.length = v)) },
          { kind: 'length', label: 'Curb height', value: s.curb ?? SKYLIGHT_DEFAULT.curb, min: 1, max: 24, set: (v) => edit((x) => (x.curb = v)) },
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
          { kind: 'info', label: 'Roof', value: host ? `${pitchText(host.pitch)} plane` : 'Not on a roof plane — move it onto one' },
          { kind: 'button', label: 'Delete skylight', danger: true, run: () => app.editor.deleteSelection() },
        ],
      },
    ];
  },
});

// ---------------------------------------------------------------------------
// Plan

const SKY_LINE = '#3d4a63';

function drawSkylight(d: DrawingBuilder, rect: Vec2[], orphan: boolean): void {
  const color = orphan ? '#c0392b' : SKY_LINE;
  d.polygon(rect, { fill: 'rgba(160,200,235,0.28)', stroke: { color, width: 1 } });
  d.line(rect[0], rect[2], { color, width: 0.6 });
  d.line(rect[1], rect[3], { color, width: 0.6 });
}

registerDrawer({
  id: 'skylights',
  order: 61,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    const data = app.store.data;
    for (const s of data.skylights ?? []) {
      if (s.levelId !== level.id) continue;
      const host = hostOf(data, s);
      const rect = host
        ? skylightRect(s, host)
        : [add(s.center, { x: -s.width / 2, y: -s.length / 2 }), add(s.center, { x: s.width / 2, y: -s.length / 2 }), add(s.center, { x: s.width / 2, y: s.length / 2 }), add(s.center, { x: -s.width / 2, y: s.length / 2 })];
      d.with({ layer: 'roof', ref: { type: 'skylight', id: s.id }, pick: 2 }, () => drawSkylight(d, rect, !host));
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

registerBuilder3D({
  id: 'skylights',
  order: 41,
  build(ctx) {
    for (const s of ctx.plan.skylights ?? []) {
      const host = hostOf(ctx.plan, s);
      if (!host) continue;
      const to3 = planeFrame(host, s.center);
      const frame = ctx.mat(`${s.id}:frame`, 'window-frame-bronze');
      const glass = ctx.mat(`${s.id}:glass`, 'glass-tinted');
      const gb = new GeoBuilder();
      const w = s.width / 2;
      const l = s.length / 2;
      const curb = s.curb ?? SKYLIGHT_DEFAULT.curb;
      const t = 1.5;
      const z0 = -host.thickness / secantOf(host) + 0.5;
      // Curb walls around the opening.
      gb.box(frame, `${s.id}:frame`, to3, -w - t, -w, -l - t, l + t, z0, curb);
      gb.box(frame, `${s.id}:frame`, to3, w, w + t, -l - t, l + t, z0, curb);
      gb.box(frame, `${s.id}:frame`, to3, -w, w, -l - t, -l, z0, curb);
      gb.box(frame, `${s.id}:frame`, to3, -w, w, l, l + t, z0, curb);
      // Cladding frame on top, overhanging the curb.
      const f0 = curb;
      const f1 = curb + 1.5;
      const o = t + 0.75;
      gb.box(frame, `${s.id}:frame`, to3, -w - o, -w + 1, -l - o, l + o, f0, f1);
      gb.box(frame, `${s.id}:frame`, to3, w - 1, w + o, -l - o, l + o, f0, f1);
      gb.box(frame, `${s.id}:frame`, to3, -w + 1, w - 1, -l - o, -l + 1, f0, f1);
      gb.box(frame, `${s.id}:frame`, to3, -w + 1, w - 1, l - 1, l + o, f0, f1);
      gb.box(glass, `${s.id}:glass`, to3, -w + 1, w - 1, -l + 1, l - 1, f0 + 0.9, f0 + 1.15);
      const mesh = gb.mesh();
      if (mesh) ctx.add(mesh, { layer: ROOF_LAYER, ref: { type: 'skylight', id: s.id }, levelId: s.levelId });
    }
  },
});

// ---------------------------------------------------------------------------
// Tool

const hover = { p: null as Vec2 | null };

function skylightAt(app: App, p: Vec2): { plane: RoofPlane; center: Vec2 } | null {
  const plane = hostPlaneAt(app.store.data.roofPlanes ?? [], app.levelId, p);
  return plane ? { plane, center: p } : null;
}

registerTool({
  id: 'skylight',
  label: 'Skylight',
  group: 'roof',
  menu: 'Build/Roof',
  order: 31,
  icon: '<svg viewBox="0 0 16 16"><path d="M1.5 13.5h13L11 3.5H5z" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/><rect x="6" y="6.5" width="4" height="4.5" fill="currentColor" opacity=".35" stroke="currentColor" stroke-width="1"/></svg>',
  hint: () => 'Click inside a roof plane to add a 2′×4′ skylight aligned with the slope.',
  deactivate() {
    hover.p = null;
  },
  pointerMove(_app, e) {
    hover.p = e.snap({ joints: false, walls: false }).point;
  },
  pointerDown(app, e) {
    if (e.button !== 0) return;
    const p = e.snap({ joints: false, walls: false }).point;
    const at = skylightAt(app, p);
    if (!at) {
      app.ui.toast('Click inside a roof plane on this floor to place a skylight.', 'info');
      return;
    }
    const id = newId('sk');
    app.store.commit((d) => {
      d.skylights = [...(d.skylights ?? []), { id, levelId: app.levelId, planeId: at.plane.id, center: at.center, width: SKYLIGHT_DEFAULT.width, length: SKYLIGHT_DEFAULT.length, curb: SKYLIGHT_DEFAULT.curb }];
    });
  },
  overlay(app, d) {
    if (!hover.p) return;
    const at = skylightAt(app, hover.p);
    if (!at) return;
    const rect = skylightRect({ center: at.center, width: SKYLIGHT_DEFAULT.width, length: SKYLIGHT_DEFAULT.length }, at.plane);
    d.polygon(rect, { fill: 'rgba(47,125,225,0.18)', stroke: { color: '#2f7de1', width: 1.25 } });
  },
});
