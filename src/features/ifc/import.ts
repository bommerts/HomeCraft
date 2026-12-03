// IFC import (IFC2x3, IFC4, IFC4x3): reads a STEP file into a new plan.
//
//   units        IfcUnitAssignment length unit (metre with prefixes, foot, inch, conversion-based)
//   placements   IfcLocalPlacement chains of IfcAxis2Placement3D/2D (and mapped items)
//   storeys      -> levels (names, elevations; heights from the storey spacing or NetHeight)
//   walls        IfcWall / IfcWallStandardCase / IfcWallElementedCase: axis polyline (or the
//                body's long direction), thickness from the material layer set usage or the
//                body profile, height from the extrusion depth (else the bounding box);
//                corners are healed so walls join, and layer sets become wall types
//   doors/windows  IfcRelFillsElement -> opening -> IfcRelVoidsElement -> host wall
//   spaces       -> room tags (name, guessed room type)
//   furniture    -> library objects (the original item when the IFC Tag names one, else a box)
//
// Pure: no DOM. Returns the plan (unnormalized, to be loaded with app.loadPlan)
// and a summary of what was imported and skipped.

import './data';
import { closestOnSegment, cross, dist, dot, labelPoint, norm, perp, pointInPolygon, sub, type Vec2 } from '../../core/geometry';
import { addWallPieces, emptyPlan, PlanStore, type Level, type Opening, type OpeningKind, type PlanData, type PlacedObject, type RoomTag, type Wall } from '../../core/model';
import { catalog, openingStyles, roomTypes } from '../../core/registry';
import type { WallLayer, WallType } from '../../core/shared';
import { TYPED_OBJECT_CLASSES } from './classes';
import { expandGuid, isIfcGuid } from './guid';
import { isEnum, isRef, isTyped, parseStep, type StepEntity, type StepFile, type StepValue } from './step';

// ---------------------------------------------------------------------------
// Summary

export interface IfcSkip {
  /** IFC entity name, e.g. "IfcStair". */
  type: string;
  count: number;
  reason: string;
}

export interface IfcImportSummary {
  schema: string;
  /** Authoring application from the file header / IfcApplication. */
  application: string;
  /** Length unit of the file, e.g. "millimetres". */
  units: string;
  projectName: string;
  levels: number;
  walls: number;
  wallTypes: number;
  doors: number;
  windows: number;
  openings: number;
  rooms: number;
  objects: number;
  skipped: IfcSkip[];
  warnings: string[];
}

export interface IfcImportResult {
  plan: PlanData;
  summary: IfcImportSummary;
}

// ---------------------------------------------------------------------------
// 3D transforms (columns x, y, z and translation t)

type V3 = [number, number, number];
interface Xf {
  x: V3;
  y: V3;
  z: V3;
  t: V3;
}
const IDENT: Xf = { x: [1, 0, 0], y: [0, 1, 0], z: [0, 0, 1], t: [0, 0, 0] };

const rotV = (m: Xf, v: V3): V3 => [
  m.x[0] * v[0] + m.y[0] * v[1] + m.z[0] * v[2],
  m.x[1] * v[0] + m.y[1] * v[1] + m.z[1] * v[2],
  m.x[2] * v[0] + m.y[2] * v[1] + m.z[2] * v[2],
];
const applyXf = (m: Xf, p: V3): V3 => {
  const r = rotV(m, p);
  return [r[0] + m.t[0], r[1] + m.t[1], r[2] + m.t[2]];
};
const compose = (a: Xf, b: Xf): Xf => ({ x: rotV(a, b.x), y: rotV(a, b.y), z: rotV(a, b.z), t: applyXf(a, b.t) });
const len3 = (v: V3): number => Math.hypot(v[0], v[1], v[2]);
const unit3 = (v: V3): V3 => {
  const l = len3(v) || 1;
  return [v[0] / l, v[1] / l, v[2] / l];
};
const cross3 = (a: V3, b: V3): V3 => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const dot3 = (a: V3, b: V3): number => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];

function frameFrom(origin: V3, zIn: V3 | null, xIn: V3 | null): Xf {
  const z = unit3(zIn ?? [0, 0, 1]);
  let x: V3 = xIn ?? (Math.abs(z[0]) > 0.9 ? [0, 1, 0] : [1, 0, 0]);
  const d = dot3(x, z);
  x = [x[0] - d * z[0], x[1] - d * z[1], x[2] - d * z[2]];
  if (len3(x) < 1e-9) x = Math.abs(z[0]) > 0.9 ? [0, 1, 0] : [1, 0, 0];
  x = unit3(x);
  return { x, y: cross3(z, x), z, t: origin };
}

// ---------------------------------------------------------------------------
// Entity access

const TYPE_NAMES = [
  'IfcWall', 'IfcWallStandardCase', 'IfcWallElementedCase', 'IfcSlab', 'IfcSlabStandardCase', 'IfcRoof', 'IfcStair', 'IfcStairFlight',
  'IfcRailing', 'IfcColumn', 'IfcBeam', 'IfcCovering', 'IfcCurtainWall', 'IfcMember', 'IfcPlate', 'IfcFooting', 'IfcPile', 'IfcRamp',
  'IfcRampFlight', 'IfcBuildingElementProxy', 'IfcFurnishingElement', 'IfcFurniture', 'IfcSystemFurnitureElement', 'IfcFlowTerminal',
  'IfcSanitaryTerminal', 'IfcLightFixture', 'IfcElectricAppliance', 'IfcOpeningElement', 'IfcDoor', 'IfcDoorStandardCase', 'IfcWindow',
  'IfcWindowStandardCase', 'IfcSpace', 'IfcChimney', 'IfcShadingDevice', 'IfcFlowSegment', 'IfcFlowFitting', 'IfcDistributionElement',
  'IfcAnnotation', 'IfcGrid', 'IfcVirtualElement', 'IfcTransportElement', 'IfcOutlet', 'IfcSwitchingDevice', 'IfcFireSuppressionTerminal',
  'IfcAirTerminal', 'IfcGeographicElement', 'IfcBuildingElementPart', 'IfcElementAssembly', 'IfcDiscreteAccessory', 'IfcFastener',
  'IfcMechanicalFastener', 'IfcReinforcingBar', 'IfcProxy', 'IfcSite', 'IfcBuilding', 'IfcBuildingStorey', 'IfcProject',
];
const PRETTY = new Map(TYPE_NAMES.map((n) => [n.toUpperCase(), n]));
export const prettyType = (t: string): string => PRETTY.get(t) ?? (t.startsWith('IFC') ? `Ifc${t.slice(3, 4)}${t.slice(4).toLowerCase()}` : t);

class Model {
  readonly byType = new Map<string, StepEntity[]>();
  constructor(readonly file: StepFile) {
    for (const e of file.entities.values()) {
      let list = this.byType.get(e.type);
      if (!list) this.byType.set(e.type, (list = []));
      list.push(e);
    }
  }
  e(v: StepValue | undefined): StepEntity | undefined {
    return isRef(v) ? this.file.entities.get(v.ref) : undefined;
  }
  all(...types: string[]): StepEntity[] {
    return types.flatMap((t) => this.byType.get(t) ?? []);
  }
}

const num = (v: StepValue | undefined): number | undefined => {
  if (typeof v === 'number') return v;
  if (isTyped(v)) return num(v.value);
  return undefined;
};
const str = (v: StepValue | undefined): string | undefined => {
  if (typeof v === 'string') return v;
  if (isTyped(v)) return str(v.value);
  return undefined;
};
const list = (v: StepValue | undefined): StepValue[] => (Array.isArray(v) ? v : []);
const enumOf = (v: StepValue | undefined): string | undefined => (isEnum(v) ? v.enum : isTyped(v) ? enumOf(v.value) : undefined);
const bool = (v: StepValue | undefined): boolean | undefined => {
  if (typeof v === 'boolean') return v;
  const e = enumOf(v);
  return e === 'T' ? true : e === 'F' ? false : undefined;
};

// ---------------------------------------------------------------------------
// The importer

const WALL_TYPES = ['IFCWALL', 'IFCWALLSTANDARDCASE', 'IFCWALLELEMENTEDCASE'];
const DOOR_TYPES = ['IFCDOOR', 'IFCDOORSTANDARDCASE'];
const WINDOW_TYPES = ['IFCWINDOW', 'IFCWINDOWSTANDARDCASE'];
const FURNITURE_TYPES = ['IFCFURNISHINGELEMENT', 'IFCFURNITURE', 'IFCSYSTEMFURNITUREELEMENT'];

const SI_PREFIX: Record<string, number> = { EXA: 1e18, PETA: 1e15, TERA: 1e12, GIGA: 1e9, MEGA: 1e6, KILO: 1e3, HECTO: 1e2, DECA: 10, DECI: 0.1, CENTI: 0.01, MILLI: 0.001, MICRO: 1e-6, NANO: 1e-9 };

interface WallSeg {
  id: number;
  storey: number;
  a: Vec2;
  b: Vec2;
  thickness: number;
  height: number;
  guid?: string;
  external?: boolean;
  typeId?: string;
  reverseLayers?: boolean;
}

interface OpeningInfo {
  id: number;
  storey: number;
  kind: OpeningKind;
  /** Plan point on (or near) the host wall. */
  center: Vec2;
  /** Direction of the host wall, if known (plan). */
  hostDir?: Vec2;
  width: number;
  height: number;
  /** Absolute bottom height (inches, file elevation). */
  bottom: number;
  swingDir?: Vec2;
  hingeDir?: Vec2;
  style?: string;
  guid?: string;
}

class Importer {
  readonly m: Model;
  toInch = 39.37007874015748;
  unitLabel = 'metres';
  readonly warnings: string[] = [];
  private placements = new Map<number, Xf>();
  private placing = new Set<number>();
  /** element -> spatial structure it is contained in. */
  private containedIn = new Map<number, number>();
  /** part -> whole (IfcRelAggregates). */
  private parentOf = new Map<number, number>();
  private voidsHost = new Map<number, number>(); // opening -> wall
  private fillOpening = new Map<number, number>(); // door/window -> opening
  private filled = new Set<number>(); // openings that have a filling
  private materialOf = new Map<number, number>(); // element -> material definition
  private propsOf = new Map<number, number[]>(); // object -> property definitions
  readonly consumed = new Set<number>();

