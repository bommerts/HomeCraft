// Simple fallback materials for the site ids this feature uses that core
// doesn't register (the Materials feature replaces the canonical ones with
// textured versions), plus the chain-link fabric (with its own texture).

import { registerMaterial, registerTextureGenerator, type MaterialDef } from '../../core/registry';

const noise = (seed: number, spread = 0.22, dots = 8000): Pick<MaterialDef, 'texture' | 'textureParams' | 'tile'> => ({
  texture: 'noise',
  textureParams: { spread, dots, seed },
  tile: [60, 60],
});

const fallbacks: MaterialDef[] = [
  { id: 'asphalt', name: 'Asphalt', category: 'Site/Paving', color: '#545457', roughness: 0.95, ...noise(21, 0.3, 11000) },
  { id: 'concrete-broom', name: 'Concrete, Broom Finish', category: 'Site/Paving', color: '#c2bdb3', roughness: 0.95, ...noise(22, 0.14) },
  { id: 'concrete-stamped', name: 'Concrete, Stamped', category: 'Site/Paving', color: '#b9a68f', roughness: 0.9, ...noise(23, 0.18) },
  { id: 'pavers-brick', name: 'Brick Pavers', category: 'Site/Paving', color: '#a65a49', roughness: 0.9, ...noise(24, 0.2) },
  { id: 'pavers-gray', name: 'Concrete Pavers', category: 'Site/Paving', color: '#a9a7a1', roughness: 0.9, ...noise(25, 0.2) },
  { id: 'gravel', name: 'Gravel', category: 'Site/Ground', color: '#b3a994', roughness: 1, ...noise(26, 0.5, 14000) },
  { id: 'flagstone', name: 'Flagstone', category: 'Site/Paving', color: '#a69882', roughness: 0.9, ...noise(27, 0.22) },
  { id: 'mulch', name: 'Mulch', category: 'Site/Ground', color: '#6a4a33', roughness: 1, ...noise(28, 0.4, 12000) },
  { id: 'dirt', name: 'Soil', category: 'Site/Ground', color: '#7a5c42', roughness: 1, ...noise(29, 0.35, 10000) },
  { id: 'sand', name: 'Sand', category: 'Site/Ground', color: '#d6c59f', roughness: 1, ...noise(30, 0.2) },
  { id: 'wood-cedar', name: 'Cedar', category: 'Wood', color: '#a8714a', roughness: 0.8 },
  { id: 'wood-pine', name: 'Pine', category: 'Wood', color: '#b49a74', roughness: 0.85 },
  { id: 'lumber-treated', name: 'Pressure-Treated Lumber', category: 'Wood', color: '#93895f', roughness: 0.85 },
  { id: 'metal-black', name: 'Black Metal', category: 'Metal', color: '#232323', roughness: 0.5, metalness: 0.6 },
  { id: 'metal-galvanized', name: 'Galvanized Steel', category: 'Metal', color: '#a9acaa', roughness: 0.45, metalness: 0.8 },
];
for (const m of fallbacks) registerMaterial(m);

/** Diamond chain-link wire on a transparent background. */
registerTextureGenerator({
  id: 'chain-link',
  generate() {
    const c = document.createElement('canvas');
    c.width = 128;
    c.height = 128;
    const g = c.getContext('2d')!;
    g.clearRect(0, 0, 128, 128);
    g.strokeStyle = 'rgba(235,238,236,1)';
    g.lineWidth = 5;
    g.lineCap = 'round';
    for (let k = -2; k <= 2; k++) {
      g.beginPath();
      g.moveTo(k * 64 - 64, -64 + 0);
      g.lineTo(k * 64 + 192, 192);
      g.stroke();
      g.beginPath();
      g.moveTo(k * 64 + 192, -64);
      g.lineTo(k * 64 - 64, 192);
      g.stroke();
    }
    return c;
  },
});

registerMaterial({
  id: 'fence-chainlink',
  name: 'Chain-Link Fabric',
  category: 'Site/Fencing',
  color: '#d3d6d4',
  roughness: 0.45,
  metalness: 0.25,
  opacity: 0.99,
  doubleSided: true,
  texture: 'chain-link',
  tile: [4.5, 4.5],
});
