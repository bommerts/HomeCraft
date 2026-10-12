// Shared dialog fields for framing settings.

import type { Field } from '../../core/registry';
import { unitSystem } from '../../core/units';

/** An on-centre spacing field: plain inches (16") like Chief in imperial plans, a length in metric ones. */
export function spacingField(label: string, value: number, set: (v: number) => void): Field {
  const sys = unitSystem();
  if (sys === 'ft-in' || sys === 'in') return { kind: 'number', label, value, min: 8, max: 48, step: 0.5, unit: '"', set };
  return { kind: 'length', label, value, min: 8, max: 48, set };
}
