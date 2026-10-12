import { describe, expect, it } from 'vitest';
import { addWall, emptyPlan, moveJoint, PlanStore, samplePlan } from '../../core/model';
import { roofHeightAt, type RoofPlane } from '../../core/shared';
import { analyzeRoof, planeArea } from './analysis';
import { BARREL_SEGMENTS, dormerGeometry, dormerProfile, skylightRect } from './geom';
import './normalize';
import { rebuildNow } from './normalize';
import { roofSettings } from './types';

function loaded(data = samplePlan()): PlanStore {
  const s = new PlanStore();
  s.load(data);
  return s;
}

const kinds = (s: PlanStore): Record<string, number> => {
  const out: Record<string, number> = {};
  for (const l of analyzeRoof((s.data.roofPlanes ?? []).filter((p) => p.auto)).lines) out[l.kind] = (out[l.kind] ?? 0) + 1;
  return out;
};

describe('roof data lifecycle', () => {
  it('gives plans that never had roof planes an automatic roof', () => {
    const s = loaded();
    expect(s.data.settings.autoRoof).toBe(true);
    expect(s.data.roofPlanes).toHaveLength(4);
    expect(roofSettings(s.data.settings).roofPitch).toBe(6);
  });

  it('leaves plans saved with roof planes alone (auto rebuild off unless saved on)', () => {
    const d = samplePlan() as ReturnType<typeof samplePlan> & { roofPlanes?: unknown[] };
    d.roofPlanes = [];
    const s = loaded(d);
    expect(s.data.settings.autoRoof).toBe(false);
    expect(s.data.roofPlanes).toHaveLength(0);
  });

  it('follows the walls when auto rebuild is on, in one undo step', () => {
    const s = loaded();
    const before = Math.max(...s.data.roofPlanes!.flatMap((p) => p.outline.map((q) => roofHeightAt(p, q))));
    // Make the house 4' deeper by moving the front wall down.
    s.commit((d) => {
      for (const w of d.walls) {
        if (w.a.y === 384 && w.b.y === 384) {
          moveJoint(d, w.levelId, { ...w.a }, { x: w.a.x, y: 432 });
          moveJoint(d, w.levelId, { ...w.b }, { x: w.b.x, y: 432 });
        }
      }
    });
    const after = Math.max(...s.data.roofPlanes!.flatMap((p) => p.outline.map((q) => roofHeightAt(p, q))));
    expect(after).toBeCloseTo(before + 12, 3);
    s.undo();
    const undone = Math.max(...s.data.roofPlanes!.flatMap((p) => p.outline.map((q) => roofHeightAt(p, q))));
    expect(undone).toBeCloseTo(before, 3);
  });

  it('rebuilds from wall directives and keeps manual planes', () => {
    const s = loaded();
    s.commit((d) => {
      d.roofPlanes!.push({
        id: 'rp1',
        levelId: 'L1',
        outline: [
          { x: 0, y: 500 },
          { x: 100, y: 500 },
          { x: 100, y: 600 },
          { x: 0, y: 600 },
        ],
        baseA: { x: 0, y: 600 },
        baseB: { x: 100, y: 600 },
        up: { x: 0, y: -1 },
        baseHeight: 100,
        pitch: 4,
        thickness: 9,
        auto: false,
      });
    });
    s.commit((d) => {
      // Gable the two short (32') sides of the sample.
      for (const w of d.walls) if (Math.abs(w.a.x - w.b.x) < 1e-6 && (w.a.x === 0 || w.a.x === 528)) w.roof = { gable: true };
    });
    expect(s.data.roofPlanes!.filter((p) => p.auto)).toHaveLength(2);
    expect(s.data.roofPlanes!.some((p) => p.id === 'rp1')).toBe(true);
    expect(kinds(s)).toEqual({ ridge: 1, rake: 4, eave: 2 });
  });

  it('classifies a hip roof: one ridge, four hips, four eaves', () => {
    expect(kinds(loaded())).toEqual({ eave: 4, hip: 4, ridge: 1 });
  });

  it('cuts skylight and dormer openings and builds dormer roofs', () => {
    const s = loaded();
    const back = s.data.roofPlanes!.find((p) => p.up.y > 0.9)!; // rises toward the middle from the back wall
    s.commit((d) => {
      d.skylights = [{ id: 'sk1', levelId: 'L1', planeId: back.id, center: { x: 120, y: 60 }, width: 24, length: 48 }];
      d.dormers = [{ id: 'dm1', levelId: 'L1', planeId: '', at: { x: 150, y: 330 }, type: 'gable', width: 66, wallHeight: 48, pitch: 8, overhang: 6, windowWidth: 36, windowHeight: 30 }];
    });
    const host = s.data.roofPlanes!.find((p) => p.id === back.id)!;
    expect(host.holes).toHaveLength(1);
    expect(planeArea(host)).toBeLessThan(planeArea(back));
    const dormerPlanes = s.data.roofPlanes!.filter((p) => p.dormerId === 'dm1');
    expect(dormerPlanes).toHaveLength(2);
    const front = s.data.roofPlanes!.find((p) => p.id === s.data.dormers![0].planeId)!;
    expect(front.holes).toHaveLength(1);
    // Skylight rectangle: 24" wide, 48" up the slope (shorter in plan).
    const r = skylightRect(s.data.skylights![0], host);
    const ys = r.map((p) => p.y);
    expect(Math.max(...ys) - Math.min(...ys)).toBeCloseTo(48 / Math.sqrt(1.25), 3);
    // Deleting the dormer removes its planes and opening.
    s.commit((d) => {
      d.dormers = [];
    });
    expect(s.data.roofPlanes!.some((p) => p.dormerId)).toBe(false);
    expect(s.data.roofPlanes!.find((p) => p.id === front.id)!.holes).toBeUndefined();
  });

  it('dormer geometry stands on its roof', () => {
    const s = loaded();
    const front = s.data.roofPlanes!.find((p) => p.up.y < -0.9)!;
    const g = dormerGeometry({ id: 'd', levelId: 'L1', planeId: front.id, at: { x: 150, y: 330 }, type: 'hip', width: 66, wallHeight: 48, pitch: 8, overhang: 6, windowWidth: 36, windowHeight: 30 }, front, roofSettings({}))!;
    expect(g.planes).toHaveLength(3);
    // Mid-slope, a 48" front wall would put the dormer's ridge above the main ridge: the walls come down instead.
    const hostRidge = Math.max(...front.outline.map((q) => roofHeightAt(front, q)));
    expect(g.wallHeight).toBeLessThan(48);
    expect(g.frame.plate - g.frame.H0).toBeCloseTo(g.wallHeight, 6);
    // The dormer's roof meets the main roof along its valleys, below the main ridge.
    for (const p of g.planes) {
      const top = Math.max(...p.outline.map((q) => roofHeightAt({ ...p, id: '', levelId: 'L1' }, q)));
      expect(top).toBeGreaterThan(g.frame.plate);
      expect(top).toBeLessThanOrEqual(hostRidge - 3.9);
    }
    // Near the eave there is room: the dormer keeps its height and pitch.
    const low = dormerGeometry({ id: 'd2', levelId: 'L1', planeId: front.id, at: { x: 240, y: 370 }, type: 'gable', width: 48, wallHeight: 40, pitch: 8, overhang: 6, windowWidth: 30, windowHeight: 24 }, front, roofSettings({}))!;
    expect(low.wallHeight).toBe(40);
    expect(low.pitch).toBe(8);
  });

  it('builds Gambrel and Mansard dormers with a second pitch that meets the first', () => {
    const s = loaded();
    const front = s.data.roofPlanes!.find((p) => p.up.y < -0.9)!;
    const base = { levelId: 'L1', planeId: front.id, at: { x: 240, y: 380 }, width: 60, wallHeight: 30, overhang: 6, windowWidth: 30, windowHeight: 20 };
    const top = (p: Omit<RoofPlane, 'id' | 'levelId'>, q: { x: number; y: number }): number => roofHeightAt({ ...p, id: '', levelId: 'L1' }, q);
    const gam = dormerGeometry({ ...base, id: 'g', type: 'gambrel', pitch: 16, upperPitch: 5, inFromEave: 18 }, front, roofSettings({}))!;
    expect(gam.type).toBe('gambrel');
    expect(gam.planes).toHaveLength(4);
    const steep = gam.planes.filter((p) => Math.abs(p.pitch - gam.pitch) < 1e-9);
    const flat = gam.planes.filter((p) => Math.abs(p.pitch - gam.upperPitch) < 1e-9);
    expect(steep).toHaveLength(2);
    expect(flat).toHaveLength(2);
    expect(gam.upperPitch).toBeLessThan(gam.pitch);
    // Each upper plane starts where its lower plane ends (same height along the break).
    for (const up of flat) {
      const low = steep.find((p) => p.up.x * up.up.x + p.up.y * up.up.y > 0.99)!;
      const onBreak = up.outline.filter((q) => Math.abs((q.x - low.baseA.x) * low.up.x + (q.y - low.baseA.y) * low.up.y - 12) < 0.01);
      expect(onBreak).toHaveLength(2);
      for (const q of onBreak) expect(top(up, q)).toBeCloseTo(top(low, q), 6);
    }
    // The front wall follows both pitches up to the ridge.
    expect(gam.front.length).toBeGreaterThan(5);
    expect(gam.hole.length).toBe(7);
    const man = dormerGeometry({ ...base, id: 'm', type: 'mansard', pitch: 20, upperPitch: 4, inFromEave: 14 }, front, roofSettings({}))!;
    expect(man.type).toBe('mansard');
    expect(man.planes).toHaveLength(6);
    // Hipped: the front wall is level at the plate, like a hip dormer.
    expect(Math.max(...man.front.map((p) => p.y))).toBeCloseTo(man.frame.plate, 6);
  });

  it('builds a Barrel dormer as an arch of planar strips', () => {
    const s = loaded();
    const front = s.data.roofPlanes!.find((p) => p.up.y < -0.9)!;
    const g = dormerGeometry({ id: 'b', levelId: 'L1', planeId: front.id, at: { x: 240, y: 380 }, type: 'barrel', width: 60, wallHeight: 30, pitch: 12, overhang: 6, windowWidth: 30, windowHeight: 20 }, front, roofSettings({}))!;
    expect(g.type).toBe('barrel');
    // The overhang strip plus the arch's strips, on both sides.
    expect(g.planes).toHaveLength(2 * (1 + BARREL_SEGMENTS));
    const left = g.planes.filter((p) => p.up.x * g.frame.a.x + p.up.y * g.frame.a.y > 0.99);
    const pitches = left.map((p) => p.pitch).sort((x, y) => y - x);
    // Steep at the wall, nearly level at the top.
    expect(pitches[0]).toBeCloseTo(g.pitch, 6);
    expect(pitches[pitches.length - 1]).toBeLessThan(2);
    // The arch rises w/2 * tan(pitch angle / 2) above the walls' roof line.
    const prof = dormerProfile('barrel', 30, 6, 12, 12, 30);
    expect(prof.at(-1)!.r).toBeCloseTo(30 * Math.tan(Math.PI / 8), 6);
    expect(g.front.length).toBeGreaterThan(2 * BARREL_SEGMENTS);
  });

  it('survives a save/load round trip unchanged', () => {
    const s = loaded();
    s.commit((d) => {
      d.skylights = [{ id: 'sk1', levelId: 'L1', planeId: '', center: { x: 120, y: 60 }, width: 24, length: 48 }];
    });
    const before = JSON.stringify(s.data);
    const t = new PlanStore();
    t.load(JSON.parse(before));
    expect(JSON.stringify(t.data.roofPlanes)).toEqual(JSON.stringify(s.data.roofPlanes));
    expect(t.data.skylights).toEqual(s.data.skylights);
  });

  it('Rebuild Roof works when auto rebuild is off', () => {
    const d = emptyPlan() as ReturnType<typeof emptyPlan> & { roofPlanes?: unknown[] };
    d.roofPlanes = [];
    for (const [a, b] of [
      [{ x: 0, y: 0 }, { x: 240, y: 0 }],
      [{ x: 240, y: 0 }, { x: 240, y: 240 }],
      [{ x: 240, y: 240 }, { x: 0, y: 240 }],
      [{ x: 0, y: 240 }, { x: 0, y: 0 }],
    ])
      addWall(d, 'L1', a, b, 6, 96);
    const s = loaded(d);
    expect(s.data.roofPlanes).toHaveLength(0);
    s.commit((x) => rebuildNow(x));
    expect(s.data.roofPlanes).toHaveLength(4);
    expect(s.data.settings.autoRoof).toBe(false);
  });
});
