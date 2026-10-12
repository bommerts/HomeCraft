// Special Placement: things sitting on tables and fixtures inserted into
// cabinets (land, follow, copy/delete with the cabinet, countertop cut-outs).

import { describe, expect, it } from 'vitest';
import type { App } from '../../core/app';
import { addWall, emptyPlan, PlanStore, type PlacedObject, type PlanData } from '../../core/model';
import { catalog, entityTypes, propsProviders, schedules, type Field, type PropSection } from '../../core/registry';
import '../walls/index';
import '../cabinets/index';
import '../furniture/index';
import './index';
import { computeRuns, runEnv } from '../cabinets/runs';
import { kindById, type CabinetProps } from '../cabinets/spec';
import { buildModel, fixtureDefs, setCutCheck } from './defs';
import { counterIsCut, supportAt, wrapObjectEntity } from './hosting';
import * as THREE from 'three';
import { polygonArea } from '../../core/geometry';

let seq = 0;
function obj(catalogId: string, x: number, y: number, extra: Partial<PlacedObject> = {}): PlacedObject {
  const k = kindById(catalogId);
  const item = catalog.get(catalogId)!;
  seq += 1;
  return {
    id: `o${seq}`,
    levelId: 'L1',
    catalogId,
    x,
    y,
    rotation: 0,
    width: item.width,
    depth: item.depth,
    height: item.height,
    elevation: item.elevation ?? 0,
    props: k ? { ...(k.defaultProps ?? {}) } : item.defaultProps ? JSON.parse(JSON.stringify(item.defaultProps)) : undefined,
    ...extra,
  };
}

/** A store loaded with the given objects (loaded objects keep their elevation). */
function storeWith(objects: PlacedObject[], walls = false): PlanStore {
  const d: PlanData = emptyPlan();
  if (walls) addWall(d, 'L1', { x: -100, y: 0 }, { x: 300, y: 0 }, 6, 96);
  d.objects.push(...objects);
  const store = new PlanStore();
  store.load(d);
  return store;
}

/** Place a library object the way the place tool does (one commit pushing a fresh object). */
function place(store: PlanStore, o: PlacedObject): PlacedObject {
  store.commit((d) => d.objects.push(o));
  return store.object(o.id)!;
}

const appOf = (store: PlanStore): App => ({ store, levelId: 'L1' }) as unknown as App;

