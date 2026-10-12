// Plan-wide framing settings (Build > Framing > Build Framing, and Default
// Settings > Framing). Automatic framing is derived from the model while its
// assembly is set to rebuild automatically; these settings (and per-floor
// overrides on each Level) are stored as optional fields filled in by a
// migration.

import type { Level, PlanData, PlanSettings } from '../../core/model';
import { DEFAULT_HEADER_TABLE, LUMBER, type HeaderRow } from './lumber';

export type FrameFirstFloor = 'auto' | 'yes' | 'no';
/** How joists meet over bearing walls, beams and bearing lines (Chief: Lap 8" centred, or Butt). */
export type BearJoists = 'lap' | 'butt';
/** Wall corner / intersection framing (Chief: Standard = 3 studs, Reduced Stud = 2). */
export type ConnectionStyle = 'standard' | 'reduced';
/** The four framed assemblies of Chief's Build Framing dialog. */
export type Assembly = 'floor' | 'ceiling' | 'wall' | 'roof';
export const ASSEMBLIES: Assembly[] = ['floor', 'ceiling', 'wall', 'roof'];

/** Per-floor platform settings (Chief's floor-level panels); absent values use the plan defaults. */
export interface LevelFraming {
  /** The floor platform under this level's floor (framed on the level below). */
  floorSize?: string;
  floorSpacing?: number;
  floorBear?: BearJoists;
  floorRef?: boolean;
  rims?: boolean;
  blocking?: boolean;
  /** The ceiling platform of this level (rooms with nothing above). */
  ceilingSize?: string;
  ceilingSpacing?: number;
  ceilingBear?: BearJoists;
  ceilingRef?: boolean;
}

declare module '../../core/model' {
  interface PlanSettings {
    /** Wall stud spacing on centre (inches). Wall types with a framing layer spacing override it. */
    studSpacing?: number;
    /** Floor and ceiling joist spacing on centre. */
    joistSpacing?: number;
    /** Rafter / truss spacing on centre. */
    rafterSpacing?: number;
    /** 'auto' (wall type's framing layer, else 2x6 for walls >= 6" thick, else 2x4) or a size id ('2x4', '2x6'...). */
    exteriorStudSize?: string;
    interiorStudSize?: string;
    /** Number of top plates (2 = double top plate) and bottom plates. */
    topPlates?: number;
    bottomPlates?: number;
    /** Header size by opening width (rows sorted by upTo). */
    headerTable?: HeaderRow[];
    /** Plies per header (2 = "2-2x10"). */
    headerPlies?: number;
    /** 'auto' (from each floor's thickness) or a size id ('2x10', 'I-11.875'...). */
    joistSize?: string;
    ceilingJoistSize?: string;
    rimJoists?: boolean;
    midspanBlocking?: boolean;
    /** Frame the lowest floor's platform when nothing is below it: auto = when grade is below the floor (crawlspace). */
    frameFirstFloor?: FrameFirstFloor;
    collarTies?: boolean;
    /** Build Framing: which assemblies rebuild automatically as the model changes. */
    framingAuto?: Partial<Record<Assembly, boolean>>;
    /** Joists over bearing walls, beams and bearing lines: lap 8" side by side, or butt end to end. */
    bearJoists?: BearJoists;
    /** Lay floor/ceiling joists out from the Framing Reference Marker (or 0,0). */
    floorFramingRef?: boolean;
    /** Lay rafters out from the Framing Reference Marker instead of each plane's ends. */
    roofFramingRef?: boolean;
    wallCorners?: ConnectionStyle;
    wallIntersections?: ConnectionStyle;
    /** Automatic mid-height blocking in exterior / interior walls. */
    wallBlockingExt?: boolean;
    wallBlockingInt?: boolean;
    /** Ridge boards and eave subfascia when roof framing is built. */
    ridgeBoard?: boolean;
    subfascia?: boolean;
    /** Lookouts under gable overhangs, and their spacing up the slope. */
    lookouts?: boolean;
    lookoutSpacing?: number;
    /** Truss chord and web lumber. */
    trussChord?: string;
    /** Manual framing defaults (General Framing, Roof Beam, Blocking tools). */
    generalFramingSize?: string;
    roofBeamSize?: string;
    roofBeamPlies?: number;
    blockingStyle?: 'inline' | 'stagger';
  }
  interface Level {
    /** Per-floor framing overrides (Build Framing dialog floor panels). */
    framing?: LevelFraming;
  }
}

