// Plumbing and HVAC runs: the data shape (module augmentation of PlanData),
// the run kinds with their drawing/3D conventions, and pure geometry helpers
// (lengths, heights, fittings, labels). No DOM, no three.js: unit-tested.

import type { Vec2 } from '../../core/geometry';

export type PipeKind = 'cold' | 'hot' | 'drain' | 'vent' | 'gas';
export type DuctKind = 'supply-duct' | 'return-duct' | 'flex-duct';
export type RunKind = PipeKind | DuctKind;
/** Where a run sits vertically: in the floor framing under the level, in the ceiling framing above it, or at a custom height. */
export type RunElevation = 'joists' | 'ceiling' | 'custom';

/** A pipe or duct: a polyline on one level. */
export interface MepRun {
  id: string;
  levelId: string;
  kind: RunKind;
  /** Plan points (at least two). */
  pts: Vec2[];
  /** Pipes: nominal diameter; round ducts: diameter (inches). */
  size: number;
  /** Ducts: round (uses `size`) or rectangular (uses ductWidth x ductHeight). Flex ducts are always round. */
  shape?: 'round' | 'rect';
  /** Rectangular ducts: plan width and vertical height (inches). */
  ductWidth?: number;
  ductHeight?: number;
  elevation: RunElevation;
  /** Custom elevation: height of the centerline above the level's floor. */
  z?: number;
  /** Drains: fall in inches per foot from the first point toward the last. */
  slope?: number;
  /** Vertical riser at the first / last point, to this height above the level's floor (negative = down through the floor). */
  riseStart?: number;
  riseEnd?: number;
  /** Pipe material id from PIPE_MATERIALS (default per kind). */
  material?: string;
  label?: string;
  /** Created by Connect Fixtures / Connect Registers: replaced when that runs again or its fixtures move. */
  auto?: boolean;
  /** Fixture connection the first / last point was drawn to (`<fixture>|<port>`, see objectPorts): the end follows it when the fixture moves. */
  startAt?: string;
  endAt?: string;
}

/** The parts of a run its tool defaults set (Default Settings > Plumbing and HVAC). */
export type RunDefaults = Partial<Pick<MepRun, 'size' | 'shape' | 'ductWidth' | 'ductHeight' | 'elevation' | 'z' | 'slope' | 'material'>>;

/** How a floor's auto-routed runs were made, so they can be routed again when their fixtures move. */
export interface AutoRouteState {
  /** The options they were routed with. */
  opts: Record<string, unknown>;
  /** Signature of the fixtures, equipment and walls they were routed to. */
  sig: string;
}

declare module '../../core/model' {
  interface PlanData {
    /** Plumbing pipes and HVAC ducts (features/plumbing-hvac). */
    mepRuns?: MepRun[];
    /** Set once the Plumbing/HVAC layer sets have been added to the plan. */
    mepLayerSets?: boolean;
    /** Version of the plan-view layer set overrides this feature has applied (2: plan views hide each other's layers). */
    mepLayerSetsVersion?: number;
    /** Auto-routing per level id: plumbing (Connect Fixtures) and HVAC (Connect Registers). */
    mepAuto?: Record<string, { plumbing?: AutoRouteState; hvac?: AutoRouteState }>;
  }
  interface PlanSettings {
    /** Pipe and duct tool defaults per system (features/plumbing-hvac). */
    mepDefaults?: Partial<Record<RunKind, RunDefaults>>;
  }
}

// ---------------------------------------------------------------------------
// Kinds

export type RunSystem = 'cold' | 'hot' | 'dwv' | 'gas' | 'air';

export interface KindInfo {
  id: RunKind;
  /** "Cold Water" (pickers). */
  label: string;
  /** "Cold Water Pipe" (entity title). */
  title: string;
  /** Plan label abbreviation: CW, HW, DR, V, G, SA, RA, FLEX. */
  abbr: string;
  family: 'pipe' | 'duct';
  system: RunSystem;
  layer: 'plumbing' | 'hvac';
  /** Plan colour. */
  color: string;
  /** Plan dash pattern in px. */
  dash?: number[];
  /** Plan line width in px (pipes). */
  width: number;
  defaultSize: number;
  defaultElevation: RunElevation;
  defaultMaterial: string;
}

