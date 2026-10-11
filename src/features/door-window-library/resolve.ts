// Effective options for one opening: its own values where set, else its
// style's defaults, else the library's. Also works out which side of the wall
// is the exterior (Chief Architect decides interior vs exterior doors by the
// rooms on either side).

import type { App } from '../../core/app';
import { add, pointInPolygon, scale } from '../../core/geometry';
import type { Opening, Wall } from '../../core/model';
import { roomKind } from '../../core/registry';
import { defaultRise, effectiveRise } from './shapes';
import { specOf, traits, type Slot, type StyleSpec } from './styles';
import {
  GLASS_MATERIAL,
  HARDWARE_MATERIAL,
  type ArchType,
  type CasingStyle,
  type GlassKind,
  type HardwareFinish,
  type LiteStyle,
  type SillTrim,
} from './types';

export interface ResolvedCasing {
  /** Interior casing profile and face width. */
  style: CasingStyle;
  width: number;
  interior: boolean;
  exterior: boolean;
  extStyle: CasingStyle;
  extWidth: number;
}

export interface Resolved {
  spec: StyleSpec;
  W: number;
  H: number;
  arch: ArchType;
  /** Effective arch rise (0 = square top). */
  rise: number;
  /** Height of the spring line (top of the straight jambs) above the opening's bottom. */
  spring: number;
  lites: LiteStyle;
  glass: GlassKind;
  hardware: HardwareFinish;
  casing: ResolvedCasing;
  sillTrim: SillTrim | 'auto';
  openAngle: number;
  openPct: number;
  /** Hinged/pocket door wide enough to be a pair (Chief: >= 4'). */
  pair: boolean;
  /** Bifold panel count. */
  bifoldPanels: number;
  bayDepth: number;
  bowSections: number;
  garageWindows: boolean;
  nicheDepth: number;
}

/** A spec for openings whose style is unknown to the library (another feature's style). */
const FALLBACK: StyleSpec = { id: '?', kind: 'door', label: 'Opening', category: 'Openings', order: 0, family: 'cased', defaults: { width: 36, height: 80, sill: 0 }, cost: 0 };

export function specFor(o: Opening): StyleSpec {
  const s = specOf(o.style);
  if (s && s.kind === o.kind) return s;
  const def = o.kind === 'door' ? 'hinged' : o.kind === 'window' ? 'double-hung' : 'cased-opening';
  return specOf(def) ?? FALLBACK;
}

export function resolve(o: Opening, spec: StyleSpec = specFor(o)): Resolved {
  const W = o.width;
  const H = o.height;
  const canArch = traits.arches(spec.family);
  const archType: ArchType = canArch ? o.arch?.type ?? spec.arch ?? 'none' : 'none';
  const wantRise = o.arch?.rise ?? spec.archRise ?? defaultRise(archType, W);
  const rise = effectiveRise(archType, W, H, wantRise);
  const door = traits.isDoor(spec.family);
  const garage = spec.family === 'garage';
  const cs = { ...(spec.casing ?? {}), ...(o.casing ?? {}) };
  const style: CasingStyle = cs.style ?? (door || spec.kind === 'opening' ? 'colonial' : 'flat');
  const extStyle: CasingStyle = cs.extStyle ?? (door ? 'brickmould' : 'flat');
  const casing: ResolvedCasing = {
    style,
    width: cs.width ?? (style === 'brickmould' ? 2 : 3.5),
    interior: cs.interior ?? !garage,
    exterior: cs.exterior ?? true,
    extStyle,
    extWidth: cs.extWidth ?? (extStyle === 'brickmould' ? 2 : 3.5),
  };
  const swingDefault = spec.openAngle ?? (spec.family === 'hinged' || spec.family === 'double' || spec.family === 'entry' ? 90 : 0);
  const bifold = spec.family === 'bifold';
  return {
    spec,
    W,
    H,
    arch: rise > 0 ? archType : 'none',
    rise,
    spring: H - rise,
    lites: o.lites ?? spec.lites ?? 'none',
    glass: o.glass ?? 'clear',
    hardware: o.hardware ?? spec.hardware ?? 'nickel',
    casing,
    sillTrim: o.sillTrim ?? spec.sillTrim ?? 'auto',
    openAngle: o.openAngle ?? swingDefault,
    openPct: o.openPct ?? spec.openPct ?? 0,
    pair: spec.family === 'double' || ((spec.family === 'hinged' || spec.family === 'pocket') && W >= 48),
    bifoldPanels: bifold ? (spec.panels === 4 || W > 36 ? 4 : 2) : 0,
    bayDepth: o.bayDepth ?? spec.bayDepth ?? 16,
    bowSections: o.bowSections ?? spec.bowSections ?? 5,
    garageWindows: o.garageWindows ?? false,
    nicheDepth: o.nicheDepth ?? 4,
  };
}

