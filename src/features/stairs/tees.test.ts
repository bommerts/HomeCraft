// Railings that stay whole where another railing or wall tees into them
// (Chief keeps a wall whole at a T): newels, balusters and rails as on the
// railing split at its T's (core/tee-fixtures.ts).

import * as THREE from 'three';
import { describe, expect, it } from 'vitest';
import type { App } from '../../core/app';
import { BuildContext } from '../../core/build3d';
import { createTestEditor } from '../../core/editor-test-env';
import { DrawingBuilder } from '../../core/drawing';
import type { Vec2 } from '../../core/geometry';
import { emptyPlan, type PlanData, type PlanStore } from '../../core/model';
import { tools, wallKinds, type DrawOptions } from '../../core/registry';
import { addSplitWall, bothForms, fixtureApp, ptKey } from '../../core/tee-fixtures';
import { RAILING } from './railing';

const P = (x: number, y: number): Vec2 => ({ x, y });

/**
 * A loft edge: a railing along y = 0 with a railing turning down at its end
 * and one teeing into its middle, plus an interior wall teeing into it from
 * the other side (balusters style, newels at most 48" apart).
 */
function loftPlan(): PlanData {
  const d = emptyPlan();
  const rail = { kind: RAILING, newelSpacing: 48 };
  addSplitWall(d, 'L1', P(0, 0), P(300, 0), 3.5, 36, rail);
  addSplitWall(d, 'L1', P(300, 0), P(300, 120), 3.5, 36, rail);
  addSplitWall(d, 'L1', P(140, 0), P(140, 120), 3.5, 36, rail);
  addSplitWall(d, 'L1', P(220, 0), P(220, -100), 4.5, 96);
  return d;
}

const railings = (s: PlanStore) => s.wallsOn('L1').filter((w) => w.kind === RAILING);

/** Newel squares drawn in the plan, by centre. */
function planNewels(s: PlanStore): string[] {
  const app = fixtureApp(s);
  const d = new DrawingBuilder();
  const kind = wallKinds.get(RAILING)!;
  for (const w of railings(s)) kind.draw2d!(app, d, w, s.outline(w.id)!, { ghost: false, print: false, zoom: 1 } as DrawOptions);
  const out = new Set<string>();
  for (const p of d.prims) {
    if (p.k !== 'poly' || p.pts.length !== 4 || p.stroke?.width !== 0.9) continue;
    out.add(ptKey({ x: p.pts.reduce((t, q) => t + q.x, 0) / 4, y: p.pts.reduce((t, q) => t + q.y, 0) / 4 }));
  }
  return [...out].sort();
}

/** The railings' 3D model: per part (newel, baluster, rail...), its surface area and where it is. */
function model3d(s: PlanStore): Record<string, string> {
  const root = new THREE.Group();
  const ctx = new BuildContext(fixtureApp(s) as App, root);
  const kind = wallKinds.get(RAILING)!;
  for (const w of railings(s)) kind.build3d!(ctx, w, s.outline(w.id)!);
  const parts = new Map<string, { area: number; box: THREE.Box3 }>();
  root.updateMatrixWorld(true);
  root.traverse((o) => {
    const mesh = o as THREE.Mesh;
    if (!mesh.isMesh) return;
    const slot = String(mesh.userData.surface ?? '').split(':')[1];
    const cloned = mesh.geometry.clone().applyMatrix4(mesh.matrixWorld);
    const g = cloned.index ? cloned.toNonIndexed() : cloned;
    const pos = g.getAttribute('position');
    let area = 0;
    const a = new THREE.Vector3();
    const b = new THREE.Vector3();
    const c = new THREE.Vector3();
    for (let i = 0; i < pos.count; i += 3) {
      a.fromBufferAttribute(pos, i);
      b.fromBufferAttribute(pos, i + 1);
      c.fromBufferAttribute(pos, i + 2);
      area += b.clone().sub(a).cross(c.clone().sub(a)).length() / 2;
    }
    g.computeBoundingBox();
    const part = parts.get(slot) ?? { area: 0, box: new THREE.Box3() };
    part.area += area;
    part.box.union(g.boundingBox!);
    parts.set(slot, part);
  });
  const r = (x: number): string => (Math.round(x * 10) / 10).toFixed(1);
  return Object.fromEntries([...parts].map(([k, v]) => [k, `${r(v.area)} ${r(v.box.min.x)},${r(v.box.min.z)} ${r(v.box.max.x)},${r(v.box.max.z)}`]));
}

describe('railings whole at T-junctions', () => {
  it('have the newels of the split railing in plan and in 3D', async () => {
    const { split, whole } = await bothForms(loftPlan);
    expect(railings(whole).length).toBe(railings(split).length - 2);
    const newels = planNewels(split);
    // One at each T: where the railing tees in and where the wall does.
    expect(newels).toContain('140.00,0.00');
    expect(newels).toContain('220.00,0.00');
    expect(planNewels(whole)).toEqual(newels);
    const model = model3d(split);
    expect(Object.keys(model)).toEqual(expect.arrayContaining(['newel', 'baluster', 'rail']));
    expect(model3d(whole)).toEqual(model);
  });
});

describe('the Railing tool', () => {
  it('ends a chain at its start after railings drawn in line merged on the way (Auto Merge Collinear Walls)', async () => {
    const t = await createTestEditor();
    t.setTool('railing');
    const hint = (): string => tools.get('railing')!.hint!(t.app);
    // The second click goes on in line with the first railing: they merge, (0,0) still the chain's start.
    for (const p of [P(0, 0), P(120, 0), P(240, 0), P(240, 120), P(0, 120)]) t.click(p);
    expect(t.walls()).toEqual(['(0,0)-(240,0)', '(240,0)-(240,120)', '(240,120)-(0,120)']);
    expect(hint()).toMatch(/^Click the next point/);
    t.click(P(0, 0));
    expect(hint()).toMatch(/^Click to start/);
    // The next click starts a new railing; nothing is drawn from the start.
    t.click(P(0, -120));
    expect(t.walls()).toHaveLength(4);
  });
});