export const KINDS: Record<RunKind, KindInfo> = {
  cold: {
    id: 'cold',
    label: 'Cold Water',
    title: 'Cold Water Pipe',
    abbr: 'CW',
    family: 'pipe',
    system: 'cold',
    layer: 'plumbing',
    color: '#1f6fd1',
    width: 1.25,
    defaultSize: 0.75,
    defaultElevation: 'joists',
    defaultMaterial: 'pex',
  },
  hot: {
    id: 'hot',
    label: 'Hot Water',
    title: 'Hot Water Pipe',
    abbr: 'HW',
    family: 'pipe',
    system: 'hot',
    layer: 'plumbing',
    color: '#d0342c',
    width: 1.25,
    defaultSize: 0.75,
    defaultElevation: 'joists',
    defaultMaterial: 'pex',
  },
  drain: {
    id: 'drain',
    label: 'Drain / Waste',
    title: 'Drain Pipe',
    abbr: 'DR',
    family: 'pipe',
    system: 'dwv',
    layer: 'plumbing',
    color: '#2e8b3e',
    dash: [9, 3.5],
    width: 1.5,
    defaultSize: 3,
    defaultElevation: 'joists',
    defaultMaterial: 'pvc',
  },
  vent: {
    id: 'vent',
    label: 'Vent',
    title: 'Vent Pipe',
    abbr: 'V',
    family: 'pipe',
    system: 'dwv',
    layer: 'plumbing',
    color: '#7c7a74',
    dash: [4, 3],
    width: 1.25,
    defaultSize: 2,
    defaultElevation: 'ceiling',
    defaultMaterial: 'pvc',
  },
  gas: {
    id: 'gas',
    label: 'Gas',
    title: 'Gas Pipe',
    abbr: 'G',
    family: 'pipe',
    system: 'gas',
    layer: 'plumbing',
    color: '#c99a06',
    dash: [10, 3, 2, 3],
    width: 1.25,
    defaultSize: 0.75,
    defaultElevation: 'joists',
    defaultMaterial: 'black-iron',
  },
  'supply-duct': {
    id: 'supply-duct',
    label: 'Supply Air',
    title: 'Supply Duct',
    abbr: 'SA',
    family: 'duct',
    system: 'air',
    layer: 'hvac',
    color: '#2f6fae',
    width: 1,
    defaultSize: 6,
    defaultElevation: 'ceiling',
    defaultMaterial: 'galvanized',
  },
  'return-duct': {
    id: 'return-duct',
    label: 'Return Air',
    title: 'Return Duct',
    abbr: 'RA',
    family: 'duct',
    system: 'air',
    layer: 'hvac',
    color: '#7a4fa8',
    width: 1,
    defaultSize: 10,
    defaultElevation: 'ceiling',
    defaultMaterial: 'galvanized',
  },
  'flex-duct': {
    id: 'flex-duct',
    label: 'Flex Duct',
    title: 'Flex Duct',
    abbr: 'FLEX',
    family: 'duct',
    system: 'air',
    layer: 'hvac',
    color: '#3f87b8',
    width: 1,
    defaultSize: 6,
    defaultElevation: 'ceiling',
    defaultMaterial: 'flex-foil',
  },
};

export const PIPE_KINDS: PipeKind[] = ['cold', 'hot', 'drain', 'vent', 'gas'];
export const DUCT_KINDS: DuctKind[] = ['supply-duct', 'return-duct', 'flex-duct'];
export const ALL_KINDS: RunKind[] = [...PIPE_KINDS, ...DUCT_KINDS];

export function isRunKind(k: unknown): k is RunKind {
  return typeof k === 'string' && (ALL_KINDS as string[]).includes(k);
}

export function kindInfo(kind: RunKind): KindInfo {
  return KINDS[kind] ?? KINDS.cold;
}

export function isDuct(run: Pick<MepRun, 'kind'>): boolean {
  return kindInfo(run.kind).family === 'duct';
}

/** Nominal pipe sizes offered (inches). */
export const PIPE_SIZES = [0.5, 0.75, 1, 1.25, 1.5, 2, 2.5, 3, 4];
/** Round duct diameters offered (inches). */
export const DUCT_SIZES = [4, 5, 6, 7, 8, 9, 10, 12, 14];
export const DRAIN_SLOPES = [0, 0.125, 0.25, 0.5];

