// Dormers: click on a roof plane to add one (hip, gable, shed, gambrel,
// mansard or barrel, Chief's Auto Dormer types but the curved-eave and eyebrow ones). A dormer
// has a front wall with a window, two cheek walls, its own little roof
// (real roof planes in plan.roofPlanes, tagged with dormerId and rebuilt from
// the dormer) and cuts an opening in the plane it sits on.

import type { App } from '../../core/app';
import type { DrawingBuilder } from '../../core/drawing';
import { add, dot, scale, sub, type Vec2 } from '../../core/geometry';
import { newId, type PlanData } from '../../core/model';
import { registerBuilder3D, registerDefaultsSection, registerDrawer, registerEntityType, registerProps, registerTool, type Field, type PropSection } from '../../core/registry';
import { formatLength } from '../../core/units';
import type { RoofPlane } from '../../core/shared';
import { ROOF_LAYER, exteriorMaterialId } from './build3d';
import { dormerGeometry, hostPlaneAt, SECOND_PITCH, WALL_T, type DormerGeom } from './geom';
import { GeoBuilder, at } from './mesh';
import { DORMER_TYPES, pitchField, pitchText, roofSettings, twoPitchDormer, type Dormer, type DormerType } from './types';

const findDormer = (d: PlanData, id: string): Dormer | undefined => (d.dormers ?? []).find((x) => x.id === id);
const hostOf = (d: PlanData, m: Dormer): RoofPlane | null => hostPlaneAt(d.roofPlanes ?? [], m.levelId, m.at, m.planeId);

const TYPE_LABEL: Record<DormerType, string> = { gable: 'Gable', shed: 'Shed', hip: 'Hip', gambrel: 'Gambrel', mansard: 'Mansard', barrel: 'Barrel' };
/** Chief: 8/12 for every type but Shed (3/12); for Gambrel and Mansard it is the lower (eave) pitch, steeper here. */
const DEFAULT_PITCH: Record<DormerType, number> = { gable: 8, shed: 3, hip: 8, gambrel: 16, mansard: 20, barrel: 12 };
const TYPE_OPTIONS = DORMER_TYPES.map((t) => ({ value: t, label: TYPE_LABEL[t] }));
const isType = (v: unknown): v is DormerType => typeof v === 'string' && (DORMER_TYPES as string[]).includes(v);

/** Second Pitch and In from Eave fields for a Gambrel or Mansard dormer (or its defaults). */
function secondPitchFields(type: DormerType, upper: number | undefined, inFrom: number | undefined, deg: boolean, set: (fn: (x: { upperPitch?: number; inFromEave?: number }) => void) => void): Field[] {
  if (!twoPitchDormer(type)) return [];
  const def = SECOND_PITCH[type as 'gambrel' | 'mansard'];
  return [
    pitchField('Second Pitch', upper ?? def.pitch, deg, (v) => set((x) => (x.upperPitch = Math.max(0.5, Math.min(24, v)))), { min: 0.5, max: 24 }),
    { kind: 'length', label: 'In from Eave', value: inFrom ?? def.inFromEave, min: 2, max: 120, set: (v) => set((x) => (x.inFromEave = v)) },
  ];
}

export const DORMER_DEFAULTS = { type: 'gable' as DormerType, width: 66, wallHeight: 48, overhang: 6, windowWidth: 36, windowHeight: 30 };

function geometryOf(d: PlanData, m: Dormer): DormerGeom | null {
  const host = hostOf(d, m);
  return host ? dormerGeometry(m, host, roofSettings(d.settings)) : null;
}

