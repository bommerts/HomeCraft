// The default wall type library (Chief Architect-like templates), the
// fallback materials the layers use, and small helpers to describe layers.
// Pure: no DOM at module load.

import type { WallLayer, WallType } from '../../core/shared';

/** Nominal stud sizes and their actual depth in inches. */
export const STUDS: { id: string; depth: number }[] = [
  { id: '2x3', depth: 2.5 },
  { id: '2x4', depth: 3.5 },
  { id: '2x6', depth: 5.5 },
  { id: '2x8', depth: 7.25 },
  { id: '2x10', depth: 9.25 },
  { id: '2x12', depth: 11.25 },
];

export const STUD_SPACINGS = [12, 16, 19.2, 24];

const siding = (name: string, thickness: number, material: string): WallLayer => ({ name, thickness, material, role: 'cladding' });
const osb = (): WallLayer => ({ name: 'OSB Sheathing', thickness: 7 / 16, material: 'osb', role: 'standard' });
const studs = (size: '2x4' | '2x6', insulated: boolean): WallLayer => ({
  name: `${size} Studs`,
  thickness: size === '2x4' ? 3.5 : 5.5,
  material: 'lumber-spf',
  role: 'framing',
  stud: size,
  spacing: 16,
  ...(insulated ? { insulation: true } : {}),
});
const drywall = (): WallLayer => ({ name: 'Drywall', thickness: 0.5, material: 'drywall', role: 'standard' });

/** Framed exterior wall: finish, sheathing, insulated 2x6 studs, drywall. */
function framedExterior(id: string, name: string, finish: WallLayer[]): WallType {
  const layers = [...finish, osb(), studs('2x6', true), drywall()];
  return { id, name, layers, main: layers.length - 2, use: 'exterior' };
}

/** A fresh copy of the default library (ids are stable so plans can refer to them). */
export function defaultWallTypes(): WallType[] {
  return [
    framedExterior('siding-6', 'Siding-6', [siding('Lap Siding', 0.75, 'siding-lap-gray')]),
    framedExterior('brick-10', 'Brick-10', [
      { name: 'Brick Veneer', thickness: 3.625, material: 'brick-red', role: 'standard' },
      { name: 'Air Gap', thickness: 0.5, material: 'default', role: 'air' },
    ]),
    framedExterior('stone-8', 'Stone-8', [{ name: 'Stone Veneer', thickness: 1.5, material: 'stone-ledgestone', role: 'standard' }]),
    framedExterior('stucco-6', 'Stucco-6', [siding('Stucco', 0.875, 'stucco-white')]),
    framedExterior('board-batten-6', 'Board & Batten-6', [siding('Board & Batten', 1, 'siding-board-batten-white')]),
    framedExterior('shingle-6', 'Shingle-6', [siding('Cedar Shingles', 0.625, 'siding-shake-cedar')]),
    { id: 'interior-4', name: 'Interior-4', layers: [drywall(), studs('2x4', false), drywall()], main: 1, use: 'interior' },
    {
      id: 'interior-6',
      name: 'Interior-6',
      layers: [drywall(), { ...studs('2x6', false), name: '2x6 Studs (plumbing wall)' }, drywall()],
      main: 1,
      use: 'interior',
    },
    {
      id: 'garage-6',
      name: 'Garage-6',
      layers: [siding('Lap Siding', 0.75, 'siding-lap-gray'), osb(), studs('2x6', false)],
      main: 2,
      use: 'exterior',
    },
    {
      id: 'foundation-8',
      name: 'Foundation-8',
      layers: [{ name: 'Concrete', thickness: 8, material: 'concrete', role: 'standard' }],
      main: 0,
      use: 'foundation',
    },
    glassWallType(),
    {
      id: 'railing',
      name: 'Railing',
      layers: [{ name: 'Rail', thickness: 2, material: 'trim-white', role: 'standard' }],
      main: 0,
      use: 'railing',
    },
  ];
}

export const GLASS_WALL = 'glass-wall';

/** Chief's Glass Wall type: a single layer of 1/2" glass (Straight Glass Wall / Glass Pony Wall tools). */
export function glassWallType(): WallType {
  return { id: GLASS_WALL, name: 'Glass Wall', layers: [{ name: 'Glass', thickness: 0.5, material: 'glass-clear', role: 'standard' }], main: 0, use: 'other' };
}

export const DEFAULT_EXTERIOR = 'siding-6';
export const DEFAULT_INTERIOR = 'interior-4';

// ---------------------------------------------------------------------------
// Material classification (by canonical id, see docs/MATERIAL-IDS.md)