/** 0.75 -> 3/4", 1.25 -> 1-1/4", 3 -> 3" (trade sizes are always written in inches). */
export function pipeSizeLabel(size: number): string {
  const whole = Math.floor(size + 1e-9);
  const frac = size - whole;
  const eighths = Math.round(frac * 8);
  if (eighths === 0) return `${whole}"`;
  if (eighths === 8) return `${whole + 1}"`;
  const g = eighths % 4 === 0 ? 4 : eighths % 2 === 0 ? 2 : 1;
  const f = `${eighths / g}/${8 / g}`;
  return whole ? `${whole}-${f}"` : `${f}"`;
}

/** Slope label: 0.25 -> 1/4" per ft. */
export function slopeLabel(slope: number): string {
  return slope <= 0 ? 'Level' : `${pipeSizeLabel(slope)} per ft`;
}

// ---------------------------------------------------------------------------
// Pipe materials

export interface PipeMaterial {
  id: string;
  label: string;
  /** Run kinds it is offered for. */
  kinds: RunKind[];
  /** 3D material id per kind (falls back to `mat`). */
  mat: string;
  matByKind?: Partial<Record<RunKind, string>>;
  /** Default $ per lf for 1/2" (scaled by size in the estimator). */
  costPerFt: number;
}

export const PIPE_MATERIALS: PipeMaterial[] = [
  { id: 'pex', label: 'PEX', kinds: ['cold', 'hot'], mat: 'paint-blue', matByKind: { cold: 'paint-blue', hot: 'paint-red' }, costPerFt: 0.6 },
  { id: 'copper', label: 'Copper (Type L)', kinds: ['cold', 'hot', 'gas'], mat: 'metal-copper', costPerFt: 3.2 },
  { id: 'cpvc', label: 'CPVC', kinds: ['cold', 'hot'], mat: 'paint-cream', costPerFt: 0.9 },
  { id: 'pvc', label: 'PVC (Sch. 40)', kinds: ['drain', 'vent'], mat: 'plastic-white', costPerFt: 1.1 },
  { id: 'abs', label: 'ABS', kinds: ['drain', 'vent'], mat: 'plastic-black', costPerFt: 1.2 },
  { id: 'cast-iron', label: 'Cast Iron', kinds: ['drain', 'vent'], mat: 'metal-iron', costPerFt: 6 },
  { id: 'black-iron', label: 'Black Iron', kinds: ['gas'], mat: 'metal-black', costPerFt: 2.4 },
  { id: 'csst', label: 'CSST (Yellow)', kinds: ['gas'], mat: 'paint-yellow', costPerFt: 2.8 },
  { id: 'galvanized', label: 'Galvanized Sheet Metal', kinds: ['supply-duct', 'return-duct'], mat: 'metal-galvanized', costPerFt: 4 },
  { id: 'flex-foil', label: 'Insulated Flex (Foil)', kinds: ['flex-duct'], mat: 'metal-aluminum', costPerFt: 1.6 },
];

export function pipeMaterial(run: Pick<MepRun, 'kind' | 'material'>): PipeMaterial {
  const want = run.material ?? kindInfo(run.kind).defaultMaterial;
  const m = PIPE_MATERIALS.find((x) => x.id === want && x.kinds.includes(run.kind));
  return m ?? PIPE_MATERIALS.find((x) => x.id === kindInfo(run.kind).defaultMaterial) ?? PIPE_MATERIALS[0];
}

/** The default 3D material id for a run. */
export function runMaterialId(run: Pick<MepRun, 'kind' | 'material'>): string {
  const m = pipeMaterial(run);
  return m.matByKind?.[run.kind] ?? m.mat;
}

// ---------------------------------------------------------------------------
// Sizes

/** Actual outside diameter of a pipe (inches), by material family. */
export function pipeOD(run: Pick<MepRun, 'kind' | 'size' | 'material'>): number {
  const s = run.size;
  const m = pipeMaterial(run).id;
  // Iron pipe sizes (PVC/ABS/black iron/cast iron) are bigger than their nominal size.
  const ips: Record<string, number> = { 0.5: 0.84, 0.75: 1.05, 1: 1.315, 1.25: 1.66, 1.5: 1.9, 2: 2.375, 2.5: 2.875, 3: 3.5, 4: 4.5 };
  if (m === 'pvc' || m === 'abs' || m === 'black-iron' || m === 'cast-iron') return ips[String(s)] ?? s * 1.15;
  // Copper tube size / PEX / CPVC: nominal + 1/8".
  return s + 0.125;
}

