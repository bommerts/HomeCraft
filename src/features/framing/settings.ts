// Plan-wide framing settings (Build > Framing > Framing Settings). Framing
// itself is derived from the model whenever it is shown; only these settings
// are stored, as optional PlanSettings fields filled in by a migration.

import type { PlanData, PlanSettings } from '../../core/model';
import { DEFAULT_HEADER_TABLE, LUMBER, type HeaderRow } from './lumber';

export type FrameFirstFloor = 'auto' | 'yes' | 'no';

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
};

const KEYS = Object.keys(FRAMING_DEFAULTS) as (keyof FramingSettings)[];

const clampNum = (v: unknown, lo: number, hi: number, fallback: number): number => {
  const n = Number(v);
  return Number.isFinite(n) ? Math.min(hi, Math.max(lo, n)) : fallback;
};

const sizeOr = (v: unknown, fallback: string, allowAuto: boolean): string =>
  typeof v === 'string' && ((allowAuto && v === 'auto') || !!LUMBER[v]) ? v : fallback;

function cleanTable(v: unknown): HeaderRow[] {
  if (!Array.isArray(v) || !v.length) return DEFAULT_HEADER_TABLE.map((r) => ({ ...r }));
  const rows = (v as Partial<HeaderRow>[])
    .map((r) => ({ upTo: clampNum(r?.upTo, 1, 9999, 9999), size: sizeOr(r?.size, '2x12', false) }))
    .sort((a, b) => a.upTo - b.upTo);
  return rows.length ? rows : DEFAULT_HEADER_TABLE.map((r) => ({ ...r }));
}

/** The plan's framing settings with defaults for anything missing or invalid. */
export function framingSettings(s: PlanSettings): FramingSettings {
  return {
    studSpacing: clampNum(s.studSpacing, 8, 48, FRAMING_DEFAULTS.studSpacing),
    joistSpacing: clampNum(s.joistSpacing, 8, 48, FRAMING_DEFAULTS.joistSpacing),
    rafterSpacing: clampNum(s.rafterSpacing, 8, 48, FRAMING_DEFAULTS.rafterSpacing),
    exteriorStudSize: sizeOr(s.exteriorStudSize, 'auto', true),
    interiorStudSize: sizeOr(s.interiorStudSize, 'auto', true),
    topPlates: Math.round(clampNum(s.topPlates, 1, 3, FRAMING_DEFAULTS.topPlates)),
    bottomPlates: Math.round(clampNum(s.bottomPlates, 1, 2, FRAMING_DEFAULTS.bottomPlates)),
    headerTable: cleanTable(s.headerTable),
    headerPlies: Math.round(clampNum(s.headerPlies, 1, 4, FRAMING_DEFAULTS.headerPlies)),
    joistSize: sizeOr(s.joistSize, 'auto', true),
    ceilingJoistSize: sizeOr(s.ceilingJoistSize, FRAMING_DEFAULTS.ceilingJoistSize, false),
    rimJoists: typeof s.rimJoists === 'boolean' ? s.rimJoists : FRAMING_DEFAULTS.rimJoists,
    midspanBlocking: typeof s.midspanBlocking === 'boolean' ? s.midspanBlocking : FRAMING_DEFAULTS.midspanBlocking,
    frameFirstFloor: s.frameFirstFloor === 'yes' || s.frameFirstFloor === 'no' ? s.frameFirstFloor : 'auto',
    collarTies: typeof s.collarTies === 'boolean' ? s.collarTies : FRAMING_DEFAULTS.collarTies,
  };
}

/** Migration: fill missing framing settings with defaults (existing values are cleaned, not replaced). */
export function migrateFramingSettings(d: PlanData): void {
  const clean = framingSettings(d.settings);
  const target = d.settings as unknown as Record<string, unknown>;
  for (const k of KEYS) target[k] = JSON.parse(JSON.stringify(clean[k]));
}

/** Normalizer: keep stored values valid (never adds keys that are absent). */
export function normalizeFramingSettings(d: PlanData): void {
  const target = d.settings as unknown as Record<string, unknown>;
  if (!KEYS.some((k) => k in target)) return;
  const clean = framingSettings(d.settings);
  for (const k of KEYS) {
    if (!(k in target)) continue;
    const want = clean[k];
    if (JSON.stringify(target[k]) !== JSON.stringify(want)) target[k] = JSON.parse(JSON.stringify(want));
  }
}
