// Material slots of stairs and railings, their default material ids, and
// simple fallbacks for the non-core ids (the Materials feature replaces them
// with textured versions).

import { registerMaterial } from '../../core/registry';
import type { RailStyle, Stair } from './model';

registerMaterial({ id: 'wood-oak', name: 'Oak', category: 'Wood', color: '#b8885a', roughness: 0.6 });
registerMaterial({ id: 'metal-black', name: 'Black Metal', category: 'Metal', color: '#262626', roughness: 0.45, metalness: 0.6 });
registerMaterial({ id: 'metal-stainless', name: 'Stainless Steel', category: 'Metal', color: '#c9ccce', roughness: 0.25, metalness: 0.9 });

export type StairSlot = 'tread' | 'riser' | 'stringer' | 'runner' | 'rail' | 'baluster' | 'newel' | 'panel';

export const SLOT_LABELS: Record<StairSlot, string> = {
  tread: 'Treads',
  riser: 'Risers',
  stringer: 'Stringers / skirts',
  runner: 'Runner',
  rail: 'Handrail',
  baluster: 'Balusters',
  newel: 'Newel posts',
  panel: 'Panels / half-wall',
};

/** Default material of a stair's slot. */
export function stairMaterial(s: Pick<Stair, 'type' | 'railStyle'>, slot: StairSlot): string {
  const ramp = s.type === 'ramp';
  const spiral = s.type === 'spiral';
  switch (slot) {
    case 'tread':
      return ramp ? 'concrete' : 'wood-oak';
    case 'riser':
      return 'trim-white';
    case 'runner':
      return 'carpet-gray';
    case 'stringer':
      return ramp ? 'concrete' : 'trim-white';
    case 'rail':
      return 'wood-oak';
    case 'baluster':
      return spiral ? 'metal-black' : s.railStyle === 'cable' ? 'metal-stainless' : 'trim-white';
    case 'newel':
      return spiral ? 'metal-black' : 'trim-white';
    case 'panel':
      return s.railStyle === 'glass' ? 'glass-clear' : 'paint-white';
  }
}

/** Default material of a railing wall's slot. */
export function railingMaterial(style: RailStyle | undefined, slot: StairSlot): string {
  return stairMaterial({ type: 'straight', railStyle: style }, slot);
}

/** Slots shown in a stair's property panel. */
export function stairSlots(s: Pick<Stair, 'type' | 'railStyle' | 'openRisers' | 'runnerWidth'>): StairSlot[] {
  if (s.type === 'ramp') return ['tread', 'stringer', 'rail', 'baluster', 'newel'];
  if (s.type === 'landing') return ['tread', 'riser', 'rail', 'baluster', 'newel'];
  const out: StairSlot[] = ['tread'];
  if (!s.openRisers) out.push('riser');
  if (s.type !== 'spiral') out.push('stringer');
  if (!s.openRisers && (s.runnerWidth ?? 0) > 0) out.push('runner');
  out.push('rail', 'newel');
  if (s.railStyle === 'solid' || s.railStyle === 'glass') out.push('panel');
  else if (s.railStyle !== 'open' && s.railStyle !== 'middle') out.push('baluster');
  return out;
}

/** Slots shown for a railing wall. */
export function railingSlots(style: RailStyle | undefined): StairSlot[] {
  if (style === 'solid') return ['panel', 'rail', 'newel'];
  if (style === 'glass') return ['panel', 'rail', 'newel'];
  if (style === 'open' || style === 'middle') return ['rail', 'newel'];
  return ['rail', 'baluster', 'newel'];
}
