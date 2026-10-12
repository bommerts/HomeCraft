// Materials the furniture library uses. Canonical ids (docs/MATERIAL-IDS.md)
// get a plain colour fallback here, registered only if nothing registered
// them first; the Materials feature replaces them with textured versions in
// its init(). Ids starting with "furn-" are this feature's own (car paint,
// screens, lamp shades, artwork and rug patterns).

import { materialDefs, registerMaterial, registerTextureGenerator, type MaterialDef } from '../../core/registry';

type Fallback = Omit<MaterialDef, 'id' | 'name' | 'category'> & { name?: string; category?: string };

const CANONICAL: Record<string, Fallback> = {
  // Fabric & leather
  'fabric-white': { color: '#f1eee8', roughness: 0.95, category: 'Fabric' },
  'fabric-linen': { color: '#d8cdb9', roughness: 0.95, category: 'Fabric' },
  'fabric-gray': { color: '#8e8d89', roughness: 0.97, category: 'Fabric' },
  'fabric-charcoal': { color: '#4b4a48', roughness: 0.97, category: 'Fabric' },
  'fabric-beige': { color: '#c9b99d', roughness: 0.96, category: 'Fabric' },
  'fabric-navy': { color: '#2e3a55', roughness: 0.96, category: 'Fabric' },
  'fabric-blue': { color: '#5a77a0', roughness: 0.96, category: 'Fabric' },
  'fabric-green': { color: '#6c8566', roughness: 0.96, category: 'Fabric' },
  'fabric-red': { color: '#a4433b', roughness: 0.96, category: 'Fabric' },
  'fabric-mustard': { color: '#c79c38', roughness: 0.96, category: 'Fabric' },
  'velvet-green': { color: '#2e5843', roughness: 0.8, category: 'Fabric' },
  'velvet-blue': { color: '#2b4877', roughness: 0.8, category: 'Fabric' },
  'leather-brown': { color: '#6e4429', roughness: 0.55, category: 'Leather' },
  'leather-black': { color: '#2a2725', roughness: 0.5, category: 'Leather' },
  'leather-cognac': { color: '#94552a', roughness: 0.55, category: 'Leather' },
  'leather-white': { color: '#ebe6dc', roughness: 0.55, category: 'Leather' },
  // Wood
  'wood-oak': { color: '#b48a5a', roughness: 0.7, category: 'Wood' },
  'wood-white-oak': { color: '#c4a57c', roughness: 0.7, category: 'Wood' },
  'wood-maple': { color: '#d4b68b', roughness: 0.65, category: 'Wood' },
  'wood-cherry': { color: '#8a4a2f', roughness: 0.6, category: 'Wood' },
  'wood-walnut': { color: '#654531', roughness: 0.62, category: 'Wood' },
  'wood-pine': { color: '#cfa774', roughness: 0.75, category: 'Wood' },
  'wood-cedar': { color: '#a86a42', roughness: 0.8, category: 'Wood' },
  'wood-teak': { color: '#a3743f', roughness: 0.72, category: 'Wood' },
  plywood: { color: '#cdb084', roughness: 0.85, category: 'Wood' },
  'cabinet-white': { color: '#f3f1ec', roughness: 0.5, category: 'Cabinets' },
  'cabinet-gray': { color: '#9a9c9a', roughness: 0.5, category: 'Cabinets' },
  'counter-butcher-block': { color: '#c39a62', roughness: 0.6, category: 'Countertops' },
  'decking-composite-brown': { color: '#7a5b43', roughness: 0.85, category: 'Decking' },
  // Metal
  'metal-black': { color: '#2e2e2e', roughness: 0.5, metalness: 0.3, category: 'Metal' },
  'metal-chrome': { color: '#e4e7ea', roughness: 0.18, metalness: 0.6, category: 'Metal' },
  'metal-stainless': { color: '#cdd0d2', roughness: 0.3, metalness: 0.5, category: 'Metal' },
  'metal-brass': { color: '#cfa65a', roughness: 0.3, metalness: 0.55, category: 'Metal' },
  'metal-bronze': { color: '#7d5c3b', roughness: 0.4, metalness: 0.5, category: 'Metal' },
  'metal-aluminum': { color: '#d0d3d6', roughness: 0.35, metalness: 0.45, category: 'Metal' },
  'metal-galvanized': { color: '#b3b7ba', roughness: 0.5, metalness: 0.4, category: 'Metal' },
  'metal-iron': { color: '#404040', roughness: 0.6, metalness: 0.4, category: 'Metal' },
  // Plastic, ceramic, glass
  'plastic-white': { color: '#efefec', roughness: 0.45, category: 'Plastic' },
  'plastic-black': { color: '#222222', roughness: 0.45, category: 'Plastic' },
  'rubber-black': { color: '#1c1c1c', roughness: 0.9, category: 'Plastic' },
  'ceramic-white': { color: '#f0ede7', roughness: 0.3, category: 'Ceramic' },
  'porcelain-white': { color: '#f6f5f2', roughness: 0.2, category: 'Ceramic' },
  'paint-black': { color: '#262626', roughness: 0.6, category: 'Paint' },
  'paint-terracotta': { color: '#b8653f', roughness: 0.9, category: 'Paint' },
  'paint-yellow': { color: '#e2b93b', roughness: 0.85, category: 'Paint' },
  'paint-red': { color: '#a93a32', roughness: 0.6, category: 'Paint' },
  'paint-green': { color: '#6f9a45', roughness: 0.6, category: 'Paint' },
  'paint-charcoal': { color: '#3c3d3f', roughness: 0.85, category: 'Paint' },
  mirror: { color: '#e3eaee', roughness: 0.08, metalness: 0.4, category: 'Glass' },
  'glass-tinted': { color: '#2c3238', roughness: 0.08, metalness: 0.3, opacity: 0.75, category: 'Glass' },
  // Nature & site
  'foliage-green': { color: '#4f7a38', roughness: 0.85, category: 'Nature', doubleSided: true },
  'foliage-dark': { color: '#2e5528', roughness: 0.8, category: 'Nature', doubleSided: true },
  'foliage-flowering': { color: '#d77a9a', roughness: 0.85, category: 'Nature' },
  'bark-brown': { color: '#5b4332', roughness: 0.95, category: 'Nature' },
  dirt: { color: '#5d4636', roughness: 1, category: 'Site' },
  'stone-fieldstone': { color: '#8e877b', roughness: 0.95, category: 'Stone' },
  water: { color: '#3f8fa8', roughness: 0.08, metalness: 0.1, opacity: 0.85, category: 'Site' },
  // Carpet
  'carpet-beige': { color: '#cbbd9f', roughness: 1, category: 'Carpet' },
  'carpet-gray': { color: '#9a9893', roughness: 1, category: 'Carpet' },
  // Light
  'light-bulb': { color: '#fff4dc', roughness: 0.4, emissive: '#ffe2b0', emissiveIntensity: 1.2, category: 'Light' },
};

