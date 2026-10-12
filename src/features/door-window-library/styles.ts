// The door, window and opening style table: every style the library offers,
// with its family (which decides the plan symbol and the 3D model), default
// size and options, materials and a rough unit cost for estimating.

import type { OpeningKind } from '../../core/model';
import type { ArchType, CasingSpec, HardwareFinish, LiteStyle, SillTrim } from './types';

export type Family =
  // doors
  | 'hinged'
  | 'double'
  | 'entry'
  | 'sliding'
  | 'bypass'
  | 'pocket'
  | 'bifold'
  | 'barn'
  | 'garage'
  | 'fixed-door'
  | 'shower'
  // windows
  | 'win-fixed'
  | 'single-hung'
  | 'double-hung'
  | 'casement'
  | 'awning'
  | 'hopper'
  | 'win-sliding'
  | 'bay'
  | 'box'
  | 'bow'
  | 'garden'
  | 'shaped'
  | 'niche'
  // openings
  | 'cased'
  | 'wrapped'
  | 'pass-through'
  // mulled units
  | 'mulled';

export type LeafDesign = 'slab' | 'six-panel' | 'shaker' | 'full-lite' | 'half-lite' | 'louvered' | 'glass-slab' | 'craftsman' | 'barn' | 'flush-glass';

export type Slot = 'frame' | 'leaf' | 'casing' | 'glass' | 'hardware' | 'roof' | 'skirt' | 'shutter' | 'treatment';

export interface StyleSpec {
  id: string;
  kind: OpeningKind;
  label: string;
  /** Library path: "Doors/Hinged", "Windows/Bay & Bow", "Openings"... */
  category: string;
  order: number;
  defaults: { width: number; height: number; sill: number };
  family: Family;
  /** Door leaf design (doors), or the panel design of sliding/bifold/bypass leaves. */
  design?: LeafDesign;
  /** Sliding/bypass panels, bifold panels, casement units. */
  panels?: number;
  shape?: 'round' | 'octagon';
  arch?: ArchType;
  archRise?: number;
  lites?: LiteStyle;
  casing?: Partial<CasingSpec>;
  sillTrim?: SillTrim;
  mats?: Partial<Record<Slot, string>>;
  openAngle?: number;
  openPct?: number;
  hardware?: HardwareFinish;
  bayDepth?: number;
  bowSections?: number;
  keywords?: string[];
  /** Short description for the library tooltip. */
  note?: string;
  /** Rough installed unit price (USD) for the estimator. */
  cost: number;
  /** Replaces a core style id (registered in init so it wins). */
  core?: boolean;
}

const D = (s: Omit<StyleSpec, 'kind'>): StyleSpec => ({ kind: 'door', ...s });
const W = (s: Omit<StyleSpec, 'kind'>): StyleSpec => ({ kind: 'window', ...s });
const O = (s: Omit<StyleSpec, 'kind'>): StyleSpec => ({ kind: 'opening', ...s });

const DOOR = { width: 32, height: 80, sill: 0 };

