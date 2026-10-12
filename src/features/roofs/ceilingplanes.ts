// Ceiling Planes [M p.857-860]: manually drawn sloped ceilings (vaulted
// ceilings with their own pitch). They are drawn with the Ceiling Plane tool
// (planes.ts), shown in plan on the "Ceiling Planes" layer with dash-dot
// lines and a pitch label, built in 3D as a ceiling surface (the plane's
// underside, painted like a ceiling) on the ceilings layer, and edited in the
// Ceiling Plane Specification dialog. Build them over rooms whose flat
// ceiling is turned off, as in Chief.

import type { DrawingBuilder, Stroke } from '../../core/drawing';
import { add, labelPoint, scale, sub } from '../../core/geometry';
import { registerBuilder3D, registerDrawer, registerLayer, registerProps, type Field, type PropSection } from '../../core/registry';
import { roofHeightAt, type RoofPlane } from '../../core/shared';
import { formatArea, formatLength } from '../../core/units';
import { planArea, planeArea } from './analysis';
import { GeoBuilder, at, v3 } from './mesh';
import { planeHeights, setPlaneHeight, setPlanePitch } from './planeedit';
import { editPlane, findCeilingPlane } from './planes';
import { lineInside } from './poly';
import { pitchField, pitchText, roofSettings, verticalThickness } from './types';

export const CEILING_PLANE_LAYER = 'ceiling-planes';
const COLOR = '#7a6a9c';

registerLayer({ id: CEILING_PLANE_LAYER, name: 'Ceiling Planes', group: 'Architectural', order: 62, has3d: false });

// ---------------------------------------------------------------------------
// Plan

function drawCeilingPlane(d: DrawingBuilder, p: RoofPlane, degrees: boolean, print: boolean): void {
  const stroke: Stroke = { color: COLOR, width: 1, dash: [12, 3, 2, 3] };
  d.with({ ref: { type: 'ceilingPlane', id: p.id }, pick: 0.5 }, () => {
    if (!print) d.poly([...p.outline, p.outline[0]], { stroke: { color: 'rgba(0,0,0,0)', width: 1.5 } });
    d.poly([...p.outline, p.outline[0]], { stroke });
  });
  if (planArea(p.outline) < 144 * 9) return;
  // Beside the middle, so it doesn't sit on the label of the roof plane above it.
  const mid = labelPoint(p.outline);
  const along = { x: p.up.y, y: -p.up.x };
  const across = lineInside(p.outline, mid, along).find(([a, b]) => a <= 0 && b >= 0);
  const c = across ? add(mid, scale(along, Math.min(60, across[1] / 2))) : mid;
  d.text(c, p.pitch < 0.01 ? 'CLG FLAT' : `CLG ${pitchText(p.pitch, degrees)}`, { size: 6.5, color: COLOR, bold: true });
  const span = lineInside(p.outline, c, p.up).find(([a, b]) => a <= 0 && b >= 0);
  const len = Math.min(22, (span ? span[1] : 0) - 12);
  if (p.pitch < 0.01 || len < 8) return;
  const tail = add(c, scale(p.up, 7));
  const head = add(c, scale(p.up, 7 + len));
  d.line(tail, head, { color: COLOR, width: 0.8 });
  const back = scale(p.up, -5);
  const side = { x: -p.up.y * 2.4, y: p.up.x * 2.4 };
  d.polygon([head, add(add(head, back), side), sub(add(head, back), side)], { fill: COLOR });
}

registerDrawer({
  id: 'ceiling-planes',
  order: 59,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    const planes = (app.store.data.ceilingPlanes ?? []).filter((p) => p.levelId === level.id && p.outline.length >= 3);
    if (!planes.length) return;
    const deg = roofSettings(app.store.data.settings).pitchDegrees;
    d.with({ layer: CEILING_PLANE_LAYER }, () => {
      for (const p of planes) drawCeilingPlane(d, p, deg, opts.print);
    });
  },
});

// ---------------------------------------------------------------------------
// 3D: the ceiling surface (underside), the top of the framing and the edges.

