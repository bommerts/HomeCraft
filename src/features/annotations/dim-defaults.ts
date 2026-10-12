// Dimension Defaults (Edit > Default Settings > Dimension > Dimensions;
// CAD > Dimensions > Dimension Defaults; double-click the Dimension parent
// button): Chief's paneled dialog [M p.478–492] with GENERAL, SETUP
// AUTOMATIC, SETUP TEMPORARY, the LOCATE panels, PRIMARY / SECONDARY
// FORMAT, EXTENSIONS, ARROW, TEXT STYLE, LINE STYLE and LAYER. Changes are
// one undo step (OK) or rolled back (Cancel); they apply to every
// dimension that does not override them (Chief's dynamic defaults).

import type { App } from '../../core/app';
import { registerCommand, registerDefaultsSection, type Field } from '../../core/registry';
import { openDefaultsSections } from '../../core/ui/defaults-dialog';
import { dimStyleOf, hintField } from './data';
import { arrowSelect, formatFields, locateFields } from './dimfields';
import { layerField } from './anno-entity';
import { DEFAULT_LOCATE, type DimStyle, type LocateTool } from './types';

interface Panel {
  name: string;
  groups: { title?: string; fields: Field[] }[];
}

function setter(app: App): (fn: (x: DimStyle) => void) => void {
  return (fn) =>
    app.store.commit((d) => {
      const cur = dimStyleOf(d.settings);
      fn(cur);
      d.settings.dimStyle = cur;
    });
}

const LOCATE_PANELS: [LocateTool, string][] = [
  ['manual', 'Locate Manual'],
  ['end', 'Locate End to End'],
  ['centerline', 'Locate Centerline'],
  ['interior', 'Locate Interior'],
  ['autoExterior', 'Locate Auto Exterior'],
  ['autoRoom', 'Locate Auto Room'],
];

const sqft = (sqin: number): number => Math.round((sqin / 144) * 100) / 100;

