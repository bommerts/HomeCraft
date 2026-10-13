// Effective options for one opening: its own values where set, else its
// style's defaults, else the library's. Also works out which side of the wall
// is the exterior (Chief Architect decides interior vs exterior doors by the
// rooms on either side).

import type { App } from '../../core/app';
import { add, detectFaces, norm, perp, pointInPolygon, scale, sub, type Vec2 } from '../../core/geometry';
import { definesRooms, type Opening, type PlanData, type Wall } from '../../core/model';
import { roomKind, roomTypes, type RoomKind } from '../../core/registry';
import type { WallSpan } from '../openings/tees';
import { dynamicOption, keyForOpening, storedDefaults, type DefaultsKey, type DynamicOptions } from './defaults';
import { defaultBayAngle, hasComponents } from './bays';
import { defaultRise, effectiveRise } from './shapes';
import { MULLED_SPEC, specOf, traits, type Slot, type StyleSpec } from './styles';
import {
  GLASS_MATERIAL,
  HARDWARE_MATERIAL,
  type ArchType,
  type BayLabel,
  type BayUnit,
  type CasingStyle,
  type DoorPanels,
  type GlassKind,
  type HardwareFinish,
  type LintelSpec,
  type LiteStyle,
  type OpaqueGlass,
  type PairSwing,
  type ShutterSpec,
  type SillTrim,
  type TreatmentSpec,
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
  /** The defaults type this opening follows. */
  key: DefaultsKey;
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
  /** Swing angle (plan, and 3D when shown open). */
  openAngle: number;
  openPct: number;
  /** Shown open in plan / in 3D. */
  showOpen2d: boolean;
  showOpen3d: boolean;
  /** Hinged/pocket door wide enough to be a pair (Chief: >= 4'), or forced by Door Panels. */
  pair: boolean;
  /** Bifold panel count. */
  bifoldPanels: number;
  bayDepth: number;
  bowSections: number;
  /** Bays and boxes: side angle; bays, boxes and bows: component types and label display. */
  bayAngle: number;
  bayCenter: BayUnit;
  baySides: BayUnit;
  bayLabel: BayLabel;
  garageWindows: boolean;
  nicheDepth: number;
  /** Door leaf thickness and the gap under it. */
  thickness: number;
  undercut: number;
  swingBoth: boolean;
  /** Double doors: which leaves swing; hinged at the centre. */
  pairSwing: PairSwing;
  swingFromCenter: boolean;
  /** Glass drawn as an opaque solid colour. */
  opaqueGlass: OpaqueGlass;
  /** Dashed wall-surface lines above the opening in plan. */
  topEdge: boolean;
  lintel: LintelSpec;
  shutters: ShutterSpec;
  treatment: TreatmentSpec;
  /** Window frame face and sash member widths. */
  frameWidth: number;
  sashWidth: number;
  /** Lite grid (0 = the pattern's own count), muntin width, grid in the top sash only. */
  liteCols: number;
  liteRows: number;
  muntinWidth: number;
  topSashOnly: boolean;
  /** Hung windows: bottom sash share of the sash height, percent. */
  bottomSash: number;
  tempered: boolean;
  egress: boolean;
  fireDoor: boolean;
  uFactor: number | null;
  shgc: number | null;
}

/** A spec for openings whose style is unknown to the library (another feature's style). */
const FALLBACK: StyleSpec = { id: '?', kind: 'door', label: 'Opening', category: 'Openings', order: 0, family: 'cased', defaults: { width: 36, height: 80, sill: 0 }, cost: 0 };

/**
 * Curtains or blinds set on the window itself (Opening.treatments, from
 * features/furniture/treatments.ts). When there are any, they are the
 * window's treatments and this library's simple Treatment is not built.
 */
export function hasOwnTreatments(o: Opening): boolean {
  const t = (o as { treatments?: { curtains?: unknown; blinds?: unknown } }).treatments;
  const set = (v: unknown): boolean => typeof v === 'string' && v !== 'none';
  return !!t && (set(t.curtains) || set(t.blinds));
}

export function specFor(o: Opening): StyleSpec {
  if (o.mulled && o.mulled.components.length >= 2) return o.kind === MULLED_SPEC.kind ? MULLED_SPEC : { ...MULLED_SPEC, kind: o.kind };
  const s = specOf(o.style);
  if (s && s.kind === o.kind) return s;
  const def = o.kind === 'door' ? 'hinged' : o.kind === 'window' ? 'double-hung' : 'cased-opening';
  return specOf(def) ?? FALLBACK;
}

/** Door families that are a pair at 4' (Chief) unless Door Panels says otherwise. */
function isPair(spec: StyleSpec, W: number, panels: DoorPanels): boolean {
  if (spec.family === 'double') return panels !== 'single';
  if (spec.family !== 'hinged' && spec.family !== 'pocket') return false;
  if (panels === 'single') return false;
  if (panels === 'double') return true;
  return W >= 48;
}