  constructor(text: string) {
    this.m = new Model(parseStep(text));
    this.indexRelations();
    this.detectUnits();
  }

  // ---------------------------------------------------------------- relations

  private indexRelations(): void {
    const m = this.m;
    for (const r of m.all('IFCRELCONTAINEDINSPATIALSTRUCTURE')) {
      const s = r.args[5];
      for (const el of list(r.args[4])) if (isRef(el) && isRef(s)) this.containedIn.set(el.ref, s.ref);
    }
    for (const r of m.all('IFCRELAGGREGATES', 'IFCRELNESTS')) {
      const p = r.args[4];
      for (const c of list(r.args[5])) if (isRef(c) && isRef(p)) this.parentOf.set(c.ref, p.ref);
    }
    for (const r of m.all('IFCRELVOIDSELEMENT')) {
      const host = r.args[4];
      const op = r.args[5];
      if (isRef(host) && isRef(op)) this.voidsHost.set(op.ref, host.ref);
    }
    for (const r of m.all('IFCRELFILLSELEMENT')) {
      const op = r.args[4];
      const fill = r.args[5];
      if (isRef(op) && isRef(fill)) {
        this.fillOpening.set(fill.ref, op.ref);
        this.filled.add(op.ref);
      }
    }
    for (const r of m.all('IFCRELASSOCIATESMATERIAL')) {
      const mat = r.args[5];
      for (const o of list(r.args[4])) if (isRef(o) && isRef(mat)) this.materialOf.set(o.ref, mat.ref);
    }
    for (const r of m.all('IFCRELDEFINESBYPROPERTIES')) {
      const def = r.args[5];
      for (const o of list(r.args[4])) {
        if (!isRef(o) || !isRef(def)) continue;
        const arr = this.propsOf.get(o.ref) ?? [];
        arr.push(def.ref);
        this.propsOf.set(o.ref, arr);
      }
    }
  }

  private detectUnits(): void {
    const m = this.m;
    const siFactor = (e: StepEntity | undefined): number | undefined => {
      if (!e || e.type !== 'IFCSIUNIT') return undefined;
      if (enumOf(e.args[3]) !== 'METRE') return undefined;
      return SI_PREFIX[enumOf(e.args[2]) ?? ''] ?? 1;
    };
    for (const ua of m.all('IFCUNITASSIGNMENT')) {
      for (const u of list(ua.args[0])) {
        const e = m.e(u);
        if (!e || enumOf(e.args[1]) !== 'LENGTHUNIT') continue;
        if (e.type === 'IFCSIUNIT') {
          const f = siFactor(e);
          if (f) {
            this.toInch = f / 0.0254;
            const prefix = enumOf(e.args[2]);
            this.unitLabel = prefix === 'MILLI' ? 'millimetres' : prefix === 'CENTI' ? 'centimetres' : prefix ? `${prefix.toLowerCase()}metres` : 'metres';
          }
          return;
        }
        if (e.type === 'IFCCONVERSIONBASEDUNIT' || e.type === 'IFCCONVERSIONBASEDUNITWITHOFFSET') {
          const name = (str(e.args[2]) ?? '').toUpperCase();
          if (/FOOT|FEET|\bFT\b/.test(name)) {
            this.toInch = 12;
            this.unitLabel = 'feet';
          } else if (/INCH/.test(name)) {
            this.toInch = 1;
            this.unitLabel = 'inches';
          } else {
            const mwu = m.e(e.args[3]);
            const v = num(mwu?.args[0]);
            const f = siFactor(m.e(mwu?.args[1]));
            if (v && f) {
              this.toInch = (v * f) / 0.0254;
              this.unitLabel = name.toLowerCase() || 'custom units';
            }
          }
          return;
        }
      }
    }
    this.warnings.push('The file has no length unit; metres were assumed.');
  }

  // ---------------------------------------------------------------- geometry

  point(v: StepValue | undefined): V3 | null {
    const e = this.m.e(v);
    if (!e || e.type !== 'IFCCARTESIANPOINT') return null;
    const c = list(e.args[0]).map((x) => num(x) ?? 0);
    return [c[0] ?? 0, c[1] ?? 0, c[2] ?? 0];
  }

  direction(v: StepValue | undefined): V3 | null {
    const e = this.m.e(v);
    if (!e || e.type !== 'IFCDIRECTION') return null;
    const c = list(e.args[0]).map((x) => num(x) ?? 0);
    const d: V3 = [c[0] ?? 0, c[1] ?? 0, c[2] ?? 0];
    return len3(d) > 1e-12 ? unit3(d) : null;
  }

  axisPlacement(v: StepValue | undefined): Xf {
    const e = this.m.e(v);
    if (!e) return IDENT;
    const loc = this.point(e.args[0]) ?? [0, 0, 0];
    if (e.type === 'IFCAXIS2PLACEMENT3D') return frameFrom(loc, this.direction(e.args[1]), this.direction(e.args[2]));
    if (e.type === 'IFCAXIS2PLACEMENT2D') return frameFrom(loc, [0, 0, 1], this.direction(e.args[1]));
    if (e.type === 'IFCAXIS1PLACEMENT') return frameFrom(loc, this.direction(e.args[1]), null);
    return IDENT;
  }

  placement(v: StepValue | undefined): Xf {
    const e = this.m.e(v);
    if (!e || e.type !== 'IFCLOCALPLACEMENT') return IDENT;
    const cached = this.placements.get(e.id);
    if (cached) return cached;
    if (this.placing.has(e.id)) return IDENT; // cycle
    this.placing.add(e.id);
    const parent = e.args[0] ? this.placement(e.args[0]) : IDENT;
    const xf = compose(parent, this.axisPlacement(e.args[1]));
    this.placing.delete(e.id);
    this.placements.set(e.id, xf);
    return xf;
  }

  transformOperator(v: StepValue | undefined): Xf {
    const e = this.m.e(v);
    if (!e || !e.type.startsWith('IFCCARTESIANTRANSFORMATIONOPERATOR')) return IDENT;
    const a1 = this.direction(e.args[0]);
    const a2 = this.direction(e.args[1]);
    const o = this.point(e.args[2]) ?? [0, 0, 0];
    const s = num(e.args[3]) ?? 1;
    const a3 = e.type.includes('3D') ? this.direction(e.args[4]) : null;
    const s2 = e.type.endsWith('NONUNIFORM') ? num(e.args[e.type.includes('3D') ? 5 : 4]) ?? s : s;
    const s3 = e.type.endsWith('NONUNIFORM') && e.type.includes('3D') ? num(e.args[6]) ?? s : s;
    const f = frameFrom(o, a3 ?? (a1 && a2 ? cross3(a1, a2) : null), a1);
    const y = a2 ? unit3(a2) : f.y;
    return { x: f.x.map((c) => c * s) as V3, y: y.map((c) => c * s2) as V3, z: f.z.map((c) => c * s3) as V3, t: o };
  }