/** Width of a run in plan (ducts) or its outside diameter (pipes). */
export function runWidth(run: MepRun): number {
  if (!isDuct(run)) return pipeOD(run);
  return ductShape(run) === 'rect' ? run.ductWidth ?? 12 : run.size;
}

/** Vertical size of a run (ducts: height or diameter; pipes: OD). */
export function runDepth(run: MepRun): number {
  if (!isDuct(run)) return pipeOD(run);
  return ductShape(run) === 'rect' ? run.ductHeight ?? 8 : run.size;
}

export function ductShape(run: Pick<MepRun, 'kind' | 'shape'>): 'round' | 'rect' {
  return run.kind === 'flex-duct' ? 'round' : run.shape === 'rect' ? 'rect' : 'round';
}

/** Size text: 3/4" (pipes), 6" Ø or 14x8 (ducts). */
export function sizeText(run: MepRun, metric = false): string {
  if (!isDuct(run)) return pipeSizeLabel(run.size);
  const mm = (n: number): string => `${Math.round(n * 25.4)}`;
  if (ductShape(run) === 'rect') {
    const w = run.ductWidth ?? 12;
    const h = run.ductHeight ?? 8;
    return metric ? `${mm(w)}x${mm(h)}` : `${trim(w)}x${trim(h)}`;
  }
  return metric ? `Ø${mm(run.size)}` : `${trim(run.size)}" Ø`;
}

function trim(n: number): string {
  return String(Math.round(n * 100) / 100);
}

/** The plan label of a run: '3/4" CW', '14x8 RA', '6" Ø FLEX'. */
export function runLabel(run: MepRun, metric = false): string {
  if (run.label) return run.label;
  return `${sizeText(run, metric)} ${kindInfo(run.kind).abbr}`;
}

// ---------------------------------------------------------------------------
// Geometry

const dist = (a: Vec2, b: Vec2): number => Math.hypot(a.x - b.x, a.y - b.y);

/** Total plan length of a polyline. */
export function planLength(pts: Vec2[]): number {
  let L = 0;
  for (let i = 1; i < pts.length; i++) L += dist(pts[i - 1], pts[i]);
  return L;
}

export interface LevelLike {
  elevation: number;
  height: number;
  floorThickness: number;
}

/**
 * Absolute height of a run's centerline at its first point: in the floor
 * framing under the level, in the ceiling framing above it (the level
 * above's floor structure, else `defaultFloor`), or at a custom height.
 */
export function runBaseHeight(run: Pick<MepRun, 'elevation' | 'z'>, level: LevelLike, above?: LevelLike | null, defaultFloor = 12): number {
  switch (run.elevation) {
    case 'ceiling':
      return level.elevation + level.height + (above?.floorThickness ?? defaultFloor) / 2;
    case 'custom':
      return level.elevation + (run.z ?? 48);
    default:
      return level.elevation - level.floorThickness / 2;
  }
}

export interface Point3 {
  x: number;
  /** Absolute height. */
  y: number;
  /** Plan y. */
  z: number;
}

/**
 * The run as a 3D polyline (world X = plan x, Y = height, Z = plan y):
 * the plan points at the run's height (drains fall by their slope from the
 * first point), with vertical risers at the ends when set.
 */
export function runPath3D(run: MepRun, baseY: number, floorY: number): Point3[] {
  const out: Point3[] = [];
  const fall = run.kind === 'drain' ? Math.max(0, run.slope ?? 0) / 12 : 0;
  let s = 0;
  const pts = run.pts;
  if (typeof run.riseStart === 'number' && pts.length) out.push({ x: pts[0].x, y: floorY + run.riseStart, z: pts[0].y });
  for (let i = 0; i < pts.length; i++) {
    if (i > 0) s += dist(pts[i - 1], pts[i]);
    out.push({ x: pts[i].x, y: baseY - fall * s, z: pts[i].y });
  }
  const last = pts[pts.length - 1];
  if (typeof run.riseEnd === 'number' && last) out.push({ x: last.x, y: floorY + run.riseEnd, z: last.y });
  // Drop zero-length legs (e.g. a riser to the run's own height).
  return out.filter((p, i) => i === 0 || Math.hypot(p.x - out[i - 1].x, p.y - out[i - 1].y, p.z - out[i - 1].z) > 0.01);
}

