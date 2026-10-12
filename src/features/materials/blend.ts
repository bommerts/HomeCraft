// Blend Colors With Materials [M p.1104, p.1112]: painting a solid colour
// onto a textured or patterned surface keeps the texture and blends the
// colour into it. The result is a new plan material named
// "<textured material>--PAINTED: <colour>", reused when the same pair is
// painted again, so it can be edited in Plan Materials or added to the
// library like any other.

import type { PlanData, PlanStore } from '../../core/model';
import { materialDefs } from '../../core/registry';
import { draftFrom, putCustom, type CustomMaterial } from './custom';
import { currentMaterial, resolveKey, type SurfaceIndex } from './painter-core';

export const PAINTED = '--PAINTED: ';

/** A material without a texture (a paint colour): the only kind that blends. */
export function isSolidColor(id: string | null | undefined): boolean {
  if (!id) return false;
  const def = materialDefs.get(id);
  return !!def && !def.texture;
}

/** The textured material a blended one was made from (blends of blends go back to the original). */
function blendBase(plan: PlanData, id: string): string {
  const cm = plan.customMaterials?.find((m) => m.id === id);
  if (cm && cm.basedOn && cm.name.includes(PAINTED)) return cm.basedOn;
  return id;
}

/** Find or make (inside a commit) the blend of `textured` with the colour of `paint`. */
export function blendedMaterial(plan: PlanData, textured: string, paint: string): string | null {
  const base = blendBase(plan, textured);
  const tex = materialDefs.get(base);
  const color = materialDefs.get(paint);
  if (!tex?.texture || !color) return null;
  const name = `${tex.name.split(PAINTED)[0]}${PAINTED}${color.name}`;
  const tint = color.color.toLowerCase();
  const found = plan.customMaterials?.find((m) => m.basedOn === base && m.name === name && (m.tint ?? '').toLowerCase() === tint);
  if (found) return found.id;
  const cm: CustomMaterial = { ...draftFrom(tex), name, tint, basedOn: base, category: 'Blended' };
  putCustom(plan, cm);
  return cm.id;
}

/**
 * Paint `keys` with a solid colour, blending it into the surfaces that show
 * a texture (one undo step). Returns how many surfaces changed.
 */
export function paintBlended(store: PlanStore, index: SurfaceIndex, keys: string[], paint: string): number {
  if (!keys.length) return 0;
  const plan = store.data;
  // Which material each surface ends up with.
  const target = new Map<string, string>();
  for (const k of keys) target.set(k, currentMaterial(index, plan, k) ?? '');
  let changed = 0;
  store.commit((d) => {
    const tags = new Map<string, string>();
    const made = new Map<string, string | null>();
    for (const k of keys) {
      const shown = target.get(k) ?? '';
      const def = shown ? materialDefs.get(shown) : undefined;
      let to = paint;
      if (def?.texture) {
        if (!made.has(shown)) made.set(shown, blendedMaterial(d, shown, paint));
        to = made.get(shown) ?? paint;
      }
      const key = resolveKey(store, d, k, tags);
      if (!key || d.materials[key] === to) continue;
      d.materials[key] = to;
      changed++;
    }
  });
  return changed;
}