registerEntityType({
  id: 'dormer',
  title: (app, id) => {
    const m = findDormer(app.store.data, id);
    return `${TYPE_LABEL[m?.type ?? 'gable']} ${m?.floating ? 'Floating ' : ''}Dormer`;
  },
  exists: (app, id) => !!findDormer(app.store.data, id),
  levelOf: (app, id) => findDormer(app.store.data, id)?.levelId,
  remove(d, id) {
    d.dormers = (d.dormers ?? []).filter((x) => x.id !== id);
    d.roofPlanes = (d.roofPlanes ?? []).filter((p) => p.dormerId !== id);
  },
  translate(d, id, delta) {
    const m = findDormer(d, id);
    if (m) m.at = add(m.at, delta);
  },
  copy(app, id) {
    const m = findDormer(app.store.data, id);
    return m ? { ...m } : null;
  },
  paste(d, data, levelId, delta) {
    const src = data as Dormer;
    if (!src?.at) return null;
    const id = newId('dm');
    d.dormers = [...(d.dormers ?? []), { ...src, id, levelId, at: add(src.at, delta) }];
    return id;
  },
  // Chief: resize handles on the side walls change the width; the other side stays put.
  handles(app, id) {
    const m = findDormer(app.store.data, id);
    const g = m ? geometryOf(app.store.data, m) : null;
    if (!m || !g) return [];
    const { a, u } = g.frame;
    const w2 = Math.max(12, m.width) / 2;
    const depth = Math.max(...g.cheek.map((p) => p.x));
    return ([1, -1] as const).map((sign) => ({
      p: add(add(m.at, scale(a, sign * w2)), scale(u, Math.min(18, depth / 2))),
      kind: 'edge' as const,
      cursor: 'ew-resize',
      drag: (ap: App) => {
        const cur = findDormer(ap.store.data, id) ?? m;
        const side = scale(a, sign);
        const opposite = add(cur.at, scale(side, -Math.max(12, cur.width) / 2));
        return {
          move(pt: Vec2) {
            const x = findDormer(ap.store.data, id);
            if (!x) return;
            const width = Math.round(Math.max(24, Math.min(360, dot(sub(pt, opposite), side))) * 8) / 8;
            x.width = width;
            x.at = add(opposite, scale(side, width / 2));
          },
        };
      },
    }));
  },
});

registerProps({
  id: 'dormer',
  type: 'dormer',
  order: 0,
  sections(app, ref): PropSection[] | null {
    const m = findDormer(app.store.data, ref.id);
    if (!m) return null;
    const host = hostOf(app.store.data, m);
    const edit = (fn: (x: Dormer) => void): void =>
      app.store.commit((d) => {
        const x = findDormer(d, m.id);
        if (x) fn(x);
      });
    const rs = roofSettings(app.store.data.settings);
    const g = host ? dormerGeometry(m, host, rs) : null;
    const fields: Field[] = [
      {
        kind: 'select',
        label: 'Type',
        value: m.type,
        options: TYPE_OPTIONS,
        set: (v) =>
          edit((x) => {
            if (!isType(v)) return;
            if (x.pitch === DEFAULT_PITCH[x.type]) x.pitch = DEFAULT_PITCH[v];
            x.type = v;
          }),
      },
      { kind: 'length', label: 'Width', value: m.width, min: 24, max: 360, set: (v) => edit((x) => (x.width = v)) },
      { kind: 'length', label: 'Height', value: m.wallHeight, min: 18, max: 144, set: (v) => edit((x) => (x.wallHeight = v)) },
      pitchField(twoPitchDormer(m.type) ? 'Pitch (lower)' : 'Pitch', m.pitch, rs.pitchDegrees, (v) => edit((x) => (x.pitch = Math.max(0.5, Math.min(24, v)))), { min: 0.5, max: 24 }),
      ...secondPitchFields(m.type, m.upperPitch, m.inFromEave, rs.pitchDegrees, (fn) => edit((x) => fn(x))),
      { kind: 'length', label: 'Overhang', value: m.overhang, min: 0, max: 36, set: (v) => edit((x) => (x.overhang = v)) },
      { kind: 'length', label: 'Window width', value: m.windowWidth, min: 0, max: 240, set: (v) => edit((x) => (x.windowWidth = v)) },
      { kind: 'length', label: 'Window height', value: m.windowHeight, min: 0, max: 120, set: (v) => edit((x) => (x.windowHeight = v)) },
      {
        kind: 'material',
        label: 'Walls',
        value: app.store.data.materials[`${m.id}:walls`] ?? null,
        set: (v) => app.store.commit((d) => (v ? (d.materials[`${m.id}:walls`] = v) : delete d.materials[`${m.id}:walls`])),
      },
    ];
    if (!host) fields.push({ kind: 'info', label: 'Roof', value: 'Not on a roof plane — move it onto one' });
    else if (host.pitch < 2) fields.push({ kind: 'info', label: 'Roof', value: 'The roof is too flat for a dormer' });
    else if (m.type === 'shed' && m.pitch >= host.pitch - 1) fields.push({ kind: 'info', label: 'Note', value: 'A shed dormer needs a lower pitch than its roof' });
    else if (g && g.type !== m.type) {
      fields.push({ kind: 'info', label: 'Note', value: `Built as a ${TYPE_LABEL[g.type]} dormer: it is too short for its hips` });
    } else if (g && (g.wallHeight < m.wallHeight - 0.05 || (m.type !== 'shed' && g.pitch < m.pitch - 0.05))) {
      fields.push({
        kind: 'info',
        label: 'Note',
        value: `Built ${formatLength(g.wallHeight)} high at ${pitchText(g.pitch, rs.pitchDegrees)} so its ridge stays below the main ridge`,
      });
    }
    fields.push({ kind: 'button', label: 'Delete dormer', danger: true, run: () => app.editor.deleteSelection() });
    return [{ title: 'Dormer', order: 0, panel: 'General', fields }];
  },
});

