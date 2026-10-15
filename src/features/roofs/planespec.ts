// The Roof Plane Specification dialog's panels [M p.845-849], as property
// sections: GENERAL (framing method; Top of Plate, Ridge Top, Baseline and
// Fascia Top heights and Pitch, interlocked about a lock; measurements,
// overhang, Mark as Edited), OPTIONS (cut, boxed eave), STRUCTURE, RAFTER
// TAILS, RIDGE CAPS, GUTTER, FRIEZE, SHADOW BOARDS, POLYLINE (areas) and
// MATERIALS. Heights are absolute, from Floor 1's 0" datum, like Chief.

import type { App } from '../../core/app';
import { dist, dot, perp, scale, sub } from '../../core/geometry';
import type { PlanData } from '../../core/model';
import { registerProps, type Field, type PropSection } from '../../core/registry';
import type { RoofPlane } from '../../core/shared';
import { formatArea, formatLength } from '../../core/units';
import { isRaked } from '../walls/data';
import { planArea, planeArea } from './analysis';
import { planeHeights, runOf, setPlaneHeight, setPlaneOverhang, setPlanePitch, type HeightKind, type HeightLock } from './planeedit';
import { editPlane, findPlane } from './planes';
import { pitchField, pitchText, planeSettings, roofingFor, roofSettings, verticalThickness, type RoofPlaneOptions } from './types';

/** The lock (pivot) for height and pitch edits; Chief remembers it while the program runs. */
let lock: HeightLock = 'baseline';

/** The wall top plate under a plane's baseline (absolute), or null where no wall bears it. */
export function topOfPlate(d: PlanData, p: RoofPlane, elevation: number): number | null {
  const L = dist(p.baseA, p.baseB);
  if (L < 1) return null;
  const u = scale(sub(p.baseB, p.baseA), 1 / L);
  const n = perp(u);
  let best: number | null = null;
  for (const w of d.walls) {
    if (w.levelId !== p.levelId) continue;
    const wl = dist(w.a, w.b);
    if (wl < 1) continue;
    const wu = scale(sub(w.b, w.a), 1 / wl);
    if (Math.abs(wu.x * u.y - wu.y * u.x) > 0.03) continue;
    // The baseline runs over the wall's outer face, and along it.
    const off = Math.abs(dot(sub(w.a, p.baseA), n));
    if (Math.abs(off - w.thickness / 2) > 1.5) continue;
    const s0 = dot(sub(w.a, p.baseA), u);
    const s1 = dot(sub(w.b, p.baseA), u);
    if (Math.max(s0, s1) < -1 || Math.min(s0, s1) > L + 1) continue;
    // A raked wall: its highest top under the baseline (the same whole or split where walls tee into it).
    const top = (x: number): number => w.height + ((w.heightB ?? w.height) - w.height) * Math.max(0, Math.min(1, (x - s0) / (s1 - s0)));
    const h = isRaked(w) ? Math.max(top(Math.max(Math.min(s0, s1), 0)), top(Math.min(Math.max(s0, s1), L))) : w.height;
    best = Math.max(best ?? -Infinity, elevation + h);
  }
  return best;
}