const OWN: MaterialDef[] = [
  { id: 'furn-car-paint-red', name: 'Car Paint — Red', category: 'Vehicles', color: '#a8181e', roughness: 0.28, metalness: 0.15 },
  { id: 'furn-car-paint-graphite', name: 'Car Paint — Graphite', category: 'Vehicles', color: '#5a6067', roughness: 0.28, metalness: 0.2 },
  { id: 'furn-car-paint-white', name: 'Car Paint — Pearl White', category: 'Vehicles', color: '#eef0f0', roughness: 0.25, metalness: 0.1 },
  { id: 'furn-car-paint-silver', name: 'Car Paint — Silver', category: 'Vehicles', color: '#b8bdc3', roughness: 0.28, metalness: 0.25 },
  { id: 'furn-car-paint-blue', name: 'Car Paint — Deep Blue', category: 'Vehicles', color: '#23406e', roughness: 0.28, metalness: 0.2 },
  { id: 'furn-car-glass', name: 'Car Glass', category: 'Vehicles', color: '#2b3843', roughness: 0.08, metalness: 0.2 },
  { id: 'furn-headlight', name: 'Headlight Lens', category: 'Vehicles', color: '#eef3f7', roughness: 0.1, metalness: 0.3, emissive: '#3a3a36', emissiveIntensity: 0.4 },
  { id: 'furn-taillight', name: 'Tail Light Lens', category: 'Vehicles', color: '#b0141a', roughness: 0.15, emissive: '#4a0508', emissiveIntensity: 0.6 },
  { id: 'furn-tv-screen', name: 'TV Screen', category: 'Electronics', color: '#15181d', roughness: 0.12, metalness: 0.3 },
  { id: 'furn-lampshade', name: 'Lamp Shade (Linen)', category: 'Lighting', color: '#efe5d2', roughness: 0.95, emissive: '#ffcf8a', emissiveIntensity: 0 },
  { id: 'furn-flame', name: 'Flame', category: 'Fire', color: '#ffb347', roughness: 1, emissive: '#ff7a1a', emissiveIntensity: 1.6 },
  { id: 'furn-piano-black', name: 'Piano Gloss Black', category: 'Paint', color: '#121212', roughness: 0.12, metalness: 0.2 },
  { id: 'furn-cardboard', name: 'Cardboard', category: 'Decor', color: '#b38c5e', roughness: 0.95 },
  { id: 'furn-book-pages', name: 'Book Pages', category: 'Decor', color: '#efe7d4', roughness: 0.9 },
  { id: 'furn-art-abstract', name: 'Art — Abstract', category: 'Decor/Art', color: '#ffffff', roughness: 0.85, texture: 'furn-art', textureParams: { style: 'abstract', seed: 5 }, tile: [36, 24] },
  { id: 'furn-art-landscape', name: 'Art — Landscape', category: 'Decor/Art', color: '#ffffff', roughness: 0.85, texture: 'furn-art', textureParams: { style: 'landscape', seed: 9 }, tile: [40, 28] },
  { id: 'furn-art-geometric', name: 'Art — Geometric', category: 'Decor/Art', color: '#ffffff', roughness: 0.85, texture: 'furn-art', textureParams: { style: 'geometric', seed: 3 }, tile: [24, 30] },
  { id: 'furn-rug-bordered', name: 'Rug — Bordered', category: 'Decor/Rugs', color: '#ffffff', roughness: 1, texture: 'furn-rug', textureParams: { style: 'bordered' }, tile: [96, 120] },
  { id: 'furn-rug-modern', name: 'Rug — Modern Stripe', category: 'Decor/Rugs', color: '#ffffff', roughness: 1, texture: 'furn-rug', textureParams: { style: 'modern' }, tile: [60, 96] },
  { id: 'furn-rug-round', name: 'Rug — Round Medallion', category: 'Decor/Rugs', color: '#ffffff', roughness: 1, texture: 'furn-rug', textureParams: { style: 'round' }, tile: [72, 72] },
  { id: 'furn-rug-runner', name: 'Rug — Runner', category: 'Decor/Rugs', color: '#ffffff', roughness: 1, texture: 'furn-rug', textureParams: { style: 'runner' }, tile: [30, 96] },
  { id: 'furn-sheer', name: 'Sheer Curtain Fabric', category: 'Fabric', color: '#fbf8f2', roughness: 0.9, opacity: 0.5, doubleSided: true },
];