// ---------------------------------------------------------------------------
// Plan: front and cheek walls (the dormer's roof lines come from the roof drawer).

const WALL_FILL = '#6d7080';

function drawDormer(d: DrawingBuilder, g: DormerGeom, m: Dormer): void {
  const { toPlan } = g.frame;
  const w2 = Math.max(12, m.width) / 2;
  const rect = (x0: number, y0: number, x1: number, y1: number): Vec2[] => [toPlan(x0, y0), toPlan(x1, y0), toPlan(x1, y1), toPlan(x0, y1)];
  const cheekEnd = Math.max(...g.cheek.map((p) => p.x));
  d.polygon(rect(-w2, 0, w2, WALL_T), { fill: WALL_FILL });
  d.polygon(rect(-w2, 0, -w2 + WALL_T, cheekEnd), { fill: WALL_FILL });
  d.polygon(rect(w2 - WALL_T, 0, w2, cheekEnd), { fill: WALL_FILL });
  if (g.window) {
    const ww = g.window[1].x;
    d.polygon(rect(-ww, 0, ww, WALL_T), { fill: '#ffffff', stroke: { color: '#3d4a63', width: 0.75 } });
    d.line(toPlan(-ww, WALL_T / 2), toPlan(ww, WALL_T / 2), { color: '#3d4a63', width: 0.75 });
  }
}

registerDrawer({
  id: 'dormers',
  order: 62,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    const data = app.store.data;
    for (const m of data.dormers ?? []) {
      if (m.levelId !== level.id) continue;
      const g = geometryOf(data, m);
      d.with({ layer: 'roof', ref: { type: 'dormer', id: m.id }, pick: 2 }, () => {
        if (g) drawDormer(d, g, m);
        else d.circle(m.at, 8, { stroke: { color: '#c0392b', width: 1.5 } });
      });
    }
  },
});

// ---------------------------------------------------------------------------
// 3D: walls and window (the roof planes are built with the other roofs).

