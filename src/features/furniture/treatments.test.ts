// Window treatments: curtains and blinds sized to their window, and library
// treatments dropped on a window becoming its treatment.

import * as THREE from 'three';
import { describe, expect, it } from 'vitest';
import '../../core/materials';
import { addWall, emptyPlan, newId, PlanStore, type Opening, type PlacedObject } from '../../core/model';
import { catalog, propsProviders, type Field, type PropSection } from '../../core/registry';
import type { App } from '../../core/app';
import '../openings/index';
import '../door-window-library/index';
import './index';
import { FOLDS, Model } from './mesh';
import { buildBlinds, buildCurtains, resolveTreatments, treatable, type TreatmentRect, type Treatments } from './treatments';
import { testKit } from './test-helpers';

function built(fn: (m: Model) => void): THREE.Box3 {
  const o = { id: 't', levelId: 'L1', catalogId: 'x', x: 0, y: 0, rotation: 0, width: 1, depth: 1, height: 1, elevation: 0 } as PlacedObject;
  const m = new Model(o, testKit(o));
  fn(m);
  const g = m.build();
  g.updateMatrixWorld(true);
  return new THREE.Box3().setFromObject(g);
}

const WINDOW: TreatmentRect = { W: 36, H: 48, sill: 36, cw: 3.5, door: false };

describe('treatment geometry', () => {
  it('hangs drapery panels from a rod above the casing to just off the floor, past the casing', () => {
    const t = resolveTreatments({ curtains: 'panels' });
    const b = built((m) => buildCurtains(m, WINDOW, t));
    // Rod: 8" past the casing each side (plus finials).
    expect(b.max.x).toBeGreaterThan(36 / 2 + 3.5 + 8);
    expect(b.max.x).toBeLessThan(36 / 2 + 3.5 + 8 + 3);
    // Top 4" above the casing, bottom 1/2" off the floor, in front of the wall.
    expect(b.max.y).toBeCloseTo(36 + 48 + 3.5 + 4, 0);
    expect(b.min.y).toBeCloseTo(0.5, 1);
    expect(b.min.z).toBeGreaterThanOrEqual(-0.01);
    // Taller "above casing" raises the top; a higher floor offset raises the hem.
    const c = built((m) => buildCurtains(m, WINDOW, resolveTreatments({ curtains: 'panels', above: 10, floor: 6 })));
    expect(c.max.y).toBeCloseTo(36 + 48 + 3.5 + 10, 0);
    expect(c.min.y).toBeCloseTo(6, 1);
  });

  it('shades the folds of pleated fabric smoothly but keeps the hem sharp', () => {
    const o = { id: 'f', levelId: 'L1', catalogId: 'x', x: 0, y: 0, rotation: 0, width: 1, depth: 1, height: 1, elevation: 0 } as PlacedObject;
    const pleat = (crease: number): THREE.BufferGeometry => {
      const m = new Model(o, testKit(o));
      const front: [number, number][] = [];
      const back: [number, number][] = [];
      for (let i = 0; i <= 32; i++) {
        const x = i * 0.5;
        const z = 1.5 * Math.sin((x / 4) * Math.PI * 2);
        front.push([x, z + 0.1]);
        back.push([x, z - 0.1]);
      }
      m.prismXZ('fabric', [...front, ...back.reverse()], 0, 40, 0, crease);
      return (m.build().children[0] as THREE.Mesh).geometry;
    };
    // Fold edges: points of the side faces where the faces meeting there are shaded with different normals.
    const sideNormals = (g: THREE.BufferGeometry): { creased: number; vertical: number } => {
      const p = g.getAttribute('position');
      const n = g.getAttribute('normal');
      const at = new Map<string, Set<string>>();
      let vertical = 0;
      for (let i = 0; i < n.count; i++) {
        if (Math.abs(n.getY(i)) > 0.99) {
          vertical++;
          continue;
        }
        const key = `${p.getX(i).toFixed(3)},${p.getY(i).toFixed(3)},${p.getZ(i).toFixed(3)}`;
        const set = at.get(key) ?? new Set<string>();
        set.add(`${n.getX(i).toFixed(3)},${n.getZ(i).toFixed(3)}`);
        at.set(key, set);
      }
      return { creased: [...at.values()].filter((s) => s.size > 1).length, vertical };
    };
    const flat = sideNormals(pleat(0));
    const smooth = sideNormals(pleat(FOLDS));
    expect(flat.creased).toBeGreaterThan(100);
    // At most the corners where a thin end turns back on a steep fold stay crisp.
    expect(smooth.creased).toBeLessThanOrEqual(4);
    // The top and bottom caps keep straight up/down normals.
    expect(smooth.vertical).toBe(flat.vertical);
    expect(smooth.vertical).toBeGreaterThan(0);
  });

  it('mounts blinds inside the window and lets them down by the lowered percentage', () => {
    const full = built((m) => buildBlinds(m, WINDOW, resolveTreatments({ blinds: 'blinds' })));
    expect(full.max.x - full.min.x).toBeLessThanOrEqual(36);
    expect(full.max.y).toBeLessThanOrEqual(36 + 48 + 0.01);
    expect(full.min.y).toBeLessThan(36 + 2);
    // Inside the jamb: behind the wall face.
    expect(full.max.z).toBeLessThan(0.5);
    const half = built((m) => buildBlinds(m, WINDOW, resolveTreatments({ blinds: 'roller', lowered: 50 })));
    expect(half.min.y).toBeGreaterThan(36 + 48 / 2 - 4);
    expect(half.min.y).toBeLessThan(36 + 48 / 2 + 4);
    // Over a patio door they are outside-mounted, covering the casing.
    const door = built((m) => buildBlinds(m, { ...WINDOW, sill: 0, H: 80, door: true }, resolveTreatments({ blinds: 'vertical' })));
    expect(door.max.x - door.min.x).toBeGreaterThan(36 + 2 * 3.5 - 4);
    expect(door.min.z).toBeGreaterThan(0);
  });

  it('builds every curtain and blind style', () => {
    for (const curtains of ['panels', 'panels-closed', 'valance', 'sheers', 'cafe'] as const) {
      expect(built((m) => buildCurtains(m, WINDOW, resolveTreatments({ curtains }))).isEmpty(), curtains).toBe(false);
    }
    for (const blinds of ['mini-blinds', 'blinds', 'vertical', 'roller', 'roman', 'cellular'] as const) {
      for (const lowered of [0, 40, 100]) expect(built((m) => buildBlinds(m, WINDOW, resolveTreatments({ blinds, lowered }))).isEmpty(), blinds).toBe(false);
    }
  });
});

