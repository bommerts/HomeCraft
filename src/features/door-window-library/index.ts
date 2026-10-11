// Door & window library: ~40 door, window and opening styles (hinged and
// French doors, entry doors with sidelights, sliding, pocket, bifold, barn,
// garage and shower doors; hung, casement, awning, hopper, sliding, bay, box,
// bow, garden, arched, round and octagon windows; cased, arched and wrapped
// openings, pass-throughs and niches) with plan symbols and detailed 3D
// models; arches, lites, casing, sills, glass and hardware options; size-code
// labels; the Doors & Windows panel; placement tools; door and window
// schedules; and estimating.

import './door-window-library.css';
import type { App } from '../../core/app';
import { registerMigration, registerNormalizer } from '../../core/model';
import {
  registerDrawer,
  registerFeature,
  registerLayer,
  registerMaterial,
  registerOpeningStyle,
  registerPrefsSection,
  registerProps,
  type OpeningStyle,
} from '../../core/registry';
import { add, scale } from '../../core/geometry';
import { hostsOpenings, openingFrame } from '../openings/index';
import { buildOpening3d } from './model3d';
import { drawOpening2d } from './plan2d';
import { extraSections, mainSection } from './props';
import { resolve, sideInfo, specFor } from './resolve';
import { SUM_SIMILAR_PREF } from './schedules';
import { sizeCode } from './shapes';
import { STYLE_SPECS, traits, type StyleSpec } from './styles';
import { sanitizeOpening } from './types';
import './tools';
import './panel';

export { sizeCode, archCurve, openingOutline } from './shapes';
export { STYLE_SPECS } from './styles';

// ---------------------------------------------------------------------------
// Materials used by default that the core doesn't define (the Materials
// feature replaces these with textured versions).

const FALLBACK_MATERIALS = [
  { id: 'door-white', name: 'White Painted Door', category: 'Doors', color: '#f3f1ec', roughness: 0.55 },
  { id: 'glass-frosted', name: 'Frosted Glass', category: 'Glass', color: '#e4edf0', roughness: 0.55, metalness: 0, opacity: 0.72, doubleSided: true },
  { id: 'glass-tinted', name: 'Tinted Glass', category: 'Glass', color: '#56656b', roughness: 0.08, metalness: 0.1, opacity: 0.5, doubleSided: true },
  // Moderate metalness so the colour reads without an environment map.
  { id: 'metal-chrome', name: 'Polished Chrome', category: 'Metal', color: '#e1e4e6', roughness: 0.18, metalness: 0.55 },
  { id: 'metal-stainless', name: 'Stainless Steel', category: 'Metal', color: '#c9cac9', roughness: 0.3, metalness: 0.5 },
  { id: 'metal-black', name: 'Matte Black Metal', category: 'Metal', color: '#2a2a2a', roughness: 0.6, metalness: 0.3 },
  { id: 'metal-bronze', name: 'Oil-Rubbed Bronze', category: 'Metal', color: '#5a4030', roughness: 0.45, metalness: 0.45 },
  { id: 'metal-brass', name: 'Satin Brass', category: 'Metal', color: '#c9a663', roughness: 0.35, metalness: 0.55 },
  { id: 'metal-galvanized', name: 'Galvanized Steel', category: 'Metal', color: '#b4b8ba', roughness: 0.5, metalness: 0.4 },
  { id: 'roof-shingle-charcoal', name: 'Charcoal Shingles', category: 'Roofing', color: '#4b4c4e', roughness: 0.95 },
];
for (const m of FALLBACK_MATERIALS) registerMaterial(m);

// ---------------------------------------------------------------------------
// Layers

registerLayer({ id: 'opening-labels', name: 'Door & Window Labels', group: 'Annotation', order: 86, visible: false });

// ---------------------------------------------------------------------------
// Styles