  /** 2D points of a curve (x, y). */
  curvePoints(v: StepValue | undefined, depth = 0): [number, number][] {
    const e = this.m.e(v);
    if (!e || depth > 8) return [];
    const p2 = (p: V3 | null): [number, number][] => (p ? [[p[0], p[1]]] : []);
    switch (e.type) {
      case 'IFCPOLYLINE':
        return list(e.args[0]).flatMap((p) => p2(this.point(p)));
      case 'IFCINDEXEDPOLYCURVE': {
        const pl = this.m.e(e.args[0]);
        const coords = list(pl?.args[0]).map((c) => {
          const xy = list(c).map((x) => num(x) ?? 0);
          return [xy[0] ?? 0, xy[1] ?? 0] as [number, number];
        });
        const segs = list(e.args[1]);
        if (!segs.length) return coords;
        const out: [number, number][] = [];
        const pushPt = (p: [number, number] | undefined): void => {
          if (!p) return;
          const prev = out[out.length - 1];
          if (!prev || Math.hypot(p[0] - prev[0], p[1] - prev[1]) > 1e-9) out.push(p);
        };
        for (const s of segs) {
          if (!isTyped(s)) continue;
          const idxs = list(s.value).map((x) => Math.round(num(x) ?? 0) - 1);
          if (s.type === 'IFCLINEINDEX') {
            for (const i of idxs) pushPt(coords[i]);
          } else if (s.type === 'IFCARCINDEX' && idxs.length >= 3) {
            const p0 = coords[idxs[0]];
            const pm = coords[idxs[1]];
            const p1 = coords[idxs[2]];
            if (p0 && pm && p1) {
              const d = 2 * (p0[0] * (pm[1] - p1[1]) + pm[0] * (p1[1] - p0[1]) + p1[0] * (p0[1] - pm[1]));
              if (Math.abs(d) < 1e-9) {
                pushPt(p0);
                pushPt(pm);
                pushPt(p1);
              } else {
                const a2 = p0[0] * p0[0] + p0[1] * p0[1];
                const b2 = pm[0] * pm[0] + pm[1] * pm[1];
                const c2 = p1[0] * p1[0] + p1[1] * p1[1];
                const cx = (a2 * (pm[1] - p1[1]) + b2 * (p1[1] - p0[1]) + c2 * (p0[1] - pm[1])) / d;
                const cy = (a2 * (p1[0] - pm[0]) + b2 * (p0[0] - p1[0]) + c2 * (pm[0] - p0[0])) / d;
                const r = Math.hypot(p0[0] - cx, p0[1] - cy);
                const TAU = Math.PI * 2;
                const wrap = (x: number): number => ((x % TAU) + TAU) % TAU;
                const a0 = Math.atan2(p0[1] - cy, p0[0] - cx);
                const toM = wrap(Math.atan2(pm[1] - cy, pm[0] - cx) - a0);
                const to1 = wrap(Math.atan2(p1[1] - cy, p1[0] - cx) - a0);
                const sweep = toM < to1 ? to1 : to1 - TAU;
                const steps = Math.max(2, Math.min(48, Math.ceil((Math.abs(sweep) / TAU) * 24)));
                for (let k = 0; k <= steps; k++) {
                  const t = a0 + (sweep * k) / steps;
                  pushPt([cx + Math.cos(t) * r, cy + Math.sin(t) * r]);
                }
              }
            }
          }
        }
        return out.length ? out : coords;
      }
      case 'IFCCOMPOSITECURVE':
      case 'IFCCOMPOSITECURVEONSURFACE':
        return list(e.args[0]).flatMap((s) => {
          const seg = this.m.e(s);
          if (!seg) return [];
          const pts = this.curvePoints(seg.args[2], depth + 1);
          return bool(seg.args[1]) === false ? pts.reverse() : pts;
        });
      case 'IFCTRIMMEDCURVE': {
        const basis = this.m.e(e.args[0]);
        const trimPoint = (t: StepValue | undefined): V3 | null => {
          for (const x of list(t)) {
            const p = this.point(x);
            if (p) return p;
          }
          return null;
        };
        const trimParam = (t: StepValue | undefined): number | undefined => {
          for (const x of list(t)) {
            const n = num(x);
            if (n !== undefined) return n;
          }
          return undefined;
        };
        const pa = trimPoint(e.args[1]);
        const pb = trimPoint(e.args[2]);
        if (basis?.type === 'IFCCIRCLE') {
          const pos = this.axisPlacement(basis.args[0]);
          const r = num(basis.args[1]) ?? 0;
          const ptAngle = (p: V3): number => {
            const dx = p[0] - pos.t[0];
            const dy = p[1] - pos.t[1];
            const dz = p[2] - pos.t[2];
            const lx = dx * pos.x[0] + dy * pos.x[1] + dz * pos.x[2];
            const ly = dx * pos.y[0] + dy * pos.y[1] + dz * pos.y[2];
            return Math.atan2(ly, lx);
          };
          const tp1 = trimParam(e.args[1]);
          const tp2 = trimParam(e.args[2]);
          let t1: number;
          let t2: number;
          if (tp1 !== undefined && tp2 !== undefined) {
            const toRad = Math.abs(tp2 - tp1) > 2 * Math.PI + 1e-6 ? Math.PI / 180 : 1;
            t1 = tp1 * toRad;
            t2 = tp2 * toRad;
          } else if (pa && pb) {
            t1 = ptAngle(pa);
            t2 = ptAngle(pb);
          } else {
            t1 = tp1 !== undefined ? tp1 : pa ? ptAngle(pa) : 0;
            t2 = tp2 !== undefined ? tp2 : pb ? ptAngle(pb) : Math.PI * 2;
            if (Math.abs(t2 - t1) > 2 * Math.PI + 1e-6) {
              t1 *= Math.PI / 180;
              t2 *= Math.PI / 180;
            }
          }
          const sense = bool(e.args[3]) !== false;
          const TAU = Math.PI * 2;
          const rawSweep = sense ? t2 - t1 : t1 - t2;
          const mod = ((rawSweep % TAU) + TAU) % TAU;
          const sweep = mod <= 1e-9 ? TAU : mod;
          const out: [number, number][] = [];
          const n = Math.max(2, Math.min(96, Math.ceil((sweep / TAU) * 24)));
          for (let i = 0; i <= n; i++) {
            const t = t1 + ((sense ? 1 : -1) * sweep * i) / n;
            const p = applyXf(pos, [Math.cos(t) * r, Math.sin(t) * r, 0]);
            out.push([p[0], p[1]]);
          }
          return out;
        }
        if (pa && pb) return [[pa[0], pa[1]], [pb[0], pb[1]]];
        if (basis?.type === 'IFCLINE') {
          const o = this.point(basis.args[0]) ?? [0, 0, 0];
          const vec = this.m.e(basis.args[1]);
          const d = this.direction(vec?.args[0]) ?? [1, 0, 0];
          const mag = num(vec?.args[1]) ?? 1;
          const at = (t: number): [number, number] => [o[0] + d[0] * mag * t, o[1] + d[1] * mag * t];
          const t1 = trimParam(e.args[1]);
          const t2 = trimParam(e.args[2]);
          if (t1 !== undefined && t2 !== undefined) return [at(t1), at(t2)];
        }
        return this.curvePoints(e.args[0], depth + 1);
      }
      case 'IFCCIRCLE':
      case 'IFCELLIPSE': {
        const pos = this.axisPlacement(e.args[0]);
        const r1 = num(e.args[1]) ?? 0;
        const r2 = e.type === 'IFCELLIPSE' ? num(e.args[2]) ?? r1 : r1;
        const out: [number, number][] = [];
        for (let i = 0; i < 24; i++) {
          const t = (i / 24) * Math.PI * 2;
          const p = applyXf(pos, [Math.cos(t) * r1, Math.sin(t) * r2, 0]);
          out.push([p[0], p[1]]);
        }
        return out;
      }
      default:
        return [];
    }
  }

  /** Outline points of a profile definition in its own 2D coordinates. */
  profilePoints(v: StepValue | undefined, depth = 0): [number, number][] {
    const e = this.m.e(v);
    if (!e || depth > 6) return [];
    const placed = (pos: StepValue | undefined, pts: [number, number][]): [number, number][] => {
      const xf = this.axisPlacement(pos);
      return pts.map(([x, y]) => {
        const p = applyXf(xf, [x, y, 0]);
        return [p[0], p[1]];
      });
    };
    const rect = (pos: StepValue | undefined, w: number | undefined, h: number | undefined): [number, number][] =>
      w && h
        ? placed(pos, [
            [-w / 2, -h / 2],
            [w / 2, -h / 2],
            [w / 2, h / 2],
            [-w / 2, h / 2],
          ])
        : [];
    switch (e.type) {
      case 'IFCRECTANGLEPROFILEDEF':
      case 'IFCROUNDEDRECTANGLEPROFILEDEF':
      case 'IFCRECTANGLEHOLLOWPROFILEDEF':
        return rect(e.args[2], num(e.args[3]), num(e.args[4]));
      case 'IFCARBITRARYCLOSEDPROFILEDEF':
      case 'IFCARBITRARYPROFILEDEFWITHVOIDS': {
        const pts = this.curvePoints(e.args[2]);
        if (pts.length > 1) {
          const f = pts[0];
          const l = pts[pts.length - 1];
          if (Math.hypot(f[0] - l[0], f[1] - l[1]) < 1e-9) pts.pop();
        }
        return pts;
      }
      case 'IFCCIRCLEPROFILEDEF':
      case 'IFCCIRCLEHOLLOWPROFILEDEF':
      case 'IFCELLIPSEPROFILEDEF': {
        const r1 = num(e.args[3]) ?? 0;
        const r2 = e.type === 'IFCELLIPSEPROFILEDEF' ? num(e.args[4]) ?? r1 : r1;
        const pts: [number, number][] = [];
        for (let i = 0; i < 24; i++) {
          const t = (i / 24) * Math.PI * 2;
          pts.push([Math.cos(t) * r1, Math.sin(t) * r2]);
        }
        return placed(e.args[2], pts);
      }
      case 'IFCISHAPEPROFILEDEF':
      case 'IFCASYMMETRICISHAPEPROFILEDEF':
        return rect(e.args[2], num(e.args[3]), num(e.args[4]));
      case 'IFCLSHAPEPROFILEDEF':
      case 'IFCUSHAPEPROFILEDEF':
      case 'IFCCSHAPEPROFILEDEF':
      case 'IFCZSHAPEPROFILEDEF':
        return rect(e.args[2], num(e.args[4]) ?? num(e.args[3]), num(e.args[3]));
      case 'IFCTSHAPEPROFILEDEF':
        return rect(e.args[2], num(e.args[4]), num(e.args[3]));
      case 'IFCDERIVEDPROFILEDEF': {
        const op = this.transformOperator(e.args[3]);
        return this.profilePoints(e.args[2], depth + 1).map(([x, y]) => {
          const p = applyXf(op, [x, y, 0]);
          return [p[0], p[1]];
        });
      }
      case 'IFCCOMPOSITEPROFILEDEF':
        return list(e.args[2]).flatMap((p) => this.profilePoints(p, depth + 1));
      default:
        return [];
    }
  }