function sectionsFor(app: App, p: RoofPlane): PropSection[] {
  const d = app.store.data;
  const rs = roofSettings(d.settings);
  const eff = planeSettings(rs, p);
  const deg = rs.pitchDegrees;
  const h = planeHeights(p);
  const sec = Math.sqrt(1 + (p.pitch / 12) ** 2);
  const elev = app.store.elevation(p.levelId);
  const plate = topOfPlate(d, p, elev);
  const surfaceKey = `${p.id}:surface`;
  const edit = (fn: (x: RoofPlane) => void): void => editPlane(app, p.id, fn);
  const setOpt = (k: keyof RoofPlaneOptions, v: RoofPlaneOptions[keyof RoofPlaneOptions]): void =>
    edit((x) => {
      const o: RoofPlaneOptions = { ...(x.options ?? {}) };
      // A value equal to the Build Roof default is stored as "use the default".
      const def = (rs as unknown as Record<string, unknown>)[k];
      if (v === def) delete o[k];
      else (o as Record<string, unknown>)[k] = v;
      if (Object.keys(o).length) x.options = o;
      else delete x.options;
    });
  const height = (label: string, which: HeightKind): Field => ({
    kind: 'length',
    label: lock === which ? `${label} (locked)` : label,
    value: Math.round(h[which] * 1000) / 1000,
    set: (v) => edit((x) => setPlaneHeight(x, which, v, lock)),
  });

  const general: Field[] = [
    {
      kind: 'select',
      label: 'Framing Method',
      value: p.framing ?? rs.roofFraming,
      options: [
        { value: 'trusses', label: 'Trusses' },
        { value: 'rafters', label: 'Rafters' },
      ],
      set: (v) => edit((x) => (x.framing = v === 'trusses' ? 'trusses' : 'rafters')),
    },
  ];
  const heights: Field[] = [
    { kind: 'info', label: 'Top of Plate', value: plate === null ? 'N/A' : formatLength(plate) },
    height('Ridge Top Height', 'ridge'),
    height('Baseline Height', 'baseline'),
    height('Fascia Top Height', 'fascia'),
    pitchField(lock === 'pitch' ? 'Pitch (locked)' : 'Pitch', p.pitch, deg, (v) => edit((x) => setPlanePitch(x, v, lock))),
    {
      kind: 'select',
      label: 'Lock',
      value: lock,
      options: [
        { value: 'ridge', label: 'Ridge Top Height' },
        { value: 'baseline', label: 'Baseline Height' },
        { value: 'fascia', label: 'Fascia Top Height' },
        { value: 'pitch', label: 'Pitch' },
      ],
      set: (v) => {
        lock = v === 'ridge' || v === 'fascia' || v === 'pitch' ? v : 'baseline';
        // Re-render the dialog (and the Object Properties window) to show the new lock.
        app.store.mutateWithoutHistory(() => {});
        app.ui.refreshPanels();
      },
    },
    { kind: 'checkbox', label: 'Pitch in Degrees', value: deg, set: (v) => app.store.commit((x) => (x.settings.roofPitchDegrees = v)) },
    { kind: 'info', label: 'Angle', value: pitchText(p.pitch, true) },
  ];
  const measure: Field[] = [
    {
      kind: 'length',
      label: 'Structure Thickness',
      value: Math.round((p.thickness / sec) * 1000) / 1000,
      min: 0.5,
      max: 48,
      set: (v) => edit((x) => (x.thickness = verticalThickness(v, x.pitch))),
    },
    { kind: 'info', label: 'Vertical Structure Depth', value: formatLength(p.thickness) },
    {
      kind: 'length',
      label: 'Overhang from Baseline',
      value: Math.max(0, Math.round(-h.runFascia * 1000) / 1000),
      min: 0,
      max: 120,
      set: (v) => edit((x) => setPlaneOverhang(x, v)),
    },
  ];
  if (p.auto || p.edited) {
    measure.push({
      kind: 'checkbox',
      label: 'Mark as Edited',
      value: !!p.edited,
      set: (v) =>
        app.store.commit((x) => {
          const q = findPlane(x, p.id);
          if (!q) return;
          if (v) {
            q.auto = false;
            q.edited = true;
          } else {
            // Unmarked: the plane is automatic again and the next rebuild replaces it.
            q.auto = true;
            delete q.edited;
          }
        }),
    });
  } else measure.push({ kind: 'info', label: 'Kind', value: 'Manual Roof Plane' });

  const optCheck = (label: string, k: 'gutters' | 'frieze' | 'shadowBoards' | 'rafterTails' | 'ridgeCaps'): Field => ({
    kind: 'checkbox',
    label,
    value: eff[k],
    set: (v) => setOpt(k, v),
  });
  const options: Field[] = [
    {
      kind: 'select',
      label: 'Cut',
      value: eff.cut,
      options: [
        { value: 'square', label: 'Square Cut' },
        { value: 'plumb', label: 'Plumb Cut' },
      ],
      set: (v) => setOpt('cut', v === 'square' ? 'square' : 'plumb'),
    },
    { kind: 'checkbox', label: 'Boxed Eave', value: eff.soffit === 'boxed', set: (v) => setOpt('soffit', v ? 'boxed' : 'sloped') },
  ];
  if (eff.soffit === 'boxed') options.push({ kind: 'checkbox', label: 'Flush Eave', value: eff.flushEave, set: (v) => setOpt('flushEave', v) });
  if (p.options) options.push({ kind: 'button', label: 'Use Build Roof Defaults', run: () => edit((x) => delete x.options) });

  const area = planeArea(p);
  const projected = planArea(p.outline);
  const overhangPlan = projectedOverhang(p);
  let perimeter = 0;
  for (let i = 0; i < p.outline.length; i++) {
    const a = p.outline[i];
    const b = p.outline[(i + 1) % p.outline.length];
    perimeter += Math.hypot(dist(a, b), ((p.pitch / 12) * (runOf(p, b) - runOf(p, a))));
  }

  return [
    { title: 'General', order: 0, panel: 'General', fields: general },
    { title: 'Height/Pitch', order: 1, panel: 'General', fields: heights },
    { title: 'Measurements', order: 2, panel: 'General', fields: measure },
    { title: 'Eaves', order: 3, panel: 'Options', fields: options },
    {
      title: 'Roof Structure',
      order: 4,
      panel: 'Structure',
      fields: [
        { kind: 'length', label: p.framing === 'trusses' ? 'Top Chord Depth' : 'Rafter Depth', value: p.rafterDepth ?? rs.rafterDepth, min: 1.5, max: 24, set: (v) => edit((x) => (x.rafterDepth = v)) },
        { kind: 'info', label: 'Structure Thickness', value: formatLength(p.thickness / sec) },
      ],
    },
    { title: 'Rafter Tails', order: 5, panel: 'Rafter Tails', fields: [optCheck('Rafter Tails', 'rafterTails'), { kind: 'info', label: 'Note', value: 'Shown under open (unboxed) eaves.' }] },
    { title: 'Ridge Caps', order: 6, panel: 'Ridge Caps', fields: [optCheck('Ridge and Hip Caps', 'ridgeCaps')] },
    { title: 'Gutter', order: 7, panel: 'Gutter', fields: [optCheck('Gutter', 'gutters')] },
    { title: 'Frieze', order: 8, panel: 'Frieze', fields: [optCheck('Frieze Under Eaves', 'frieze')] },
    { title: 'Shadow Boards', order: 9, panel: 'Shadow Boards', fields: [optCheck('Shadow Boards on Fascia', 'shadowBoards')] },
    {
      title: 'Polyline',
      order: 10,
      panel: 'Polyline',
      fields: [
        { kind: 'info', label: 'Perimeter', value: formatLength(perimeter) },
        { kind: 'info', label: 'Projected Area', value: formatArea(projected) },
        { kind: 'info', label: 'Roof Surface Area', value: formatArea(area) },
        { kind: 'info', label: 'Projected Overhang Area', value: formatArea(overhangPlan) },
        { kind: 'info', label: 'Overhang Area', value: formatArea(overhangPlan * sec) },
      ],
    },
    {
      title: 'Roofing',
      order: 11,
      panel: 'Materials',
      fields: [
        {
          kind: 'material',
          label: 'Roofing',
          value: d.materials[surfaceKey] ?? p.material ?? roofingFor(rs, p.pitch),
          set: (v) =>
            app.store.commit((x) => {
              if (v) x.materials[surfaceKey] = v;
              else delete x.materials[surfaceKey];
            }),
        },
      ],
    },
  ];
}

/** Plan area of the part of a plane outside its baseline (the eave overhang). */
function projectedOverhang(p: RoofPlane): number {
  // Clip the outline to the downhill side of the baseline.
  const out: { x: number; y: number }[] = [];
  const pts = p.outline;
  for (let i = 0; i < pts.length; i++) {
    const a = pts[i];
    const b = pts[(i + 1) % pts.length];
    const ra = runOf(p, a);
    const rb = runOf(p, b);
    if (ra <= 0) out.push(a);
    if ((ra < 0) !== (rb < 0) && Math.abs(ra - rb) > 1e-9) {
      const t = ra / (ra - rb);
      out.push({ x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t });
    }
  }
  return out.length >= 3 ? planArea(out) : 0;
}

registerProps({
  id: 'roofPlane',
  type: 'roofPlane',
  order: 0,
  sections(app, ref): PropSection[] | null {
    const p = findPlane(app.store.data, ref.id);
    if (!p) return null;
    return sectionsFor(app, p);
  },
});