export function length3D(path: Point3[]): number {
  let L = 0;
  for (let i = 1; i < path.length; i++) L += Math.hypot(path[i].x - path[i - 1].x, path[i].y - path[i - 1].y, path[i].z - path[i - 1].z);
  return L;
}

/** Turn angle (radians) at interior vertex i of a polyline. */
function turnAt(pts: Vec2[], i: number): number {
  const a = pts[i - 1];
  const b = pts[i];
  const c = pts[i + 1];
  const u = { x: b.x - a.x, y: b.y - a.y };
  const v = { x: c.x - b.x, y: c.y - b.y };
  const lu = Math.hypot(u.x, u.y);
  const lv = Math.hypot(v.x, v.y);
  if (lu < 1e-9 || lv < 1e-9) return 0;
  const cos = Math.max(-1, Math.min(1, (u.x * v.x + u.y * v.y) / (lu * lv)));
  return Math.acos(cos);
}

/** Elbows in a run: interior vertices that change direction, plus one per riser. */
export function runElbows(run: Pick<MepRun, 'pts' | 'riseStart' | 'riseEnd'>): number {
  let n = 0;
  for (let i = 1; i + 1 < run.pts.length; i++) if (turnAt(run.pts, i) > (1 * Math.PI) / 180) n++;
  if (typeof run.riseStart === 'number') n++;
  if (typeof run.riseEnd === 'number') n++;
  return n;
}

/** Interior vertices where the run turns (for fitting dots). */
export function elbowPoints(pts: Vec2[]): Vec2[] {
  const out: Vec2[] = [];
  for (let i = 1; i + 1 < pts.length; i++) if (turnAt(pts, i) > (1 * Math.PI) / 180) out.push(pts[i]);
  return out;
}

function closestOnSegment(p: Vec2, a: Vec2, b: Vec2): { point: Vec2; t: number; d: number } {
  const abx = b.x - a.x;
  const aby = b.y - a.y;
  const l2 = abx * abx + aby * aby;
  const t = l2 < 1e-9 ? 0 : Math.max(0, Math.min(1, ((p.x - a.x) * abx + (p.y - a.y) * aby) / l2));
  const point = { x: a.x + abx * t, y: a.y + aby * t };
  return { point, t, d: dist(p, point) };
}

/** Is p on the polyline somewhere other than its two ends? */
export function onRunInterior(p: Vec2, pts: Vec2[], tol = 0.5): boolean {
  if (pts.length < 2) return false;
  if (dist(p, pts[0]) < tol || dist(p, pts[pts.length - 1]) < tol) return false;
  for (let i = 1; i < pts.length; i++) if (closestOnSegment(p, pts[i - 1], pts[i]).d < tol) return true;
  return false;
}

export interface Tee {
  /** The run whose end lands on another run. */
  runId: string;
  /** The run it tees into. */
  hostId: string;
  at: Vec2;
}

/**
 * Tees: run ends (without a riser) that land on the middle of another run of
 * the same system on the same level.
 */
export function findTees(runs: MepRun[], tol = 0.5): Tee[] {
  const out: Tee[] = [];
  for (const r of runs) {
    if (r.pts.length < 2) continue;
    const ends: { p: Vec2; rise: boolean }[] = [
      { p: r.pts[0], rise: typeof r.riseStart === 'number' },
      { p: r.pts[r.pts.length - 1], rise: typeof r.riseEnd === 'number' },
    ];
    for (const e of ends) {
      if (e.rise) continue;
      const host = runs.find(
        (h) => h.id !== r.id && h.levelId === r.levelId && kindInfo(h.kind).system === kindInfo(r.kind).system && onRunInterior(e.p, h.pts, tol),
      );
      if (host) out.push({ runId: r.id, hostId: host.id, at: e.p });
    }
  }
  return out;
}

