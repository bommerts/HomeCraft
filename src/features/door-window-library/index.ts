// Door & window library: ~40 door, window and opening styles (hinged and
// French doors, entry doors with sidelights, sliding, pocket, bifold, barn,
// garage and shower doors; hung, casement, awning, hopper, sliding, bay, box,
// bow, garden, arched, round and octagon windows; cased, arched and wrapped
// openings, pass-throughs and niches) with plan symbols and detailed 3D
// models; arches, lites, casing, sills, glass and hardware options; size-code
// labels; the Doors & Windows panel; placement tools; door and window
// schedules with schedule callouts on the plan; Door and Window Defaults
// per type; and estimating.

import './door-window-library.css';
import type { App } from '../../core/app';
import { registerMigration, registerNormalizer, registerWallReverseHook } from '../../core/model';
import {
  registerDrawer,
  registerFeature,
  registerLayer,
  registerMaterial,
  registerOpeningStyle,
  registerPrefsSection,
  registerProps,
  type OpeningFrame,
  type OpeningStyle,
} from '../../core/registry';
import { add, scale, sub, type Vec2 } from '../../core/geometry';
import type { Opening } from '../../core/model';
import type { DrawingBuilder } from '../../core/drawing';
import { hostsOpenings, openingFrame } from '../openings/index';
import { buildOpening3d } from './model3d';
import { drawOpening2d } from './plan2d';
import { extraSections, mainSection } from './props';
import { bayComponents, componentLabel, hasComponents } from './bays';
import { resolve, sideInfo, sidesTie, specFor, type Resolved } from './resolve';
import { scheduleLabelSettings, scheduleMarks, SUM_SIMILAR_PREF, type LabelFormat } from './schedules';
import { STYLE_SPECS, traits, type StyleSpec } from './styles';
import { sanitizeOpening } from './types';
import { defaultsSource, migrateDefaults } from './defaults';
import { autoLabel } from './props';
import './tools';
import './panel';
import './defaults-ui';
import { installSwingHandle } from './edit';
import { mullComponents, relayout, turnMulled } from './mulled';
import type { MullComponent } from './types';

export { sizeCode, windowLabel, archCurve, openingOutline } from './shapes';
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

// Chief's label layers [M p.577, p.614]: shown in the default plan view.
registerLayer({ id: 'door-labels', name: 'Doors, Labels', group: 'Annotation', order: 86 });
registerLayer({ id: 'window-labels', name: 'Windows, Labels', group: 'Annotation', order: 87 });
registerLayer({ id: 'niche-labels', name: 'Wall Niches, Labels', group: 'Annotation', order: 88 });
// Shared with features/furniture (window treatment objects): the same definition, so either may load last.
registerLayer({ id: 'window-treatments', name: 'Windows, Curtains & Blinds', group: 'Interior', order: 26, has3d: true });
registerMaterial({ id: 'shutter-paint', name: 'Painted Shutter', category: 'Paint', color: '#2e3a34', roughness: 0.6 });
registerMaterial({ id: 'fabric-curtain', name: 'Curtain Fabric', category: 'Fabric', color: '#e9e2d4', roughness: 0.95 });
// Chief's Opaque Glass: a solid, slightly reflective dark glass colour.
registerMaterial({ id: 'glass-opaque', name: 'Opaque Glass', category: 'Glass', color: '#46525c', roughness: 0.2, metalness: 0.15 });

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
// Labels ("Doors, Labels" / "Windows, Labels" layers) and schedule callouts

/**
 * Text angle readable from the bottom or the right of the sheet (drafting
 * convention, as Chief): plan angles in [-90°, 90°), so text on a vertical
 * wall reads bottom to top.
 */
export function readableAngle(a: number): number {
  let x = Math.atan2(Math.sin(a), Math.cos(a));
  if (x >= Math.PI / 2 - 1e-6) x -= Math.PI;
  else if (x < -Math.PI / 2 - 1e-6) x += Math.PI;
  return x;
}