/** Every material id this feature registers (canonical fallbacks + its own). */
export const FURNITURE_MATERIAL_IDS = [...Object.keys(CANONICAL), ...OWN.map((m) => m.id)];

function titleOf(id: string): string {
  return id
    .split('-')
    .map((w) => w.charAt(0).toUpperCase() + w.slice(1))
    .join(' ');
}

export function registerFurnitureMaterials(): void {
  for (const [id, f] of Object.entries(CANONICAL)) {
    if (materialDefs.get(id)) continue;
    const { name, category, ...rest } = f;
    registerMaterial({ id, name: name ?? titleOf(id), category: category ?? 'Basic', ...rest });
  }
  for (const m of OWN) registerMaterial(m);
}

// ---------------------------------------------------------------------------
// Procedural artwork and rug patterns (canvas; browser only)

function canvas(w: number, h: number): [HTMLCanvasElement, CanvasRenderingContext2D] {
  const c = document.createElement('canvas');
  c.width = w;
  c.height = h;
  return [c, c.getContext('2d')!];
}

function seeded(seed: number): () => number {
  let s = Math.max(1, Math.floor(seed) % 2147483647);
  return () => {
    s = (s * 16807) % 2147483647;
    return s / 2147483647;
  };
}

registerTextureGenerator({
  id: 'furn-art',
  generate(params) {
    const style = String(params.style ?? 'abstract');
    const rnd = seeded(Number(params.seed ?? 7));
    const [c, g] = canvas(512, 512);
    if (style === 'landscape') {
      const sky = g.createLinearGradient(0, 0, 0, 300);
      sky.addColorStop(0, '#9fc3d9');
      sky.addColorStop(1, '#f2dcc0');
      g.fillStyle = sky;
      g.fillRect(0, 0, 512, 512);
      g.fillStyle = 'rgba(255,240,210,0.9)';
      g.beginPath();
      g.arc(360, 170, 34, 0, Math.PI * 2);
      g.fill();
      const hills = ['#7d9a8a', '#5f7f68', '#476650', '#34503d'];
      hills.forEach((col, i) => {
        g.fillStyle = col;
        g.beginPath();
        g.moveTo(0, 512);
        const base = 250 + i * 55;
        for (let x = 0; x <= 512; x += 16) g.lineTo(x, base - Math.sin(x / (70 + i * 25) + i * 1.7) * (30 - i * 4) - rnd() * 6);
        g.lineTo(512, 512);
        g.closePath();
        g.fill();
      });
    } else if (style === 'geometric') {
      g.fillStyle = '#f3efe6';
      g.fillRect(0, 0, 512, 512);
      const cols = ['#1f3a5f', '#c8553d', '#f2a541', '#2a9d8f', '#e9e3d5'];
      for (let i = 0; i < 9; i++) {
        g.fillStyle = cols[i % cols.length];
        const x = rnd() * 400;
        const y = rnd() * 400;
        const s = 80 + rnd() * 160;
        if (i % 3 === 0) {
          g.beginPath();
          g.arc(x + s / 2, y + s / 2, s / 2, 0, Math.PI * 2);
          g.fill();
        } else if (i % 3 === 1) g.fillRect(x, y, s, s * 0.6);
        else {
          g.beginPath();
          g.moveTo(x, y + s);
          g.lineTo(x + s / 2, y);
          g.lineTo(x + s, y + s);
          g.closePath();
          g.fill();
        }
      }
    } else {
      g.fillStyle = '#efe9dd';
      g.fillRect(0, 0, 512, 512);
      const cols = ['#d98e73', '#3f5e74', '#c9b27c', '#8aa39b', '#2e2b28', '#e7c9b5'];
      for (let i = 0; i < 14; i++) {
        g.globalAlpha = 0.55 + rnd() * 0.4;
        g.fillStyle = cols[Math.floor(rnd() * cols.length)];
        g.beginPath();
        const x = rnd() * 512;
        const y = rnd() * 512;
        g.ellipse(x, y, 40 + rnd() * 140, 20 + rnd() * 90, rnd() * Math.PI, 0, Math.PI * 2);
        g.fill();
      }
      g.globalAlpha = 1;
      g.strokeStyle = '#2e2b28';
      g.lineWidth = 5;
      g.beginPath();
      g.moveTo(40, 420);
      g.bezierCurveTo(180, 300, 300, 480, 470, 120);
      g.stroke();
    }
    return c;
  },
});

