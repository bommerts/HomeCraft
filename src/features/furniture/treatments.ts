// Window treatments (Chief's Window Specification > Treatments panel):
// curtains and blinds that belong to a window (or a patio or French door),
// built on its interior side and sized to it, so they move, resize and
// delete with it. They show in 3D only, on the "Windows, Curtains & Blinds"
// layer. Library treatments (Decor/Window Treatments) dropped on a window
// are applied to it the same way; dropped on a bare wall they stay free
// library objects.

import * as THREE from 'three';
import type { App } from '../../core/app';
import type { Opening, PlacedObject, PlanData } from '../../core/model';
import { registerBuilder3D, registerLayer, registerProps, type Field, type ModelKit } from '../../core/registry';
import { resolve, sideInfo, specFor } from '../door-window-library/resolve';
import { traits } from '../door-window-library/styles';
import { openingFrame } from '../openings/index';
import { clamp, FOLDS, Model } from './mesh';

export type CurtainStyle = 'none' | 'panels' | 'panels-closed' | 'valance' | 'sheers' | 'cafe';
export type BlindStyle = 'none' | 'mini-blinds' | 'blinds' | 'vertical' | 'roller' | 'roman' | 'cellular';

/** A window's treatments (all optional; absent = none). */
export interface Treatments {
  curtains?: CurtainStyle;
  blinds?: BlindStyle;
  /** Height of the curtains' bottom edge above the floor (Chief: Height Off Floor). */
  floor?: number;
  /** Top of the curtains above the top of the casing (Chief: Height Above Casing). */
  above?: number;
  /** How far blinds and shades are let down, 0-100 %. */
  lowered?: number;
}

declare module '../../core/model' {
  interface Opening {
    /** Curtains and blinds on the interior side (features/furniture/treatments.ts). */
    treatments?: Treatments;
  }
}

export const TREATMENTS_LAYER = 'window-treatments';

export const CURTAINS: { value: CurtainStyle; label: string }[] = [
  { value: 'none', label: 'None' },
  { value: 'panels', label: 'Drapery panels (open)' },
  { value: 'panels-closed', label: 'Drapery panels (closed)' },
  { value: 'valance', label: 'Drapes with valance' },
  { value: 'sheers', label: 'Sheers with drapes' },
  { value: 'cafe', label: 'Café curtains' },
];

export const BLINDS: { value: BlindStyle; label: string }[] = [
  { value: 'none', label: 'None' },
  { value: 'mini-blinds', label: 'Mini blinds 1"' },
  { value: 'blinds', label: 'Faux wood blinds 2"' },
  { value: 'vertical', label: 'Vertical blinds' },
  { value: 'roller', label: 'Roller shade' },
  { value: 'roman', label: 'Roman shade' },
  { value: 'cellular', label: 'Cellular shade' },
];

/** Default materials of the treatment slots (painted per opening as `<openingId>:<slot>`). */
export const TREATMENT_SLOTS: Record<string, string> = {
  curtain: 'fabric-linen',
  sheer: 'furn-sheer',
  rod: 'metal-black',
  blind: 'plastic-white',
  shade: 'fabric-white',
};
const WOOD_BLIND = 'wood-white-oak';

const DEFAULT_LOWERED: Record<BlindStyle, number> = { none: 0, 'mini-blinds': 100, blinds: 100, vertical: 100, roller: 45, roman: 55, cellular: 60 };

/** Can this opening take treatments? Windows (not wall niches), sliding patio doors and glazed French doors. */
export function treatable(o: Opening): boolean {
  if (o.kind === 'window') return specFor(o).family !== 'niche';
  if (o.kind !== 'door') return false;
  const spec = specFor(o);
  if (spec.family === 'sliding') return true;
  return (spec.family === 'double' || spec.family === 'hinged') && traits.glazed(spec.family, spec.design);
}