/** Label layer of an opening. */
export function labelLayer(o: { kind: string }, family: string): string {
  if (o.kind !== 'window') return 'door-labels';
  return family === 'niche' ? 'niche-labels' : 'window-labels';
}

const LABEL_COLOR = '#2b2a26';

registerDrawer({
  id: 'door-window-labels',
  order: 82,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    let marks: Map<string, string> | null = null;
    const modes = scheduleLabelSettings(app.store.data.settings);
    for (const o of app.store.openingsOn(level.id)) {
      const f = openingFrame(app, o);
      if (!f || !hostsOpenings(f.wall)) continue;
      const spec = specFor(o);
      const side = sideInfo(app, o, f.wall, f.u, f.n);
      // Doors: the side away from the swing; windows: inside.
      const sgn = traits.isDoor(spec.family) && spec.family !== 'garage' ? -side.S : -side.E;
      const extra = traits.projects(spec.family) && sgn === side.E ? resolve(o, spec).bayDepth + 4 : 0;
      const c = add(f.wall.a, scale(f.u, o.offset));
      const angle = readableAngle(Math.atan2(f.u.y, f.u.x));
      const layer = labelLayer(o, spec.family);
      const mode = o.kind === 'window' ? modes.window : modes.door;
      const ref = { type: 'opening', id: o.id };
      const labelOff = f.wall.thickness / 2 + 8 + extra;
      // Bays, boxes and bows: Suppress All Labels, or a label (and callout) per component window.
      if (hasComponents(spec.family)) {
        const r = resolve(o, spec);
        if (r.bayLabel === 'none') continue;
        if (r.bayLabel === 'components') {
          if (mode !== 'label') marks ??= scheduleMarks(app);
          drawComponentLabels(d, o, f, side.E, r, mode, marks, layer, ref);
          continue;
        }
      }
      if (mode !== 'callout') {
        const at = add(c, scale(f.n, sgn * labelOff));
        const text = o.labelText?.trim() || autoLabel(o, spec);
        d.with({ layer, ref, pick: 3 }, () => d.text(at, text, { size: 5.5, color: LABEL_COLOR, angle, align: 'center', baseline: 'middle', bg: 'rgba(255,255,255,0.85)' }));
      }
      if (mode === 'label') continue;
      marks ??= scheduleMarks(app);
      const mark = marks.get(o.id);
      if (!mark) continue;
      // Callouts: windows on the exterior side, doors beyond their label (Chief's schedule callout labels).
      const out = o.kind === 'window' ? side.E * (f.wall.thickness / 2 + 12 + (traits.projects(spec.family) ? resolve(o, spec).bayDepth + 4 : 0)) : sgn * (mode === 'callout' ? labelOff + 2 : labelOff + 15);
      const at = add(c, scale(f.n, out));
      d.with({ layer, ref, pick: 3 }, () => drawCallout(d, at, mark, o.kind === 'window' ? 'hexagon' : 'circle'));
    }
  },
});

/**
 * Show Component Labels: each component window's label ("2046 DH") outside
 * its section, along it, and its schedule callout beyond that.
 */
