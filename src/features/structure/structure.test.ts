import * as THREE from 'three';
import { describe, expect, it } from 'vitest';
import type { App } from '../../core/app';
import { emptyPlan, PlanStore, type PlacedObject, type PlanData } from '../../core/model';
import { catalog, entityTypes, type ModelKit } from '../../core/registry';
import '../walls/index';
import '../rooms/index';
import '../ceilings/index';
import './index';
import { autoBeamLabel, beamLabel, inchText, migrateBeams, nominalFor, sanitizeBeam, type Beam } from './beam-data';
import { beamLines } from './estimate';
import { beamOutline } from './beams';
import { COLUMN_IDS, SOFFIT_IDS } from './columns';

const beam = (over: Partial<Beam> = {}): Beam => ({
  id: 'b1',
  levelId: 'L1',
  a: { x: 0, y: 0 },
  b: { x: 120, y: 0 },
  width: 4.5,
  depth: 9.25,
  plies: 3,
  material: 'wood',
  ...over,
});

function storeWith(d: PlanData): PlanStore {
  const s = new PlanStore();
  s.load(d);
  return s;
}

describe('beam labels', () => {
  it('names built-up lumber beams like a framing plan', () => {
    expect(autoBeamLabel(beam())).toBe('3-2x10 BEAM');
    expect(autoBeamLabel(beam({ plies: 2, width: 3, depth: 11.25 }))).toBe('2-2x12 BEAM');
    expect(autoBeamLabel(beam({ plies: 1, width: 1.5, depth: 7.25 }))).toBe('2x8 BEAM');
    expect(autoBeamLabel(beam({ width: 5.5, depth: 11.875 }))).toBe('5 1/2x11 7/8 BEAM');
    expect(beamLabel(beam({ label: 'GLULAM' }))).toBe('GLULAM');
  });

  it('formats fractions and finds nominal sizes', () => {
    expect(inchText(3.5)).toBe('3 1/2');
    expect(inchText(0.75)).toBe('3/4');
    expect(inchText(12)).toBe('12');
    expect(nominalFor(9.25)).toBe('2x10');
    expect(nominalFor(10)).toBeNull();
  });
});

describe('beam data', () => {
  it('validates loaded beams', () => {
    const ok = sanitizeBeam({ id: 'x', a: { x: 0, y: 0 }, b: { x: 10, y: 0 }, plies: 2.6, material: 'steel', top: 'high' }, new Set(['L1']), 'L1')!;
    expect(ok.plies).toBe(3);
    expect(ok.material).toBe('wood');
    expect(ok.top).toBeUndefined();
    expect(ok.depth).toBe(9.25);
    expect(sanitizeBeam({ id: 'y' }, new Set(['L1']), 'L1')).toBeNull();
    const d = emptyPlan();
    d.beams = [beam(), { nope: true } as unknown as Beam];
    migrateBeams(d);
    expect(d.beams).toHaveLength(1);
  });

  it('is a plan entity: move, rotate, copy/paste, delete, undo', () => {
    const d = emptyPlan();
    d.beams = [beam()];
    const store = storeWith(d);
    const app = { store, levelId: 'L1' } as unknown as App;
    const t = entityTypes.get('beam')!;
    store.commit((x) => t.translate!(x, 'b1', { x: 10, y: 5 }, []));
    expect(store.data.beams![0].a).toEqual({ x: 10, y: 5 });
    store.commit((x) => t.rotate!(x, 'b1', Math.PI / 2, { x: 10, y: 5 }));
    expect(store.data.beams![0].b.x).toBeCloseTo(10);
    expect(store.data.beams![0].b.y).toBeCloseTo(125);
    const clip = JSON.parse(JSON.stringify(t.copy!(app, 'b1')));
    store.commit((x) => t.paste!(x, clip, 'L1', { x: 100, y: 0 }));
    expect(store.data.beams).toHaveLength(2);
    store.commit((x) => t.remove!(x, 'b1'));
    expect(store.data.beams!.map((b) => b.id)).not.toContain('b1');
    store.undo();
    expect(store.data.beams!.map((b) => b.id)).toContain('b1');
    // A deleted floor takes its beams with it.
    store.commit((x) => {
      x.levels.push({ ...x.levels[0], id: 'L2', name: 'Floor 2' });
      x.beams!.push(beam({ id: 'b9', levelId: 'L2' }));
    });
    store.commit((x) => (x.levels = x.levels.filter((l) => l.id !== 'L2')));
    expect(store.data.beams!.some((b) => b.id === 'b9')).toBe(false);
  });

  it('has a rectangular outline of its width', () => {
    const o = beamOutline(beam());
    expect(o).toHaveLength(4);
    const ys = o.map((p) => p.y).sort((a, b) => a - b);
    expect(ys[0]).toBeCloseTo(-2.25);
    expect(ys[3]).toBeCloseTo(2.25);
  });

  it('estimates beams in linear feet by size', () => {
    const lines = beamLines([beam(), beam({ id: 'b2', b: { x: 100, y: 0 } }), beam({ id: 'b3', material: 'drywall', plies: 2, width: 3, depth: 11.25 })]);
    const b310 = lines.find((l) => l.code === 'beam-3-2x10')!;
    expect(b310.qty).toBe(10 + 9);
    expect(b310.unit).toBe('lf');
    expect(lines.find((l) => l.code === 'beam-2-2x12')!.qty).toBe(10);
    expect(lines.find((l) => l.code === 'drywall-beam-wrap')!.qty).toBe(Math.ceil((120 * (3 + 22.5)) / 144));
  });
});