function toStyle(spec: StyleSpec): OpeningStyle {
  return {
    id: spec.id,
    kind: spec.kind,
    label: spec.label,
    category: spec.category,
    order: spec.order,
    defaults: spec.defaults,
    draw2d: (app, d, o, f) => drawOpening2d(app, d, o, f),
    build3d: (ctx, o, f) => buildOpening3d(ctx, o, f),
  };
}

// New ids register now; the core's own ids (hinged, double-hung, cased-opening) in init so they win.
for (const spec of STYLE_SPECS) if (!spec.core) registerOpeningStyle(toStyle(spec));

// ---------------------------------------------------------------------------
// Size-code labels (layer "Door & Window Labels", hidden by default)

registerDrawer({
  id: 'door-window-labels',
  order: 82,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    for (const o of app.store.openingsOn(level.id)) {
      const f = openingFrame(app, o);
      if (!f || !hostsOpenings(f.wall)) continue;
      const spec = specFor(o);
      const side = sideInfo(app, o, f.wall, f.u, f.n);
      // Doors: the side away from the swing; windows: inside.
      const sgn = traits.isDoor(spec.family) && spec.family !== 'garage' ? -side.S : -side.E;
      const extra = traits.projects(spec.family) && sgn === side.E ? resolve(o, spec).bayDepth + 4 : 0;
      const c = add(f.wall.a, scale(f.u, o.offset));
      const at = add(c, scale(f.n, sgn * (f.wall.thickness / 2 + 8 + extra)));
      let angle = Math.atan2(f.u.y, f.u.x);
      if (angle > Math.PI / 2) angle -= Math.PI;
      if (angle <= -Math.PI / 2) angle += Math.PI;
      const text = o.labelText?.trim() || sizeCode(o.width, o.height);
      d.with({ layer: 'opening-labels', ref: { type: 'opening', id: o.id }, pick: 3 }, () =>
        d.text(at, text, { size: 5.5, color: '#2b2a26', angle, align: 'center', baseline: 'middle', bg: 'rgba(255,255,255,0.85)' }),
      );
    }
  },
});

// ---------------------------------------------------------------------------
// Data: defaults and consistency

registerMigration((d) => {
  for (const o of d.openings) {
    sanitizeOpening(o);
    // The core styles painted casing and jambs as "trim": carry those overrides to the new slots.
    const trim = d.materials[`${o.id}:trim`];
    if (trim) {
      if (!d.materials[`${o.id}:casing`]) d.materials[`${o.id}:casing`] = trim;
      if (o.kind !== 'window' && !d.materials[`${o.id}:frame`]) d.materials[`${o.id}:frame`] = trim;
    }
  }
});

registerNormalizer((d) => {
  for (const o of d.openings) sanitizeOpening(o);
});

// ---------------------------------------------------------------------------
// Preferences

registerPrefsSection({
  id: 'door-window-library',
  title: 'Doors & Windows',
  order: 40,
  fields: (app) => [
    {
      kind: 'checkbox',
      label: 'Schedules: sum similar rows',
      value: app.prefs.get(SUM_SIMILAR_PREF) !== false,
      set: (v) => app.prefs.set(SUM_SIMILAR_PREF, v),
    },
  ],
});

// ---------------------------------------------------------------------------
// Properties

registerProps({
  id: 'door-window-library',
  type: 'opening',
  order: 1,
  sections(app, ref) {
    const o = app.store.opening(ref.id);
    return o ? extraSections(app, o) : null;
  },
});

registerFeature({
  id: 'door-window-library',
  init(_app: App) {
    // Replace the core styles and the core opening properties section (registered in init so they win).
    for (const spec of STYLE_SPECS) if (spec.core) registerOpeningStyle(toStyle(spec));
    registerProps({
      id: 'opening',
      type: 'opening',
      order: 0,
      sections(app, ref) {
        const o = app.store.opening(ref.id);
        return o ? mainSection(app, o) : null;
      },
    });
  },
});