/** The panels of the Dimension Defaults dialog. */
export function dimDefaultsPanels(app: App): Panel[] {
  const s = dimStyleOf(app.store.data.settings);
  const set = setter(app);
  const panels: Panel[] = [];
  panels.push({
    name: 'General',
    groups: [
      {
        title: 'General',
        fields: [
          { kind: 'length', label: 'Reach', value: s.reach, min: 0, max: 600, set: (v) => set((x) => (x.reach = v)) },
          { kind: 'length', label: 'Baseline Line Separation', value: s.baselineSep, min: 1, max: 240, set: (v) => set((x) => (x.baselineSep = v)) },
        ],
      },
      {
        title: 'Rounded Value Indicators',
        fields: [
          { kind: 'checkbox', label: '+ or - After Number', value: s.roundPlus, set: (v) => set((x) => (x.roundPlus = v)) },
          { kind: 'checkbox', label: '~ Before Number', value: s.roundTilde, set: (v) => set((x) => (x.roundTilde = v)) },
        ],
      },
      {
        title: 'Rounding Method',
        fields: [
          {
            kind: 'select',
            label: 'Rounding',
            value: s.rounding,
            options: [
              { value: 'grid', label: 'Grid Rounding (parts add up to the whole)' },
              { value: 'distance', label: 'Distance Rounding (legacy)' },
            ],
            set: (v) => set((x) => (x.rounding = v as DimStyle['rounding'])),
          },
        ],
      },
      {
        title: 'Dimension Text Position',
        fields: [
          {
            kind: 'select',
            label: 'Position',
            value: s.textPos,
            options: [
              { value: 'centered', label: 'Centered on Dimension Line' },
              { value: 'above', label: 'Above Dimension Line' },
              { value: 'below', label: 'Below Dimension Line' },
            ],
            set: (v) => set((x) => (x.textPos = v as DimStyle['textPos'])),
          },
        ],
      },
      {
        title: 'Leader Line',
        fields: [
          {
            kind: 'select',
            label: 'Leader Style',
            value: s.leader,
            options: [
              { value: 'none', label: 'None' },
              { value: 'straight', label: 'Straight' },
              { value: 'square', label: 'Square Corner' },
            ],
            set: (v) => set((x) => (x.leader = v as DimStyle['leader'])),
          },
          hintField('Leader lines join labels that were moved off a short segment to the segment they describe.'),
        ],
      },
    ],
  });
  panels.push({
    name: 'Setup Automatic',
    groups: [
      {
        title: 'General',
        fields: [
          { kind: 'length', label: 'Line Separation', value: s.separation, min: 6, max: 120, set: (v) => set((x) => (x.separation = v)) },
          { kind: 'length', label: 'First Line Offset', value: s.firstOffset, min: 6, max: 240, set: (v) => set((x) => (x.firstOffset = v)) },
        ],
      },
      {
        title: 'Exterior',
        fields: [
          { kind: 'length', label: 'Reach', value: s.extReach, min: 0, max: 2400, set: (v) => set((x) => (x.extReach = v)) },
          hintField('Exterior walls set back further than this get dimension lines of their own.'),
          { kind: 'number', label: 'Minimum Area', value: sqft(s.minArea), min: 0, max: 100000, step: 1, unit: 'sq ft', set: (v) => set((x) => (x.minArea = v * 144)) },
          { kind: 'checkbox', label: 'Overall Dimension', value: s.overall, set: (v) => set((x) => (x.overall = v)) },
          { kind: 'checkbox', label: 'Inner Dimension', value: s.inner, set: (v) => set((x) => (x.inner = v)) },
          { kind: 'checkbox', label: 'Auto Refresh', value: s.autoRefresh, set: (v) => set((x) => (x.autoRefresh = v)) },
        ],
      },
      {
        title: 'Room',
        fields: [
          { kind: 'number', label: 'Minimum Area', value: sqft(s.roomMinArea), min: 0, max: 100000, step: 1, unit: 'sq ft', set: (v) => set((x) => (x.roomMinArea = v * 144)) },
          {
            kind: 'select',
            label: 'Line Position',
            value: s.roomLinePos,
            options: [
              { value: 'inside', label: 'Inside Room' },
              { value: 'outside', label: 'Outside Room' },
            ],
            set: (v) => set((x) => (x.roomLinePos = v as DimStyle['roomLinePos'])),
          },
          { kind: 'length', label: 'Offset From Walls', value: s.roomOffset, min: 1, max: 120, set: (v) => set((x) => (x.roomOffset = v)) },
          { kind: 'checkbox', label: 'Auto Refresh', value: s.roomAutoRefresh, set: (v) => set((x) => (x.roomAutoRefresh = v)) },
        ],
      },
    ],
  });
  panels.push({
    name: 'Setup Temporary',
    groups: [
      {
        title: 'Options',
        fields: [
          { kind: 'number', label: 'Dimension Row Limit', value: s.tempRowLimit, min: 1, max: 5, step: 1, set: (v) => set((x) => (x.tempRowLimit = Math.max(1, Math.round(v)))) },
          { kind: 'length', label: 'Reach', value: s.tempReach, min: 12, max: 2400, set: (v) => set((x) => (x.tempReach = v)) },
          {
            kind: 'select',
            label: 'Walls',
            value: s.tempWalls,
            options: [
              { value: 'surfaces', label: 'Surfaces' },
              { value: 'centers', label: 'Centers' },
            ],
            set: (v) => set((x) => (x.tempWalls = v as DimStyle['tempWalls'])),
          },
        ],
      },
    ],
  });
  for (const [key, name] of LOCATE_PANELS) {
    const groups = locateFields(s.locate[key], (patch) => set((x) => (x.locate[key] = { ...x.locate[key], ...patch })));
    groups[groups.length - 1].fields.push({ kind: 'button', label: 'Reset to Default', run: () => set((x) => (x.locate[key] = { ...DEFAULT_LOCATE[key] })) });
    panels.push({ name, groups });
  }
  panels.push({ name: 'Primary Format', groups: [{ title: 'Format', fields: formatFields(s.fmt, (patch) => set((x) => (x.fmt = { ...x.fmt, ...patch })), { angular: true }) }] });
  panels.push({
    name: 'Secondary Format',
    groups: [
      {
        title: 'Format',
        fields: [
          { kind: 'checkbox', label: 'Include Second Format', value: s.fmt2.on, set: (v) => set((x) => (x.fmt2 = { ...x.fmt2, on: v })) },
          ...(s.fmt2.on ? formatFields(s.fmt2, (patch) => set((x) => (x.fmt2 = { ...x.fmt2, ...patch }))) : [hintField('A second label (e.g. millimeters) under each primary label.')]),
        ],
      },
    ],
  });
  panels.push({
    name: 'Extensions',
    groups: [
      {
        title: 'Extension Length',
        fields: [
          { kind: 'length', label: 'Length Away From Marked Object', value: s.extOver, min: 0, max: 24, set: (v) => set((x) => (x.extOver = v)) },
          {
            kind: 'select',
            label: 'Length Towards Marked Object',
            value: s.extMode,
            options: [
              { value: 'gap', label: 'Gap From Marked Object' },
              { value: 'toward', label: 'Fixed Length Towards Marked Object' },
            ],
            set: (v) => set((x) => (x.extMode = v as DimStyle['extMode'])),
          },
          s.extMode === 'toward'
            ? { kind: 'length', label: 'Length Towards Marked Object', value: s.extToward, min: 0, max: 240, set: (v) => set((x) => (x.extToward = v)) }
            : { kind: 'length', label: 'Gap From Marked Object', value: s.extGap, min: 0, max: 24, set: (v) => set((x) => (x.extGap = v)) },
        ],
      },
      {
        title: 'Centerline',
        fields: [
          { kind: 'checkbox', label: 'Auto Mark Centerlines', value: s.autoCenter, set: (v) => set((x) => (x.autoCenter = v)) },
          { kind: 'checkbox', label: 'Same Angle as Dimension', value: s.centerSameAngle, set: (v) => set((x) => (x.centerSameAngle = v)) },
          { kind: 'length', label: 'Offset From Extension', value: s.centerOffset, min: 0, max: 24, set: (v) => set((x) => (x.centerOffset = v)) },
        ],
      },
    ],
  });
  panels.push({
    name: 'Arrow',
    groups: [
      {
        title: 'Arrowhead',
        fields: [
          arrowSelect(s.arrow, (v) => set((x) => (x.arrow = v as DimStyle['arrow']))),
          { kind: 'checkbox', label: 'Size From Number Height', value: !(s.arrowSize > 0), set: (v) => set((x) => (x.arrowSize = v ? 0 : x.arrow === 'tick' ? x.textSize : x.textSize * 0.75)) },
          ...(s.arrowSize > 0 ? [{ kind: 'length', label: 'Arrow Size', value: s.arrowSize, min: 0.5, max: 96, set: (v: number) => set((x) => (x.arrowSize = v)) } as Field] : []),
        ],
      },
    ],
  });
  panels.push({
    name: 'Text Style',
    groups: [
      {
        title: 'Text Style',
        fields: [
          { kind: 'length', label: 'Character Height', value: s.textSize, min: 1, max: 48, set: (v) => set((x) => (x.textSize = v)) },
          { kind: 'checkbox', label: 'Bold', value: s.textBold, set: (v) => set((x) => (x.textBold = v)) },
          { kind: 'checkbox', label: 'Italic', value: s.textItalic, set: (v) => set((x) => (x.textItalic = v)) },
          { kind: 'checkbox', label: 'Text Color Same as Line', value: !s.textColor, set: (v) => set((x) => (x.textColor = v ? '' : x.color)) },
          ...(s.textColor ? [{ kind: 'color', label: 'Text Color', value: s.textColor, set: (v: string) => set((x) => (x.textColor = v)) } as Field] : []),
          { kind: 'checkbox', label: 'Fill Labels With Background Color', value: s.textFill, set: (v) => set((x) => (x.textFill = v)) },
        ],
      },
    ],
  });
  panels.push({
    name: 'Line Style',
    groups: [
      {
        title: 'Line Style',
        fields: [
          { kind: 'color', label: 'Line Color', value: s.color, set: (v) => set((x) => (x.color = v)) },
          { kind: 'number', label: 'Line Weight', value: s.weight, min: 0.25, max: 6, step: 0.25, unit: 'px', set: (v) => set((x) => (x.weight = v)) },
        ],
      },
    ],
  });
  panels.push({ name: 'Layer', groups: [{ title: 'Layer', fields: [layerField(s.layer, (v) => set((x) => (x.layer = v))), hintField('Automatic dimensions go on the Auto Dimensions layer.')] }] });
  return panels;
}

registerDefaultsSection({
  id: 'dimensions',
  title: 'Dimensions',
  order: 80,
  keywords: ['reach', 'locate', 'format', 'extension', 'arrow', 'auto refresh', 'temporary'],
  // The single-panel form (Object Properties tool settings, older dialogs): the main settings.
  fields: (app) => dimDefaultsPanels(app).flatMap((p) => (p.name === 'General' || p.name === 'Text Style' || p.name === 'Arrow' ? p.groups.flatMap((g) => g.fields) : [])),
  panels: (app) => dimDefaultsPanels(app),
  dialogTitle: 'Dimension Defaults',
});

registerCommand({
  id: 'annotate.dimDefaults',
  label: 'Dimension Defaults…',
  menu: 'Annotate/Dimensions',
  order: 31,
  description: 'Default settings of dimensions: what they locate, formats, extensions, arrows, text and automatic dimensions.',
  run: (app) => openDefaultsSections(app, ['dimensions'], { dimensions: 'Dimension' }),
});