registerBuilder3D({
  id: 'ceiling-planes',
  order: 43,
  build(ctx) {
    const rs = roofSettings(ctx.plan.settings);
    for (const p of ctx.plan.ceilingPlanes ?? []) {
      if (p.outline.length < 3 || !Number.isFinite(p.baseHeight)) continue;
      const key = `${p.id}:surface`;
      const mat = ctx.mat(key, rs.ceilingMaterial);
      const T = Math.max(1, p.thickness);
      const gb = new GeoBuilder();
      const h = (q: { x: number; y: number }): number => roofHeightAt(p, q);
      gb.polygon(mat, key, p.outline, [], (q) => at(q, h(q)), v3(0, -1, 0));
      gb.polygon(mat, key, p.outline, [], (q) => at(q, h(q) + T), v3(0, 1, 0));
      for (let i = 0; i < p.outline.length; i++) {
        const a = p.outline[i];
        const b = p.outline[(i + 1) % p.outline.length];
        const dvec = sub(b, a);
        const L = Math.hypot(dvec.x, dvec.y);
        if (L < 1e-6) continue;
        gb.quad(mat, key, at(a, h(a)), at(b, h(b)), at(b, h(b) + T), at(a, h(a) + T));
      }
      const mesh = gb.mesh();
      if (mesh) ctx.add(mesh, { layer: 'ceilings', ref: { type: 'ceilingPlane', id: p.id }, levelId: p.levelId, shadows: false });
    }
  },
});

// ---------------------------------------------------------------------------
// Ceiling Plane Specification

registerProps({
  id: 'ceilingPlane',
  type: 'ceilingPlane',
  order: 0,
  sections(app, ref): PropSection[] | null {
    const p = findCeilingPlane(app.store.data, ref.id);
    if (!p) return null;
    const rs = roofSettings(app.store.data.settings);
    const h = planeHeights(p);
    const edit = (fn: (x: RoofPlane) => void): void => editPlane(app, p.id, fn);
    const sec = Math.sqrt(1 + (p.pitch / 12) ** 2);
    const heights: Field[] = [
      { kind: 'length', label: 'Ridge Height', value: Math.round(h.ridge * 1000) / 1000, set: (v) => edit((x) => setPlaneHeight(x, 'ridge', v, 'baseline')) },
      { kind: 'length', label: 'Height Inside Wall', value: Math.round(h.baseline * 1000) / 1000, set: (v) => edit((x) => setPlaneHeight(x, 'baseline', v, 'pitch')) },
      pitchField('Pitch', p.pitch, rs.pitchDegrees, (v) => edit((x) => setPlanePitch(x, v, 'baseline'))),
      { kind: 'checkbox', label: 'Pitch in Degrees', value: rs.pitchDegrees, set: (v) => app.store.commit((d) => (d.settings.roofPitchDegrees = v)) },
    ];
    const measure: Field[] = [
      {
        kind: 'length',
        label: 'Structure Thickness',
        value: Math.round((p.thickness / sec) * 1000) / 1000,
        min: 0.5,
        max: 24,
        set: (v) => edit((x) => (x.thickness = verticalThickness(v, x.pitch))),
      },
      { kind: 'info', label: 'Vertical Rafter Depth', value: formatLength(p.thickness) },
      { kind: 'info', label: 'Top of Plate', value: formatLength(app.store.elevation(p.levelId) + (app.store.level(p.levelId)?.height ?? 0)) },
    ];
    const key = `${p.id}:surface`;
    return [
      { title: 'Height/Pitch', order: 0, panel: 'General', fields: heights },
      { title: 'Measurements', order: 1, panel: 'General', fields: measure },
      {
        title: 'Polyline',
        order: 2,
        panel: 'Polyline',
        fields: [
          { kind: 'info', label: 'Projected Area', value: formatArea(planArea(p.outline)) },
          { kind: 'info', label: 'Surface Area', value: formatArea(planeArea(p)) },
        ],
      },
      {
        title: 'Ceiling Surface',
        order: 3,
        panel: 'Materials',
        fields: [
          {
            kind: 'material',
            label: 'Ceiling Surface',
            value: app.store.data.materials[key] ?? rs.ceilingMaterial,
            set: (v) =>
              app.store.commit((d) => {
                if (v) d.materials[key] = v;
                else delete d.materials[key];
              }),
          },
        ],
      },
    ];
  },
});