function drawComponentLabels(
  d: DrawingBuilder,
  o: Opening,
  f: OpeningFrame,
  E: 1 | -1,
  r: Resolved,
  mode: LabelFormat,
  marks: Map<string, string> | null,
  layer: string,
  ref: { type: string; id: string },
): void {
  const h = f.wall.thickness / 2;
  const c = add(f.wall.a, scale(f.u, o.offset));
  // Opening-local (x along the wall, y out of the wall's exterior face) to plan.
  const Q = (x: number, y: number): Vec2 => add(add(c, scale(f.u, x)), scale(f.n, E * y));
  for (const k of bayComponents(specFor(o).family, o.width, h, r)) {
    const L = Math.hypot(k.b.x - k.a.x, k.b.y - k.a.y) || 1;
    const ux = (k.b.x - k.a.x) / L;
    const uy = (k.b.y - k.a.y) / L;
    // The section's outward normal (the polyline has the exterior on its left).
    const nx = -uy;
    const ny = ux;
    const mx = (k.a.x + k.b.x) / 2;
    const my = (k.a.y + k.b.y) / 2;
    const dir = sub(Q(ux, uy), Q(0, 0));
    const angle = readableAngle(Math.atan2(dir.y, dir.x));
    let out = 9;
    if (mode !== 'callout') {
      d.with({ layer, ref, pick: 3 }, () => d.text(Q(mx + nx * out, my + ny * out), componentLabel(k, o.height), { size: 5, color: LABEL_COLOR, angle, align: 'center', baseline: 'middle', bg: 'rgba(255,255,255,0.85)' }));
      out += 12;
    }
    const mark = mode === 'label' ? undefined : marks?.get(`${o.id}#${k.i}`);
    if (mark) d.with({ layer, ref, pick: 3 }, () => drawCallout(d, Q(mx + nx * out, my + ny * out), mark, 'hexagon'));
  }
}

/** A schedule callout: the number inside a circle (doors) or hexagon (windows). */
function drawCallout(d: DrawingBuilder, at: Vec2, text: string, shape: 'circle' | 'hexagon'): void {
  const r = Math.max(6.5, 2.4 + text.length * 2.1);
  const style = { fill: '#ffffff', stroke: { color: LABEL_COLOR, width: 0.9 } };
  if (shape === 'circle') d.circle(at, r, style);
  else {
    const pts: Vec2[] = [];
    for (let i = 0; i < 6; i++) pts.push({ x: at.x + r * Math.cos((i * Math.PI) / 3), y: at.y + r * Math.sin((i * Math.PI) / 3) });
    d.polygon(pts, style);
  }
  d.text(at, text, { size: 4.6, color: LABEL_COLOR, align: 'center', baseline: 'middle', bold: true });
}

// ---------------------------------------------------------------------------
// Data: defaults and consistency

registerMigration((d) => {
  migrateDefaults(d);
  for (const o of d.openings) {
    // Chief: a Pass-Through is a window type (it was a doorway-like opening before).
    if (o.style === 'opening-pass-through' && o.kind === 'opening') o.kind = 'window';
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
  for (const o of d.openings) {
    sanitizeOpening(o);
    // Mulled units keep the size of their components (Chief: they can't be resized).
    if (o.mulled) relayout(o);
  }
});
registerWallReverseHook(turnMulled);
// A wall turned around (to merge): a window whose exterior side follows the wall's direction (the rooms either side
// rank alike: sideInfo) keeps it on the same face, Reverse Interior/Exterior toggled; a door's follows its swing,
// which core (and turnMulled, for a unit's components) turned with it.
registerWallReverseHook((d, w) => {
  const list = d.openings.filter((o) => o.wallId === w.id);
  if (!list.length) return;
  const ties = sidesTie(d, w);
  const keep = (x: Opening | MullComponent, offset: number, door: boolean): void => {
    if (door || !ties(offset)) return;
    if (x.reverseSides) delete x.reverseSides;
    else x.reverseSides = true;
  };
  for (const o of list) {
    keep(o, o.offset, traits.isDoor(specFor(o).family));
    if (!o.mulled) continue;
    // The unit's components left to right, as mullComponents lays them out.
    const comps = [...o.mulled.components].sort((a, b) => a.x - b.x);
    mullComponents(o).forEach((c, k) => keep(comps[k], c.offset, traits.isDoor(specFor(c).family)));
  }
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
  init(app: App) {
    // Dynamic defaults follow the live plan.
    defaultsSource.get = () => app.store?.data?.settings?.openingDefaults;
    // The hinged-door swing handle also sets the Swing Angle (after the core's handle provider).
    installSwingHandle();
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