/** Treatments with every value filled in. */
export function resolveTreatments(t: Treatments | undefined): Required<Treatments> {
  const curtains = CURTAINS.some((c) => c.value === t?.curtains) ? t!.curtains! : 'none';
  const blinds = BLINDS.some((c) => c.value === t?.blinds) ? t!.blinds! : 'none';
  const num = (v: unknown, d: number): number => (typeof v === 'number' && Number.isFinite(v) ? v : d);
  return {
    curtains,
    blinds,
    floor: clamp(num(t?.floor, 0.5), 0, 120),
    above: clamp(num(t?.above, 4), 0, 48),
    lowered: clamp(num(t?.lowered, DEFAULT_LOWERED[blinds]), 0, 100),
  };
}

export function hasTreatments(t: Treatments | undefined): boolean {
  const r = resolveTreatments(t);
  return r.curtains !== 'none' || r.blinds !== 'none';
}

// ---------------------------------------------------------------------------
// Geometry. Local frame: x along the opening (0 at its centre), y up from
// the floor, z out of the interior wall face into the room (z = 0 on it).

/** The opening a treatment hangs at. */
export interface TreatmentRect {
  /** Opening width and height, bottom above the floor. */
  W: number;
  H: number;
  sill: number;
  /** Interior casing face width (0: none). */
  cw: number;
  /** Doors take outside-mount blinds (on the wall, clear of the panels). */
  door: boolean;
}

function wave(x0: number, x1: number, zc: number, a: number, lambda: number, off: number): [number, number][] {
  const n = Math.max(4, Math.ceil(((x1 - x0) / lambda) * 8));
  const pts: [number, number][] = [];
  for (let i = 0; i <= n; i++) {
    const x = x0 + ((x1 - x0) * i) / n;
    pts.push([x, zc + a * Math.sin(((x - x0) / lambda) * Math.PI * 2) + off]);
  }
  return pts;
}

/** A pleated fabric panel between x0..x1 hanging from y1 down to y0. */
function pleats(m: Model, slot: string, x0: number, x1: number, y0: number, y1: number, zc: number, a: number, lambda: number, t = 0.22): void {
  if (x1 - x0 < 0.5 || y1 - y0 < 0.5) return;
  const front = wave(x0, x1, zc, a, lambda, t / 2);
  const back = wave(x0, x1, zc, a, lambda, -t / 2).reverse();
  m.prismXZ(slot, [...front, ...back], y0, y1, 0, FOLDS);
}

function rod(m: Model, R: number, y: number, z: number, r = 0.55, finials = true): void {
  m.rod('rod', [-R, y, z], [R, y, z], r, 10);
  if (!finials) return;
  for (const sx of [-1, 1]) {
    m.sphere('rod', r * 2, sx * (R + r * 1.6), y, z, [1, 1, 1], 12);
    // Bracket back to the wall.
    m.box('rod', 0.5, 2.2, z, sx * (R - 4), y - 1, z / 2);
  }
}

/** Curtains (and their rods) for an opening. */
export function buildCurtains(m: Model, r: TreatmentRect, t: Required<Treatments>): void {
  if (t.curtains === 'none') return;
  const top = r.sill + r.H + r.cw + t.above;
  if (t.curtains === 'cafe') {
    // A tension rod halfway up the window, panels to the sill.
    const R = r.W / 2 + r.cw;
    const y = r.sill + r.H * 0.5;
    const z = 1.6;
    rod(m, R, y, z, 0.3, false);
    pleats(m, 'curtain', -R, -0.2, r.sill + 0.25, y - 0.2, z, 0.7, 2.8);
    pleats(m, 'curtain', 0.2, R, r.sill + 0.25, y - 0.2, z, 0.7, 2.8);
    return;
  }
  const R = r.W / 2 + r.cw + 8;
  const zr = 4.5;
  const rodY = top - 1;
  rod(m, R, rodY, zr);
  const y0 = Math.min(t.floor, rodY - 6);
  const closed = t.curtains === 'panels-closed';
  const pw = closed ? R - 1.2 : clamp(R * 0.36, 8, R - 2);
  pleats(m, 'curtain', -R + 1, -R + 1 + pw, y0, rodY - 0.4, zr, closed ? 1.1 : 1.7, closed ? 4.4 : 2.4);
  pleats(m, 'curtain', R - 1 - pw, R - 1, y0, rodY - 0.4, zr, closed ? 1.1 : 1.7, closed ? 4.4 : 2.4);
  // Rings on the rod.
  for (const [a, b] of [
    [-R + 1, -R + 1 + pw],
    [R - 1 - pw, R - 1],
  ]) {
    const step = closed ? 4.4 : 2.4;
    for (let x = a + 0.4; x <= b; x += step) m.torus('rod', 0.75, 0.09, x, rodY, zr, 10, 4, Math.PI * 2, { rz: Math.PI / 2 });
  }
  if (t.curtains === 'sheers') {
    // Sheers drawn across on an inner rod.
    const zs = 2.4;
    m.rod('rod', [-R + 0.5, rodY - 0.6, zs], [R - 0.5, rodY - 0.6, zs], 0.3, 8);
    pleats(m, 'sheer', -R + 1, R - 1, y0 + 0.5, rodY - 0.9, zs, 0.6, 3.2, 0.08);
  }
  if (t.curtains === 'valance') {
    // A gathered valance across the top, in front of the rod.
    const zv = zr + 1.8;
    pleats(m, 'curtain', -R - 2, R + 2, rodY - 13, top + 0.5, zv, 0.8, 3.0);
    // The dust board it hangs from, wrapped in the same fabric.
    m.box('curtain', 2 * R + 4.4, 0.75, zv + 1.1, 0, top + 0.5, (zv + 1.1) / 2);
  }
}

