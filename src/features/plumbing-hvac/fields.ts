// Property fields shared by the Pipe/Duct tools (settings for new runs) and
// the properties of a selected run: system, size, shape, material, elevation
// and slope.

import type { Field } from '../../core/registry';
import {
  DRAIN_SLOPES,
  DUCT_KINDS,
  DUCT_SIZES,
  ductShape,
  kindInfo,
  PIPE_KINDS,
  PIPE_MATERIALS,
  PIPE_SIZES,
  pipeMaterial,
  pipeSizeLabel,
  slopeLabel,
  type MepRun,
  type RunElevation,
  type RunKind,
} from './model';

export type RunSpec = Pick<MepRun, 'kind' | 'size' | 'shape' | 'ductWidth' | 'ductHeight' | 'elevation' | 'z' | 'slope' | 'material'>;

export const ELEVATION_OPTIONS: { value: RunElevation; label: string }[] = [
  { value: 'joists', label: 'In floor joists' },
  { value: 'ceiling', label: 'In ceiling' },
  { value: 'custom', label: 'Custom height' },
];

/** Defaults a run takes on when its kind changes (sizes kept unless `resetSize`). */
export function kindChange(spec: RunSpec, kind: RunKind, resetSize: boolean): Partial<RunSpec> {
  const info = kindInfo(kind);
  const patch: Partial<RunSpec> = { kind };
  const wasDuct = kindInfo(spec.kind).family === 'duct';
  const familyChanged = wasDuct !== (info.family === 'duct');
  if (resetSize || familyChanged) {
    patch.size = info.defaultSize;
    patch.elevation = info.defaultElevation;
    if (kind === 'return-duct') {
      patch.shape = 'rect';
      patch.ductWidth = spec.ductWidth ?? 14;
      patch.ductHeight = spec.ductHeight ?? 8;
    } else if (info.family === 'duct') patch.shape = 'round';
  }
  if (kind === 'flex-duct') patch.shape = 'round';
  if (kind === 'drain') patch.slope = spec.slope ?? 0.25;
  else patch.slope = undefined;
  // A material that doesn't suit the new kind falls back to the kind's default.
  if (spec.material && !PIPE_MATERIALS.some((m) => m.id === spec.material && m.kinds.includes(kind))) patch.material = undefined;
  return patch;
}

/** The size/spec fields for a run (or the tool's new-run settings). */
const lengthField = (label: string, value: number, set: (v: number) => void, min?: number): Field => ({ kind: 'length', label, value, min, set });

export function specFields(spec: RunSpec, apply: (patch: Partial<RunSpec>) => void, opts: { resetSizeOnKind: boolean }): Field[] {
  const info = kindInfo(spec.kind);
  const duct = info.family === 'duct';
  const kinds = duct ? DUCT_KINDS : PIPE_KINDS;
  const fields: Field[] = [
    {
      kind: 'select',
      label: duct ? 'Duct type' : 'System',
      value: spec.kind,
      options: kinds.map((k) => ({ value: k, label: kindInfo(k).label })),
      set: (v) => apply(kindChange(spec, v as RunKind, opts.resetSizeOnKind)),
    },
  ];
  if (!duct) {
    const sizes = PIPE_SIZES.includes(spec.size) ? PIPE_SIZES : [...PIPE_SIZES, spec.size].sort((a, b) => a - b);
    fields.push({
      kind: 'select',
      label: 'Size',
      value: String(spec.size),
      options: sizes.map((s) => ({ value: String(s), label: pipeSizeLabel(s) })),
      set: (v) => apply({ size: Number(v) }),
    });
    const mats = PIPE_MATERIALS.filter((m) => m.kinds.includes(spec.kind));
    fields.push({
      kind: 'select',
      label: 'Material',
      value: pipeMaterial(spec).id,
      options: mats.map((m) => ({ value: m.id, label: m.label })),
      set: (v) => apply({ material: v === info.defaultMaterial ? undefined : v }),
    });
  } else {
    const shape = ductShape(spec);
    if (spec.kind !== 'flex-duct') {
      fields.push({
        kind: 'select',
        label: 'Shape',
        value: shape,
        options: [
          { value: 'round', label: 'Round' },
          { value: 'rect', label: 'Rectangular' },
        ],
        set: (v) => apply(v === 'rect' ? { shape: 'rect', ductWidth: spec.ductWidth ?? 14, ductHeight: spec.ductHeight ?? 8 } : { shape: 'round' }),
      });
    }
    if (shape === 'round') {
      const sizes = DUCT_SIZES.includes(spec.size) ? DUCT_SIZES : [...DUCT_SIZES, spec.size].sort((a, b) => a - b);
      fields.push({
        kind: 'select',
        label: 'Diameter',
        value: String(spec.size),
        options: sizes.map((s) => ({ value: String(s), label: `${s}" Ø` })),
        set: (v) => apply({ size: Number(v) }),
      });
    } else {
      fields.push(lengthField('Width', spec.ductWidth ?? 14, (v) => apply({ ductWidth: Math.max(2, v) }), 2));
      fields.push(lengthField('Height', spec.ductHeight ?? 8, (v) => apply({ ductHeight: Math.max(2, v) }), 2));
    }
  }
  fields.push({
    kind: 'select',
    label: 'Elevation',
    value: spec.elevation,
    options: ELEVATION_OPTIONS,
    set: (v) => apply({ elevation: v as RunElevation, z: v === 'custom' ? spec.z ?? (duct ? 84 : 48) : spec.z }),
  });
  if (spec.elevation === 'custom') fields.push(lengthField('Height above floor', spec.z ?? (duct ? 84 : 48), (v) => apply({ z: v }), -240));
  if (spec.kind === 'drain') {
    const slope = spec.slope ?? 0.25;
    const slopes = DRAIN_SLOPES.includes(slope) ? DRAIN_SLOPES : [...DRAIN_SLOPES, slope].sort((a, b) => a - b);
    fields.push({
      kind: 'select',
      label: 'Slope',
      value: String(slope),
      options: slopes.map((s) => ({ value: String(s), label: slopeLabel(s) })),
      set: (v) => apply({ slope: Number(v) }),
    });
  }
  return fields;
}