export const STYLE_SPECS: StyleSpec[] = [
  // ------------------------------------------------------------ hinged doors
  D({ id: 'hinged', label: 'Hinged Door', category: 'Doors/Hinged', order: 0, family: 'hinged', design: 'six-panel', defaults: { width: 36, height: 80, sill: 0 }, core: true, cost: 260, keywords: ['panel', 'interior', 'swing', '6 panel'], note: 'Six-panel hinged door; becomes a double door at 4\' wide' }),
  D({ id: 'door-slab', label: 'Slab Door', category: 'Doors/Hinged', order: 1, family: 'hinged', design: 'slab', defaults: DOOR, cost: 180, keywords: ['flush', 'flat', 'modern', 'interior'] }),
  D({ id: 'door-shaker', label: 'Shaker 2-Panel Door', category: 'Doors/Hinged', order: 2, family: 'hinged', design: 'shaker', defaults: DOOR, cost: 240, keywords: ['two panel', 'craftsman', 'interior'] }),
  D({ id: 'door-full-lite', label: 'Full-Lite Glass Door', category: 'Doors/Hinged', order: 3, family: 'hinged', design: 'full-lite', defaults: DOOR, cost: 420, keywords: ['glass', 'office', 'pantry'] }),
  D({ id: 'door-half-lite', label: 'Half-Lite Door', category: 'Doors/Hinged', order: 4, family: 'hinged', design: 'half-lite', defaults: { width: 36, height: 80, sill: 0 }, mats: { leaf: 'door-wood' }, cost: 520, keywords: ['glass', 'exterior', 'back door', 'kitchen'] }),
  D({ id: 'door-louvered', label: 'Louvered Door', category: 'Doors/Hinged', order: 5, family: 'hinged', design: 'louvered', defaults: { width: 30, height: 80, sill: 0 }, cost: 230, keywords: ['louver', 'vented', 'closet', 'laundry'] }),
  D({ id: 'door-double', label: 'Double French Door', category: 'Doors/Hinged', order: 6, family: 'double', design: 'full-lite', lites: 'colonial', defaults: { width: 60, height: 80, sill: 0 }, cost: 1150, keywords: ['french', 'pair', 'patio', 'glass'] }),
  D({ id: 'door-double-panel', label: 'Double Panel Door', category: 'Doors/Hinged', order: 7, family: 'double', design: 'six-panel', defaults: { width: 60, height: 80, sill: 0 }, cost: 560, keywords: ['pair', 'closet', 'six panel'] }),
  // ------------------------------------------------------------ exterior
  D({ id: 'door-entry', label: 'Entry Door with Sidelights', category: 'Doors/Exterior', order: 10, family: 'entry', design: 'craftsman', lites: 'prairie', defaults: { width: 64, height: 96, sill: 0 }, mats: { leaf: 'door-wood' }, hardware: 'bronze', cost: 2400, keywords: ['front', 'sidelight', 'transom', 'craftsman'], note: 'Front door with two sidelights and a transom' }),
  D({ id: 'door-entry-arched', label: 'Arched Entry Door', category: 'Doors/Exterior', order: 11, family: 'entry', design: 'six-panel', lites: 'none', arch: 'round', defaults: { width: 64, height: 110, sill: 0 }, mats: { leaf: 'door-wood' }, hardware: 'brass', cost: 3100, keywords: ['front', 'sidelight', 'round top', 'transom'] }),
  D({ id: 'door-sliding-2', label: 'Sliding Glass Door', category: 'Doors/Sliding & Folding', order: 20, family: 'sliding', panels: 2, defaults: { width: 72, height: 80, sill: 0 }, mats: { leaf: 'window-frame-white', frame: 'window-frame-white' }, cost: 1450, keywords: ['patio', 'slider', 'glass'] }),
  D({ id: 'door-sliding-3', label: 'Sliding Glass Door (3 Panel)', category: 'Doors/Sliding & Folding', order: 21, family: 'sliding', panels: 3, defaults: { width: 108, height: 80, sill: 0 }, mats: { leaf: 'window-frame-white', frame: 'window-frame-white' }, cost: 2600, keywords: ['patio', 'slider', 'glass', 'triple'] }),
  D({ id: 'door-bypass', label: 'Bypass Closet Doors', category: 'Doors/Sliding & Folding', order: 22, family: 'bypass', design: 'shaker', panels: 2, defaults: { width: 60, height: 80, sill: 0 }, casing: { exterior: false }, cost: 380, keywords: ['closet', 'sliding', 'wardrobe'] }),
  D({ id: 'door-pocket', label: 'Pocket Door', category: 'Doors/Sliding & Folding', order: 23, family: 'pocket', design: 'shaker', defaults: DOOR, openPct: 35, cost: 450, keywords: ['sliding', 'cavity'], note: 'Slides into the wall; becomes a double pocket door at 4\' wide' }),
  D({ id: 'door-bifold-2', label: 'Bifold Door', category: 'Doors/Sliding & Folding', order: 24, family: 'bifold', design: 'louvered', panels: 2, defaults: { width: 30, height: 80, sill: 0 }, openAngle: 30, cost: 210, keywords: ['closet', 'folding'], note: 'Two panels; becomes a 4-panel double bifold over 3\' wide' }),
  D({ id: 'door-bifold-4', label: 'Double Bifold Door', category: 'Doors/Sliding & Folding', order: 25, family: 'bifold', design: 'shaker', panels: 4, defaults: { width: 60, height: 80, sill: 0 }, openAngle: 30, cost: 380, keywords: ['closet', 'folding', 'four panel'] }),
  D({ id: 'door-barn', label: 'Barn Door', category: 'Doors/Sliding & Folding', order: 26, family: 'barn', design: 'barn', defaults: { width: 36, height: 84, sill: 0 }, mats: { leaf: 'door-wood' }, hardware: 'black', openPct: 0, cost: 650, keywords: ['sliding', 'track', 'rustic', 'farmhouse'] }),
  // ------------------------------------------------------------ garage
  D({ id: 'door-garage-16', label: "Garage Door 16'×7'", category: 'Doors/Garage', order: 30, family: 'garage', defaults: { width: 192, height: 84, sill: 0 }, mats: { leaf: 'door-white' }, casing: { style: 'none', interior: false, exterior: true, extStyle: 'flat', extWidth: 5.5 }, hardware: 'galvanized', cost: 1900, keywords: ['overhead', 'sectional', 'double', 'two car'] }),
  D({ id: 'door-garage-9', label: "Garage Door 9'×7'", category: 'Doors/Garage', order: 31, family: 'garage', defaults: { width: 108, height: 84, sill: 0 }, mats: { leaf: 'door-white' }, casing: { style: 'none', interior: false, exterior: true, extStyle: 'flat', extWidth: 5.5 }, hardware: 'galvanized', cost: 1100, keywords: ['overhead', 'sectional', 'single'] }),
  // ------------------------------------------------------------ specialty
  D({ id: 'door-fixed', label: 'Fixed Door / Sidelite', category: 'Doors/Specialty', order: 40, family: 'fixed-door', design: 'full-lite', defaults: { width: 14, height: 80, sill: 0 }, cost: 380, keywords: ['sidelight', 'sidelite', 'glass panel', 'fixed'] }),
  D({ id: 'door-shower', label: 'Shower Door', category: 'Doors/Specialty', order: 41, family: 'shower', design: 'glass-slab', defaults: { width: 30, height: 76, sill: 0 }, casing: { style: 'none', interior: false, exterior: false }, hardware: 'chrome', openAngle: 0, cost: 720, keywords: ['glass', 'bath', 'frameless'] }),

  // ------------------------------------------------------------ windows
  W({ id: 'double-hung', label: 'Double-Hung Window', category: 'Windows/Hung & Fixed', order: 0, family: 'double-hung', defaults: { width: 36, height: 48, sill: 32 }, core: true, cost: 420, keywords: ['sash', 'standard'] }),
  W({ id: 'window-single-hung', label: 'Single-Hung Window', category: 'Windows/Hung & Fixed', order: 1, family: 'single-hung', defaults: { width: 36, height: 48, sill: 32 }, cost: 330, keywords: ['sash'] }),
  W({ id: 'window-fixed', label: 'Picture Window', category: 'Windows/Hung & Fixed', order: 2, family: 'win-fixed', defaults: { width: 60, height: 48, sill: 30 }, cost: 480, keywords: ['fixed', 'picture', 'view'] }),
  W({ id: 'window-transom', label: 'Transom Window', category: 'Windows/Hung & Fixed', order: 3, family: 'win-fixed', defaults: { width: 36, height: 14, sill: 82 }, sillTrim: 'none', cost: 260, keywords: ['fixed', 'above door', 'clerestory'] }),
  W({ id: 'window-casement', label: 'Casement Window', category: 'Windows/Casement & Awning', order: 10, family: 'casement', panels: 1, defaults: { width: 24, height: 48, sill: 32 }, cost: 450, keywords: ['crank', 'hinged'] }),
  W({ id: 'window-casement-double', label: 'Double Casement Window', category: 'Windows/Casement & Awning', order: 11, family: 'casement', panels: 2, defaults: { width: 48, height: 48, sill: 32 }, cost: 820, keywords: ['crank', 'pair', 'french'] }),
  W({ id: 'window-casement-triple', label: 'Triple Casement Window', category: 'Windows/Casement & Awning', order: 12, family: 'casement', panels: 3, defaults: { width: 72, height: 48, sill: 32 }, cost: 1180, keywords: ['crank', 'three'] }),
  W({ id: 'window-awning', label: 'Awning Window', category: 'Windows/Casement & Awning', order: 13, family: 'awning', defaults: { width: 36, height: 24, sill: 54 }, cost: 380, keywords: ['top hinged', 'crank', 'bath'] }),
  W({ id: 'window-hopper', label: 'Hopper Window', category: 'Windows/Casement & Awning', order: 14, family: 'hopper', defaults: { width: 32, height: 16, sill: 60 }, sillTrim: 'none', cost: 300, keywords: ['basement', 'bottom hinged'] }),
  W({ id: 'window-sliding-2', label: 'Sliding Window', category: 'Windows/Sliding', order: 20, family: 'win-sliding', panels: 2, defaults: { width: 48, height: 36, sill: 42 }, cost: 380, keywords: ['slider', 'glider'] }),
  W({ id: 'window-sliding-3', label: 'Sliding Window (3 Panel)', category: 'Windows/Sliding', order: 21, family: 'win-sliding', panels: 3, defaults: { width: 72, height: 40, sill: 38 }, cost: 620, keywords: ['slider', 'end vent'] }),
  W({ id: 'window-bay', label: 'Bay Window', category: 'Windows/Bay & Bow', order: 30, family: 'bay', defaults: { width: 72, height: 54, sill: 20 }, bayDepth: 16, cost: 2600, keywords: ['projecting', 'seat', '45'], note: 'Three units at 45° with a window seat and roof cap' }),
  W({ id: 'window-box', label: 'Box Window', category: 'Windows/Bay & Bow', order: 31, family: 'box', defaults: { width: 50, height: 48, sill: 24 }, bayDepth: 18, cost: 2100, keywords: ['projecting', '90', 'square bay'] }),
  W({ id: 'window-bow', label: 'Bow Window', category: 'Windows/Bay & Bow', order: 32, family: 'bow', defaults: { width: 96, height: 54, sill: 20 }, bayDepth: 16, bowSections: 5, cost: 3400, keywords: ['curved', 'projecting', 'seat'], note: 'Five units on a curve' }),
  W({ id: 'window-garden', label: 'Garden Window', category: 'Windows/Bay & Bow', order: 33, family: 'garden', defaults: { width: 36, height: 36, sill: 42 }, bayDepth: 14, sillTrim: 'none', cost: 1300, keywords: ['greenhouse', 'kitchen', 'plant'] }),
  W({ id: 'window-round-top', label: 'Arched Round-Top Window', category: 'Windows/Specialty', order: 40, family: 'win-fixed', arch: 'round', defaults: { width: 36, height: 60, sill: 30 }, cost: 780, keywords: ['arch', 'arched', 'palladian'] }),
  W({ id: 'window-eyebrow', label: 'Eyebrow Arch Window', category: 'Windows/Specialty', order: 41, family: 'double-hung', arch: 'segment', archRise: 6, defaults: { width: 36, height: 56, sill: 30 }, cost: 690, keywords: ['arch', 'segment', 'hung'] }),
  W({ id: 'window-half-round', label: 'Half-Round Window', category: 'Windows/Specialty', order: 42, family: 'win-fixed', arch: 'round', defaults: { width: 48, height: 24, sill: 82 }, lites: 'none', sillTrim: 'none', cost: 520, keywords: ['transom', 'arch', 'fan', 'half moon'] }),
  W({ id: 'window-octagon', label: 'Octagon Window', category: 'Windows/Specialty', order: 43, family: 'shaped', shape: 'octagon', defaults: { width: 24, height: 24, sill: 54 }, sillTrim: 'none', cost: 420, keywords: ['eight', 'accent'] }),
  W({ id: 'window-round', label: 'Round Window', category: 'Windows/Specialty', order: 44, family: 'shaped', shape: 'round', defaults: { width: 24, height: 24, sill: 54 }, sillTrim: 'none', cost: 460, keywords: ['circle', 'oculus', 'porthole'] }),
  W({ id: 'window-niche', label: 'Wall Niche', category: 'Windows/Pass-Throughs & Niches', order: 61, family: 'niche', defaults: { width: 24, height: 36, sill: 40 }, casing: { style: 'none', interior: false, exterior: false }, sillTrim: 'none', cost: 140, keywords: ['recess', 'shelf', 'art'], note: 'A recess that does not go through the wall' }),

  // ------------------------------------------------------------ openings
  O({ id: 'cased-opening', label: 'Cased Opening', category: 'Openings', order: 50, family: 'cased', defaults: { width: 36, height: 80, sill: 0 }, core: true, cost: 140, keywords: ['doorway', 'passage'] }),
  O({ id: 'opening-arched', label: 'Arched Opening', category: 'Openings', order: 51, family: 'cased', arch: 'elliptical', archRise: 12, defaults: { width: 48, height: 90, sill: 0 }, cost: 320, keywords: ['archway', 'doorway', 'arch'] }),
  O({ id: 'opening-wrapped', label: 'Drywall-Wrapped Opening', category: 'Openings', order: 52, family: 'wrapped', defaults: { width: 48, height: 84, sill: 0 }, casing: { style: 'none', interior: false, exterior: false }, cost: 90, keywords: ['doorway', 'passage', 'modern', 'no trim'] }),
  // Chief: a Pass-Through is a window type (Build > Window, window schedule) [M p.605].
  W({ id: 'opening-pass-through', label: 'Pass-Through', category: 'Windows/Pass-Throughs & Niches', order: 60, family: 'pass-through', defaults: { width: 48, height: 40, sill: 36 }, cost: 260, keywords: ['counter', 'kitchen', 'serving', 'shelf'], note: 'Counter-height wall opening with a shelf' }),
];