/** Blinds and shades for an opening (inside mount in a window, outside mount over a door). */
export function buildBlinds(m: Model, r: TreatmentRect, t: Required<Treatments>): void {
  if (t.blinds === 'none') return;
  const outside = r.door;
  const BW = outside ? r.W + 2 * r.cw + 1 : Math.max(4, r.W - 0.75);
  const top = outside ? r.sill + r.H + r.cw + 1.75 : r.sill + r.H - 0.4;
  const bottom = outside ? r.sill + 0.5 : r.sill + 0.4;
  const zc = outside ? 2.6 : -1.3;
  const f = t.lowered / 100;
  const span = Math.max(0, top - 2 - bottom);
  const yb = top - 2 - span * f;
  // Head rail.
  m.box('blind', BW, 2, 2.2, 0, top - 2, zc);
  switch (t.blinds) {
    case 'mini-blinds':
    case 'blinds': {
      const wood = t.blinds === 'blinds';
      const pitch = wood ? 1.75 : 0.85;
      const sd = wood ? 2 : 1;
      const th = wood ? 0.12 : 0.04;
      const slot = 'blind';
      // Lowered slats, tilted half open.
      for (let y = top - 2 - pitch; y > yb + 0.5; y -= pitch) m.box(slot, BW - 0.2, th, sd, 0, y, zc, { rx: 0.45 });
      // Raised slats stack under the head rail.
      const raised = Math.round((span * (1 - f)) / pitch);
      for (let i = 0; i < Math.min(raised, 40); i++) m.box(slot, BW - 0.2, th, sd, 0, top - 2 - 0.2 - (i + 1) * th * 1.4, zc);
      // Bottom rail and ladder strings.
      m.box(slot, BW - 0.1, wood ? 0.8 : 0.45, sd + 0.15, 0, yb, zc);
      for (const sx of [-0.33, 0.33]) for (const sz of [-1, 1]) m.box(slot, 0.08, Math.max(0.1, top - 2 - yb), 0.03, sx * BW, yb, zc + (sz * sd) / 2);
      return;
    }
    case 'vertical': {
      // Vanes hang to the sill (to the floor in a door), stacked to one side as they open.
      const low = r.door ? 0.75 : bottom;
      const pitch = 3;
      const cover = Math.max(pitch, BW * Math.max(0.12, f));
      const n = Math.max(1, Math.floor(cover / pitch));
      for (let i = 0; i < n; i++) {
        const x = -BW / 2 + 1.75 + i * (f < 0.99 ? Math.min(pitch, cover / n) : (BW - 3.5) / Math.max(1, n - 1));
        m.box('blind', 3.5, top - 2.2 - low, 0.06, Math.min(x, BW / 2 - 1.75), low, zc + 0.4, { ry: f < 0.99 ? 1.35 : 0.7 });
      }
      return;
    }
    case 'roller': {
      m.rod('shade', [-BW / 2 + 0.3, top - 1, zc + 0.3], [BW / 2 - 0.3, top - 1, zc + 0.3], 1, 16);
      if (yb < top - 2.2) m.box('shade', BW - 0.8, top - 2 - yb, 0.06, 0, yb, zc + 1.1);
      m.box('blind', BW - 0.6, 0.9, 0.5, 0, yb - 0.45, zc + 1.1);
      return;
    }
    case 'roman': {
      if (yb < top - 2.2) m.box('shade', BW - 0.4, top - 2 - yb, 0.12, 0, yb + 1.5, zc + 0.6);
      // Soft folds gathered at the bottom of the raised part.
      const folds = f > 0.97 ? 1 : 3;
      for (let i = 0; i < folds; i++) m.rod('shade', [-BW / 2 + 0.2, yb + 1.5 + i * 2.6, zc + 0.9], [BW / 2 - 0.2, yb + 1.5 + i * 2.6, zc + 0.9], 1.25, 10);
      return;
    }
    case 'cellular': {
      const cell = 1.5;
      for (let y = top - 2 - cell; y > yb - 0.01; y -= cell) {
        m.box('shade', BW - 0.4, cell - 0.25, 0.9, 0, y + 0.125, zc + 0.3);
        m.box('shade', BW - 0.4, 0.25, 0.6, 0, y, zc + 0.3);
      }
      m.box('blind', BW - 0.4, 0.7, 1, 0, yb - 0.7, zc + 0.3);
      return;
    }
  }
}