describe('treatments on windows', () => {
  /** A 6" wall along y = 0 (faces at y = ±3) with a 36" window at x = 60. */
  function plan(): { store: PlanStore; win: Opening } {
    const d = emptyPlan();
    addWall(d, 'L1', { x: 0, y: 0 }, { x: 200, y: 0 }, 6, 96);
    const win: Opening = { id: 'win', wallId: d.walls[0].id, kind: 'window', style: 'double-hung', offset: 60, width: 36, height: 48, sill: 36 };
    d.openings.push(win);
    d.openings.push({ id: 'door', wallId: d.walls[0].id, kind: 'door', style: 'hinged', offset: 150, width: 36, height: 80, sill: 0 });
    const store = new PlanStore();
    store.load(d);
    return { store, win: store.opening('win')! };
  }

  /** A library object placed against the wall's +y face (as the place tool does). */
  function libObject(catalogId: string, x: number): PlacedObject {
    const it = catalog.get(catalogId)!;
    return {
      id: newId('obj'),
      levelId: 'L1',
      catalogId,
      x,
      y: 3 + it.depth / 2,
      rotation: 0,
      width: it.width,
      depth: it.depth,
      height: it.height,
      elevation: it.elevation ?? 0,
      props: JSON.parse(JSON.stringify(it.defaultProps ?? {})),
    };
  }

  it('applies library blinds and curtains dropped on a window to the window (one undo step)', () => {
    const { store } = plan();
    store.commit((d) => d.objects.push(libObject('furn-roman-shade', 62)));
    expect(store.data.objects).toHaveLength(0);
    expect(store.opening('win')!.treatments).toEqual({ blinds: 'roman' });
    store.commit((d) => d.objects.push({ ...libObject('furn-curtains', 58), props: { state: 'closed', _attach: true } }));
    expect(store.opening('win')!.treatments).toEqual({ blinds: 'roman', curtains: 'panels-closed' });
    store.undo();
    expect(store.opening('win')!.treatments).toEqual({ blinds: 'roman' });
  });

  it('keeps library treatments placed on a bare wall (or over a solid door) as objects', () => {
    const { store } = plan();
    store.commit((d) => d.objects.push(libObject('furn-blinds', 110), libObject('furn-roller-shade', 150)));
    expect(store.data.objects).toHaveLength(2);
    for (const o of store.data.objects) expect(o.props && '_attach' in o.props).toBe(false);
    expect(store.opening('door')!.treatments).toBeUndefined();
  });

  it('offers a Treatments panel on windows, not on solid doors, and edits it', () => {
    const { store } = plan();
    expect(treatable(store.opening('win')!)).toBe(true);
    expect(treatable(store.opening('door')!)).toBe(false);
    const app = { store } as unknown as App;
    const p = propsProviders.get('furniture.treatments')!;
    expect(p.sections(app, { type: 'opening', id: 'door' })).toBeNull();
    const sec = p.sections(app, { type: 'opening', id: 'win' }) as PropSection;
    expect(sec.panel).toBe('Treatments');
    (sec.fields.find((f) => f.label === 'Curtains') as Extract<Field, { kind: 'select' }>).set('valance');
    expect(store.opening('win')!.treatments).toEqual({ curtains: 'valance' } satisfies Treatments);
    const sec2 = p.sections(app, { type: 'opening', id: 'win' }) as PropSection;
    (sec2.fields.find((f) => f.label === 'Height off floor') as Extract<Field, { kind: 'length' }>).set(2);
    expect(store.opening('win')!.treatments?.floor).toBe(2);
    // Saved with the plan.
    const again = new PlanStore();
    again.load(JSON.parse(JSON.stringify(store.data)));
    expect(again.opening('win')!.treatments).toEqual({ curtains: 'valance', floor: 2 });
    // None of either: the window has no treatments left.
    (sec2.fields.find((f) => f.label === 'Curtains') as Extract<Field, { kind: 'select' }>).set('none');
    expect(store.opening('win')!.treatments).toBeUndefined();
  });
});