  /** World (file-unit) points of a representation item. */
  itemPoints(v: StepValue | undefined, xf: Xf, out: V3[], depth = 0): void {
    const e = this.m.e(v);
    if (!e || depth > 10) return;
    switch (e.type) {
      case 'IFCEXTRUDEDAREASOLID':
      case 'IFCEXTRUDEDAREASOLIDTAPERED': {
        const prof = this.profilePoints(e.args[0]);
        const pos = compose(xf, e.args[1] ? this.axisPlacement(e.args[1]) : IDENT);
        const d = this.direction(e.args[2]) ?? [0, 0, 1];
        const depthV = num(e.args[3]) ?? 0;
        for (const [x, y] of prof) {
          out.push(applyXf(pos, [x, y, 0]));
          out.push(applyXf(pos, [x + d[0] * depthV, y + d[1] * depthV, d[2] * depthV]));
        }
        return;
      }
      case 'IFCREVOLVEDAREASOLID': {
        // Rough: the profile itself plus its mirror about the axis.
        const prof = this.profilePoints(e.args[0]);
        const pos = compose(xf, e.args[1] ? this.axisPlacement(e.args[1]) : IDENT);
        for (const [x, y] of prof) {
          out.push(applyXf(pos, [x, y, 0]));
          out.push(applyXf(pos, [-x, y, 0]));
        }
        return;
      }
      case 'IFCBOOLEANCLIPPINGRESULT':
      case 'IFCBOOLEANRESULT':
        this.itemPoints(e.args[1], xf, out, depth + 1);
        return;
      case 'IFCMAPPEDITEM': {
        const src = this.m.e(e.args[0]);
        if (!src) return;
        const origin = this.axisPlacement(src.args[0]);
        const target = this.transformOperator(e.args[1]);
        const m = compose(xf, compose(target, origin));
        const rep = this.m.e(src.args[1]);
        for (const it of list(rep?.args[3])) this.itemPoints(it, m, out, depth + 1);
        return;
      }
      case 'IFCFACETEDBREP':
      case 'IFCFACETEDBREPWITHVOIDS':
      case 'IFCADVANCEDBREP':
      case 'IFCADVANCEDBREPWITHVOIDS':
        this.itemPoints(e.args[0], xf, out, depth + 1);
        return;
      case 'IFCCLOSEDSHELL':
      case 'IFCOPENSHELL':
      case 'IFCCONNECTEDFACESET':
        for (const f of list(e.args[0])) {
          const face = this.m.e(f);
          for (const b of list(face?.args[0])) {
            const bound = this.m.e(b);
            const loopE = this.m.e(bound?.args[0]);
            if (loopE?.type === 'IFCPOLYLOOP') for (const p of list(loopE.args[0])) {
              const q = this.point(p);
              if (q) out.push(applyXf(xf, q));
            }
          }
        }
        return;
      case 'IFCSHELLBASEDSURFACEMODEL':
      case 'IFCFACEBASEDSURFACEMODEL':
      case 'IFCGEOMETRICSET':
      case 'IFCGEOMETRICCURVESET':
        for (const s of list(e.args[0])) this.itemPoints(s, xf, out, depth + 1);
        return;
      case 'IFCTRIANGULATEDFACESET':
      case 'IFCPOLYGONALFACESET': {
        const pl = this.m.e(e.args[0]);
        for (const c of list(pl?.args[0])) {
          const xyz = list(c).map((x) => num(x) ?? 0);
          out.push(applyXf(xf, [xyz[0] ?? 0, xyz[1] ?? 0, xyz[2] ?? 0]));
        }
        return;
      }
      case 'IFCBOUNDINGBOX': {
        const c = this.point(e.args[0]) ?? [0, 0, 0];
        const [dx, dy, dz] = [num(e.args[1]) ?? 0, num(e.args[2]) ?? 0, num(e.args[3]) ?? 0];
        for (const i of [0, 1]) for (const j of [0, 1]) for (const k of [0, 1]) out.push(applyXf(xf, [c[0] + i * dx, c[1] + j * dy, c[2] + k * dz]));
        return;
      }
      case 'IFCBLOCK': {
        const pos = compose(xf, this.axisPlacement(e.args[0]));
        const [dx, dy, dz] = [num(e.args[1]) ?? 0, num(e.args[2]) ?? 0, num(e.args[3]) ?? 0];
        for (const i of [0, 1]) for (const j of [0, 1]) for (const k of [0, 1]) out.push(applyXf(pos, [i * dx, j * dy, k * dz]));
        return;
      }
      case 'IFCCSGSOLID':
        this.itemPoints(e.args[0], xf, out, depth + 1);
        return;
      default: {
        const pts = this.curvePoints(v);
        for (const [x, y] of pts) out.push(applyXf(xf, [x, y, 0]));
      }
    }
  }

  /** Shape representations of a product by identifier ("Body", "Axis", "Box", ...). */
  reps(product: StepEntity): StepEntity[] {
    const pds = this.m.e(product.args[6]);
    return list(pds?.args[2])
      .map((r) => this.m.e(r))
      .filter((r): r is StepEntity => !!r);
  }

  /** World points (file units) of a product's body (else any 3D representation). */
  productPoints(product: StepEntity): V3[] {
    const xf = this.placement(product.args[5]);
    const reps = this.reps(product);
    const pick = (ids: string[]): StepEntity[] => reps.filter((r) => ids.includes((str(r.args[1]) ?? '').toLowerCase()));
    let chosen = pick(['body', 'facetation', 'brep', 'mesh', 'surface']);
    if (!chosen.length) chosen = pick(['box']);
    if (!chosen.length) chosen = reps.filter((r) => !['axis', 'footprint', 'plan', 'annotation', 'profile'].includes((str(r.args[1]) ?? '').toLowerCase()));
    const out: V3[] = [];
    for (const r of chosen) for (const it of list(r.args[3])) this.itemPoints(it, xf, out);
    return out;
  }

  // ---------------------------------------------------------------- properties

  propertyValue(obj: number, setName: RegExp, prop: string): StepValue | undefined {
    for (const defId of this.propsOf.get(obj) ?? []) {
      const def = this.m.file.entities.get(defId);
      if (!def || def.type !== 'IFCPROPERTYSET' || !setName.test(str(def.args[2]) ?? '')) continue;
      for (const p of list(def.args[4])) {
        const pe = this.m.e(p);
        if (pe?.type === 'IFCPROPERTYSINGLEVALUE' && (str(pe.args[0]) ?? '').toLowerCase() === prop.toLowerCase()) return pe.args[2];
      }
    }
    return undefined;
  }

  quantity(obj: number, name: string): number | undefined {
    for (const defId of this.propsOf.get(obj) ?? []) {
      const def = this.m.file.entities.get(defId);
      if (!def || def.type !== 'IFCELEMENTQUANTITY') continue;
      for (const q of list(def.args[5])) {
        const qe = this.m.e(q);
        if (qe && (str(qe.args[0]) ?? '').toLowerCase() === name.toLowerCase()) return num(qe.args[3]);
      }
    }
    return undefined;
  }

  /** Layer set of an element: { set, usage } (usage when IfcMaterialLayerSetUsage). */
  layerSet(id: number): { set: StepEntity; usage?: StepEntity } | null {
    const mat = this.m.file.entities.get(this.materialOf.get(id) ?? -1);
    if (!mat) return null;
    if (mat.type === 'IFCMATERIALLAYERSETUSAGE') {
      const set = this.m.e(mat.args[0]);
      return set ? { set, usage: mat } : null;
    }
    if (mat.type === 'IFCMATERIALLAYERSET') return { set: mat };
    return null;
  }

  /** The storey an element belongs to (via containment and aggregation), if any. */
  storeyOf(id: number): number | undefined {
    let cur: number | undefined = id;
    for (let i = 0; i < 12 && cur !== undefined; i++) {
      const e = this.m.file.entities.get(cur);
      if (e?.type === 'IFCBUILDINGSTOREY') return cur;
      cur = this.containedIn.get(cur) ?? this.parentOf.get(cur);
    }
    return undefined;
  }

  host(fill: number): { opening?: number; wall?: number } {
    const opening = this.fillOpening.get(fill);
    return { opening, wall: opening !== undefined ? this.voidsHost.get(opening) : undefined };
  }

  isFilled(opening: number): boolean {
    return this.filled.has(opening);
  }

  hostOfOpening(opening: number): number | undefined {
    return this.voidsHost.get(opening);
  }

  elementsInStructure(): Set<number> {
    return new Set([...this.containedIn.keys()]);
  }
}

// ---------------------------------------------------------------------------
// 2D helpers

type P2 = [number, number];

