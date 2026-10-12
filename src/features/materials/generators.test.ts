import { describe, expect, it } from 'vitest';
import { generatorList, hasGenerator, renderPattern, renderTile } from './generators';
import { LIBRARY } from './library';

describe('texture generators', () => {
  it('render every library texture without NaNs, deterministically', () => {
    const seen = new Set<string>();
    for (const m of LIBRARY) {
      if (!m.texture) continue;
      const key = `${m.texture}|${JSON.stringify(m.textureParams)}`;
      if (seen.has(key)) continue;
      seen.add(key);
      const r = renderPattern(m.texture, m.textureParams ?? {}, 24);
      if (!r) continue; // canvas-drawn (damask, OSB)
      let sum = 0;
      for (let i = 0; i < r.rgba.length; i++) sum += r.rgba[i];
      expect(Number.isFinite(sum), m.id).toBe(true);
      // Not a blank tile.
      const first = r.rgba[0];
      expect(r.rgba.some((v, i) => i % 4 !== 3 && v !== first), m.id).toBe(true);
      const again = renderPattern(m.texture, m.textureParams ?? {}, 24)!;
      expect(Buffer.from(again.rgba).equals(Buffer.from(r.rgba)), m.id).toBe(true);
    }
    expect(seen.size).toBeGreaterThan(100);
  });

  it('work with default parameters (new custom materials)', () => {
    for (const g of generatorList()) {
      const r = renderPattern(g.id, g.defaults, 16);
      if (r) expect(r.rgba.length).toBe(16 * 16 * 4);
      expect(g.tile[0]).toBeGreaterThan(0);
    }
  });

  it('render worker tiles (colour and height) without a DOM', () => {
    const r = renderTile('brick', { color: '#a0503c' }, 32)!;
    expect(r.rgba.length).toBe(32 * 32 * 4);
    expect(r.height.length).toBe(32 * 32);
    expect(Buffer.from(r.rgba).equals(Buffer.from(renderPattern('brick', { color: '#a0503c' }, 32)!.rgba))).toBe(true);
    // Canvas-drawn patterns need a canvas (the worker passes an OffscreenCanvas).
    expect(hasGenerator('damask')).toBe(true);
    expect(renderTile('damask', {}, 32)).toBeNull();
    expect(renderTile('no-such-pattern', {}, 32)).toBeNull();
  });

  it('keep the main colour close to the representative swatch colour', () => {
    // A plain tile pattern averages close to its tile colour.
    const r = renderPattern('tile-grid', { color: '#808080', joint: '#808080', cols: 2, rows: 2 }, 32)!;
    let s = 0;
    for (let i = 0; i < r.rgba.length; i += 4) s += r.rgba[i];
    expect(Math.abs(s / (32 * 32) - 128)).toBeLessThan(16);
  });
});