registerTextureGenerator({
  id: 'furn-rug',
  generate(params) {
    const style = String(params.style ?? 'bordered');
    const [c, g] = canvas(512, 512);
    const speckle = (alpha: number): void => {
      const rnd = seeded(13);
      for (let i = 0; i < 9000; i++) {
        g.fillStyle = rnd() < 0.5 ? `rgba(0,0,0,${rnd() * alpha})` : `rgba(255,255,255,${rnd() * alpha})`;
        g.fillRect(rnd() * 512, rnd() * 512, 1.5, 1.5);
      }
    };
    if (style === 'round') {
      const rings = ['#5d6a72', '#e4dccb', '#9b5e4a', '#e4dccb', '#7c8a86', '#efe7d6', '#9b5e4a'];
      rings.forEach((col, i) => {
        g.fillStyle = col;
        g.beginPath();
        g.arc(256, 256, 256 - i * 34, 0, Math.PI * 2);
        g.fill();
      });
      g.fillStyle = '#c99a4a';
      for (let i = 0; i < 12; i++) {
        const a = (i / 12) * Math.PI * 2;
        g.beginPath();
        g.ellipse(256 + Math.cos(a) * 60, 256 + Math.sin(a) * 60, 22, 9, a, 0, Math.PI * 2);
        g.fill();
      }
    } else if (style === 'modern') {
      g.fillStyle = '#d9d3c7';
      g.fillRect(0, 0, 512, 512);
      const cols = ['#3b4a5a', '#b9a88c', '#8d9a8f', '#3b4a5a'];
      cols.forEach((col, i) => {
        g.fillStyle = col;
        g.fillRect(0, 70 + i * 110, 512, i % 2 ? 18 : 42);
      });
    } else if (style === 'runner') {
      g.fillStyle = '#6e4a3c';
      g.fillRect(0, 0, 512, 512);
      g.fillStyle = '#e3d8c3';
      g.fillRect(36, 20, 440, 472);
      g.fillStyle = '#4f5d66';
      g.fillRect(64, 44, 384, 424);
      g.fillStyle = '#c9ad7a';
      for (let i = 0; i < 6; i++) {
        g.beginPath();
        const y = 90 + i * 66;
        g.moveTo(256, y - 26);
        g.lineTo(300, y);
        g.lineTo(256, y + 26);
        g.lineTo(212, y);
        g.closePath();
        g.fill();
      }
    } else {
      g.fillStyle = '#5f6b70';
      g.fillRect(0, 0, 512, 512);
      g.fillStyle = '#e8e0cf';
      g.fillRect(22, 22, 468, 468);
      g.fillStyle = '#8f5845';
      g.fillRect(40, 40, 432, 432);
      g.fillStyle = '#e8e0cf';
      g.fillRect(52, 52, 408, 408);
      g.fillStyle = '#d9cdb5';
      g.fillRect(62, 62, 388, 388);
      g.fillStyle = '#e8e0cf';
      g.beginPath();
      g.moveTo(256, 120);
      g.lineTo(392, 256);
      g.lineTo(256, 392);
      g.lineTo(120, 256);
      g.closePath();
      g.fill();
      g.fillStyle = '#7c8a86';
      g.beginPath();
      g.arc(256, 256, 60, 0, Math.PI * 2);
      g.fill();
    }
    speckle(0.12);
    return c;
  },
});