function hull(points: P2[]): P2[] {
  const pts = [...points].sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  if (pts.length < 3) return pts;
  const crossP = (o: P2, a: P2, b: P2): number => (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
  const lower: P2[] = [];
  for (const p of pts) {
    while (lower.length >= 2 && crossP(lower[lower.length - 2], lower[lower.length - 1], p) <= 0) lower.pop();
    lower.push(p);
  }
  const upper: P2[] = [];
  for (let i = pts.length - 1; i >= 0; i--) {
    const p = pts[i];
    while (upper.length >= 2 && crossP(upper[upper.length - 2], upper[upper.length - 1], p) <= 0) upper.pop();
    upper.push(p);
  }
  upper.pop();
  lower.pop();
  return lower.concat(upper);
}

/** Direction of the long side of the minimum-area rectangle around the points. */
export function longDirection(points: P2[]): P2 | null {
  const h = hull(points);
  if (h.length < 2) return null;
  let best: { area: number; d: P2; long: P2 } | null = null;
  for (let i = 0; i < h.length; i++) {
    const a = h[i];
    const b = h[(i + 1) % h.length];
    const l = Math.hypot(b[0] - a[0], b[1] - a[1]);
    if (l < 1e-12) continue;
    const d: P2 = [(b[0] - a[0]) / l, (b[1] - a[1]) / l];
    const n: P2 = [-d[1], d[0]];
    let s0 = Infinity;
    let s1 = -Infinity;
    let t0 = Infinity;
    let t1 = -Infinity;
    for (const p of h) {
      const s = p[0] * d[0] + p[1] * d[1];
      const t = p[0] * n[0] + p[1] * n[1];
      s0 = Math.min(s0, s);
      s1 = Math.max(s1, s);
      t0 = Math.min(t0, t);
      t1 = Math.max(t1, t);
    }
    const area = (s1 - s0) * (t1 - t0);
    if (!best || area < best.area - 1e-12) best = { area, d, long: s1 - s0 >= t1 - t0 ? d : n };
  }
  return best ? best.long : null;
}

/** Range [min, max] along d of where the line through `origin` (direction d) crosses the polygon. */
function lineSpan(poly: P2[], origin: P2, d: P2): [number, number] | null {
  const n: P2 = [-d[1], d[0]];
  const off = (p: P2): number => (p[0] - origin[0]) * n[0] + (p[1] - origin[1]) * n[1];
  const along = (p: P2): number => (p[0] - origin[0]) * d[0] + (p[1] - origin[1]) * d[1];
  let lo = Infinity;
  let hi = -Infinity;
  for (let i = 0; i < poly.length; i++) {
    const a = poly[i];
    const b = poly[(i + 1) % poly.length];
    const fa = off(a);
    const fb = off(b);
    if (Math.abs(fa) < 1e-9) {
      lo = Math.min(lo, along(a));
      hi = Math.max(hi, along(a));
    }
    if ((fa < 0 && fb > 0) || (fa > 0 && fb < 0)) {
      const t = fa / (fa - fb);
      const s = along([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
      lo = Math.min(lo, s);
      hi = Math.max(hi, s);
    }
  }
  return hi > lo ? [lo, hi] : null;
}

// ---------------------------------------------------------------------------
// Joint healing: move wall ends that stop short of (or overshoot) another
// wall's centerline onto it, so walls exported with butt joints or offset
// location lines join like walls drawn in the plan.

export function healJoints(walls: { a: Vec2; b: Vec2; thickness: number }[]): void {
  for (const w of walls) {
    for (const end of ['a', 'b'] as const) {
      const E = w[end];
      const other = end === 'a' ? w.b : w.a;
      // Ends that already meet another wall (a corner or a T) stay where they are.
      if (walls.some((v) => v !== w && closestOnSegment(E, v.a, v.b).d < 0.5)) continue;
      const dw = norm(sub(w.b, w.a));
      let best: { p: Vec2; d: number } | null = null;
      for (const v of walls) {
        if (v === w) continue;
        const dv = norm(sub(v.b, v.a));
        const c = cross(dw, dv);
        if (Math.abs(c) < 0.15) continue; // (nearly) parallel
        // Intersection of the two centerlines.
        const t = cross(sub(v.a, w.a), dv) / c;
        const I = { x: w.a.x + dw.x * t, y: w.a.y + dw.y * t };
        const d = dist(E, I);
        const tol = Math.max(w.thickness, v.thickness) * 0.75 + 1;
        if (d > tol || d < 1e-6) continue;
        const Lv = dist(v.a, v.b);
        const sv = dot(sub(I, v.a), dv);
        const tolV = w.thickness * 0.75 + 1;
        if (sv < -tolV || sv > Lv + tolV) continue;
        if (dist(other, I) < 1) continue;
        if (!best || d < best.d) best = { p: I, d };
      }
      if (best) w[end] = { x: Math.round(best.p.x * 1000) / 1000, y: Math.round(best.p.y * 1000) / 1000 };
    }
  }
}

// ---------------------------------------------------------------------------
// Wall types from layer sets

const MATERIAL_GUESS: [RegExp, string, WallLayer['role']?][] = [
  [/\bair\b|cavity|air gap|airspace/, 'default', 'air'],
  [/brick/, 'brick-red', 'cladding'],
  [/stone|veneer/, 'stone-ledgestone', 'cladding'],
  [/stucco|render/, 'stucco-white', 'cladding'],
  [/siding|cladding|clapboard|weatherboard|shingle/, 'siding-lap-white', 'cladding'],
  [/gypsum|drywall|plasterboard|gyp|sheetrock|plaster/, 'drywall'],
  [/insul|mineral wool|rock ?wool|glass ?wool|batt|eps|xps|polystyrene|foam/, 'insulation'],
  [/\bosb\b|oriented strand/, 'osb'],
  [/plywood|sheathing/, 'plywood'],
  [/membrane|wrap|vapou?r|barrier|tyvek/, 'house-wrap'],
  [/stud|timber|wood|lumber|framing|softwood/, 'lumber-spf', 'framing'],
  [/cmu|concrete block|masonry|block/, 'block-concrete', 'framing'],
  [/concrete|cement/, 'concrete', 'framing'],
];

function guessLayer(name: string, thicknessIn: number): WallLayer {
  const n = name.toLowerCase();
  for (const [re, material, role] of MATERIAL_GUESS) {
    if (!re.test(n)) continue;
    const layer: WallLayer = { name, thickness: thicknessIn, material, role: role ?? 'standard' };
    if (material === 'insulation') layer.insulation = true;
    if (role === 'framing' && material === 'lumber-spf') {
      layer.stud = thicknessIn > 4.5 ? '2x6' : '2x4';
      layer.spacing = 16;
    }
    return layer;
  }
  return { name, thickness: thicknessIn, material: 'default', role: 'standard' };
}

const slug = (s: string): string =>
  s
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-|-$/g, '')
    .slice(0, 40) || 'wall';

// ---------------------------------------------------------------------------
// Room types

const ROOM_GUESS: [RegExp, string][] = [
  [/bed|bdrm|\bbr\b|sleep|nursery/, 'bedroom'],
  [/bath|\bwc\b|toilet|lav|powder|ensuite|shower/, 'bath'],
  [/kitchen|\bkit\b/, 'kitchen'],
  [/dining/, 'dining'],
  [/living|lounge|great room|sitting/, 'living'],
  [/family|\bden\b|recreation|\brec\b|media/, 'family'],
  [/hall|corridor|entry|foyer|vestibule|lobby|landing|stair/, 'hall'],
  [/closet|wardrobe|storage|pantry|\bwic\b/, 'closet'],
  [/laundry|mud ?room/, 'laundry'],
  [/office|study|library/, 'office'],
  [/garage|carport/, 'garage'],
  [/porch|deck|patio|terrace|balcony|veranda/, 'porch'],
  [/utility|mech|plant room|boiler|furnace/, 'utility'],
];

function guessRoomType(...names: (string | undefined)[]): string | undefined {
  for (const raw of names) {
    if (!raw) continue;
    const n = raw.toLowerCase().trim();
    const exact = roomTypes.all().find((t) => t.label.toLowerCase() === n || t.id === n);
    if (exact) return exact.id;
  }
  for (const raw of names) {
    if (!raw) continue;
    const n = raw.toLowerCase();
    for (const [re, id] of ROOM_GUESS) if (re.test(n) && roomTypes.get(id)) return id;
  }
  return undefined;
}

// ---------------------------------------------------------------------------
// Main entry point

const SKIP_REASON: Record<string, string> = {
  IFCSLAB: 'floors are rebuilt from the rooms',
  IFCSLABSTANDARDCASE: 'floors are rebuilt from the rooms',
  IFCROOF: 'build roofs with Build › Roof',
  IFCSTAIR: 'stairs are not imported',
  IFCSTAIRFLIGHT: 'stairs are not imported',
  IFCRAILING: 'railings are not imported',
  IFCCOLUMN: 'structural members are not imported',
  IFCBEAM: 'structural members are not imported',
  IFCMEMBER: 'structural members are not imported',
  IFCCOVERING: 'coverings are not imported',
  IFCCURTAINWALL: 'curtain walls are not imported',
  IFCOPENINGELEMENT: 'opening without a door or window (niche or duct)',
  IFCSPACE: 'no enclosing walls on its floor',
};

export function importIfc(text: string): IfcImportResult {
  const imp = new Importer(text);
  const { m } = imp;
  const k = imp.toInch;
  const toPlan = (p: V3): Vec2 => ({ x: p[0] * k, y: -p[1] * k });
  const toPlanDir = (v: V3): Vec2 => norm({ x: v[0], y: -v[1] });
  const skipped = new Map<string, number>();
  const skip = (type: string, n = 1): void => {
    skipped.set(type, (skipped.get(type) ?? 0) + n);
  };

  // ------------------------------------------------------------ header
  const fileName = imp.m.file.header.find((h) => h.type === 'FILE_NAME');
  const appEntity = m.all('IFCAPPLICATION')[0];
  const application =
    [str(appEntity?.args[2]), str(appEntity?.args[1])].filter(Boolean).join(' ') || str(fileName?.args[5]) || str(fileName?.args[4]) || 'unknown application';
  const project = m.all('IFCPROJECT')[0];
  // IfcProject: GlobalId, OwnerHistory, Name, Description, ObjectType, LongName, Phase...
  const projectName = str(project?.args[5]) || str(project?.args[2]) || '';

  // ------------------------------------------------------------ storeys
  interface StoreyInfo {
    id: number;
    name: string;
    z: number; // inches
    guid?: string;
    netHeight?: number;
  }
  const storeyEntities = m.all('IFCBUILDINGSTOREY');
  const rawZ = storeyEntities.map((s) => imp.placement(s.args[5]).t[2] * k);
  const elevAttr = storeyEntities.map((s) => (num(s.args[9]) ?? NaN) * k);
  const placementsDistinct = new Set(rawZ.map((z) => Math.round(z))).size > 1 || storeyEntities.length <= 1;
  let storeys: StoreyInfo[] = storeyEntities.map((s, i) => ({
    id: s.id,
    name: str(s.args[2]) || str(s.args[7]) || `Level ${i + 1}`,
    z: placementsDistinct || !Number.isFinite(elevAttr[i]) ? rawZ[i] : elevAttr[i],
    guid: isIfcGuid(str(s.args[0])) ? str(s.args[0]) : undefined,
    netHeight: ((): number | undefined => {
      const h = imp.quantity(s.id, 'NetHeight');
      return h !== undefined ? h * k : undefined;
    })(),
  }));
  storeys.sort((a, b) => a.z - b.z);
  const zOf = new Map(storeys.map((s) => [s.id, s.z]));

  // ------------------------------------------------------------ walls
  const walls: WallSeg[] = [];
  const wallTypeMap = new Map<string, WallType>();
  const storeyByZ = (z: number): number | undefined => {
    let best: StoreyInfo | undefined;
    for (const s of storeys) if (s.z <= z + 6) best = s;
    return (best ?? storeys[0])?.id ?? -1;
  };

  for (const e of m.all(...WALL_TYPES)) {
    const seg = analyzeWall(e);
    if (!seg) {
      skip(e.type);
      continue;
    }
    imp.consumed.add(e.id);
    walls.push(seg);
  }

  function wallTypeFrom(set: StepEntity): { id: string; total: number } | null {
    const layers = list(set.args[0])
      .map((l) => m.e(l))
      .filter((l): l is StepEntity => !!l && l.type === 'IFCMATERIALLAYER');
    const total = layers.reduce((t, l) => t + (num(l.args[1]) ?? 0), 0) * k;
    if (layers.length < 2 || total <= 0) return total > 0 ? { id: '', total } : null;
    const name = str(set.args[1]) || `Imported Wall ${Math.round(total * 25.4)} mm`;
    const id = `ifc-${slug(name)}-${Math.round(total * 100)}`;
    if (!wallTypeMap.has(id)) {
      const wl: WallLayer[] = layers.map((l, i) => {
        const matName = str(m.e(l.args[0])?.args[0]) ?? '';
        const layerName = str(l.args[3]) || matName || `Layer ${i + 1}`;
        const guessed = guessLayer(`${layerName} ${matName}`.trim(), (num(l.args[1]) ?? 0) * k);
        guessed.name = layerName;
        if (bool(l.args[2]) === true) guessed.role = 'air';
        return guessed;
      });
      // Only the outermost finish counts as cladding.
      wl.forEach((l, i) => {
        if (l.role === 'cladding' && i !== 0) l.role = 'standard';
      });
      let main = wl.findIndex((l) => l.role === 'framing');
      if (main < 0) {
        main = wl.reduce((bi, l, i) => (l.thickness > wl[bi].thickness ? i : bi), 0);
        if (wl[main].role === 'standard') wl[main].role = 'framing';
      }
      wallTypeMap.set(id, { id, name, layers: wl, main });
    }
    return { id, total };
  }

  function analyzeWall(e: StepEntity): WallSeg | null {
    const P = imp.placement(e.args[5]);
    const reps = imp.reps(e);
    const repId = (r: StepEntity): string => (str(r.args[1]) ?? '').toLowerCase();
    // Axis in world coordinates.
    let axis: P2[] = [];
    const axisRep = reps.find((r) => repId(r) === 'axis');
    if (axisRep) {
      for (const it of list(axisRep.args[3])) {
        for (const [x, y] of imp.curvePoints(it)) {
          const p = applyXf(P, [x, y, 0]);
          axis.push([p[0], p[1]]);
        }
      }
    }
    if (axis.length >= 2 && Math.hypot(axis[axis.length - 1][0] - axis[0][0], axis[axis.length - 1][1] - axis[0][1]) < 1e-9) axis = [];
    // Body: the first vertical extrusion (through clipping and mapping), else all points.
    let ring: P2[] = [];
    let extrusionHeight: number | undefined;
    const bodyReps = reps.filter((r) => repId(r) === 'body');
    const findExtrusion = (v: StepValue | undefined, xf: Xf, depth = 0): boolean => {
      const it = m.e(v);
      if (!it || depth > 6) return false;
      if (it.type === 'IFCEXTRUDEDAREASOLID') {
        const pos = compose(xf, it.args[1] ? imp.axisPlacement(it.args[1]) : IDENT);
        const d = imp.direction(it.args[2]) ?? [0, 0, 1];
        const wd = rotV(pos, d);
        if (Math.abs(wd[2]) < 0.7) return false;
        const prof = imp.profilePoints(it.args[0]);
        if (prof.length < 3) return false;
        ring = prof.map(([x, y]) => {
          const p = applyXf(pos, [x, y, 0]);
          return [p[0], p[1]] as P2;
        });
        extrusionHeight = (num(it.args[3]) ?? 0) * Math.abs(wd[2]);
        return true;
      }
      if (it.type === 'IFCBOOLEANCLIPPINGRESULT' || it.type === 'IFCBOOLEANRESULT') return findExtrusion(it.args[1], xf, depth + 1);
      if (it.type === 'IFCMAPPEDITEM') {
        const src = m.e(it.args[0]);
        const mx = compose(xf, compose(imp.transformOperator(it.args[1]), imp.axisPlacement(src?.args[0])));
        const rep = m.e(src?.args[1]);
        return list(rep?.args[3]).some((x) => findExtrusion(x, mx, depth + 1));
      }
      return false;
    };
    for (const r of bodyReps) if (list(r.args[3]).some((it) => findExtrusion(it, P))) break;
    const pts3 = imp.productPoints(e);
    const pts2: P2[] = ring.length >= 3 ? ring : pts3.map((p) => [p[0], p[1]] as P2);
    if (pts2.length < 2 && axis.length < 2) return null;

    // Direction.
    let d: P2 | null = null;
    if (axis.length >= 2) {
      const a0 = axis[0];
      const a1 = axis[axis.length - 1];
      const l = Math.hypot(a1[0] - a0[0], a1[1] - a0[1]);
      d = [(a1[0] - a0[0]) / l, (a1[1] - a0[1]) / l];
    } else d = longDirection(pts2);
    if (!d) return null;
    const n: P2 = [-d[1], d[0]];
    const origin: P2 = axis.length ? axis[0] : pts2[0];
    const S = (p: P2): number => (p[0] - origin[0]) * d![0] + (p[1] - origin[1]) * d![1];
    const T = (p: P2): number => (p[0] - origin[0]) * n[0] + (p[1] - origin[1]) * n[1];

    // Thickness and centre offset from the body.
    let t0 = Infinity;
    let t1 = -Infinity;
    for (const p of pts2) {
      t0 = Math.min(t0, T(p));
      t1 = Math.max(t1, T(p));
    }
    const bodyThickness = Number.isFinite(t0) && t1 > t0 ? t1 - t0 : undefined;
    let tc = bodyThickness !== undefined ? (t0 + t1) / 2 : 0;

    // Material layers.
    const ls = imp.layerSet(e.id);
    let layerTotal: number | undefined;
    let typeId: string | undefined;
    let firstDir: Vec2 | undefined;
    if (ls) {
      const wt = wallTypeFrom(ls.set);
      if (wt) {
        layerTotal = wt.total / k;
        typeId = wt.id || undefined;
      }
      if (ls.usage && layerTotal !== undefined) {
        const sense = enumOf(ls.usage.args[2]) === 'NEGATIVE' ? -1 : 1;
        const offset = num(ls.usage.args[3]) ?? 0;
        // Without a body, the layers' centre relative to the axis (local Y = n for an axis along local X).
        if (bodyThickness === undefined) tc = offset + (sense * layerTotal) / 2;
        // Which side the first layer is on, as a plan direction.
        const firstLayer = m.e(list(ls.set.args[0])[0]);
        const t1st = (num(firstLayer?.args[1]) ?? 0) / 2;
        const firstCenter = offset + sense * t1st;
        const centerLocal = offset + (sense * layerTotal) / 2;
        const side = Math.sign(firstCenter - centerLocal) || 1;
        // The wall's local +Y in the world, toward the first layer, as a plan direction.
        firstDir = toPlanDir([P.y[0] * side, P.y[1] * side, 0]);
      }
    }
    const thicknessFile =
      layerTotal !== undefined && (bodyThickness === undefined || (layerTotal > bodyThickness * 0.5 && layerTotal < bodyThickness * 2)) ? layerTotal : bodyThickness;

    // Extent along the centreline.
    const rangeOf = <T>(items: T[], fn: (x: T) => number): [number, number] => {
      let lo = Infinity;
      let hi = -Infinity;
      for (const x of items) {
        const v = fn(x);
        if (v < lo) lo = v;
        if (v > hi) hi = v;
      }
      return [lo, hi];
    };
    let s0: number;
    let s1: number;
    const axisOnCenter = axis.length >= 2 && Math.abs(T(axis[0]) - tc) * k < 0.75;
    if (axisOnCenter) {
      [s0, s1] = rangeOf(axis, S);
    } else {
      const span = ring.length >= 3 ? lineSpan(ring, [origin[0] + n[0] * tc, origin[1] + n[1] * tc], d) : null;
      if (span) [s0, s1] = span;
      else [s0, s1] = rangeOf(pts2, S);
    }
    if (!(s1 - s0 > 1e-6)) return null;
    const at = (s: number): V3 => [origin[0] + d![0] * s + n[0] * tc, origin[1] + d![1] * s + n[1] * tc, 0];
    let height = extrusionHeight;
    if (height === undefined && pts3.length) {
      const [zMin, zMax] = rangeOf(pts3, (p) => p[2]);
      height = zMax - zMin;
    }
    const heightIn = (height ?? 0) * k;
    const storey = imp.storeyOf(e.id) ?? storeyByZ(P.t[2] * k);
    if (storey === undefined) return null;
    const ext = bool(imp.propertyValue(e.id, /^pset_wallcommon$/i, 'IsExternal'));
    const seg: WallSeg = {
      id: e.id,
      storey,
      a: toPlan(at(s0)),
      b: toPlan(at(s1)),
      thickness: Math.max(0.5, (thicknessFile ?? 6 / k) * k),
      height: heightIn > 6 ? heightIn : 96,
      guid: isIfcGuid(str(e.args[0])) ? str(e.args[0]) : undefined,
      external: ext,
      typeId,
    };
    // Layers run exterior -> interior from the plan-left side unless reversed.
    if (typeId && firstDir && dot(firstDir, perp(norm(sub(seg.b, seg.a)))) < 0) seg.reverseLayers = true;
    return seg;
  }

  // ------------------------------------------------------------ doors, windows, openings
  const openings: OpeningInfo[] = [];
  const wallById = new Map(walls.map((w) => [w.id, w]));
  const bboxOf = (pts: V3[]): { min: V3; max: V3 } | null => {
    if (!pts.length) return null;
    const min: V3 = [Infinity, Infinity, Infinity];
    const max: V3 = [-Infinity, -Infinity, -Infinity];
    for (const p of pts) for (let i = 0; i < 3; i++) {
      min[i] = Math.min(min[i], p[i]);
      max[i] = Math.max(max[i], p[i]);
    }
    return { min, max };
  };

  const openingFrom = (fill: StepEntity | null, openingEl: StepEntity | null, kind: OpeningKind): OpeningInfo | null => {
    const hostId = openingEl ? imp.hostOfOpening(openingEl.id) : undefined;
    const host = hostId !== undefined ? wallById.get(hostId) : undefined;
    const geomSource = openingEl ?? fill!;
    let pts = imp.productPoints(geomSource);
    if (!pts.length && fill && geomSource !== fill) pts = imp.productPoints(fill);
    const placementXf = imp.placement((fill ?? geomSource).args[5]);
    const bb = bboxOf(pts);
    const centerW: V3 = bb ? [(bb.min[0] + bb.max[0]) / 2, (bb.min[1] + bb.max[1]) / 2, bb.min[2]] : placementXf.t;
    const center = toPlan(centerW);
    // Extent along the host wall (or the longer horizontal side).
    let hostDir = host ? norm(sub(host.b, host.a)) : undefined;
    if (!hostDir && pts.length >= 2) {
      const ld = longDirection(pts.map((p) => [p[0], p[1]] as P2));
      if (ld) hostDir = toPlanDir([ld[0], ld[1], 0]);
    }
    let width = num(fill?.args[9]);
    let height = num(fill?.args[8]);
    width = width && width > 0 ? width * k : undefined;
    height = height && height > 0 ? height * k : undefined;
    if ((!width || !height) && pts.length && hostDir) {
      let lo = Infinity;
      let hi = -Infinity;
      for (const p of pts) {
        const a = dot(toPlan(p), hostDir);
        if (a < lo) lo = a;
        if (a > hi) hi = a;
      }
      width ??= hi - lo;
      height ??= bb ? (bb.max[2] - bb.min[2]) * k : undefined;
    }
    if (!width || !height || width < 4 || height < 4) return null;
    const storey = (fill ? imp.storeyOf(fill.id) : undefined) ?? (host ? host.storey : undefined) ?? storeyByZ(centerW[2] * k);
    if (storey === undefined) return null;
    const info: OpeningInfo = {
      id: (fill ?? geomSource).id,
      storey,
      kind,
      center,
      hostDir,
      width,
      height,
      bottom: centerW[2] * k,
      guid: fill && isIfcGuid(str(fill.args[0])) ? str(fill.args[0]) : undefined,
    };
    if (fill) {
      const tag = str(fill.args[7]);
      if (tag && openingStyles.get(tag)?.kind === kind) info.style = tag;
    }
    if (fill && kind === 'door') {
      const op = enumOf(fill.args[11]) ?? enumOf(fill.args[10]) ?? '';
      const Y = placementXf.y;
      const X = placementXf.x;
      info.swingDir = toPlanDir(Y);
      if (op.includes('LEFT') || op.includes('RIGHT')) {
        const sign = op.includes('LEFT') ? -1 : 1;
        info.hingeDir = toPlanDir([X[0] * sign, X[1] * sign, 0]);
      }
    }
    return info;
  };

  for (const e of m.all(...DOOR_TYPES, ...WINDOW_TYPES)) {
    const kind: OpeningKind = DOOR_TYPES.includes(e.type) ? 'door' : 'window';
    const { opening } = imp.host(e.id);
    const openingEl = opening !== undefined ? m.file.entities.get(opening) ?? null : null;
    const info = openingFrom(e, openingEl, kind);
    if (!info) {
      skip(e.type);
      continue;
    }
    imp.consumed.add(e.id);
    if (openingEl) imp.consumed.add(openingEl.id);
    openings.push(info);
  }
  for (const e of m.all('IFCOPENINGELEMENT')) {
    if (imp.isFilled(e.id) || imp.consumed.has(e.id)) continue;
    const info = openingFrom(null, e, 'opening');
    const storeyZ = storeys.find((s) => s.id === info?.storey)?.z ?? 0;
    // Only full-height openings at the floor become cased openings.
    if (info && imp.hostOfOpening(e.id) !== undefined && info.height >= 60 && info.bottom - storeyZ < 6) {
      imp.consumed.add(e.id);
      openings.push(info);
    }
  }

  // ------------------------------------------------------------ spaces
  interface SpaceInfo {
    id: number;
    storey: number;
    name: string;
    at: Vec2;
    poly?: Vec2[];
    type?: string;
    guid?: string;
  }
  const spaces: SpaceInfo[] = [];
  for (const e of m.all('IFCSPACE')) {
    const pts = imp.productPoints(e);
    const P = imp.placement(e.args[5]);
    let poly: Vec2[] | undefined;
    if (pts.length >= 3) {
      const h = hull(pts.map((p) => [p[0], p[1]] as P2));
      if (h.length >= 3) poly = h.map(([x, y]) => toPlan([x, y, 0]));
    }
    // Prefer the extrusion profile (handles L-shaped rooms) when there is one.
    for (const r of imp.reps(e)) {
      for (const it of list(r.args[3])) {
        const ex = m.e(it);
        if (ex?.type !== 'IFCEXTRUDEDAREASOLID') continue;
        const pos = compose(P, ex.args[1] ? imp.axisPlacement(ex.args[1]) : IDENT);
        const prof = imp.profilePoints(ex.args[0]);
        if (prof.length >= 3) poly = prof.map(([x, y]) => toPlan(applyXf(pos, [x, y, 0])));
      }
    }
    const at = poly ? labelPoint(poly) : toPlan(P.t);
    const storey = imp.storeyOf(e.id) ?? storeyByZ(P.t[2] * k);
    if (storey === undefined) {
      skip(e.type);
      continue;
    }
    const longName = str(e.args[7]);
    const name = (longName || str(e.args[2]) || '').trim();
    const reference = str(imp.propertyValue(e.id, /^pset_spacecommon$/i, 'Reference'));
    spaces.push({
      id: e.id,
      storey,
      name,
      at,
      poly,
      type: guessRoomType(str(e.args[4]), reference, name),
      guid: isIfcGuid(str(e.args[0])) ? str(e.args[0]) : undefined,
    });
  }

  // ------------------------------------------------------------ furniture
  interface ObjInfo {
    id: number;
    storey: number;
    o: Omit<PlacedObject, 'id' | 'levelId' | 'elevation'> & { bottom: number };
  }
  const objects: ObjInfo[] = [];
  for (const e of m.all(...FURNITURE_TYPES, ...TYPED_OBJECT_CLASSES)) {
    // Fixtures, equipment, columns and plants come back as library objects when they
    // name one of ours (our own export); from other programs only furniture is read.
    const tagged = str(e.args[7]);
    if (!FURNITURE_TYPES.includes(e.type) && !(tagged && catalog.get(tagged))) continue;
    if (imp.consumed.has(e.id)) continue;
    const P = imp.placement(e.args[5]);
    const world = imp.productPoints(e);
    if (!world.length) {
      skip(e.type);
      continue;
    }
    // Box in the element's own (rotated) frame.
    const X = unit3([P.x[0], P.x[1], 0]);
    const Y: V3 = [-X[1], X[0], 0];
    let [x0, x1, y0, y1, z0, z1] = [Infinity, -Infinity, Infinity, -Infinity, Infinity, -Infinity];
    for (const p of world) {
      const q: V3 = [p[0] - P.t[0], p[1] - P.t[1], p[2]];
      const lx = dot3(q, X);
      const ly = dot3(q, Y);
      x0 = Math.min(x0, lx);
      x1 = Math.max(x1, lx);
      y0 = Math.min(y0, ly);
      y1 = Math.max(y1, ly);
      z0 = Math.min(z0, p[2]);
      z1 = Math.max(z1, p[2]);
    }
    const cx = (x0 + x1) / 2;
    const cy = (y0 + y1) / 2;
    const c = toPlan([P.t[0] + X[0] * cx + Y[0] * cy, P.t[1] + X[1] * cx + Y[1] * cy, 0]);
    const xPlan = toPlanDir(X);
    const tag = str(e.args[7]);
    const known = tag && catalog.get(tag) ? tag : undefined;
    const storey = imp.storeyOf(e.id) ?? storeyByZ(z0 * k);
    if (storey === undefined) {
      skip(e.type);
      continue;
    }
    imp.consumed.add(e.id);
    const label = (str(e.args[2]) ?? '').trim();
    const item = known ? catalog.get(known) : undefined;
    objects.push({
      id: e.id,
      storey,
      o: {
        catalogId: known ?? 'shape-box',
        x: c.x,
        y: c.y,
        rotation: Math.atan2(xPlan.y, xPlan.x),
        width: Math.max(0.5, (x1 - x0) * k),
        depth: Math.max(0.5, (y1 - y0) * k),
        height: Math.max(0.5, (z1 - z0) * k),
        bottom: z0 * k,
        ...(label && label !== item?.name ? { label } : {}),
        ...(isIfcGuid(str(e.args[0])) ? { ifcGuid: str(e.args[0]) } : {}),
      },
    });
  }

  // ------------------------------------------------------------ levels
  const used = new Set<number>([...walls.map((w) => w.storey), ...openings.map((o) => o.storey), ...spaces.map((s) => s.storey), ...objects.map((o) => o.storey)]);
  let kept = storeys.filter((s) => used.has(s.id));
  if (!kept.length) kept = storeys.length ? [storeys[0]] : [];
  // Merge storeys at (nearly) the same height into the lower one.
  const mergeInto = new Map<number, number>();
  const merged: StoreyInfo[] = [];
  for (const s of kept) {
    const prev = merged[merged.length - 1];
    if (prev && s.z - prev.z < 12) mergeInto.set(s.id, prev.id);
    else merged.push(s);
  }
  storeys = merged;
  const storeyIndex = new Map<number, number>();
  storeys.forEach((s, i) => storeyIndex.set(s.id, i));
  for (const [from, to] of mergeInto) storeyIndex.set(from, storeyIndex.get(to)!);
  const levelOfStorey = (id: number): number => {
    const i = storeyIndex.get(id);
    if (i !== undefined) return i;
    // An unused storey: the nearest kept one below it.
    const z = zOf.get(id) ?? 0;
    let best = 0;
    storeys.forEach((s, j) => {
      if (s.z <= z + 6) best = j;
    });
    return best;
  };

  const plan = emptyPlan();
  // U.S. Units or Metric: what our own export recorded, else the file's length unit.
  const marked = m.all('IFCPROPERTYSINGLEVALUE').find((e) => str(e.args[0]) === 'PlanUnits');
  const markedUnits = marked ? str(marked.args[2]) : undefined;
  plan.units = markedUnits === 'imperial' || markedUnits === 'metric' ? markedUnits : /feet|inch/.test(imp.unitLabel) ? 'imperial' : 'metric';
  const modeHeight = (idx: number): number | undefined => {
    const counts = new Map<number, number>();
    for (const w of walls) if (levelOfStorey(w.storey) === idx) counts.set(Math.round(w.height), (counts.get(Math.round(w.height)) ?? 0) + 1);
    let best: number | undefined;
    let bestN = 0;
    for (const [h, n] of counts) if (n > bestN || (n === bestN && best !== undefined && h < best)) [best, bestN] = [h, n];
    return best;
  };
  const DEFAULT_FT = plan.settings.floorThickness;
  const levels: Level[] = [];
  if (!storeys.length) storeys = [{ id: -1, name: 'Floor 1', z: 0 }];
  // The first floor: the storey closest to elevation 0; lower ones are basements.
  let firstIdx = 0;
  storeys.forEach((s, i) => {
    if (Math.abs(s.z) < Math.abs(storeys[firstIdx].z) - 1e-6) firstIdx = i;
  });
  const floorThickness: number[] = storeys.map(() => DEFAULT_FT);
  const heights: number[] = storeys.map(() => plan.settings.ceilingHeight);
  storeys.forEach((s, i) => {
    const next = storeys[i + 1];
    const mode = modeHeight(i);
    if (!next) {
      heights[i] = s.netHeight && s.netHeight > 24 ? s.netHeight : mode && mode > 24 ? mode : plan.settings.ceilingHeight;
      return;
    }
    const spacing = next.z - s.z;
    if (s.netHeight && s.netHeight > 24 && s.netHeight <= spacing) {
      heights[i] = s.netHeight;
      floorThickness[i + 1] = spacing - s.netHeight;
    } else if (mode && mode < spacing - 2 && spacing - mode <= 36) {
      heights[i] = mode;
      floorThickness[i + 1] = spacing - mode;
    } else {
      const ft = Math.min(DEFAULT_FT, spacing * 0.12);
      floorThickness[i + 1] = ft;
      heights[i] = Math.max(24, spacing - ft);
    }
  });
  storeys.forEach((s, i) => {
    const level: Level = {
      id: `L${i + 1}`,
      name: s.name,
      height: Math.round(heights[i] * 1000) / 1000,
      floorThickness: Math.round(floorThickness[i] * 1000) / 1000,
      kind: i < firstIdx ? 'basement' : 'floor',
      elevation: 0,
    };
    if (s.guid) level.ifcGuid = s.guid;
    levels.push(level);
  });
  plan.levels = levels;
  const levelId = (storeyId: number): string => levels[levelOfStorey(storeyId)].id;
  const storeyZ = (storeyId: number): number => storeys[levelOfStorey(storeyId)]?.z ?? 0;

  // Large site coordinates: move the building near the origin.
  let shift: Vec2 = { x: 0, y: 0 };
  if (walls.length) {
    let minX = Infinity;
    let maxX = -Infinity;
    let minY = Infinity;
    let maxY = -Infinity;
    for (const w of walls) {
      for (const p of [w.a, w.b]) {
        if (p.x < minX) minX = p.x;
        if (p.x > maxX) maxX = p.x;
        if (p.y < minY) minY = p.y;
        if (p.y > maxY) maxY = p.y;
      }
    }
    const cx = (minX + maxX) / 2;
    const cy = (minY + maxY) / 2;
    if (Math.abs(cx) > 12000 || Math.abs(cy) > 12000) {
      shift = { x: Math.round(minX / 12) * 12, y: Math.round(minY / 12) * 12 };
      imp.warnings.push('The building was far from the origin and has been moved next to it.');
    }
  }
  const sh = (p: Vec2): Vec2 => ({ x: Math.round((p.x - shift.x) * 1000) / 1000, y: Math.round((p.y - shift.y) * 1000) / 1000 });
  for (const w of walls) {
    w.a = sh(w.a);
    w.b = sh(w.b);
  }

  // Heal joints per level, then add the walls (split only where they cross, as the Wall tool does; a wall others tee
  // into stays whole).
  for (let i = 0; i < levels.length; i++) healJoints(walls.filter((w) => levelOfStorey(w.storey) === i));
  let wallCount = 0;
  for (const w of walls) {
    if (dist(w.a, w.b) < 1) continue;
    const extra: Partial<Wall> = {};
    if (w.guid) extra.ifcGuid = w.guid;
    if (w.typeId) extra.typeId = w.typeId;
    if (w.reverseLayers) extra.reverseLayers = true;
    // Imported walls stay as the file has them: nothing merges (Auto Merge Collinear Walls merges where an edit joins walls).
    const pieces = addWallPieces(plan, levelId(w.storey), w.a, w.b, Math.round(w.thickness * 1000) / 1000, Math.round(w.height * 1000) / 1000, extra, { merge: false });
    if (pieces.length) wallCount++;
  }
  if (wallTypeMap.size) plan.wallTypes = [...wallTypeMap.values()];

  // Settings from what was imported.
  const modeOf = (vals: number[]): number | undefined => {
    const c = new Map<number, number>();
    for (const v of vals) c.set(Math.round(v * 16) / 16, (c.get(Math.round(v * 16) / 16) ?? 0) + 1);
    return [...c.entries()].sort((a, b) => b[1] - a[1])[0]?.[0];
  };
  const extT = modeOf(walls.filter((w) => w.external === true).map((w) => w.thickness));
  const intT = modeOf(walls.filter((w) => w.external === false).map((w) => w.thickness));
  if (extT) plan.settings.exteriorWallThickness = extT;
  if (intT) plan.settings.interiorWallThickness = intT;
  const first = levels.find((l) => l.kind === 'floor');
  if (first) plan.settings.ceilingHeight = first.height;

  // Openings onto the wall pieces.
  let doorCount = 0;
  let windowCount = 0;
  let openingCount = 0;
  for (const info of openings) {
    const lvl = levelId(info.storey);
    const c = sh(info.center);
    let best: { w: Wall; d: number; s: number } | null = null;
    for (const w of plan.walls) {
      if (w.levelId !== lvl) continue;
      const u = norm(sub(w.b, w.a));
      if (info.hostDir && Math.abs(dot(u, info.hostDir)) < 0.9) continue;
      const cs = closestOnSegment(c, w.a, w.b);
      if (cs.d > w.thickness / 2 + 4) continue;
      if (!best || cs.d < best.d) best = { w, d: cs.d, s: dot(sub(cs.point, w.a), u) };
    }
    if (!best) {
      skip(info.kind === 'door' ? 'IFCDOOR' : info.kind === 'window' ? 'IFCWINDOW' : 'IFCOPENINGELEMENT');
      continue;
    }
    const { w } = best;
    const u = norm(sub(w.b, w.a));
    const sillAbs = info.bottom - storeyZ(info.storey);
    const o: Opening = {
      id: `o${plan.openings.length + 1}`,
      wallId: w.id,
      kind: info.kind,
      offset: Math.round(best.s * 1000) / 1000,
      width: Math.round(info.width * 1000) / 1000,
      height: Math.round(info.height * 1000) / 1000,
      sill: info.kind === 'window' ? Math.max(0, Math.round(sillAbs * 1000) / 1000) : Math.abs(sillAbs) < 3 ? 0 : Math.max(0, Math.round(sillAbs * 1000) / 1000),
    };
    if (info.style) o.style = info.style;
    if (info.guid) o.ifcGuid = info.guid;
    if (info.kind === 'door') {
      if (info.swingDir && dot(info.swingDir, perp(u)) < 0) o.swingRight = true;
      if (info.hingeDir && dot(info.hingeDir, u) > 0) o.hingeAtB = true;
    }
    plan.openings.push(o);
    if (info.kind === 'door') doorCount++;
    else if (info.kind === 'window') windowCount++;
    else openingCount++;
  }

  // Objects.
  let objectCount = 0;
  for (const it of objects) {
    const { bottom, ...rest } = it.o;
    const c = sh({ x: rest.x, y: rest.y });
    plan.objects.push({
      ...rest,
      x: c.x,
      y: c.y,
      id: `obj${plan.objects.length + 1}`,
      levelId: levelId(it.storey),
      elevation: Math.round(Math.max(0, bottom - storeyZ(it.storey)) * 1000) / 1000,
    });
    objectCount++;
  }

  // Spaces -> room tags (only those inside a room formed by the imported walls).
  const tags: RoomTag[] = spaces.map((s, i) => {
    const tag: RoomTag = { id: `r${i + 1}`, levelId: levelId(s.storey), at: sh(s.at) };
    if (s.name) tag.name = s.name;
    if (s.type) tag.type = s.type;
    if (s.guid) tag.ifcGuid = s.guid;
    return tag;
  });
  plan.roomTags = tags;
  let roomCount = 0;
  try {
    const probe = new PlanStore();
    probe.load(plan);
    const inside = new Set<string>();
    for (const level of probe.data.levels) {
      for (const r of probe.rooms(level.id)) if (r.tag) inside.add(r.tag.id);
    }
    // Tags whose point is not in a room but whose space outline overlaps one: move them in.
    plan.roomTags = tags.filter((t, i) => {
      if (inside.has(t.id)) return true;
      const s = spaces[i];
      const rooms = probe.rooms(t.levelId).filter((r) => !r.tag);
      const hit = rooms.find((r) => s.poly && pointInPolygon(labelPoint(r.inner), s.poly.map(sh)));
      if (hit) {
        t.at = labelPoint(hit.inner);
        return true;
      }
      return false;
    });
    roomCount = plan.roomTags.length;
    const dropped = tags.length - roomCount;
    if (dropped > 0) skip('IFCSPACE', dropped);
  } catch (err) {
    imp.warnings.push(`Rooms could not be checked: ${err instanceof Error ? err.message : String(err)}`);
    roomCount = tags.length;
  }
  // Rooms get what their room type applies when picked in the plan (default materials...).
  for (const t of plan.roomTags) {
    if (!t.type) continue;
    try {
      roomTypes.get(t.type)?.apply?.(plan, t.id);
    } catch (err) {
      console.error(err);
    }
  }

  // Project id: keep the IFC project's GlobalId so re-exports keep it.
  const pg = str(project?.args[0]);
  if (isIfcGuid(pg)) plan.ifcProjectId = expandGuid(pg);

  // Everything else in the building that was not imported.
  for (const id of imp.elementsInStructure()) {
    if (imp.consumed.has(id)) continue;
    const e = m.file.entities.get(id);
    if (!e || ['IFCSPACE', 'IFCBUILDINGSTOREY', 'IFCBUILDING', 'IFCSITE', 'IFCOPENINGELEMENT'].includes(e.type)) continue;
    if (skipped.has(e.type) && [...WALL_TYPES, ...DOOR_TYPES, ...WINDOW_TYPES, ...FURNITURE_TYPES].includes(e.type)) continue;
    skip(e.type);
  }
  // Openings without a filling that were not imported as cased openings.
  const looseOpenings = m.all('IFCOPENINGELEMENT').filter((e) => !imp.isFilled(e.id) && !imp.consumed.has(e.id)).length;
  if (looseOpenings) skip('IFCOPENINGELEMENT', looseOpenings);

  const summary: IfcImportSummary = {
    schema: imp.m.file.schema || 'IFC',
    application,
    units: imp.unitLabel,
    projectName,
    levels: levels.length,
    walls: wallCount,
    wallTypes: wallTypeMap.size,
    doors: doorCount,
    windows: windowCount,
    openings: openingCount,
    rooms: roomCount,
    objects: objectCount,
    skipped: [...skipped.entries()]
      .map(([type, count]) => ({ type: prettyType(type), count, reason: SKIP_REASON[type] ?? 'not supported' }))
      .sort((a, b) => b.count - a.count || a.type.localeCompare(b.type)),
    warnings: imp.warnings,
  };
  if (!walls.length) summary.warnings.push('No walls were found in this file.');
  return { plan, summary };
}