export const specs = new Map(STYLE_SPECS.map((s) => [s.id, s]));

/** The spec of a mulled unit (not a library style: units are made from placed doors and windows). */
export const MULLED_SPEC: StyleSpec = { id: 'mulled-unit', kind: 'window', label: 'Mulled Unit', category: 'Windows', order: 99, family: 'mulled', defaults: { width: 72, height: 48, sill: 32 }, casing: { style: 'none', interior: false, exterior: false }, sillTrim: 'none', cost: 0 };

/** Window type abbreviations for automatic labels ("3040 DH") [M p.614]. */
export const WINDOW_ABBR: Partial<Record<Family, string>> = {
  'win-fixed': 'FX',
  shaped: 'FX',
  'single-hung': 'SH',
  'double-hung': 'DH',
  casement: 'CS',
  awning: 'AW',
  hopper: 'HP',
  'win-sliding': 'SL',
  bay: 'BAY',
  box: 'BOX',
  bow: 'BOW',
  garden: 'GDN',
  'pass-through': 'PT',
  niche: 'NICHE',
};

export function specOf(styleId: string | undefined): StyleSpec | undefined {
  return styleId ? specs.get(styleId) : undefined;
}

// ---------------------------------------------------------------------------
// Family traits

const DOOR_FAMILIES = new Set<Family>(['hinged', 'double', 'entry', 'sliding', 'bypass', 'pocket', 'bifold', 'barn', 'garage', 'fixed-door', 'shower']);
const PROJECTING = new Set<Family>(['bay', 'box', 'bow', 'garden']);