export interface FramingSettings {
  studSpacing: number;
  joistSpacing: number;
  rafterSpacing: number;
  exteriorStudSize: string;
  interiorStudSize: string;
  topPlates: number;
  bottomPlates: number;
  headerTable: HeaderRow[];
  headerPlies: number;
  joistSize: string;
  ceilingJoistSize: string;
  rimJoists: boolean;
  midspanBlocking: boolean;
  frameFirstFloor: FrameFirstFloor;
  collarTies: boolean;
  framingAuto: Record<Assembly, boolean>;
  bearJoists: BearJoists;
  floorFramingRef: boolean;
  roofFramingRef: boolean;
  wallCorners: ConnectionStyle;
  wallIntersections: ConnectionStyle;
  wallBlockingExt: boolean;
  wallBlockingInt: boolean;
  ridgeBoard: boolean;
  subfascia: boolean;
  lookouts: boolean;
  lookoutSpacing: number;
  trussChord: string;
  generalFramingSize: string;
  roofBeamSize: string;
  roofBeamPlies: number;
  blockingStyle: 'inline' | 'stagger';
}

export const FRAMING_DEFAULTS: FramingSettings = {
  studSpacing: 16,
  joistSpacing: 16,
  rafterSpacing: 24,
  exteriorStudSize: 'auto',
  interiorStudSize: 'auto',
  topPlates: 2,
  bottomPlates: 1,
  headerTable: DEFAULT_HEADER_TABLE,
  headerPlies: 2,
  joistSize: 'auto',
  ceilingJoistSize: '2x6',
  rimJoists: true,
  midspanBlocking: true,
  frameFirstFloor: 'auto',
  collarTies: true,
  framingAuto: { floor: true, ceiling: true, wall: true, roof: true },
  bearJoists: 'lap',
  floorFramingRef: false,
  roofFramingRef: false,
  wallCorners: 'standard',
  wallIntersections: 'standard',
  wallBlockingExt: false,
  wallBlockingInt: false,
  ridgeBoard: true,
  subfascia: true,
  lookouts: true,
  lookoutSpacing: 24,
  trussChord: '2x4',
  generalFramingSize: '2x6',
  roofBeamSize: '2x10',
  roofBeamPlies: 2,
  blockingStyle: 'stagger',
};

const KEYS = Object.keys(FRAMING_DEFAULTS) as (keyof FramingSettings)[];

const clampNum = (v: unknown, lo: number, hi: number, fallback: number): number => {
  const n = Number(v);
  return v !== null && v !== '' && Number.isFinite(n) ? Math.min(hi, Math.max(lo, n)) : fallback;
};

const sizeOr = (v: unknown, fallback: string, allowAuto: boolean): string =>
  typeof v === 'string' && ((allowAuto && v === 'auto') || !!LUMBER[v]) ? v : fallback;

const bool = (v: unknown, fallback: boolean): boolean => (typeof v === 'boolean' ? v : fallback);
const oneOf = <T extends string>(v: unknown, options: readonly T[], fallback: T): T => (options.includes(v as T) ? (v as T) : fallback);

function cleanTable(v: unknown): HeaderRow[] {
  if (!Array.isArray(v) || !v.length) return DEFAULT_HEADER_TABLE.map((r) => ({ ...r }));
  const rows = (v as Partial<HeaderRow>[])
    .map((r) => ({ upTo: clampNum(r?.upTo, 1, 9999, 9999), size: sizeOr(r?.size, '2x12', false) }))
    .sort((a, b) => a.upTo - b.upTo);
  return rows.length ? rows : DEFAULT_HEADER_TABLE.map((r) => ({ ...r }));
}

function cleanAuto(v: unknown): Record<Assembly, boolean> {
  const o = (v && typeof v === 'object' ? v : {}) as Partial<Record<Assembly, unknown>>;
  return { floor: bool(o.floor, true), ceiling: bool(o.ceiling, true), wall: bool(o.wall, true), roof: bool(o.roof, true) };
}