registerBuilder3D({
  id: 'dormers',
  order: 42,
  build(ctx) {
    for (const m of ctx.plan.dormers ?? []) {
      const g = geometryOf(ctx.plan, m);
      if (!g) continue;
      const { O, a, u, toPlan } = g.frame;
      const w2 = Math.max(12, m.width) / 2;
      const outside = ctx.mat(`${m.id}:walls`, exteriorMaterialId(ctx, m.levelId));
      const inside = ctx.mat(null, 'paint-white');
      const gb = new GeoBuilder();
      const key = `${m.id}:walls`;
      gb.verticalSolid(outside, key, O, a, u, g.front, g.window ? [g.window] : [], WALL_T, inside);
      gb.verticalSolid(outside, key, toPlan(-w2, 0), u, a, g.cheek, [], WALL_T, inside);
      gb.verticalSolid(outside, key, toPlan(w2, 0), u, scale(a, -1), g.cheek, [], WALL_T, inside);
      if (g.window) {
        const frame = ctx.mat(`${m.id}:frame`, 'window-frame-white');
        const glass = ctx.mat(`${m.id}:glass`, 'glass-clear');
        const trim = ctx.mat(`${m.id}:trim`, 'trim-white');
        const to3 = (x: number, y: number, z: number) => at(add(add(O, scale(a, x)), scale(u, z)), y);
        const [p0, , p2] = g.window;
        const x0 = p0.x;
        const x1 = p2.x;
        const y0 = p0.y;
        const y1 = p2.y;
        const fw = 2;
        // Frame in the wall opening, glass in the middle, casing outside.
        gb.box(frame, `${m.id}:frame`, to3, x0, x0 + fw, y0, y1, 0.5, 3);
        gb.box(frame, `${m.id}:frame`, to3, x1 - fw, x1, y0, y1, 0.5, 3);
        gb.box(frame, `${m.id}:frame`, to3, x0 + fw, x1 - fw, y0, y0 + fw, 0.5, 3);
        gb.box(frame, `${m.id}:frame`, to3, x0 + fw, x1 - fw, y1 - fw, y1, 0.5, 3);
        gb.box(frame, `${m.id}:frame`, to3, x0 + fw, x1 - fw, (y0 + y1) / 2 - 0.75, (y0 + y1) / 2 + 0.75, 0.3, 2.5);
        gb.box(glass, `${m.id}:glass`, to3, x0 + fw, x1 - fw, y0 + fw, y1 - fw, 1.6, 1.85);
        const cw = 3;
        gb.box(trim, `${m.id}:trim`, to3, x0 - cw, x0, y0 - 1, y1 + cw, -0.75, 0);
        gb.box(trim, `${m.id}:trim`, to3, x1, x1 + cw, y0 - 1, y1 + cw, -0.75, 0);
        gb.box(trim, `${m.id}:trim`, to3, x0, x1, y1, y1 + cw, -0.75, 0);
        gb.box(trim, `${m.id}:trim`, to3, x0 - cw - 1, x1 + cw + 1, y0 - 1.5, y0, -1.75, 1);
      }
      const mesh = gb.mesh();
      if (mesh) {
        // The Specification dialog's preview looks at the dormer's front, from a little above and to the side.
        mesh.userData.previewDir = { x: -u.x * 0.9 + a.x * 0.35, y: 0.55, z: -u.y * 0.9 + a.y * 0.35 };
        ctx.add(mesh, { layer: ROOF_LAYER, ref: { type: 'dormer', id: m.id }, levelId: m.levelId });
      }
    }
  },
});

// ---------------------------------------------------------------------------
// Dormer Defaults (Default Settings > Roofs and Custom Ceilings > Dormer) and the tools

export type DormerDefaults = Omit<Dormer, 'id' | 'levelId' | 'planeId' | 'at' | 'floating'>;

/** The plan's dormer defaults: Chief's 8/12 pitch (shed 3/12) and our starting sizes. */
export function dormerDefaults(d: PlanData): DormerDefaults {
  const src = (d.settings.roofDormerDefaults ?? {}) as Partial<DormerDefaults>;
  const num = (v: unknown, def: number, lo: number, hi: number): number => (typeof v === 'number' && Number.isFinite(v) ? Math.max(lo, Math.min(hi, v)) : def);
  const type: DormerType = isType(src.type) ? src.type : 'gable';
  const out: DormerDefaults = {
    type,
    width: num(src.width, DORMER_DEFAULTS.width, 24, 360),
    wallHeight: num(src.wallHeight, DORMER_DEFAULTS.wallHeight, 18, 144),
    pitch: num(src.pitch, DEFAULT_PITCH[type], 0.5, 24),
    overhang: num(src.overhang, DORMER_DEFAULTS.overhang, 0, 36),
    windowWidth: num(src.windowWidth, DORMER_DEFAULTS.windowWidth, 0, 240),
    windowHeight: num(src.windowHeight, DORMER_DEFAULTS.windowHeight, 0, 120),
  };
  if (typeof src.upperPitch === 'number') out.upperPitch = num(src.upperPitch, 5, 0.5, 24);
  if (typeof src.inFromEave === 'number') out.inFromEave = num(src.inFromEave, 18, 2, 120);
  return out;
}

function setDefault(app: App, fn: (x: DormerDefaults) => void): void {
  app.store.commit((d) => {
    const cur = dormerDefaults(d);
    const next = { ...cur };
    fn(next);
    if (next.type !== cur.type && cur.pitch === DEFAULT_PITCH[cur.type]) next.pitch = DEFAULT_PITCH[next.type];
    d.settings.roofDormerDefaults = next;
  });
}

