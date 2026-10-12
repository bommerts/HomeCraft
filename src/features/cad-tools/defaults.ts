// Default Settings > CAD (Chief's CAD Defaults [M p.319]): General CAD
// (layer, line color, weight and style, fill of closed shapes, construction
// lines), Arrows (heads on new lines and their size) and Line Styles (the
// dash patterns). Double-clicking the CAD parent button opens General CAD.

import type { App } from '../../core/app';
import { registerDefaultsSection } from '../../core/registry';
import { hintField } from '../annotations/data';
import { arrowFields, cadLayerField, fillFields, lineStyleFields } from './entity';
import { cadDefaultsOf } from './data';
import { DASH_OPTIONS, DASHES, DEFAULT_CAD, type CadDefaults } from './types';

function set(app: App, fn: (c: CadDefaults) => void): void {
  app.store.commit((d) => {
    const c = cadDefaultsOf(d.settings);
    fn(c);
    d.settings.cadDefaults = c;
  });
}

type Target = Parameters<typeof lineStyleFields>[0];

/** Map the shared style field setters onto the defaults (fill '' = none). */
function bridge(app: App): (fn: (t: Target) => void) => void {
  return (fn) =>
    set(app, (c) => {
      const t: Target = { color: c.color, weight: c.weight, dash: c.dash, fill: c.fill || undefined, arrowStart: c.arrowStart, arrowEnd: c.arrowEnd };
      fn(t);
      c.color = t.color ?? DEFAULT_CAD.color;
      c.weight = t.weight ?? DEFAULT_CAD.weight;
      c.dash = t.dash ?? 'solid';
      c.fill = t.fill ?? '';
      c.arrowStart = t.arrowStart ?? 'none';
      c.arrowEnd = t.arrowEnd ?? 'none';
    });
}

registerDefaultsSection({
  id: 'cad-general',
  title: 'General CAD',
  order: 87,
  path: ['CAD', 'General CAD'],
  keywords: ['cad', 'line', 'layer', 'fill', 'construction'],
  dialogTitle: 'CAD Defaults',
  fields(app) {
    const c = cadDefaultsOf(app.store.data.settings);
    const cur = { color: c.color, weight: c.weight, dash: c.dash, fill: c.fill || undefined };
    return [
      cadLayerField(c.layer, (v) => set(app, (x) => (x.layer = v))),
      ...lineStyleFields(cur, bridge(app)),
      ...fillFields(cur, bridge(app)),
      { kind: 'checkbox', label: 'New Construction Lines Are Infinite', value: c.constructionInfinite, set: (v) => set(app, (x) => (x.constructionInfinite = v)) },
      hintField('Lines, polylines, arcs, boxes, circles, ellipses and splines you draw from now on use these settings.'),
    ];
  },
});

registerDefaultsSection({
  id: 'cad-arrows',
  title: 'Arrows',
  order: 88,
  path: ['CAD', 'Arrows'],
  keywords: ['arrow', 'arrowhead'],
  dialogTitle: 'Arrow Defaults',
  fields(app) {
    const c = cadDefaultsOf(app.store.data.settings);
    return [
      ...arrowFields({ arrowStart: c.arrowStart, arrowEnd: c.arrowEnd }, bridge(app)),
      { kind: 'length', label: 'Arrow Size', value: c.arrowSize, min: 1, max: 96, set: (v) => set(app, (x) => (x.arrowSize = v)) },
      hintField('Arrowheads on the ends of new lines, polylines and arcs. Line With Arrow always ends in an arrow.'),
    ];
  },
});

registerDefaultsSection({
  id: 'cad-line-styles',
  title: 'Line Styles',
  order: 89,
  path: ['CAD', 'Line Styles'],
  keywords: ['dash', 'dashed', 'hidden', 'centerline'],
  fields(app) {
    const c = cadDefaultsOf(app.store.data.settings);
    return [
      { kind: 'select', label: 'Default Line Style', value: c.dash, options: DASH_OPTIONS, set: (v) => set(app, (x) => (x.dash = v as CadDefaults['dash'])) },
      ...DASH_OPTIONS.map((o) => ({ kind: 'info' as const, label: o.label, value: DASHES[o.value] ? `dashes ${DASHES[o.value]!.join(' / ')} px` : 'continuous' })),
    ];
  },
});
