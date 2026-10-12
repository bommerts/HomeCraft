// Beam data (PlanData.beams), defaults, validation and labels. Pure: no DOM.

import type { Vec2 } from '../../core/geometry';
import type { PlanData } from '../../core/model';

export type BeamMaterial = 'wood' | 'drywall';

/** A beam under the ceiling (Chief Architect's framing beam / dropped beam). */
export interface Beam {
  id: string;
  levelId: string;
  /** Centre line ends in plan. */
  a: Vec2;
  b: Vec2;
  /** Overall width (across) and depth (vertical), inches. */
  width: number;
  depth: number;
  /** Number of plies of dimensional lumber (built-up beam). */
  plies: number;
  /** Height of the beam's top above the floor; absent = at the ceiling. */
  top?: number;
  /** Exposed wood, or wrapped in drywall and painted. */
  material: BeamMaterial;
  /** Custom plan label; absent = automatic ("3-2x10 BEAM"). */
  label?: string;
}

declare module '../../core/model' {
  interface PlanData {
    beams?: Beam[];
  }
}

/** Nominal 2x lumber depths (actual inches). */
export const LUMBER: { nominal: string; depth: number }[] = [
  { nominal: '2x4', depth: 3.5 },
  { nominal: '2x6', depth: 5.5 },
  { nominal: '2x8', depth: 7.25 },
  { nominal: '2x10', depth: 9.25 },
  { nominal: '2x12', depth: 11.25 },
];

export const PLY = 1.5;

export const BEAM_DEFAULTS = { plies: 3, depth: 9.25, width: 4.5, material: 'wood' as BeamMaterial };

/** The nominal lumber size whose depth matches, if any. */
export function nominalFor(depth: number): string | null {
  return LUMBER.find((l) => Math.abs(l.depth - depth) < 0.06)?.nominal ?? null;
}

/** Inches as a fraction to 1/8 without unit marks: 11.875 -> "11 7/8". */
export function inchText(v: number): string {
  const eighths = Math.round(v * 8);
  const whole = Math.floor(eighths / 8);
  let frac = eighths - whole * 8;
  if (!frac) return String(whole);
  let den = 8;
  while (frac % 2 === 0) {
    frac /= 2;
    den /= 2;
  }
  return whole ? `${whole} ${frac}/${den}` : `${frac}/${den}`;
}

/** A built-up beam: plies of nominal 2x lumber side by side (its width is the plies' total). */
export function isBuiltUp(b: Pick<Beam, 'width' | 'depth' | 'plies'>): boolean {
  return !!nominalFor(b.depth) && Math.abs(b.width - b.plies * PLY) < 0.06;
}

/** The automatic label: "3-2x10 BEAM" for built-up lumber, else "5 1/2x11 7/8 BEAM". */
export function autoBeamLabel(b: Pick<Beam, 'width' | 'depth' | 'plies'>): string {
  const nominal = nominalFor(b.depth);
  if (nominal && isBuiltUp(b)) return b.plies > 1 ? `${b.plies}-${nominal} BEAM` : `${nominal} BEAM`;
  return `${inchText(b.width)}x${inchText(b.depth)} BEAM`;
}

export function beamLabel(b: Beam): string {
  return b.label?.trim() || autoBeamLabel(b);
}

export function beamLength(b: Pick<Beam, 'a' | 'b'>): number {
  return Math.hypot(b.b.x - b.a.x, b.b.y - b.a.y);
}

const num = (x: unknown, fallback: number): number => (typeof x === 'number' && Number.isFinite(x) ? x : fallback);

/** A valid beam from loaded data, or null. */
export function sanitizeBeam(raw: unknown, levelIds: Set<string>, firstLevel: string): Beam | null {
  if (!raw || typeof raw !== 'object') return null;
  const r = raw as Partial<Beam>;
  if (!r.a || !r.b || typeof r.id !== 'string') return null;
  const b: Beam = {
    ...r,
    id: r.id,
    levelId: typeof r.levelId === 'string' && levelIds.has(r.levelId) ? r.levelId : firstLevel,
    a: { x: num(r.a.x, 0), y: num(r.a.y, 0) },
    b: { x: num(r.b.x, 0), y: num(r.b.y, 0) },
    width: Math.max(0.5, num(r.width, BEAM_DEFAULTS.width)),
    depth: Math.max(0.5, num(r.depth, BEAM_DEFAULTS.depth)),
    plies: Math.max(1, Math.min(8, Math.round(num(r.plies, BEAM_DEFAULTS.plies)))),
    material: r.material === 'drywall' ? 'drywall' : 'wood',
  };
  if (r.top === undefined || r.top === null || !Number.isFinite(r.top)) delete b.top;
  if (typeof b.label !== 'string' || !b.label.trim()) delete b.label;
  return b;
}

/** Migration: validate saved beams. */
export function migrateBeams(d: PlanData): void {
  if (d.beams === undefined) return;
  const levelIds = new Set(d.levels.map((l) => l.id));
  const first = (d.levels.find((l) => l.kind === 'floor') ?? d.levels[0]).id;
  d.beams = Array.isArray(d.beams) ? d.beams.map((b) => sanitizeBeam(b, levelIds, first)).filter((b): b is Beam => !!b) : [];
}

/** Normalizer: drop beams whose floor was deleted or that shrank to nothing. */
export function normalizeBeams(d: PlanData): void {
  if (!Array.isArray(d.beams)) return;
  const levelIds = new Set(d.levels.map((l) => l.id));
  d.beams = d.beams.filter((b) => levelIds.has(b.levelId) && beamLength(b) >= 1);
}