describe('Sits on Cabinet or Table', () => {
  it('lands a table lamp on the end table it is dropped on, else keeps the library elevation', () => {
    const table = obj('furn-end-table', 100, 100);
    const store = storeWith([table]);
    const lamp = place(store, obj('furn-table-lamp', 102, 98));
    expect(lamp.elevation).toBeCloseTo(24, 6);
    expect(lamp.host?.id).toBe(table.id);
    const free = place(store, obj('furn-table-lamp', 300, 300));
    expect(free.elevation).toBe(30);
    expect(free.host?.id).toBe('');
  });

  it('lands vases, bowls and books on a dining table, a desk and a base cabinet countertop', () => {
    const dining = obj(catalog.all().find((i) => /^furn-dining-table/.test(i.id))!.id, 0, 0);
    const desk = obj('furn-desk', 200, 0);
    const base = obj('cab-base', 400, 0);
    const store = storeWith([dining, desk, base]);
    // The table top, not the chair backs.
    expect(place(store, obj('furn-vase-flowers', 0, 0)).elevation).toBeCloseTo(30, 6);
    expect(place(store, obj('furn-book-stack', 200, 0)).elevation).toBeCloseTo(30, 6);
    // Countertop: 34 1/2" box + 1 1/2" counter.
    expect(place(store, obj('furn-fruit-bowl', 400, 0)).elevation).toBeCloseTo(36, 6);
  });

  it('follows its table when the table moves or turns, and lands again when moved by itself', () => {
    const table = obj('furn-end-table', 100, 100);
    const coffee = obj('furn-coffee-table', 300, 100);
    const store = storeWith([table, coffee]);
    const lamp = place(store, obj('furn-table-lamp', 104, 100));
    store.commit((d) => {
      const t = d.objects.find((o) => o.id === table.id)!;
      t.x += 50;
      t.y += 10;
    });
    let l = store.object(lamp.id)!;
    expect(l.x).toBeCloseTo(154, 6);
    expect(l.y).toBeCloseTo(110, 6);
    store.commit((d) => (d.objects.find((o) => o.id === table.id)!.rotation = Math.PI / 2));
    l = store.object(lamp.id)!;
    // 4" to the right of the table's center turns to 4" below it.
    expect(l.x).toBeCloseTo(150, 6);
    expect(l.y).toBeCloseTo(114, 6);
    expect(l.rotation).toBeCloseTo(Math.PI / 2, 6);
    // The table grows taller: the lamp stays on it.
    store.commit((d) => (d.objects.find((o) => o.id === table.id)!.height = 28));
    expect(store.object(lamp.id)!.elevation).toBeCloseTo(28, 6);
    // Moved onto the coffee table: lands at 18".
    store.commit((d) => {
      const x = d.objects.find((o) => o.id === lamp.id)!;
      x.x = 300;
      x.y = 100;
    });
    expect(store.object(lamp.id)!.elevation).toBeCloseTo(18, 6);
    expect(store.object(lamp.id)!.host?.id).toBe(coffee.id);
    // Moved off onto the floor: back to the library elevation.
    store.commit((d) => (d.objects.find((o) => o.id === lamp.id)!.x = 600));
    expect(store.object(lamp.id)!.elevation).toBe(30);
    // Undo walks back through it all.
    store.undo();
    expect(store.object(lamp.id)!.elevation).toBeCloseTo(18, 6);
  });

  it('keeps an edited elevation as the offset from the surface', () => {
    const table = obj('furn-end-table', 100, 100);
    const console1 = obj('furn-console-table', 300, 100);
    const store = storeWith([table, console1]);
    const lamp = place(store, obj('furn-table-lamp', 100, 100));
    store.commit((d) => (d.objects.find((o) => o.id === lamp.id)!.elevation = 26));
    expect(store.object(lamp.id)!.host?.dz).toBeCloseTo(2, 6);
    store.commit((d) => (d.objects.find((o) => o.id === lamp.id)!.x = 300));
    expect(store.object(lamp.id)!.elevation).toBeCloseTo(console1.height + 2, 6);
  });

  it('does not sit on chairs, beds or rugs, and keeps plans from before', () => {
    const chair = obj('furn-armchair', 0, 0);
    const store = storeWith([chair, obj('furn-table-lamp', 0, 0, { id: 'old' })]);
    expect(store.object('old')!.elevation).toBe(30);
    expect(supportAt(store.data, store.object('old')!, { x: 0, y: 0 })).toBeNull();
    // A lamp already standing on a table in an old plan is attached to it.
    const t = obj('furn-end-table', 0, 0);
    const s2 = storeWith([t, obj('furn-table-lamp', 0, 0, { id: 'old2', elevation: 24 })]);
    expect(s2.object('old2')!.host?.id).toBe(t.id);
    expect(s2.object('old2')!.elevation).toBe(24);
  });
});

