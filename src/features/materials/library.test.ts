import { describe, expect, it } from 'vitest';
import doc from '../../../docs/MATERIAL-IDS.md?raw';
import { LIBRARY, libraryCategories } from './library';
import { generatorList } from './generators';

/** Canonical ids listed in docs/MATERIAL-IDS.md (the "Group: id, id, ..." lines). */
function canonicalIds(): string[] {
  const lines = doc.split(/\r?\n/);
  const start = lines.findIndex((l) => l.startsWith('Paint:'));
  const ids: string[] = [];
  for (const raw of lines.slice(start)) {
    // A group label ends with ':' before the first id ("Trim & frames: trim-white, ...").
    const text = raw.replace(/^[A-Za-z][A-Za-z &]*:\s*/, '').replace(/\([^)]*\)/g, '');
    for (const part of text.split(',')) {
      const id = part.trim();
      if (/^[a-z0-9]+(-[a-z0-9]+)*$/.test(id)) ids.push(id);
    }
  }
  return ids;
}

describe('materials library', () => {
  const byId = new Map(LIBRARY.map((m) => [m.id, m]));

  it('parses the canonical list', () => {
    const ids = canonicalIds();
    expect(ids.length).toBeGreaterThan(150);
    expect(ids).toContain('paint-white');
    expect(ids).toContain('light-diffuser');
    expect(ids).toContain('stucco-white');
  });

  it('defines every canonical id from docs/MATERIAL-IDS.md', () => {
    const missing = canonicalIds().filter((id) => !byId.has(id));
    expect(missing).toEqual([]);
  });

  it('has no duplicate ids and a large catalogue', () => {
    const ids = LIBRARY.map((m) => m.id);
    expect(new Set(ids).size).toBe(ids.length);
    expect(ids.length).toBeGreaterThanOrEqual(250);
  });

  it('covers the expected categories', () => {
    const cats = libraryCategories();
    for (const c of ['Paint', 'Flooring', 'Stone', 'Countertops', 'Cabinets', 'Siding', 'Masonry', 'Roofing', 'Concrete & Paving', 'Ground', 'Metal', 'Wood', 'Glass & Mirror', 'Fabric', 'Leather', 'Nature', 'Lighting', 'Wallpaper']) {
      expect(cats).toContain(c);
    }
    const subs = new Set(LIBRARY.map((m) => m.category));
    for (const s of ['Paint/Interior', 'Paint/Exterior', 'Flooring/Wood', 'Flooring/Tile', 'Flooring/Carpet']) expect(subs).toContain(s);
    // Every category has a handful of materials.
    for (const c of cats) expect(LIBRARY.filter((m) => m.category.split('/')[0] === c).length).toBeGreaterThan(1);
  });

  it('uses valid parameters, colours and known generators', () => {
    const gens = new Set(generatorList().map((g) => g.id));
    for (const m of LIBRARY) {
      expect(m.color, m.id).toMatch(/^#[0-9a-f]{6}$/);
      expect(m.name.length, m.id).toBeGreaterThan(2);
      expect(m.roughness ?? 0.85).toBeGreaterThanOrEqual(0);
      expect(m.roughness ?? 0.85).toBeLessThanOrEqual(1);
      expect(m.metalness ?? 0).toBeLessThanOrEqual(1);
      if (m.opacity !== undefined) expect(m.opacity).toBeGreaterThan(0);
      if (m.texture) {
        expect(gens.has(m.texture), `${m.id} uses ${m.texture}`).toBe(true);
        expect(m.tile, m.id).toBeDefined();
        expect(m.tile![0]).toBeGreaterThan(0);
        expect(m.tile![1]).toBeGreaterThan(0);
        // Full-colour textures: the swatch colour is not multiplied in 3D.
        expect(m.tint).toBe('#ffffff');
      }
    }
  });

  it('gives lights a glow and glass some transparency', () => {
    expect(byId.get('light-bulb')!.emissive).toBeDefined();
    expect(byId.get('light-diffuser')!.emissiveIntensity).toBeGreaterThan(0);
    expect(byId.get('glass-clear')!.opacity).toBeLessThan(0.5);
    expect(byId.get('mirror')!.metalness).toBeGreaterThan(0.5);
  });
});