/** Remove repeated points and straight-through (collinear, same direction) interior points. */
export function cleanPoints(pts: Vec2[], eps = 0.05): Vec2[] {
  const out: Vec2[] = [];
  for (const p of pts) {
    const last = out[out.length - 1];
    if (!last || dist(last, p) > eps) out.push({ x: p.x, y: p.y });
  }
  for (let i = 1; i + 1 < out.length; ) {
    const a = out[i - 1];
    const b = out[i];
    const c = out[i + 1];
    const u = { x: b.x - a.x, y: b.y - a.y };
    const v = { x: c.x - b.x, y: c.y - b.y };
    const cr = u.x * v.y - u.y * v.x;
    const dt = u.x * v.x + u.y * v.y;
    if (Math.abs(cr) <= 1e-6 * Math.hypot(u.x, u.y) * Math.hypot(v.x, v.y) && dt > 0) out.splice(i, 1);
    else i++;
  }
  return out;
}

/**
 * Snap p orthogonally from `from`: keep the axis the cursor is mostly along,
 * with the length rounded to the grid.
 */
export function orthoPoint(from: Vec2, p: Vec2, grid = 1): Vec2 {
  const g = grid > 0 ? grid : 1;
  const dx = p.x - from.x;
  const dy = p.y - from.y;
  const r = (n: number): number => Math.round(n * 1e6) / 1e6;
  if (Math.abs(dx) >= Math.abs(dy)) return { x: r(from.x + Math.round(dx / g) * g), y: from.y };
  return { x: from.x, y: r(from.y + Math.round(dy / g) * g) };
}

/**
 * Snap p from `from` to the nearest multiple of 45°: square directions as
 * orthoPoint, diagonals with both offsets rounded to the grid.
 */
export function diagPoint(from: Vec2, p: Vec2, grid = 1): Vec2 {
  const g = grid > 0 ? grid : 1;
  const dx = p.x - from.x;
  const dy = p.y - from.y;
  const ang = Math.round(Math.atan2(dy, dx) / (Math.PI / 4)) * (Math.PI / 4);
  const ux = Math.round(Math.cos(ang));
  const uy = Math.round(Math.sin(ang));
  if (ux === 0 || uy === 0) return orthoPoint(from, p, grid);
  const r = (n: number): number => Math.round(n * 1e6) / 1e6;
  const k = Math.round((dx * ux + dy * uy) / 2 / g) * g;
  return { x: r(from.x + ux * k), y: r(from.y + uy * k) };
}

/**
 * The points to add going from `from` to `to` with square and 45° legs:
 * `to` itself when it lies square or diagonal from `from`, else a straight
 * leg along the longer axis and a 45° leg into `to`.
 */
export function diagLegs(from: Vec2, to: Vec2, eps = 0.01): Vec2[] {
  const dx = to.x - from.x;
  const dy = to.y - from.y;
  if (Math.abs(dx) < eps || Math.abs(dy) < eps || Math.abs(Math.abs(dx) - Math.abs(dy)) < eps) return [to];
  const corner = Math.abs(dx) > Math.abs(dy) ? { x: to.x - Math.sign(dx) * Math.abs(dy), y: from.y } : { x: from.x, y: to.y - Math.sign(dy) * Math.abs(dx) };
  return [corner, to];
}

/**
 * The points to add going from `from` to `to` with only horizontal and
 * vertical legs: `to` itself when aligned, else an elbow first. The first leg
 * continues the previous direction `prevDir` when given, else follows the
 * longer axis.
 */
export function orthoLegs(from: Vec2, to: Vec2, prevDir?: Vec2 | null, eps = 0.01): Vec2[] {
  const dx = to.x - from.x;
  const dy = to.y - from.y;
  if (Math.abs(dx) < eps || Math.abs(dy) < eps) return [to];
  let horizontalFirst = Math.abs(dx) >= Math.abs(dy);
  if (prevDir && Math.hypot(prevDir.x, prevDir.y) > 1e-9) horizontalFirst = Math.abs(prevDir.x) >= Math.abs(prevDir.y);
  const corner = horizontalFirst ? { x: to.x, y: from.y } : { x: from.x, y: to.y };
  return [corner, to];
}