describe('Inserts into Countertop', () => {
  /** Three base cabinets against the wall (inside face y = 3), the middle one a sink base. */
  function kitchen(): { store: PlanStore; left: PlacedObject; mid: PlacedObject; right: PlacedObject } {
    const left = obj('cab-base', 0, 15, { width: 30 });
    const mid = obj('cab-sink-base', 0, 15, { width: 36 });
    const right = obj('cab-base', 0, 15, { width: 30 });
    left.x = 15;
    mid.x = 30 + 18;
    right.x = 66 + 15;
    const store = storeWith([left, mid, right], true);
    return { store, left: store.object(left.id)!, mid: store.object(mid.id)!, right: store.object(right.id)! };
  }

  it('inserts a kitchen sink into the cabinet it is dropped on: centred, rim on the counter, built-in sink off', () => {
    const { store, mid } = kitchen();
    const sink = place(store, obj('fx-sink-kitchen-double-33', 46, 14, { rotation: 0.2 }));
    expect(sink.host?.id).toBe(mid.id);
    expect(sink.x).toBeCloseTo(mid.x, 6);
    // Half the 1" front overhang forward of the box center.
    expect(sink.y).toBeCloseTo(mid.y + 0.5, 6);
    expect(sink.rotation).toBeCloseTo(0, 6);
    // 34 1/2" + 1 1/2" counter, the rim 1/2" above the elevation.
    expect(sink.elevation).toBeCloseTo(35.5, 6);
    expect((store.object(mid.id)!.props as CabinetProps).sink).toBe('none');
  });

  it('moves and turns with its cabinet, also live while dragging, and is drawn above it', () => {
    const { store, mid } = kitchen();
    const sink = place(store, obj('fx-sink-kitchen-single-33', 48, 15));
    // Cabinet moved 34" into the room (any edit: properties, align tools...).
    store.commit((d) => (d.objects.find((o) => o.id === mid.id)!.y += 34));
    let s = store.object(sink.id)!;
    expect(s.y).toBeCloseTo(15 + 34 + 0.5, 6);
    expect(s.host?.id).toBe(mid.id);
    // Drawn after the cabinet.
    const ids = store.data.objects.map((o) => o.id);
    expect(ids.indexOf(sink.id)).toBeGreaterThan(ids.indexOf(mid.id));
    // A taller cabinet raises it.
    store.commit((d) => (d.objects.find((o) => o.id === mid.id)!.height = 36));
    s = store.object(sink.id)!;
    expect(s.elevation).toBeCloseTo(37, 6);
  });

  it('cuts the countertop for it instead of masking the basin', () => {
    const { store, mid } = kitchen();
    const env = (): ReturnType<typeof runEnv> => runEnv(store.data, 'L1');
    // The sink base's own double sink cuts two bowls.
    expect(computeRuns(env()).flatMap((r) => r.shapes.flatMap((sh) => sh.holes))).toHaveLength(2);
    store.commit((d) => ((d.objects.find((o) => o.id === mid.id)!.props as CabinetProps).sink = 'none'));
    const before = computeRuns(env());
    expect(before.flatMap((r) => r.shapes.flatMap((sh) => sh.holes))).toHaveLength(0);
    const sink = place(store, obj('fx-sink-kitchen-double-33', 48, 15));
    const after = computeRuns(env());
    const holes = after.flatMap((r) => r.shapes.flatMap((sh) => sh.holes));
    // One cut-out for the inserted sink, none for the built-in one it replaced.
    expect(holes).toHaveLength(1);
    const h = holes[0];
    const xs = h.map((p) => p.x);
    // 33" sink, cut 1" in under the rim: 31" wide, centred on the cabinet.
    expect(Math.max(...xs) - Math.min(...xs)).toBeCloseTo(31, 1);
    expect((Math.max(...xs) + Math.min(...xs)) / 2).toBeCloseTo(mid.x, 1);
    expect(before).toHaveLength(1);
    expect(after[0].area).toBeCloseTo(before[0].area - polygonArea(h), 3);
    expect(polygonArea(h)).toBeGreaterThan(30 * 19);
    // The model no longer needs the depth mask.
    const def = fixtureDefs.get('fx-sink-kitchen-double-33')!;
    const kit = { mat: () => new THREE.MeshStandardMaterial() };
    const masks = (o: PlacedObject): number => {
      let n = 0;
      buildModel(def, o, kit).traverse((c) => {
        if (c.userData.countertopMask) n += 1;
      });
      return n;
    };
    setCutCheck((o) => counterIsCut(computeRuns(env()), o));
    try {
      expect(masks(store.object(sink.id)!)).toBe(0);
      expect(masks({ ...store.object(sink.id)!, host: undefined })).toBe(1);
      // A sink too wide for its counter is not cut (the hole would run off the edge): it keeps its mask.
      store.commit((d) => (d.objects.find((o) => o.id === mid.id)!.width = 24));
      expect(computeRuns(env()).flatMap((r) => r.shapes.flatMap((sh) => sh.holes))).toHaveLength(0);
      expect(masks(store.object(sink.id)!)).toBe(1);
    } finally {
      setCutCheck(null);
    }
  });

  it('is deleted, copied and pasted with its cabinet', () => {
    const { store, mid } = kitchen();
    wrapObjectEntity();
    const app = appOf(store);
    const t = entityTypes.get('object')!;
    const sink = place(store, obj('fx-sink-kitchen-single-33', 48, 15));
    // Copying the cabinet with the sink selected too copies the sink once.
    const sel = [
      { type: 'object', id: mid.id },
      { type: 'object', id: sink.id },
    ];
    expect(t.copy!(app, sink.id, sel)).toBeNull();
    const data = JSON.parse(JSON.stringify(t.copy!(app, mid.id, sel)));
    let pasted: string | null = null;
    store.commit((d) => (pasted = t.paste!(d, data, 'L1', { x: 0, y: 60 })));
    expect(pasted).toBeTruthy();
    const sinks = store.data.objects.filter((o) => o.catalogId === 'fx-sink-kitchen-single-33');
    expect(sinks).toHaveLength(2);
    const copy = sinks.find((o) => o.id !== sink.id)!;
    expect(copy.host?.id).toBe(pasted);
    expect(copy.y).toBeCloseTo(sink.y + 60, 6);
    expect('__insertedFixtures' in store.object(pasted!)!).toBe(false);
    // The sink follows the cabinet as a follower of a move.
    expect(t.followers!(app, [{ type: 'object', id: mid.id }])).toEqual([{ type: 'object', id: sink.id }]);
    // Deleting the cabinet deletes its sink; other objects stay.
    store.commit((d) => t.remove!(d, mid.id));
    expect(store.object(sink.id)).toBeUndefined();
    expect(store.object(copy.id)).toBeTruthy();
  });

  it('inserts a bath sink into a vanity (turning its built-in sink off) and keeps a vertical offset', () => {
    const vanity = obj('cab-vanity', 50, 15);
    const store = storeWith([vanity], true);
    const sink = place(store, obj('fx-sink-undermount-bath', 50, 15));
    const e0 = sink.elevation;
    const v = store.object(vanity.id)!;
    expect(sink.host?.id).toBe(v.id);
    expect((v.props as CabinetProps).vanitySink).toBe('none');
    expect(sink.elevation).toBeCloseTo(v.elevation + v.height + 1.5 - 0.5, 6);
    // Specification > Special Placement: Vertical Offset 0 = rim on the counter.
    const app = appOf(store);
    const sec = propsProviders.get('fixtures.special-placement')!.sections(app, { type: 'object', id: sink.id }) as PropSection;
    expect(sec.panel).toBe('Options');
    const off = sec.fields.find((f) => f.label === 'Vertical offset') as Extract<Field, { kind: 'length' }>;
    expect(off.value).toBeCloseTo(0, 6);
    off.set(-1);
    expect(store.object(sink.id)!.elevation).toBeCloseTo(e0 - 1, 6);
    // The cabinet moves: the offset is kept.
    store.commit((d) => (d.objects.find((o) => o.id === v.id)!.x += 10));
    expect(store.object(sink.id)!.elevation).toBeCloseTo(e0 - 1, 6);
    expect(store.object(sink.id)!.x).toBeCloseTo(60, 6);
  });

  it('centres a cooktop on an island cabinet box, clear of the seating overhang', () => {
    const island = obj('cab-island', 100, 100);
    const store = storeWith([island]);
    const ck = place(store, obj('fx-cooktop-gas-30', 104, 92));
    const isl = store.object(island.id)!;
    expect(ck.host?.id).toBe(isl.id);
    expect(ck.x).toBeCloseTo(100, 6);
    // Seating (12") at the back: the box's centre is 6" forward, plus half the 1" overhang.
    expect(ck.y).toBeCloseTo(100 + 6 + 0.5, 6);
    expect(ck.elevation).toBeCloseTo(isl.elevation + isl.height + 1.5 - 0.5, 6);
  });

  it('leaves a sink dropped on the floor where it is', () => {
    const store = storeWith([]);
    const sink = place(store, obj('fx-sink-kitchen-single-33', 48, 15));
    expect(sink.elevation).toBe(35.5);
    expect(sink.host?.id).toBe('');
  });
});

describe('fixture schedule', () => {
  it('names the room by its type when it has no name', () => {
    const d = emptyPlan();
    addWall(d, 'L1', { x: 0, y: 0 }, { x: 200, y: 0 }, 6, 96);
    addWall(d, 'L1', { x: 200, y: 0 }, { x: 200, y: 150 }, 6, 96);
    addWall(d, 'L1', { x: 200, y: 150 }, { x: 0, y: 150 }, 6, 96);
    addWall(d, 'L1', { x: 0, y: 150 }, { x: 0, y: 0 }, 6, 96);
    d.roomTags.push({ id: 'k', levelId: 'L1', at: { x: 100, y: 75 }, type: 'kitchen' });
    d.objects.push(obj('fx-dishwasher-24', 100, 15));
    const store = new PlanStore();
    store.load(d);
    const rows = schedules.get('fixtures')!.rows(appOf(store));
    expect(rows[0].room).toBe('Kitchen');
  });
});