function defaultFields(app: App): Field[] {
  const def = dormerDefaults(app.store.data);
  const deg = roofSettings(app.store.data.settings).pitchDegrees;
  return [
    {
      kind: 'select',
      label: 'Type',
      value: def.type,
      options: TYPE_OPTIONS,
      set: (v) => setDefault(app, (x) => (x.type = isType(v) ? v : x.type)),
    },
    { kind: 'length', label: 'Width', value: def.width, min: 24, max: 360, set: (v) => setDefault(app, (x) => (x.width = v)) },
    { kind: 'length', label: 'Height', value: def.wallHeight, min: 18, max: 144, set: (v) => setDefault(app, (x) => (x.wallHeight = v)) },
    pitchField(twoPitchDormer(def.type) ? 'Pitch (lower)' : 'Pitch', def.pitch, deg, (v) => setDefault(app, (x) => (x.pitch = v)), { min: 0.5, max: 24 }),
    ...secondPitchFields(def.type, def.upperPitch, def.inFromEave, deg, (fn) => setDefault(app, (x) => fn(x))),
    { kind: 'length', label: 'Overhang', value: def.overhang, min: 0, max: 36, set: (v) => setDefault(app, (x) => (x.overhang = v)) },
    { kind: 'length', label: 'Window width', value: def.windowWidth, min: 0, max: 240, set: (v) => setDefault(app, (x) => (x.windowWidth = v)) },
    { kind: 'length', label: 'Window height', value: def.windowHeight, min: 0, max: 120, set: (v) => setDefault(app, (x) => (x.windowHeight = v)) },
  ];
}

registerDefaultsSection({
  id: 'dormers',
  title: 'Dormer',
  order: 36,
  path: ['Roofs and Custom Ceilings', 'Dormer'],
  keywords: ['dormer', 'roof window'],
  fields: (app) => defaultFields(app),
});

const hover = { p: null as Vec2 | null };

function dormerDraft(app: App, p: Vec2, floating: boolean): Dormer | null {
  const host = hostPlaneAt(app.store.data.roofPlanes ?? [], app.levelId, p);
  if (!host) return null;
  const def = dormerDefaults(app.store.data);
  const out: Dormer = { id: '', levelId: app.levelId, planeId: host.id, at: p, ...def };
  if (floating) out.floating = true;
  return out;
}

function dormerTool(floating: boolean): Parameters<typeof registerTool>[0] {
  return {
    id: floating ? 'roof.floatingDormer' : 'dormer',
    label: floating ? 'Auto Floating Dormer' : 'Auto Dormer',
    group: 'roof',
    menu: 'Build/Roof',
    order: floating ? 32.5 : 32,
    description: floating ? 'Click on a roof plane to place a floating dormer: its walls stand on the roof.' : 'Click on a roof plane where the dormer’s front wall should stand.',
    icon: '<svg viewBox="0 0 16 16"><path d="M1 14h14L11.5 5h-7z" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/><path d="M5.5 11.5V8.5L8 6.5l2.5 2v3" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/></svg>',
    hint: () => 'Click on a roof plane where the center of the dormer’s front wall should be. Dormer Defaults set its type and size.',
    deactivate() {
      hover.p = null;
    },
    pointerMove(_app, e) {
      hover.p = e.snap({ joints: false, walls: false }).point;
    },
    pointerDown(app, e) {
      if (e.button !== 0) return;
      const draft = dormerDraft(app, e.snap({ joints: false, walls: false }).point, floating);
      if (!draft) {
        app.ui.toast('Click on a roof plane on this floor to place a dormer.', 'info');
        return;
      }
      const host = hostPlaneAt(app.store.data.roofPlanes ?? [], app.levelId, draft.at);
      if (host && host.pitch < 2) {
        app.ui.toast('That roof is too flat for a dormer.', 'info');
        return;
      }
      const id = newId('dm');
      app.store.commit((d) => {
        d.dormers = [...(d.dormers ?? []), { ...draft, id }];
      });
      app.setTool('select');
      app.select({ type: 'dormer', id });
    },
    overlay(app, d) {
      if (!hover.p) return;
      const draft = dormerDraft(app, hover.p, floating);
      if (!draft) return;
      const host = hostOf(app.store.data, draft);
      const g = host ? dormerGeometry(draft, host, roofSettings(app.store.data.settings)) : null;
      if (!g) return;
      for (const p of g.planes) d.polygon(p.outline, { fill: 'rgba(47,125,225,0.14)', stroke: { color: '#2f7de1', width: 1 } });
    },
    idleProps(app): PropSection[] {
      return [{ title: 'Dormer Defaults', fields: defaultFields(app) }];
    },
  };
}

registerTool(dormerTool(false));
registerTool(dormerTool(true));