export const traits = {
  isDoor: (f: Family): boolean => DOOR_FAMILIES.has(f),
  projects: (f: Family): boolean => PROJECTING.has(f),
  /** Framed in a stud wall with a rough opening and header (not niches, shower doors or mulled units). */
  framed: (f: Family): boolean => f !== 'niche' && f !== 'shower' && f !== 'mulled',
  /** Has a swinging leaf (open angle, flip swing/hinge). */
  swings: (f: Family): boolean => f === 'hinged' || f === 'double' || f === 'entry' || f === 'shower' || f === 'bifold',
  /** Leaves that slide (open percent). */
  slides: (f: Family): boolean => f === 'pocket' || f === 'barn' || f === 'sliding' || f === 'bypass',
  /** Can take an arched top. */
  arches: (f: Family): boolean =>
    ['hinged', 'double', 'entry', 'fixed-door', 'win-fixed', 'single-hung', 'double-hung', 'casement', 'awning', 'cased', 'wrapped', 'pass-through', 'niche'].includes(f),
  /** Has glass (glass type, lites). */
  glazed: (f: Family, design?: LeafDesign): boolean => {
    if (['cased', 'wrapped', 'pass-through', 'niche', 'bypass', 'pocket', 'bifold', 'barn'].includes(f)) return design === 'full-lite' || design === 'half-lite' || design === 'flush-glass';
    if (f === 'hinged' || f === 'double') return design === 'full-lite' || design === 'half-lite' || design === 'flush-glass' || design === 'glass-slab';
    return f !== 'mulled';
  },
  /** Gets a door/opening style jamb (vs a window unit). */
  hasHardware: (f: Family): boolean => !['cased', 'wrapped', 'pass-through', 'niche', 'win-fixed', 'shaped', 'mulled'].includes(f),
};

