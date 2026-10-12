// Room Specification > Structure: the panel's fields and what they edit,
// sunken / step-up room floors in 3D, and the section diagram.

import * as THREE from 'three';
import { describe, expect, it } from 'vitest';
import type { App } from '../../core/app';
import { addWall, emptyPlan, type PlanData } from '../../core/model';
import type { Build3DContext, Field, MeshMeta, PropSection, WalkSurface } from '../../core/registry';
import '../walls/index';
import '../rooms/index';
import './index';
import { editStructure, structureSections } from './props';
import { resolveCeiling } from './resolve';
import { buildFloorSteps, roomFloorContext, shiftFloorPrism } from './room-floor';
import { sectionDiagram } from './section-diagram';
import { sanitizePlanCeilings } from './spec';
import { fakeApp, fakeCtx } from './test-kit';

/** A 20' x 10' room on Floor 1 over a foundation level, 6" walls, 8' plates. */
function plan(withBelow = false): PlanData {
  const d = emptyPlan();
  if (withBelow) d.levels.unshift({ id: 'L0', name: 'Foundation', height: 30, floorThickness: 4, kind: 'basement', elevation: -42 });
  const P = (x: number, y: number) => ({ x, y });
  const pts = [P(0, 0), P(240, 0), P(240, 120), P(0, 120)];
  for (let i = 0; i < pts.length; i++) addWall(d, 'L1', pts[i], pts[(i + 1) % pts.length], 6, 96);
  return d;
}

const room = (app: App) => app.store.rooms('L1')[0];

function field(sections: PropSection[], label: string): Field {
  for (const s of sections) for (const f of s.fields) if ('label' in f && f.label === label) return f;
  throw new Error(`no field ${label}`);
}