export type MaterialClass = 'brick' | 'block' | 'concrete' | 'stone' | 'siding' | 'stucco' | 'sheathing' | 'drywall' | 'insulation' | 'wrap' | 'lumber' | 'other';

export function materialClass(id: string): MaterialClass {
  if (id.startsWith('brick')) return 'brick';
  if (id.startsWith('block')) return 'block';
  if (id === 'concrete' || id.startsWith('concrete-')) return 'concrete';
  if (id.startsWith('stone') || id === 'flagstone') return 'stone';
  if (id.startsWith('stucco')) return 'stucco';
  if (id.startsWith('siding') || id.startsWith('log-')) return 'siding';
  if (id === 'osb' || id === 'plywood') return 'sheathing';
  if (id === 'drywall') return 'drywall';
  if (id === 'insulation') return 'insulation';
  if (id === 'house-wrap') return 'wrap';
  if (id.startsWith('lumber')) return 'lumber';
  return 'other';
}

/** Plan hatch for a layer, in the wall's own frame (angle relative to the wall direction). */
export interface LayerHatch {
  spacing: number;
  angle: number;
  cross?: boolean;
}

export function layerHatch(layer: WallLayer): LayerHatch | null {
  if (layer.role === 'air') return null;
  switch (materialClass(layer.material)) {
    case 'brick':
      return { spacing: 1.5, angle: 45 };
    case 'block':
      return { spacing: 3, angle: 45, cross: true };
    case 'concrete':
      return { spacing: 3, angle: 45, cross: true };
    case 'stone':
      return { spacing: 2.25, angle: -45 };
    default:
      return null;
  }
}

/** Material shown on a face of the wall for a layer's material (finished drywall reads as white paint). */
export function displayMaterial(id: string): string {
  return id === 'drywall' ? 'paint-white' : id;
}

/** Imperial thickness text with 1/16" precision (layer thicknesses like 7/16" need it). */
export function inchFraction(inches: number): string {
  const steps = 16;
  let units = Math.round(Math.abs(inches) * steps);
  const whole = Math.floor(units / steps);
  units -= whole * steps;
  const gcd = (a: number, b: number): number => (b === 0 ? a : gcd(b, a % b));
  if (!units) return `${whole}"`;
  const g = gcd(units, steps);
  const frac = `${units / g}/${steps / g}`;
  return whole ? `${whole} ${frac}"` : `${frac}"`;
}

/** Fallback material definitions for the non-core ids the library uses (the Materials feature replaces them). */
export const FALLBACK_MATERIALS: { id: string; name: string; category: string; color: string; roughness: number; texture?: string; tile?: [number, number]; bump?: number }[] = [
  { id: 'siding-lap-gray', name: 'Gray Lap Siding', category: 'Siding', color: '#b9bdb8', roughness: 0.8, texture: 'wall-types-lap', tile: [48, 48], bump: 0.6 },
  { id: 'siding-lap-white', name: 'White Lap Siding', category: 'Siding', color: '#f1efe8', roughness: 0.8, texture: 'wall-types-lap', tile: [48, 48], bump: 0.6 },
  { id: 'siding-board-batten-white', name: 'White Board & Batten', category: 'Siding', color: '#f1efe8', roughness: 0.8, texture: 'wall-types-batten', tile: [48, 48], bump: 0.6 },
  { id: 'siding-shake-cedar', name: 'Cedar Shakes', category: 'Siding', color: '#b07f52', roughness: 0.9, texture: 'wall-types-shingle', tile: [48, 48], bump: 0.6 },
  { id: 'stucco-white', name: 'White Stucco', category: 'Siding', color: '#ebe6da', roughness: 1, texture: 'noise', tile: [36, 36], bump: 0.5 },
  { id: 'brick-red', name: 'Red Brick', category: 'Masonry', color: '#ffffff', roughness: 0.95, texture: 'wall-types-brick', tile: [32, 32], bump: 0.6 },
  { id: 'stone-ledgestone', name: 'Ledgestone', category: 'Stone', color: '#ffffff', roughness: 0.95, texture: 'wall-types-stone', tile: [48, 48], bump: 0.8 },
  { id: 'osb', name: 'OSB', category: 'Wood & Lumber', color: '#caa56d', roughness: 0.9 },
  { id: 'lumber-spf', name: 'SPF Lumber', category: 'Wood & Lumber', color: '#dcc69c', roughness: 0.85 },
  { id: 'drywall', name: 'Drywall', category: 'Building', color: '#ece9e2', roughness: 0.95 },
  { id: 'insulation', name: 'Insulation', category: 'Building', color: '#eab0a4', roughness: 1 },
  { id: 'house-wrap', name: 'House Wrap', category: 'Building', color: '#e9edf0', roughness: 0.7 },
];
