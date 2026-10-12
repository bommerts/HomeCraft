// Fallback definitions for the material ids decks use that core doesn't
// register (docs/MATERIAL-IDS.md); the Materials feature replaces them with
// textured versions in its init().

import { materialDefs, registerMaterial, type MaterialDef } from '../../core/registry';

const tile = (w: number, h: number): [number, number] => [w, h];

const FALLBACKS: MaterialDef[] = [
  { id: 'decking-composite-brown', name: 'Composite Decking, Brown', category: 'Wood & Lumber', color: '#7a5a44', roughness: 0.75, texture: 'noise', textureParams: { spread: 0.1, dots: 3000, seed: 31 }, tile: tile(36, 36) },
  { id: 'decking-composite-gray', name: 'Composite Decking, Gray', category: 'Wood & Lumber', color: '#8c8984', roughness: 0.75, texture: 'noise', textureParams: { spread: 0.1, dots: 3000, seed: 33 }, tile: tile(36, 36) },
  { id: 'decking-cedar', name: 'Cedar Decking', category: 'Wood & Lumber', color: '#b07a52', roughness: 0.8 },
  { id: 'wood-cedar', name: 'Cedar', category: 'Wood & Lumber', color: '#b8815a', roughness: 0.8 },
  { id: 'lumber-treated', name: 'Pressure-Treated Lumber', category: 'Wood & Lumber', color: '#9c8a62', roughness: 0.85 },
  { id: 'concrete-broom', name: 'Concrete, Broom Finish', category: 'Ground & Paving', color: '#c2bdb3', roughness: 0.95, texture: 'noise', textureParams: { spread: 0.12 }, tile: tile(48, 48) },
  { id: 'concrete-stamped', name: 'Stamped Concrete', category: 'Ground & Paving', color: '#a8927a', roughness: 0.9, texture: 'noise', textureParams: { spread: 0.18, seed: 5 }, tile: tile(48, 48) },
  { id: 'pavers-gray', name: 'Gray Pavers', category: 'Ground & Paving', color: '#98958f', roughness: 0.9, texture: 'noise', textureParams: { spread: 0.2, seed: 8 }, tile: tile(24, 24) },
  { id: 'pavers-brick', name: 'Brick Pavers', category: 'Ground & Paving', color: '#9a5a44', roughness: 0.9, texture: 'noise', textureParams: { spread: 0.2, seed: 9 }, tile: tile(24, 24) },
  { id: 'flagstone', name: 'Flagstone', category: 'Ground & Paving', color: '#a39783', roughness: 0.92, texture: 'noise', textureParams: { spread: 0.25, seed: 12 }, tile: tile(60, 60) },
  { id: 'metal-black', name: 'Black Metal', category: 'Metals', color: '#26272a', roughness: 0.45, metalness: 0.6 },
  { id: 'metal-stainless', name: 'Stainless Steel', category: 'Metals', color: '#c4c6c8', roughness: 0.25, metalness: 0.9 },
];

for (const m of FALLBACKS) if (!materialDefs.get(m.id)) registerMaterial(m);

/** Display name of a material id. */
export function materialName(id: string): string {
  return materialDefs.get(id)?.name ?? id;
}