describe('Room Specification > Structure', () => {
  it('shows absolute and relative heights, and edits them', () => {
    const app = fakeApp(plan());
    const secs = structureSections(app, room(app).id)!;
    expect(secs.map((s) => s.title)).toEqual(['Absolute Elevations', 'Relative Heights', 'Ceiling', 'Floor', 'Section']);
    expect(secs.every((s) => s.panel === 'Structure')).toBe(true);
    expect((field(secs, 'Ceiling') as { value: number }).value).toBe(96);
    expect((field(secs, 'Floor') as { value: number }).value).toBe(0);
    // R: subfloor (3/4" below the finished floor) to the ceiling framing; F: finished floor to finished ceiling.
    expect((field(secs, 'Rough Ceiling (R)') as { value: number }).value).toBeCloseTo(96.75);
    expect((field(secs, 'Finished Ceiling (F)') as { value: number }).value).toBeCloseTo(95.5);
    // Setting the finished ceiling sets the ceiling height (walls follow).
    (field(secs, 'Finished Ceiling (F)') as { set(v: number): void }).set(107.5);
    const r = resolveCeiling(app, room(app));
    expect(r.base).toBeCloseTo(108);
    expect(app.store.data.walls.every((w) => w.height === 108)).toBe(true);
    // A sunken floor: the absolute Floor field.
    (field(structureSections(app, room(app).id)!, 'Floor') as { set(v: number): void }).set(-7);
    expect(room(app).tag?.structure?.floorOffset).toBe(-7);
    const after = structureSections(app, room(app).id)!;
    expect((field(after, 'Finished Ceiling (F)') as { value: number }).value).toBeCloseTo(114.5);
    expect((field(after, 'Ceiling') as { value: number }).value).toBeCloseTo(108);
    // Undo restores the floor (one step per edit).
    app.store.undo();
    expect(room(app).tag?.structure).toBeUndefined();
  });

  it('Flat Ceiling Over This Room switches to a roof-following cathedral and back', () => {
    const app = fakeApp(plan());
    const flat = field(structureSections(app, room(app).id)!, 'Flat Ceiling Over This Room') as { value: boolean; set(v: boolean): void };
    expect(flat.value).toBe(true);
    flat.set(false);
    expect(resolveCeiling(app, room(app)).type).toBe('cathedral');
    expect(resolveCeiling(app, room(app)).spec.followRoof).toBe(true);
    const again = field(structureSections(app, room(app).id)!, 'Flat Ceiling Over This Room') as { value: boolean; set(v: boolean): void };
    expect(again.value).toBe(false);
    again.set(true);
    expect(resolveCeiling(app, room(app)).type).toBe('flat');
  });

  it('keeps Roof Over This Room and the finishes only when they differ from the defaults', () => {
    const app = fakeApp(plan());
    const roof = field(structureSections(app, room(app).id)!, 'Roof Over This Room') as { value: boolean; set(v: boolean): void };
    expect(roof.value).toBe(true);
    roof.set(false);
    expect(room(app).tag?.roofOver).toBe(false);
    (field(structureSections(app, room(app).id)!, 'Roof Over This Room') as { set(v: boolean): void }).set(true);
    expect(room(app).tag?.roofOver).toBeUndefined();
    (field(structureSections(app, room(app).id)!, 'Ceiling Finish') as { set(v: number): void }).set(12);
    expect(resolveCeiling(app, room(app)).spec.finish).toBe(12);
    expect((field(structureSections(app, room(app).id)!, 'Default ceiling finish (1/2")') as { value: boolean }).value).toBe(false);
    (field(structureSections(app, room(app).id)!, 'Default ceiling finish (1/2")') as { set(v: boolean): void }).set(true);
    expect(room(app).tag?.ceiling?.finish).toBeUndefined();
    editStructure(app, room(app).id, (st) => (st.floorFinish = 2));
    expect(room(app).tag?.structure?.floorFinish).toBe(2);
    editStructure(app, room(app).id, (st) => delete st.floorFinish);
    expect(room(app).tag?.structure).toBeUndefined();
  });

  it('validates loaded structure settings', () => {
    const d = plan();
    d.roomTags.push({ id: 't1', levelId: 'L1', at: { x: 100, y: 60 }, structure: { floorOffset: -500, floorFinish: Number.NaN }, roofOver: 'yes' as unknown as boolean });
    d.roomTags.push({ id: 't2', levelId: 'L1', at: { x: 10, y: 10 }, structure: { floorOffset: 0 } });
    sanitizePlanCeilings(d);
    expect(d.roomTags[0].structure).toEqual({ floorOffset: -120 });
    expect(d.roomTags[0].roofOver).toBeUndefined();
    expect(d.roomTags[1].structure).toBeUndefined();
  });

  it('draws the cross section with the R and F heights', () => {
    const svg = sectionDiagram({
      type: 'vaulted',
      floorOffset: 0,
      floorFinish: 0.75,
      floorStructure: 11.25,
      ceiling: 96,
      ceilingFinish: 0.5,
      ceilingStructure: 5.5,
      peak: 150,
      above: null,
      below: true,
      rough: `8' 3/4"`,
      finished: `7' 11 1/2"`,
    });
    expect(svg.startsWith('<svg')).toBe(true);
    expect(svg).toContain('>R<');
    expect(svg).toContain('>F<');
    expect(svg).toContain(`8' 3/4"`);
    expect(svg).not.toContain('NaN');
  });
});