/** Default material id of a slot for a style. */
export function slotDefault(spec: StyleSpec, r: Resolved, slot: Slot): string {
  const own = spec.mats?.[slot];
  if (own) return own;
  const door = traits.isDoor(spec.family);
  switch (slot) {
    case 'glass':
      return GLASS_MATERIAL[r.glass];
    case 'hardware':
      return HARDWARE_MATERIAL[r.hardware];
    case 'frame':
      return door || spec.kind === 'opening' || spec.family === 'niche' ? 'trim-white' : 'window-frame-white';
    case 'leaf':
      return door ? 'door-white' : 'window-frame-white';
    case 'casing':
      return 'trim-white';
    case 'roof':
      return 'roof-shingle-charcoal';
    case 'skirt':
      return 'trim-white';
  }
}

/**
 * Free wall length beside an opening on one side (-1 toward the wall's end a,
 * +1 toward b): up to the wall's end or the nearest other opening. Pocket
 * doors can only slide this far into the wall.
 */
export function roomBeside(o: Opening, wall: Wall, openings: Opening[], side: -1 | 1): number {
  const L = Math.hypot(wall.b.x - wall.a.x, wall.b.y - wall.a.y);
  const edge = o.offset + (side * o.width) / 2;
  let room = side < 0 ? edge - wall.thickness / 2 : L - edge - wall.thickness / 2;
  for (const x of openings) {
    if (x.id === o.id || x.wallId !== o.wallId) continue;
    const near = x.offset - (side * x.width) / 2;
    const d = side * (near - edge);
    if (d >= -0.01 && d < room) room = d;
  }
  return Math.max(0, room);
}

// ---------------------------------------------------------------------------
// Sides

export interface SideInfo {
  /** +1 when the exterior is on the wall's left (+normal) side, -1 on its right. */
  E: 1 | -1;
  /** The opening is in a wall between inside and outside (or a garage/porch). */
  exterior: boolean;
  /** Swing side sign (+1 = toward the wall's left side). */
  S: 1 | -1;
}

type SideKind = 'none' | 'interior' | 'semi';

function sideKind(app: App, levelId: string, p: { x: number; y: number }): SideKind {
  const room = app.store.rooms(levelId).find((r) => pointInPolygon(p, r.center));
  if (!room) return 'none';
  const k = roomKind(room);
  return k === 'interior' || k === 'open-below' || k === 'attic' ? 'interior' : 'semi';
}

/**
 * Which side of the wall is outside. An opening with a room on one side only
 * (or an interior room on one side and a garage, porch or deck on the other)
 * is exterior; otherwise doors treat the side opposite their swing as
 * "exterior" and windows the wall's left side. `reverseSides` swaps it.
 */
export function sideInfo(app: App, o: Opening, wall: Wall, u: { x: number; y: number }, n: { x: number; y: number }): SideInfo {
  const S: 1 | -1 = o.swingRight ? -1 : 1;
  const c = add(wall.a, scale(u, o.offset));
  const off = wall.thickness / 2 + 4;
  let left: SideKind = 'none';
  let right: SideKind = 'none';
  try {
    left = sideKind(app, wall.levelId, add(c, scale(n, off)));
    right = sideKind(app, wall.levelId, add(c, scale(n, -off)));
  } catch {
    // Room detection unavailable: fall back to the defaults below.
  }
  let E: 1 | -1;
  let exterior = false;
  const rank = (k: SideKind): number => (k === 'interior' ? 2 : k === 'semi' ? 1 : 0);
  if (rank(left) !== rank(right)) {
    exterior = true;
    E = rank(left) < rank(right) ? 1 : -1;
  } else {
    const spec = specFor(o);
    E = traits.isDoor(spec.family) ? ((-S) as 1 | -1) : 1;
  }
  if (o.reverseSides) E = (-E) as 1 | -1;
  return { E, exterior, S };
}