export function resolve(o: Opening, spec: StyleSpec = specFor(o)): Resolved {
  const key = keyForOpening(o, spec);
  const dyn = <K extends keyof DynamicOptions>(k: K): DynamicOptions[K] | undefined => dynamicOption(o, key, k);
  const W = o.width;
  const H = o.height;
  const canArch = traits.arches(spec.family);
  const archType: ArchType = canArch ? o.arch?.type ?? spec.arch ?? 'none' : 'none';
  const wantRise = o.arch?.rise ?? spec.archRise ?? defaultRise(archType, W);
  const rise = effectiveRise(archType, W, H, wantRise);
  const door = traits.isDoor(spec.family);
  const garage = spec.family === 'garage';
  // Own casing, else the type's stored defaults over the style's own casing.
  const stored = storedDefaults(key).casing;
  const cs = o.casing ? { ...(spec.casing ?? {}), ...o.casing } : { ...(spec.casing ?? {}), ...(stored ?? {}) };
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
  const fam = spec.family;
  // Bays: the swing of casement and awning components.
  const swingDefault = spec.openAngle ?? (fam === 'hinged' || fam === 'double' || fam === 'entry' ? 90 : fam === 'casement' ? 90 : fam === 'awning' || fam === 'hopper' || hasComponents(fam) ? 30 : 0);
  const panels = dyn('doorPanels') ?? 'auto';
  const pair = isPair(spec, W, panels);
  const bifoldPanels = fam === 'bifold' ? (panels === 'single' ? 2 : panels === 'double' || spec.panels === 4 || W > 36 ? 4 : 2) : 0;
  const lintel = dyn('lintel');
  const sh = dyn('shutters');
  const tr = dyn('treatment');
  const glazedDoorLeaf = door && traits.glazed(fam, spec.design);
  const topEdge = dyn('topEdge') ?? 'auto';
  return {
    spec,
    key,
    W,
    H,
    arch: rise > 0 ? archType : 'none',
    rise,
    spring: H - rise,
    lites: dyn('lites') ?? spec.lites ?? 'none',
    glass: dyn('glass') ?? 'clear',
    hardware: dyn('hardware') ?? spec.hardware ?? 'nickel',
    casing,
    sillTrim: dyn('sillTrim') ?? spec.sillTrim ?? 'auto',
    openAngle: dyn('openAngle') ?? swingDefault,
    openPct: dyn('openPct') ?? spec.openPct ?? 0,
    showOpen2d: dyn('showOpen2d') ?? (door || fam === 'casement'),
    showOpen3d: dyn('showOpen3d') ?? door,
    pair,
    bifoldPanels,
    bayDepth: dyn('bayDepth') ?? spec.bayDepth ?? 16,
    bowSections: dyn('bowSections') ?? spec.bowSections ?? 5,
    bayAngle: dyn('bayAngle') ?? defaultBayAngle(fam),
    bayCenter: dyn('bayCenter') ?? 'fixed',
    baySides: dyn('baySides') ?? 'double-hung',
    bayLabel: dyn('bayLabel') ?? 'single',
    garageWindows: dyn('garageWindows') ?? false,
    nicheDepth: dyn('nicheDepth') ?? 4,
    thickness: dyn('thickness') ?? (fam === 'shower' ? 0.375 : fam === 'bypass' || fam === 'pocket' ? 1.375 : fam === 'bifold' ? 1.125 : 1.75),
    undercut: dyn('undercut') ?? 0.5,
    swingBoth: dyn('swingBoth') ?? false,
    pairSwing: dyn('pairSwing') ?? 'both',
    swingFromCenter: dyn('swingFromCenter') ?? false,
    opaqueGlass: dyn('opaqueGlass') ?? 'auto',
    topEdge: topEdge === 'show' ? true : topEdge === 'hide' ? false : spec.kind === 'opening',
    lintel: lintel ?? { interior: false, exterior: false, width: 5.5, extend: 0.75 },
    shutters: sh ?? { style: 'none', width: 0 },
    treatment: tr ?? { kind: 'none', color: '#e9e2d4' },
    frameWidth: dyn('frameWidth') ?? 1.5,
    sashWidth: dyn('sashWidth') ?? 1.75,
    liteCols: dyn('liteCols') ?? 0,
    liteRows: dyn('liteRows') ?? 0,
    muntinWidth: dyn('muntinWidth') ?? 0.75,
    topSashOnly: dyn('topSashOnly') ?? false,
    bottomSash: dyn('bottomSash') ?? 50,
    tempered: dyn('tempered') ?? (glazedDoorLeaf || fam === 'sliding' || fam === 'shower'),
    egress: dyn('egress') ?? false,
    fireDoor: dyn('fireDoor') ?? false,
    uFactor: dyn('uFactor') ?? null,
    shgc: dyn('shgc') ?? null,
  };
}

