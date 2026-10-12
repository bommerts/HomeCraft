import { describe, expect, it } from 'vitest';
import { customDef, draftFrom, sanitizeCustom } from './custom';
import {
  defaultPattern,
  materialPattern,
  PATTERN_TYPES,
  patternDistance,
  patternRepeat,
  sanitizePattern,
  scalePattern,
  withPatternType,
  type MaterialPattern,
} from './material-pattern';

describe('default material patterns [M p.1117]', () => {
  it('match the brick size of a brick texture', () => {
    const p = defaultPattern({ texture: 'brick', tile: [32, 32] });
    expect(p).toMatchObject({ type: 'brick', width: 8, height: 2.667 });
    expect(defaultPattern({ texture: 'brick', tile: [32, 32], textureParams: { bond: 'stack', cols: 2 } })).toMatchObject({ type: 'grid', width: 16 });
  });

  it('give siding its exposure and shingles their courses', () => {
    expect(defaultPattern({ texture: 'lap-siding', tile: [48, 48], textureParams: { boards: 8 } })).toMatchObject({ type: 'siding', width: 6 });
    expect(defaultPattern({ texture: 'shingles', tile: [36, 40] })).toMatchObject({ type: 'shingles', width: 12, height: 5 });
  });

  it('follow the texture offset and angle', () => {
    const p = defaultPattern({ texture: 'tile-grid', tile: [24, 24], offset: [3, 0], angle: 45 });
    expect(p).toMatchObject({ type: 'tile', width: 12, height: 12, offset: [3, 0], angle: 45 });
    // Vertical seams: Parallel Lines turned a quarter.
    expect(defaultPattern({ texture: 'standing-seam', tile: [48, 48] })).toMatchObject({ type: 'lines', width: 16, angle: 90 });
  });

  it('are No Pattern for images, plain colours and organic textures', () => {
    expect(defaultPattern({}).type).toBe('none');
    expect(defaultPattern({ texture: 'asset:tx1' }).type).toBe('none');
    expect(defaultPattern({ texture: 'marble', tile: [48, 48] }).type).toBe('none');
  });

  it("prefer the material's own pattern", () => {
    const own: MaterialPattern = { type: 'crosshatch', width: 4, height: 4 };
    expect(materialPattern({ texture: 'brick', pattern: own })).toEqual(own);
    expect(materialPattern({ texture: 'brick' }).type).toBe('brick');
  });
});

describe('pattern geometry', () => {
  it('repeats by type', () => {
    expect(patternRepeat({ type: 'brick', width: 8, height: 3 })).toEqual([8, 6]);
    expect(patternRepeat({ type: 'grid-step', width: 12, height: 6, rowOffset: 0.25 })).toEqual([12, 24]);
    expect(patternRepeat({ type: 'shingles', width: 12, height: 5 })).toEqual([12, 15]);
    const [hx, hy] = patternRepeat({ type: 'herringbone', width: 12, height: 3 });
    expect(hx).toBeCloseTo(4 * 3 * Math.SQRT2);
    expect(hy).toBeCloseTo(hx);
  });

  it('measures the distance to the nearest line', () => {
    const grid = patternDistance({ type: 'grid', width: 12, height: 12 });
    expect(grid(0.5, 6)).toBeCloseTo(0.5);
    expect(grid(6, 6)).toBeCloseTo(6);
    expect(grid(24.25, 6)).toBeCloseTo(0.25); // repeats
    const lines = patternDistance({ type: 'lines', width: 6, height: 6 });
    expect(lines(100, 6.5)).toBeCloseTo(0.5);
  });

  it('offsets every other brick course by half a brick', () => {
    const brick = patternDistance({ type: 'brick', width: 8, height: 2 });
    // Course 0 has joints at x = 0, 8...; course 1 at x = 4, 12...
    expect(brick(0, 1)).toBeCloseTo(0);
    expect(brick(4, 1)).toBeCloseTo(1); // mid-brick: nearest is a bed joint 1" away
    expect(brick(4, 3)).toBeCloseTo(0);
    expect(brick(0, 3)).toBeCloseTo(1);
  });

  it('draws every type without failing', () => {
    for (const t of PATTERN_TYPES) {
      const p = withPatternType({ type: 'none', width: 12, height: 12 }, t.id);
      const d = patternDistance(p);
      const [rx, ry] = patternRepeat(p);
      let finite = 0;
      for (let i = 0; i < 40; i++) {
        const v = d((i * rx) / 40, (i * ry * 0.37) / 40);
        expect(Number.isNaN(v)).toBe(false);
        if (Number.isFinite(v)) finite++;
      }
      if (t.id === 'none') expect(finite).toBe(0);
      else expect(finite).toBeGreaterThan(0);
    }
  });
});

describe('pattern settings', () => {
  it('validates stored patterns', () => {
    expect(sanitizePattern({ type: 'bogus', width: 1, height: 1 })).toBeNull();
    expect(sanitizePattern(null)).toBeNull();
    expect(sanitizePattern({ type: 'brick', width: -4, height: 'x', lineColor: 'red', lineWeight: 99, shading: 150 })).toEqual({
      type: 'brick',
      width: 0.05,
      height: 12,
      lineWeight: 20,
      shading: 100,
    });
  });

  it('starts a new type from its typical size and keeps colours, offsets and angle', () => {
    const p = withPatternType({ type: 'lines', width: 6, height: 6, angle: 30, offset: [1, 2], lineColor: '#123456' }, 'grid-offset');
    expect(p).toEqual({ type: 'grid-offset', width: 12, height: 6, rowOffset: 0.25, angle: 30, offset: [1, 2], lineColor: '#123456' });
    expect(withPatternType(p, 'brick').rowOffset).toBeUndefined();
  });

  it('scales with the texture (Keep Pattern/Texture in Sync)', () => {
    const s = scalePattern({ type: 'brick', width: 8, height: 2.667 }, 2, 1.5);
    expect(s.width).toBe(16);
    expect(s.height).toBeCloseTo(4, 2);
    // Types without a Height keep it equal to the width.
    expect(scalePattern({ type: 'siding', width: 6, height: 6 }, 2, 3)).toMatchObject({ width: 12, height: 12 });
  });

  it('is saved with plan materials and copied with them', () => {
    const pattern: MaterialPattern = { type: 'tile', width: 6, height: 6, lineWeight: 2 };
    const [cm] = sanitizeCustom([{ id: 'custom:p', name: 'P', color: '#808080', roughness: 0.5, metalness: 0, opacity: 1, pattern, patternSync: true }]);
    expect(cm.pattern).toEqual(pattern);
    expect(cm.patternSync).toBe(true);
    expect(customDef(cm).pattern).toEqual(pattern);
    expect(draftFrom(customDef(cm)).pattern).toEqual(pattern);
    const [bad] = sanitizeCustom([{ id: 'custom:q', name: 'Q', color: '#808080', pattern: { type: 'nope' } }]);
    expect(bad.pattern).toBeUndefined();
  });
});