// ---------------------------------------------------------------------------
// The opening's treatments in 3D

/** The opening, its casing and which side is interior: the treatments' frame. */
function frameOf(app: App, o: Opening): { rect: TreatmentRect; origin: THREE.Vector3; ry: number } | null {
  const f = openingFrame(app, o);
  if (!f) return null;
  const side = sideInfo(app, o, f.wall, f.u, f.n);
  const inward = -side.E;
  const res = resolve(o);
  const cw = res.casing.interior && res.casing.style !== 'none' ? res.casing.width : 0;
  const mid = (f.s0 + f.s1) / 2;
  const h = f.wall.thickness / 2;
  const p = { x: f.wall.a.x + f.u.x * mid + f.n.x * h * inward, y: f.wall.a.y + f.u.y * mid + f.n.y * h * inward };
  const nx = f.n.x * inward;
  const ny = f.n.y * inward;
  return {
    rect: { W: o.width, H: o.height, sill: o.sill, cw, door: o.kind === 'door' },
    origin: new THREE.Vector3(p.x, f.floorY, p.y),
    // Local +z onto the interior normal (world X = plan x, Z = plan y).
    ry: Math.atan2(nx, ny),
  };
}

registerLayer({ id: TREATMENTS_LAYER, name: 'Windows, Curtains & Blinds', group: 'Interior', order: 26, has3d: true });

registerBuilder3D({
  id: 'window-treatments',
  order: 46,
  build(ctx) {
    const app = ctx.app;
    for (const o of ctx.plan.openings) {
      if (!hasTreatments(o.treatments) || !treatable(o)) continue;
      const fr = frameOf(app, o);
      if (!fr) continue;
      const t = resolveTreatments(o.treatments);
      const wood = t.blinds === 'blinds';
      const kit = { mat: (slot: string) => ctx.mat(`${o.id}:${slot}`, slot === 'blind' && wood ? WOOD_BLIND : TREATMENT_SLOTS[slot] ?? 'default') } as unknown as ModelKit;
      const pseudo: PlacedObject = {
        id: o.id,
        levelId: '',
        catalogId: `treatment:${o.kind}`,
        x: 0,
        y: 0,
        rotation: 0,
        width: Math.max(1, o.width),
        depth: 1,
        height: Math.max(1, o.height),
        elevation: 0,
        props: { ...t, sill: o.sill, cw: fr.rect.cw, door: fr.rect.door },
      };
      const g = Model.cached(pseudo, kit, (m) => {
        buildCurtains(m, fr.rect, t);
        buildBlinds(m, fr.rect, t);
      });
      if (!g.children.length) continue;
      g.position.copy(fr.origin);
      g.rotation.y = fr.ry;
      ctx.add(g, { layer: TREATMENTS_LAYER, ref: { type: 'opening', id: o.id }, levelId: ctx.store.wall(o.wallId)?.levelId });
    }
  },
});