/** Common sizes offered as presets: [width, height]. */
export function sizePresets(spec: StyleSpec): [number, number][] {
  switch (spec.family) {
    case 'hinged':
    case 'pocket':
    case 'fixed-door':
      return [24, 28, 30, 32, 34, 36].flatMap((w) => [[w, 80] as [number, number]]).concat([
        [30, 84],
        [32, 84],
        [36, 84],
        [32, 96],
        [36, 96],
      ]);
    case 'double':
    case 'bypass':
      return [
        [48, 80],
        [60, 80],
        [72, 80],
        [60, 96],
        [72, 96],
      ];
    case 'entry':
      return [
        [64, 96],
        [72, 96],
        [64, 110],
        [72, 110],
      ];
    case 'sliding':
      return [
        [60, 80],
        [72, 80],
        [96, 80],
        [108, 80],
        [144, 80],
        [72, 96],
      ];
    case 'bifold':
      return [
        [24, 80],
        [30, 80],
        [36, 80],
        [48, 80],
        [60, 80],
        [72, 80],
      ];
    case 'barn':
      return [
        [30, 84],
        [36, 84],
        [42, 84],
        [36, 96],
      ];
    case 'garage':
      return [
        [96, 84],
        [108, 84],
        [192, 84],
        [216, 84],
        [108, 96],
        [192, 96],
      ];
    case 'shower':
      return [
        [24, 72],
        [28, 76],
        [30, 76],
        [36, 76],
      ];
    case 'cased':
    case 'wrapped':
      return [
        [30, 80],
        [36, 80],
        [48, 80],
        [48, 84],
        [60, 84],
        [72, 96],
      ];
    case 'pass-through':
      return [
        [36, 30],
        [48, 36],
        [48, 40],
        [60, 40],
      ];
    case 'niche':
      return [
        [16, 24],
        [24, 36],
        [36, 48],
      ];
    case 'bay':
    case 'box':
    case 'bow':
      return [
        [50, 48],
        [72, 54],
        [96, 54],
        [96, 60],
      ];
    case 'garden':
      return [
        [36, 36],
        [48, 36],
        [48, 48],
      ];
    case 'shaped':
      return [
        [18, 18],
        [24, 24],
        [30, 30],
        [36, 36],
      ];
    case 'casement':
      return spec.panels && spec.panels > 1
        ? [
            [48, 48],
            [60, 48],
            [72, 48],
            [72, 60],
          ]
        : [
            [20, 36],
            [24, 36],
            [24, 48],
            [30, 48],
            [30, 60],
          ];
    case 'awning':
    case 'hopper':
      return [
        [24, 16],
        [32, 16],
        [36, 24],
        [48, 24],
      ];
    case 'win-sliding':
      return [
        [36, 24],
        [48, 36],
        [60, 36],
        [72, 48],
      ];
    default:
      return [
        [24, 36],
        [24, 48],
        [30, 48],
        [32, 48],
        [36, 48],
        [36, 60],
        [48, 48],
        [60, 48],
      ];
  }
}