describe('sunken and step-up rooms in 3D', () => {
  it('moves the floor layers by the floor offset', () => {
    // Core floor over a floor below: finish elev-3/4..elev, structure elev-12..elev-3/4.
    expect(shiftFloorPrism('finish', -0.75, 0, 0, -7, 0.75)).toEqual([-7.75, -7]);
    expect(shiftFloorPrism('structure', -12, -0.75, 0, -7, 0.75)).toEqual([-19, -7.75]);
    // Raised: the finish block fills the riser, the structure keeps its place.
    expect(shiftFloorPrism('finish', -0.75, 0, 0, 7, 0.75)).toEqual([-0.75, 7]);
    expect(shiftFloorPrism('structure', -12, -0.75, 0, 7, 0.75)).toEqual([-12, -0.75]);
    // A thicker finish eats into the structure.
    expect(shiftFloorPrism('finish', -0.75, 0, 0, 0, 2)).toEqual([-2, 0]);
    expect(shiftFloorPrism('structure', -12, -0.75, 0, 0, 2)).toEqual([-12, -2]);
    // A slab on grade (no floor below) drops whole or fills up.
    expect(shiftFloorPrism('finish', -4, 0, 0, -6, 0.75)).toEqual([-10, -6]);
    expect(shiftFloorPrism('finish', -4, 0, 0, 6, 0.75)).toEqual([-4, 6]);
  });

  it('wraps the floors and objects builders: floors, walk surfaces and objects follow the room', () => {
    const app = fakeApp(plan(true));
    editStructure(app, room(app).id, (st) => (st.floorOffset = -7));
    const r = room(app);
    const prisms: { y0: number; y1: number; surface?: string }[] = [];
    const surfaces: WalkSurface[] = [];
    const added: THREE.Object3D[] = [];
    const base = fakeCtx(app);
    const ctx = {
      ...base,
      prism: (_poly: unknown, y0: number, y1: number, _m: unknown, meta: MeshMeta) => {
        prisms.push({ y0, y1, surface: meta.surface });
        return null;
      },
      addWalkSurface: (s: WalkSurface) => surfaces.push(s),
      add: (o: THREE.Object3D) => added.push(o),
    } as unknown as Build3DContext;
    const wrapped = roomFloorContext(ctx);
    const meta = { layer: 'floors', ref: { type: 'room', id: r.id }, levelId: 'L1' };
    wrapped.prism(r.center, -12, -0.75, new THREE.MeshBasicMaterial(), meta);
    wrapped.prism(r.center, -0.75, 0, new THREE.MeshBasicMaterial(), { ...meta, surface: `${r.id}:floor` });
    wrapped.addWalkSurface({ contains: () => true, heightAt: () => 0 });
    expect(prisms).toEqual([
      { y0: -19, y1: -7.75, surface: undefined },
      { y0: -7.75, y1: -7, surface: `${r.id}:floor` },
    ]);
    expect(surfaces[0].heightAt({ x: 100, y: 60 })).toBe(-7);
    // A library object in the room stands on its floor.
    app.store.commit((d) => d.objects.push({ id: 'o1', levelId: 'L1', catalogId: 'x', x: 100, y: 60, rotation: 0, width: 10, depth: 10, height: 10, elevation: 0 }));
    const g = new THREE.Group();
    g.position.y = 0;
    wrapped.add(g, { layer: 'objects', ref: { type: 'object', id: 'o1' }, levelId: 'L1' });
    expect(added[0].position.y).toBe(-7);
  });

  it('closes the gap under the walls of a room sunk below their bottoms', () => {
    // On a slab (no floor below) the walls start at the floor: a sunken room needs wall faces down to its floor.
    const app = fakeApp(plan());
    editStructure(app, room(app).id, (st) => (st.floorOffset = -7));
    const ctx = fakeCtx(app);
    buildFloorSteps(ctx);
    expect(ctx.meshes.length).toBe(4);
    for (const m of ctx.meshes) {
      m.geometry.computeBoundingBox();
      expect(m.geometry.boundingBox!.min.y).toBeCloseTo(-7);
      expect(m.geometry.boundingBox!.max.y).toBeCloseTo(0);
      expect(m.userData.layer).toBe('walls');
      expect(String(m.userData.surface)).toMatch(/:(left|right)$/);
    }
    // Over a floor below the walls already run down 12": a 7" sink needs nothing.
    const app2 = fakeApp(plan(true));
    editStructure(app2, room(app2).id, (st) => (st.floorOffset = -7));
    const ctx2 = fakeCtx(app2);
    buildFloorSteps(ctx2);
    expect(ctx2.meshes.length).toBe(0);
  });
});