/** Outline points of a polyline offset to its left (+1) or right (-1) by `off`, with mitred corners. */
export function offsetPolyline(pts: Vec2[], off: number): Vec2[] {
  const n = pts.length;
  if (n < 2) return pts.map((p) => ({ ...p }));
  const dirs: Vec2[] = [];
  for (let i = 0; i + 1 < n; i++) {
    const dx = pts[i + 1].x - pts[i].x;
    const dy = pts[i + 1].y - pts[i].y;
    const L = Math.hypot(dx, dy) || 1;
    dirs.push({ x: dx / L, y: dy / L });
  }
  const normal = (d: Vec2): Vec2 => ({ x: -d.y, y: d.x });
  const out: Vec2[] = [];
  for (let i = 0; i < n; i++) {
    if (i === 0 || i === n - 1) {
      const nn = normal(dirs[i === 0 ? 0 : n - 2]);
      out.push({ x: pts[i].x + nn.x * off, y: pts[i].y + nn.y * off });
      continue;
    }
    const n0 = normal(dirs[i - 1]);
    const n1 = normal(dirs[i]);
    const m = { x: n0.x + n1.x, y: n0.y + n1.y };
    const ml = Math.hypot(m.x, m.y);
    if (ml < 1e-6) {
      out.push({ x: pts[i].x + n0.x * off, y: pts[i].y + n0.y * off });
      continue;
    }
    const mu = { x: m.x / ml, y: m.y / ml };
    // Miter length, limited so very sharp turns don't spike.
    const k = Math.min(4, 1 / Math.max(0.25, mu.x * n0.x + mu.y * n0.y));
    out.push({ x: pts[i].x + mu.x * off * k, y: pts[i].y + mu.y * off * k });
  }
  return out;
}

/** Point and direction at distance s along a polyline. */
export function pointAlong(pts: Vec2[], s: number): { p: Vec2; dir: Vec2 } {
  let acc = 0;
  for (let i = 1; i < pts.length; i++) {
    const L = dist(pts[i - 1], pts[i]);
    if (acc + L >= s || i === pts.length - 1) {
      const t = L > 1e-9 ? Math.max(0, Math.min(1, (s - acc) / L)) : 0;
      const dir = L > 1e-9 ? { x: (pts[i].x - pts[i - 1].x) / L, y: (pts[i].y - pts[i - 1].y) / L } : { x: 1, y: 0 };
      return { p: { x: pts[i - 1].x + (pts[i].x - pts[i - 1].x) * t, y: pts[i - 1].y + (pts[i].y - pts[i - 1].y) * t }, dir };
    }
    acc += L;
  }
  return { p: pts[0] ?? { x: 0, y: 0 }, dir: { x: 1, y: 0 } };
}

/** Index of the longest segment (its start point). */
export function longestSegment(pts: Vec2[]): number {
  let best = 0;
  let bestL = -1;
  for (let i = 0; i + 1 < pts.length; i++) {
    const L = dist(pts[i], pts[i + 1]);
    if (L > bestL) {
      bestL = L;
      best = i;
    }
  }
  return best;
}

// ---------------------------------------------------------------------------
// Data hygiene

/** Fill defaults and fix bad values of one run in place. Returns false if the run should be dropped. */
export function sanitizeRun(r: MepRun, levelIds: Set<string>): boolean {
  if (!r || typeof r !== 'object' || !levelIds.has(r.levelId)) return false;
  if (!isRunKind(r.kind)) r.kind = 'cold';
  if (!Array.isArray(r.pts)) return false;
  r.pts = cleanPoints(r.pts.filter((p) => p && Number.isFinite(p.x) && Number.isFinite(p.y)));
  if (r.pts.length < 2) return false;
  const info = kindInfo(r.kind);
  if (!(Number(r.size) > 0)) r.size = info.defaultSize;
  if (r.elevation !== 'joists' && r.elevation !== 'ceiling' && r.elevation !== 'custom') r.elevation = info.defaultElevation;
  if (info.family === 'pipe') {
    delete r.shape;
    delete r.ductWidth;
    delete r.ductHeight;
  } else if (ductShape(r) === 'rect') {
    if (!(Number(r.ductWidth) > 0)) r.ductWidth = 12;
    if (!(Number(r.ductHeight) > 0)) r.ductHeight = 8;
  }
  if (r.kind !== 'drain') delete r.slope;
  if (r.material && !PIPE_MATERIALS.some((m) => m.id === r.material && m.kinds.includes(r.kind))) delete r.material;
  for (const k of ['riseStart', 'riseEnd', 'z'] as const) if (r[k] !== undefined && !Number.isFinite(r[k])) delete r[k];
  for (const k of ['startAt', 'endAt'] as const) if (r[k] !== undefined && typeof r[k] !== 'string') delete r[k];
  return true;
}