/** Default material id of a slot for a style. */
export function slotDefault(spec: StyleSpec, r: Resolved, slot: Slot): string {
  const own = spec.mats?.[slot];
  if (own) return own;
  const door = traits.isDoor(spec.family);
  switch (slot) {
    case 'glass':
      return r.opaqueGlass === 'opaque' ? 'glass-opaque' : GLASS_MATERIAL[r.glass];
    case 'hardware':
      return HARDWARE_MATERIAL[r.hardware];
    case 'frame':
      return door || spec.kind === 'opening' || spec.family === 'niche' || spec.family === 'pass-through' ? 'trim-white' : 'window-frame-white';
    case 'leaf':
      return door ? 'door-white' : 'window-frame-white';
    case 'casing':
      return 'trim-white';
    case 'roof':
      return 'roof-shingle-charcoal';
    case 'skirt':
      return 'trim-white';
    case 'shutter':
      return 'shutter-paint';
    case 'treatment':
      return 'fabric-curtain';
  }
}

export interface HingedLeaf {
  /** Hinge position along the wall (opening-local x), leaf width, and the direction of its free edge. */
  hx: number;
  len: number;
  dir: 1 | -1;
  /** Shown at its swing angle (Chief's Door Swing: a double door can have one fixed leaf). */
  swings: boolean;
}

/**
 * The leaves of a hinged door between its jambs (inner0..inner1, along the
 * wall): one leaf at its hinge side, or a pair hinged at the jambs or, with
 * Swings from Center, at the middle. Left / Right Swing Only keep the other
 * leaf closed; left and right are as seen from the side the doors swing away
 * from (as door handing is) [M p.588].
 */
export function hingedLeaves(o: Pick<Opening, 'hingeAtB' | 'swingRight'>, r: Pick<Resolved, 'pair' | 'pairSwing' | 'swingFromCenter'>, inner0: number, inner1: number, gap = 0): HingedLeaf[] {
  const clear = inner1 - inner0;
  if (!r.pair) {
    const left = !o.hingeAtB;
    return [{ hx: left ? inner0 : inner1, len: clear - gap, dir: left ? 1 : -1, swings: true }];
  }
  const half = clear / 2 - gap;
  // Facing the doors from the side they swing away from, the left leaf is at +x when they swing toward +normal.
  const S = o.swingRight ? -1 : 1;
  const swings = (side: 1 | -1): boolean => r.pairSwing === 'both' || (r.pairSwing === 'left' ? side === S : side === -S);
  if (r.swingFromCenter) {
    const mid = (inner0 + inner1) / 2;
    return [
      { hx: mid, len: half, dir: -1, swings: swings(-1) },
      { hx: mid, len: half, dir: 1, swings: swings(1) },
    ];
  }
  return [
    { hx: inner0, len: half, dir: 1, swings: swings(-1) },
    { hx: inner1, len: half, dir: -1, swings: swings(1) },
  ];
}

/**
 * Free wall length beside an opening on one side (-1 toward the wall's end a,
 * +1 toward b): up to the wall's end or the nearest other opening, and with
 * `span` (openings/tees.ts openingSpan) up to the T-junction where another
 * wall meets this one, as to the end of a piece split there. Pocket doors can
 * only slide this far into the wall.
 */
export function roomBeside(o: Opening, wall: Wall, openings: Opening[], side: -1 | 1, span?: WallSpan): number {
  const s0 = span?.s0 ?? 0;
  const s1 = span?.s1 ?? Math.hypot(wall.b.x - wall.a.x, wall.b.y - wall.a.y);
  const edge = o.offset + (side * o.width) / 2;
  let room = side < 0 ? edge - s0 - wall.thickness / 2 : s1 - edge - wall.thickness / 2;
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

const kindOfRoom = (k: RoomKind): SideKind => (k === 'interior' || k === 'open-below' || k === 'attic' ? 'interior' : 'semi');

function sideKind(app: App, levelId: string, p: { x: number; y: number }): SideKind {
  const room = app.store.rooms(levelId).find((r) => pointInPolygon(p, r.center));
  return room ? kindOfRoom(roomKind(room)) : 'none';
}

/**
 * Do the rooms either side of the point `offset` along `wall` rank alike in
 * plan `d` (both outside every room, or both in rooms of one kind), so that
 * an opening there takes its exterior side from its swing (doors) or from
 * the wall's direction (windows: its left side), as sideInfo does? Rooms
 * are found from `d` itself, so this works inside a commit.
 */
export function sidesTie(d: PlanData, wall: Wall): (offset: number) => boolean {
  const walls = d.walls.filter((w) => w.levelId === wall.levelId && definesRooms(w));
  const rooms = walls.length < 3 ? [] : detectFaces(walls).rooms;
  const tags = d.roomTags.filter((t) => t.levelId === wall.levelId);
  const kindAt = (p: Vec2): SideKind => {
    const room = rooms.find((r) => pointInPolygon(p, r.center));
    if (!room) return 'none';
    const tag = tags.find((t) => pointInPolygon(t.at, room.center));
    return kindOfRoom(roomTypes.get(tag?.type ?? '')?.kind ?? 'interior');
  };
  const u = norm(sub(wall.b, wall.a));
  const n = perp(u);
  const off = wall.thickness / 2 + 4;
  return (offset) => {
    const c = add(wall.a, scale(u, offset));
    return kindAt(add(c, scale(n, off))) === kindAt(add(c, scale(n, -off)));
  };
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