// ---------------------------------------------------------------------------
// Window / Door Specification > Treatments

function setTreatment(app: App, id: string, patch: Partial<Treatments>): void {
  app.store.commit((d) => applyTreatment(d, id, patch));
}

/** Merge treatment values into an opening (dropping it entirely when it ends up empty). */
export function applyTreatment(d: PlanData, id: string, patch: Partial<Treatments>): void {
  const o = d.openings.find((x) => x.id === id);
  if (!o) return;
  const next: Treatments = { ...(o.treatments ?? {}), ...patch };
  for (const k of Object.keys(next) as (keyof Treatments)[]) if (next[k] === undefined) delete next[k];
  if (!hasTreatments(next)) delete o.treatments;
  else o.treatments = next;
}

registerProps({
  id: 'furniture.treatments',
  type: 'opening',
  order: 40,
  sections(app, ref) {
    const o = app.store.opening(ref.id);
    if (!o || !treatable(o)) return null;
    const t = resolveTreatments(o.treatments);
    const fields: Field[] = [
      { kind: 'select', label: 'Curtains', value: t.curtains, options: CURTAINS, set: (v) => setTreatment(app, o.id, { curtains: v as CurtainStyle }) },
    ];
    if (t.curtains !== 'none' && t.curtains !== 'cafe') {
      fields.push(
        { kind: 'length', label: 'Height off floor', value: t.floor, min: 0, set: (v) => setTreatment(app, o.id, { floor: v }) },
        { kind: 'length', label: 'Height above casing', value: t.above, min: 0, set: (v) => setTreatment(app, o.id, { above: v }) },
      );
    }
    fields.push({ kind: 'select', label: 'Blinds', value: t.blinds, options: BLINDS, set: (v) => setTreatment(app, o.id, { blinds: v as BlindStyle, lowered: undefined }) });
    if (t.blinds !== 'none')
      fields.push({ kind: 'number', label: t.blinds === 'vertical' ? 'Closed' : 'Lowered', value: t.lowered, min: 0, max: 100, step: 5, unit: '%', set: (v) => setTreatment(app, o.id, { lowered: v }) });
    return { title: 'Treatments', fields, order: 40, panel: 'Treatments' };
  },
});

// ---------------------------------------------------------------------------
// Library treatments dropped on a window

/**
 * The window (or patio door) a library object placed against a wall covers:
 * on the same level, the object's back on the wall's face and its centre
 * within the opening's width (plus the casing and a little).
 */
export function openingUnder(d: PlanData, o: PlacedObject): Opening | null {
  let best: { op: Opening; d: number } | null = null;
  const c = Math.cos(o.rotation);
  const s = Math.sin(o.rotation);
  // Back centre of the object (local y = -depth/2).
  const back = { x: o.x + (o.depth / 2) * s, y: o.y - (o.depth / 2) * c };
  for (const op of d.openings) {
    if (!treatable(op)) continue;
    const w = d.walls.find((x) => x.id === op.wallId);
    if (!w || w.levelId !== o.levelId) continue;
    const L = Math.hypot(w.b.x - w.a.x, w.b.y - w.a.y);
    if (L < 1e-6) continue;
    const ux = (w.b.x - w.a.x) / L;
    const uy = (w.b.y - w.a.y) / L;
    const along = (back.x - w.a.x) * ux + (back.y - w.a.y) * uy;
    const off = Math.abs(-(back.x - w.a.x) * uy + (back.y - w.a.y) * ux);
    if (off > w.thickness / 2 + 3) continue;
    const dx = Math.abs(along - op.offset);
    if (dx > op.width / 2 + 6) continue;
    if (!best || dx < best.d) best = { op, d: dx };
  }
  return best?.op ?? null;
}
