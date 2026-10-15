// Flat and near-flat roofs get low-slope roofing (membrane or built-up
// gravel), not shingles: asphalt shingles need at least 2/12.

import { describe, expect, it } from 'vitest';
import '../walls/index';
import '../rooms/index';
import './index';
import { addWall, emptyPlan, PlanStore } from '../../core/model';
import { estimators } from '../../core/registry';
import { fixtureApp } from '../../core/tee-fixtures';
import { rebuildNow } from './normalize';
import { applyRoofStyle, type RoofStyle } from './styles';
import { LOW_SLOPE_PITCH, roofingFor, roofSettings } from './types';

const ft = (n: number): number => n * 12;

/** A 40' x 28' box with the given roof style. */
function house(style: RoofStyle, settings: Record<string, unknown> = {}): PlanStore {
  const d = emptyPlan();
  Object.assign(d.settings, settings);
  const pts = [
    [0, 0],
    [40, 0],
    [40, 28],
    [0, 28],
  ];
  for (let i = 0; i < 4; i++) {
    const a = { x: ft(pts[i][0]), y: ft(pts[i][1]) };
    const b = { x: ft(pts[(i + 1) % 4][0]), y: ft(pts[(i + 1) % 4][1]) };
    addWall(d, 'L1', a, b, 6, d.levels.find((l) => l.id === 'L1')!.height);
  }
  const s = new PlanStore();
  s.load(d);
  s.commit((x) => {
    applyRoofStyle(x, style, 6, roofSettings(x.settings));
    rebuildNow(x);
  });
  return s;
}

const materials = (s: PlanStore): string[] => [...new Set((s.data.roofPlanes ?? []).map((p) => p.material ?? ''))];
const codes = (s: PlanStore): string[] => (estimators.get('roofs')?.estimate(fixtureApp(s)) ?? []).map((l) => l.code ?? '');

describe('low-slope roofing', () => {
  it('picks the low-slope material below 2/12 only', () => {
    const rs = roofSettings({});
    expect(roofingFor(rs, 0)).toBe('roof-membrane-white');
    expect(roofingFor(rs, LOW_SLOPE_PITCH - 0.01)).toBe('roof-membrane-white');
    expect(roofingFor(rs, LOW_SLOPE_PITCH)).toBe(rs.roofMaterial);
    expect(roofingFor(rs, 6)).toBe(rs.roofMaterial);
  });

  it('gives a flat roof membrane, and a hip roof shingles', () => {
    expect(materials(house('flat'))).toEqual(['roof-membrane-white']);
    expect(materials(house('hip'))).toEqual(['roof-shingle-charcoal']);
  });

  it('uses the chosen low-slope material', () => {
    expect(materials(house('flat', { roofLowSlopeMaterial: 'roof-gravel' }))).toEqual(['roof-gravel']);
  });

  it('lists low-slope roofing without shingle underlayment', () => {
    const flat = codes(house('flat'));
    expect(flat).toContain('roofing-low-slope-sq');
    expect(flat).not.toContain('roofing-sq');
    expect(flat).not.toContain('roof-underlayment-sq');
    const hip = codes(house('hip'));
    expect(hip).toContain('roofing-sq');
    expect(hip).toContain('roof-underlayment-sq');
    expect(hip).not.toContain('roofing-low-slope-sq');
  });
});