/** The plan's framing settings with defaults for anything missing or invalid. */
export function framingSettings(s: PlanSettings): FramingSettings {
  const D = FRAMING_DEFAULTS;
  return {
    studSpacing: clampNum(s.studSpacing, 8, 48, D.studSpacing),
    joistSpacing: clampNum(s.joistSpacing, 8, 48, D.joistSpacing),
    rafterSpacing: clampNum(s.rafterSpacing, 8, 48, D.rafterSpacing),
    exteriorStudSize: sizeOr(s.exteriorStudSize, 'auto', true),
    interiorStudSize: sizeOr(s.interiorStudSize, 'auto', true),
    topPlates: Math.round(clampNum(s.topPlates, 1, 3, D.topPlates)),
    bottomPlates: Math.round(clampNum(s.bottomPlates, 1, 2, D.bottomPlates)),
    headerTable: cleanTable(s.headerTable),
    headerPlies: Math.round(clampNum(s.headerPlies, 1, 4, D.headerPlies)),
    joistSize: sizeOr(s.joistSize, 'auto', true),
    ceilingJoistSize: sizeOr(s.ceilingJoistSize, D.ceilingJoistSize, false),
    rimJoists: bool(s.rimJoists, D.rimJoists),
    midspanBlocking: bool(s.midspanBlocking, D.midspanBlocking),
    frameFirstFloor: oneOf(s.frameFirstFloor, ['auto', 'yes', 'no'] as const, 'auto'),
    collarTies: bool(s.collarTies, D.collarTies),
    framingAuto: cleanAuto(s.framingAuto),
    bearJoists: oneOf(s.bearJoists, ['lap', 'butt'] as const, D.bearJoists),
    floorFramingRef: bool(s.floorFramingRef, D.floorFramingRef),
    roofFramingRef: bool(s.roofFramingRef, D.roofFramingRef),
    wallCorners: oneOf(s.wallCorners, ['standard', 'reduced'] as const, D.wallCorners),
    wallIntersections: oneOf(s.wallIntersections, ['standard', 'reduced'] as const, D.wallIntersections),
    wallBlockingExt: bool(s.wallBlockingExt, D.wallBlockingExt),
    wallBlockingInt: bool(s.wallBlockingInt, D.wallBlockingInt),
    ridgeBoard: bool(s.ridgeBoard, D.ridgeBoard),
    subfascia: bool(s.subfascia, D.subfascia),
    lookouts: bool(s.lookouts, D.lookouts),
    lookoutSpacing: clampNum(s.lookoutSpacing, 12, 48, D.lookoutSpacing),
    trussChord: oneOf(s.trussChord, ['2x4', '2x6'] as const, '2x4'),
    generalFramingSize: sizeOr(s.generalFramingSize, D.generalFramingSize, false),
    roofBeamSize: sizeOr(s.roofBeamSize, D.roofBeamSize, false),
    roofBeamPlies: Math.round(clampNum(s.roofBeamPlies, 1, 4, D.roofBeamPlies)),
    blockingStyle: oneOf(s.blockingStyle, ['inline', 'stagger'] as const, D.blockingStyle),
  };
}

/** Effective settings of one platform (a level's floor or ceiling), with the level's overrides applied. */
export interface PlatformSettings {
  /** Size id, or 'auto' (floors: from the floor thickness). */
  size: string;
  spacing: number;
  bear: BearJoists;
  useRef: boolean;
  rims: boolean;
  blocking: boolean;
}

export function platformSettings(s: FramingSettings, level: Pick<Level, 'framing'> | undefined, kind: 'floor' | 'ceiling'): PlatformSettings {
  const f = level?.framing ?? {};
  const size = (v: unknown, fallback: string, allowAuto: boolean): string => sizeOr(v, fallback, allowAuto);
  if (kind === 'floor') {
    return {
      size: size(f.floorSize, s.joistSize, true),
      spacing: clampNum(f.floorSpacing, 8, 48, s.joistSpacing),
      bear: oneOf(f.floorBear, ['lap', 'butt'] as const, s.bearJoists),
      useRef: bool(f.floorRef, s.floorFramingRef),
      rims: bool(f.rims, s.rimJoists),
      blocking: bool(f.blocking, s.midspanBlocking),
    };
  }
  return {
    size: size(f.ceilingSize, s.ceilingJoistSize, false),
    spacing: clampNum(f.ceilingSpacing, 8, 48, s.joistSpacing),
    bear: oneOf(f.ceilingBear, ['lap', 'butt'] as const, s.bearJoists),
    useRef: bool(f.ceilingRef, s.floorFramingRef),
    rims: false,
    blocking: false,
  };
}

/** Migration: fill missing framing settings with defaults (existing values are cleaned, not replaced). */
export function migrateFramingSettings(d: PlanData): void {
  const clean = framingSettings(d.settings);
  const target = d.settings as unknown as Record<string, unknown>;
  for (const k of KEYS) if (clean[k] !== undefined) target[k] = structuredClone(clean[k]);
}

/** Normalizer: keep stored values valid (never adds keys that are absent). */
export function normalizeFramingSettings(d: PlanData): void {
  const target = d.settings as unknown as Record<string, unknown>;
  if (!KEYS.some((k) => k in target)) return;
  const clean = framingSettings(d.settings);
  for (const k of KEYS) {
    if (!(k in target)) continue;
    const want = clean[k];
    if (want !== undefined && JSON.stringify(target[k]) !== JSON.stringify(want)) target[k] = structuredClone(want);
  }
}
