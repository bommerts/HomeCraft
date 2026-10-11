// Plan data plumbing for dimensions and annotations: defaults (migration),
// consistency (normalizer: drop items on deleted floors, re-resolve
// associative dimension points, drop labels whose target is gone), the
// Dimensioned Plan layer set, and small lookups shared by the modules.

import type { App } from '../../core/app';
import type { PlanData, PlanSettings } from '../../core/model';
import { registerMigration, registerNormalizer, type Field } from '../../core/registry';
import { isMetric, unitSystem } from '../../core/units';
import { buildAnchorWorld, resolveAnchor, type AnchorWorld } from './anchors';
import { DEFAULT_DIM_STYLE, type Annotation, type AnnotationKind, type Dimension, type DimStyle } from './types';

/** A full-width explanatory note in a property panel or tool settings. */
export function hintField(text: string): Field {
  return {
    kind: 'custom',
    render(el) {
      el.classList.add('muted');
      el.style.fontSize = '12px';
      el.style.lineHeight = '1.35';
      el.textContent = text;
    },
  };
}

export function dimStyleOf(s: PlanSettings): DimStyle {
  return { ...DEFAULT_DIM_STYLE, ...(s.dimStyle ?? {}) };
}

export function textSizeDefault(s: PlanSettings): number {
  return s.textDefaults?.size ?? 6;
}

export const findDim = (d: PlanData, id: string): Dimension | undefined => d.dimensions?.find((x) => x.id === id);
export const findAnno = (d: PlanData, id: string): Annotation | undefined => d.annotations?.find((x) => x.id === id);

export function annoOfKind<K extends AnnotationKind>(d: PlanData, id: string, kind: K): Extract<Annotation, { kind: K }> | undefined {
  const a = findAnno(d, id);
  return a && a.kind === kind ? (a as Extract<Annotation, { kind: K }>) : undefined;
}

/** All points of a dimension in anchor order: [a, ...mid, b] (+ c for angular). */
export function dimPoints(dim: Dimension): import('../../core/geometry').Vec2[] {
  const pts = [dim.a, ...(dim.mid ?? []), dim.b];
  if (dim.kind === 'angular' && dim.c) pts.push(dim.c);
  return pts;
}

function setDimPoint(dim: Dimension, i: number, p: { x: number; y: number }): void {
  const n = 2 + (dim.mid?.length ?? 0);
  const q = { x: Math.round(p.x * 1000) / 1000, y: Math.round(p.y * 1000) / 1000 };
  if (i === 0) dim.a = q;
  else if (i === n - 1) dim.b = q;
  else if (i < n - 1 && dim.mid) dim.mid[i - 1] = q;
  else if (i === n && dim.kind === 'angular') dim.c = q;
}

/** Points of a dimension with its anchors resolved against the model (falling back to the stored points). */
export function resolvedPoints(dim: Dimension, world: AnchorWorld | null): import('../../core/geometry').Vec2[] {
  const pts = dimPoints(dim);
  if (!world || !dim.anchors) return pts;
  return pts.map((p, i) => {
    const an = dim.anchors?.[i];
    return (an && resolveAnchor(world, an, p)) || p;
  });
}

/** Rounding step for dimension numbers: the display precision (1/fraction inch or 1 mm). */
export function roundingStep(app: App): number {
  if (isMetric(unitSystem())) return 1 / 25.4;
  const f = Number(app.prefs.get('fraction')) || 8;
  return 1 / f;
}

// ---------------------------------------------------------------------------
// Anchor worlds, cached per store revision for drawing and tools.

let worldCache: { rev: number; map: Map<string, AnchorWorld> } | null = null;

export function anchorWorld(app: App, levelId: string): AnchorWorld {
  const rev = app.store.revision;
  if (!worldCache || worldCache.rev !== rev) worldCache = { rev, map: new Map() };
  let w = worldCache.map.get(levelId);
  if (!w) {
    w = buildAnchorWorld(app.store.data, levelId, app.store.outlines(levelId));
    worldCache.map.set(levelId, w);
  }
  return w;
}

// ---------------------------------------------------------------------------
// Migration and normalization

export const DIMENSIONED_SET = 'dimensioned';

registerMigration((d) => {
  if (!Array.isArray(d.dimensions)) d.dimensions = [];
  if (!Array.isArray(d.annotations)) d.annotations = [];
  d.settings.dimStyle = { ...DEFAULT_DIM_STYLE, ...(d.settings.dimStyle ?? {}) };
  d.settings.textDefaults = { size: 6, ...(d.settings.textDefaults ?? {}) };
  for (const dim of d.dimensions) {
    if (typeof dim.offset !== 'number' || !Number.isFinite(dim.offset)) dim.offset = 0;
    if (!dim.kind) dim.kind = 'aligned';
  }
  // A construction-drawing layer set: dimensions and notes on, room fills and furniture off.
  if (!d.layerSets.some((s) => s.id === DIMENSIONED_SET)) {
    d.layerSets.push({
      id: DIMENSIONED_SET,
      name: 'Dimensioned Plan',
      overrides: {
        dimensions: true,
        'dimensions-auto': true,
        text: true,
        annotations: true,
        cad: true,
        rooms: false,
        objects: false,
      },
    });
  }
});

registerNormalizer((d) => {
  const levels = new Set(d.levels.map((l) => l.id));
  if (d.dimensions?.length) {
    d.dimensions = d.dimensions.filter((x) => levels.has(x.levelId));
    const worlds = new Map<string, AnchorWorld>();
    const world = (levelId: string): AnchorWorld => {
      let w = worlds.get(levelId);
      if (!w) worlds.set(levelId, (w = buildAnchorWorld(d, levelId)));
      return w;
    };
    d.dimensions = d.dimensions.filter((dim) => {
      if (!dim.anchors) return true;
      const w = world(dim.levelId);
      let had = false;
      let live = false;
      dim.anchors = dim.anchors.map((an, i) => {
        if (!an) return null;
        had = true;
        const p = resolveAnchor(w, an, dimPoints(dim)[i]);
        if (!p) return null;
        live = true;
        setDimPoint(dim, i, p);
        return an;
      });
      if (!live) delete dim.anchors;
      // Automatic dimensions disappear with everything they located.
      return !(dim.auto && had && !live);
    });
  }
  if (d.annotations?.length) {
    const walls = new Set(d.walls.map((w) => w.id));
    const openings = new Set(d.openings.map((o) => o.id));
    const objects = new Set(d.objects.map((o) => o.id));
    const tags = new Set(d.roomTags.map((t) => t.id));
    const cad = new Set((d.cadShapes ?? []).map((s) => s.id));
    const dims = new Set((d.dimensions ?? []).map((s) => s.id));
    const exists: Record<string, Set<string>> = { wall: walls, opening: openings, object: objects, cad, dimension: dims };
    d.annotations = d.annotations.filter((a) => {
      if (a.kind !== 'north' && !levels.has(a.levelId)) return false;
      if (a.kind === 'label') {
        const set = exists[a.target.type];
        if (set && !set.has(a.target.id)) return false;
        if (a.target.type === 'room' && !a.target.id.startsWith('auto:') && !tags.has(a.target.id)) return false;
      }
      return true;
    });
  }
});