/** A minimal ModelKit for building library models in tests. */
function kit(o: PlacedObject): ModelKit {
  const mat = new THREE.MeshBasicMaterial();
  const tag = (m: THREE.Mesh, slot: string): THREE.Mesh => {
    m.userData.surface = `${o.id}:${slot}`;
    return m;
  };
  return {
    THREE,
    mat: () => mat,
    box: (w, h, d, x, y, z, slot) => {
      const m = tag(new THREE.Mesh(new THREE.BoxGeometry(w, h, d), mat), slot);
      m.position.set(x, y + h / 2, z);
      return m;
    },
    cylinder: (rt, rb, h, x, y, z, slot) => {
      const m = tag(new THREE.Mesh(new THREE.CylinderGeometry(rt, rb, h), mat), slot);
      m.position.set(x, y + h / 2, z);
      return m;
    },
    sphere: (r, x, y, z, slot) => {
      const m = tag(new THREE.Mesh(new THREE.SphereGeometry(r), mat), slot);
      m.position.set(x, y, z);
      return m;
    },
    extrude: (_outline, _depth, _z, slot) => tag(new THREE.Mesh(new THREE.BufferGeometry(), mat), slot),
    lathe: (profile, slot, segments = 32) => tag(new THREE.Mesh(new THREE.LatheGeometry(profile.map((p) => new THREE.Vector2(p.x, p.y)), segments), mat), slot),
    group: (...children) => {
      const g = new THREE.Group();
      for (const c of children) g.add(c);
      return g;
    },
  };
}

describe('columns and soffits', () => {
  it('registers Structure library items', () => {
    expect(COLUMN_IDS).toHaveLength(4);
    expect(SOFFIT_IDS.length).toBeGreaterThan(0);
    for (const id of [...COLUMN_IDS, ...SOFFIT_IDS]) expect(catalog.get(id)!.category).toMatch(/^Structure\/(Columns|Soffits)$/);
  });

  it('builds column models that stand on the floor and reach their height', () => {
    for (const id of COLUMN_IDS) {
      const item = catalog.get(id)!;
      const o: PlacedObject = { id: 'o1', levelId: 'L1', catalogId: id, x: 0, y: 0, rotation: 0, width: item.width, depth: item.depth, height: 108, elevation: 0 };
      const model = item.model(o, kit(o));
      model.updateMatrixWorld(true);
      const box = new THREE.Box3().setFromObject(model);
      expect(box.min.y).toBeCloseTo(0, 3);
      expect(box.max.y).toBeCloseTo(108, 3);
      expect(box.max.x).toBeLessThanOrEqual(item.width / 2 + 1.01);
      let meshes = 0;
      model.traverse((m) => {
        if ((m as THREE.Mesh).isMesh) {
          meshes += 1;
          expect(String(m.userData.surface)).toMatch(/^o1:/);
        }
      });
      expect(meshes).toBeGreaterThan(0);
    }
  });

  it('fits a new column floor to ceiling and a soffit up to the ceiling', () => {
    const d = emptyPlan();
    d.levels[0].height = 109;
    const store = storeWith(d);
    store.commit((x) => {
      x.objects.push({ id: 'c1', levelId: 'L1', catalogId: 'col-tuscan', x: 0, y: 0, rotation: 0, width: 14, depth: 14, height: 96, elevation: 0, props: { autoFit: true } });
      x.objects.push({ id: 's1', levelId: 'L1', catalogId: 'soffit-box', x: 50, y: 0, rotation: 0, width: 36, depth: 14, height: 12, elevation: 84, props: { autoFit: true } });
    });
    const c = store.object('c1')!;
    const s = store.object('s1')!;
    expect(c.height).toBe(109);
    expect(c.props).toBeUndefined();
    expect(s.elevation).toBe(97);
    // Fitting happens once: later edits keep the user's sizes.
    store.commit((x) => (x.objects.find((o) => o.id === 'c1')!.height = 80));
    expect(store.object('c1')!.height).toBe(80);
  });
});