/**
 * Move one end of a run to `q`, keeping the leg next to it square: the
 * neighbouring vertex slides along with it, and a two-point run gets an
 * elbow.
 */
export function moveRunEnd(pts: Vec2[], atStart: boolean, q: Vec2): Vec2[] {
  if (pts.length < 2) return pts;
  const out = pts.map((p) => ({ x: p.x, y: p.y }));
  const i = atStart ? 0 : out.length - 1;
  const j = atStart ? 1 : out.length - 2;
  const old = out[i];
  const nb = out[j];
  const horizontal = Math.abs(old.y - nb.y) < 1e-6;
  const vertical = Math.abs(old.x - nb.x) < 1e-6;
  out[i] = { x: q.x, y: q.y };
  if (out.length > 2) {
    if (horizontal) out[j] = { x: nb.x, y: q.y };
    else if (vertical) out[j] = { x: q.x, y: nb.y };
    return cleanPoints(out);
  }
  if ((horizontal || vertical) && Math.abs(q.x - nb.x) > 1e-6 && Math.abs(q.y - nb.y) > 1e-6) {
    // Keep the far end's leg as it was and turn square into the moved end.
    const corner = horizontal ? { x: q.x, y: nb.y } : { x: nb.x, y: q.y };
    return cleanPoints(atStart ? [out[0], corner, nb] : [nb, corner, out[1]]);
  }
  return cleanPoints(out);
}

/** A kind's built-in tool defaults (before the plan's Default Settings). */
export function builtinDefaults(kind: RunKind): RunDefaults & { size: number; elevation: RunElevation } {
  const info = kindInfo(kind);
  const out: RunDefaults & { size: number; elevation: RunElevation } = { size: info.defaultSize, elevation: info.defaultElevation };
  if (kind === 'return-duct') Object.assign(out, { shape: 'rect', ductWidth: 14, ductHeight: 8 });
  else if (info.family === 'duct') out.shape = 'round';
  if (kind === 'drain') out.slope = 0.25;
  return out;
}

/** Keep only valid tool defaults for a kind (bad values are dropped). */
export function sanitizeDefaults(kind: RunKind, raw: unknown): RunDefaults {
  if (!raw || typeof raw !== 'object') return {};
  const r = raw as Record<string, unknown>;
  const out: RunDefaults = {};
  const pos = (v: unknown): number | undefined => (typeof v === 'number' && Number.isFinite(v) && v > 0 ? v : undefined);
  const size = pos(r.size);
  if (size) out.size = size;
  if (r.elevation === 'joists' || r.elevation === 'ceiling' || r.elevation === 'custom') out.elevation = r.elevation;
  if (typeof r.z === 'number' && Number.isFinite(r.z)) out.z = r.z;
  const info = kindInfo(kind);
  if (info.family === 'duct') {
    if (r.shape === 'rect' || r.shape === 'round') out.shape = r.shape;
    const w = pos(r.ductWidth);
    const h = pos(r.ductHeight);
    if (w) out.ductWidth = w;
    if (h) out.ductHeight = h;
  }
  if (kind === 'drain' && typeof r.slope === 'number' && Number.isFinite(r.slope) && r.slope >= 0) out.slope = r.slope;
  if (typeof r.material === 'string' && PIPE_MATERIALS.some((m) => m.id === r.material && m.kinds.includes(kind))) out.material = r.material;
  return out;
}

/** A new run with the kind's defaults. */
export function makeRun(id: string, levelId: string, kind: RunKind, pts: Vec2[], extra: Partial<MepRun> = {}): MepRun {
  const info = kindInfo(kind);
  const run: MepRun = { id, levelId, kind, pts: pts.map((p) => ({ x: p.x, y: p.y })), size: info.defaultSize, elevation: info.defaultElevation, ...extra };
  if (kind === 'drain' && run.slope === undefined) run.slope = 0.25;
  return run;
}
