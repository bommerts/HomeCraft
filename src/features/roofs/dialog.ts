// Build > Roof: the Build Roof dialog (style presets, pitch, overhangs,
// material, framing, trim, auto rebuild), Rebuild Roof, Delete Auto Roof and
// Auto Rebuild Roofs; the Roof section of exterior walls' properties (Chief's
// Wall Specification > Roof panel); and the roof defaults in Default Settings.

import type { App } from '../../core/app';
import { cross, dist, dot, norm, perp, sub, type Vec2 } from '../../core/geometry';
import type { PlanData, Wall } from '../../core/model';
import { registerCommand, registerDefaultsSection, registerProps, type Field, type PropSection } from '../../core/registry';
import { defaultUpperStart, deleteAutoRoof, storeFor } from './generate';
import { rebuildNow } from './normalize';
import { distToSegment } from './poly';
import { roofSettings, verticalThickness, type RoofSettings, type SoffitStyle, type WallRoofDirectives } from './types';

export type RoofStyle = 'keep' | 'hip' | 'gable' | 'dutch' | 'shed' | 'gambrel' | 'mansard' | 'saltbox' | 'flat';

const STYLE_OPTIONS: { value: RoofStyle; label: string }[] = [
  { value: 'keep', label: 'Use each wall’s roof settings' },
  { value: 'hip', label: 'Hip' },
  { value: 'gable', label: 'Gable' },
  { value: 'dutch', label: 'Dutch gable' },
  { value: 'shed', label: 'Shed' },
  { value: 'gambrel', label: 'Gambrel' },
  { value: 'mansard', label: 'Mansard' },
  { value: 'saltbox', label: 'Saltbox' },
  { value: 'flat', label: 'Flat' },
];

// ---------------------------------------------------------------------------
// Presets: set the walls' roof directives the way Chief's roof styles do.

interface FootEdge {
  a: Vec2;
  b: Vec2;
  walls: Wall[];
}

/** Each footprint of a level as edges (collinear wall pieces merged) with the walls under them. */
export function footprintEdges(d: PlanData, levelId: string): FootEdge[][] {
  const st = storeFor(d);
  const walls = st.exteriorWalls(levelId);
  const out: FootEdge[][] = [];
  for (const poly of st.footprints(levelId)) {
    let edges: FootEdge[] = poly.map((a, i) => {
      const b = poly[(i + 1) % poly.length];
      const m = { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
      const ws = walls.filter((w) => distToSegment(m, w.a, w.b) < w.thickness / 2 + 1.5 && Math.abs(cross(norm(sub(b, a)), norm(sub(w.b, w.a)))) < 0.05);
      return { a, b, walls: ws };
    });
    let merged = true;
    while (merged && edges.length > 3) {
      merged = false;
      for (let i = 0; i < edges.length; i++) {
        const e = edges[i];
        const f = edges[(i + 1) % edges.length];
        const de = norm(sub(e.b, e.a));
        const df = norm(sub(f.b, f.a));
        if (Math.abs(cross(de, df)) < 2e-3 && dot(de, df) > 0) {
          const next = edges.filter((x) => x !== e && x !== f);
          next.splice(Math.min(i, next.length), 0, { a: e.a, b: f.b, walls: [...new Set([...e.walls, ...f.walls])] });
          edges = next;
          merged = true;
          break;
        }
      }
    }
    out.push(edges);
  }
  return out;
}

const elen = (e: FootEdge): number => dist(e.a, e.b);
const edir = (e: FootEdge): Vec2 => norm(sub(e.b, e.a));
/** Outward normal of a counter-clockwise footprint edge. */
const eout = (e: FootEdge): Vec2 => {
  const n = perp(edir(e));
  return { x: -n.x, y: -n.y };
};

/** Ends of wings: both corners convex, neighbours running back the same way, and the shorter way across. */
export function wingEnds(edges: FootEdge[]): Set<FootEdge> {
  const ends = new Set<FootEdge>();
  const n = edges.length;
  for (let i = 0; i < n; i++) {
    const e = edges[i];
    const prev = edges[(i - 1 + n) % n];
    const next = edges[(i + 1) % n];
    if (cross(edir(prev), edir(e)) <= 0.5 || cross(edir(e), edir(next)) <= 0.5) continue;
    if (dot(edir(prev), edir(next)) > -0.95) continue;
    const longest = Math.max(elen(prev), elen(next));
    const L = elen(e);
    if (L < longest - 0.5 || (Math.abs(L - longest) <= 0.5 && Math.abs(edir(e).y) > Math.abs(edir(e).x))) ends.add(e);
  }
  return ends;
}

function setRoof(w: Wall, r: WallRoofDirectives | null): void {
  if (!r || !Object.keys(r).length) delete w.roof;
  else w.roof = r;
}

/** Apply a roof style to the exterior walls of every floor (inside a commit). */
export function applyRoofStyle(d: PlanData, style: RoofStyle, pitch: number, rs: RoofSettings): void {
  if (style === 'keep') return;
  for (const level of d.levels) {
    if (level.kind === 'basement') continue;
    for (const edges of footprintEdges(d, level.id)) {
      if (!edges.length) continue;
      const xs = edges.map((e) => e.a.x);
      const ys = edges.map((e) => e.a.y);
      const halfDepth = Math.min(Math.max(...xs) - Math.min(...xs), Math.max(...ys) - Math.min(...ys)) / 2;
      const ends = wingEnds(edges);
      const T = verticalThickness(rs.roofThickness, rs.roofPitch);
      const startAt = (w: Wall, inset: number, lowerPitch: number): number => Math.round(w.height + T + (inset * lowerPitch) / 12);
      // Shed: the longest back-facing edge is the high wall.
      let high: FootEdge | null = null;
      if (style === 'shed') {
        const score = (e: FootEdge): number => elen(e) * (eout(e).y < -0.7 ? 2 : 1);
        high = [...edges].sort((p, q) => score(q) - score(p))[0];
      }
      for (const e of edges) {
        const end = ends.has(e);
        for (const w of e.walls) {
          if (w.levelId !== level.id) continue;
          switch (style) {
            case 'hip':
              setRoof(w, pitch !== rs.roofPitch ? { pitch } : null);
              break;
            case 'gable':
              setRoof(w, end ? { gable: true } : pitch !== rs.roofPitch ? { pitch } : null);
              break;
            case 'dutch':
              setRoof(w, end ? { dutch: true, upperStart: startAt(w, Math.min(halfDepth * 0.4, 72), pitch) } : pitch !== rs.roofPitch ? { pitch } : null);
              break;
            case 'shed': {
              const hd = edir(high!);
              const parallel = Math.abs(cross(edir(e), hd)) < 0.1;
              const sameSide = parallel && dot(eout(e), eout(high!)) > 0.9;
              if (sameSide) setRoof(w, { shedHigh: true });
              else if (parallel) setRoof(w, { pitch });
              else setRoof(w, { gable: true });
              break;
            }
            case 'gambrel': {
              const lower = Math.min(24, Math.max(16, pitch * 3));
              setRoof(w, end ? { gable: true } : { pitch: lower, upperPitch: pitch, upperStart: startAt(w, Math.max(24, halfDepth * 0.3), lower) });
              break;
            }
            case 'mansard': {
              const lower = 24;
              setRoof(w, { pitch: lower, upperPitch: Math.min(pitch, 4), upperStart: startAt(w, Math.min(48, Math.max(18, halfDepth * 0.2)), lower) });
              break;
            }
            case 'saltbox': {
              const front = eout(e).y > 0.5;
              setRoof(w, end ? { gable: true } : front ? { pitch: Math.min(24, pitch * 2) } : { pitch });
              break;
            }
            case 'flat':
              setRoof(w, { pitch: 0 });
              break;
          }
        }
      }
    }
  }
}

// ---------------------------------------------------------------------------
// Build Roof dialog

interface BuildForm {
  style: RoofStyle;
  pitch: number;
  eave: number;
  gable: number;
  thickness: number;
  framing: 'rafters' | 'trusses';
  rafterDepth: number;
  material: string;
  fascia: number;
  soffit: SoffitStyle;
  gutters: boolean;
  auto: boolean;
}

export async function openBuildRoof(app: App): Promise<void> {
  const rs = roofSettings(app.store.data.settings);
  const f: BuildForm = {
    style: 'keep',
    pitch: rs.roofPitch,
    eave: rs.eaveOverhang,
    gable: rs.gableOverhang,
    thickness: rs.roofThickness,
    framing: rs.roofFraming,
    rafterDepth: rs.rafterDepth,
    material: rs.roofMaterial,
    fascia: rs.fasciaHeight,
    soffit: rs.soffit,
    gutters: rs.gutters,
    auto: rs.autoRoof,
  };
  const sections: PropSection[] = [
    {
      title: 'Roof',
      fields: [
        { kind: 'select', label: 'Style', value: f.style, options: STYLE_OPTIONS, set: (v) => (f.style = v as RoofStyle) },
        { kind: 'number', label: 'Pitch', value: f.pitch, min: 0, max: 24, step: 0.5, unit: '/12', set: (v) => (f.pitch = v) },
        { kind: 'length', label: 'Eave overhang', value: f.eave, min: 0, max: 72, set: (v) => (f.eave = v) },
        { kind: 'length', label: 'Gable overhang', value: f.gable, min: 0, max: 72, set: (v) => (f.gable = v) },
        { kind: 'material', label: 'Roofing', value: f.material, set: (v) => (f.material = v ?? 'roof-shingle-charcoal') },
        { kind: 'checkbox', label: 'Auto rebuild roofs when walls change', value: f.auto, set: (v) => (f.auto = v) },
      ],
    },
    {
      title: 'Structure',
      fields: [
        {
          kind: 'select',
          label: 'Framing',
          value: f.framing,
          options: [
            { value: 'rafters', label: 'Rafters' },
            { value: 'trusses', label: 'Trusses' },
          ],
          set: (v) => (f.framing = v === 'trusses' ? 'trusses' : 'rafters'),
        },
        { kind: 'length', label: 'Rafter depth', value: f.rafterDepth, min: 3.5, max: 24, set: (v) => (f.rafterDepth = v) },
        { kind: 'length', label: 'Roof thickness', value: f.thickness, min: 1, max: 24, set: (v) => (f.thickness = v) },
      ],
    },
    {
      title: 'Trim',
      fields: [
        { kind: 'length', label: 'Fascia height', value: f.fascia, min: 1, max: 24, set: (v) => (f.fascia = v) },
        {
          kind: 'select',
          label: 'Soffits',
          value: f.soffit,
          options: [
            { value: 'boxed', label: 'Boxed (level)' },
            { value: 'sloped', label: 'Sloped (follow rafters)' },
          ],
          set: (v) => (f.soffit = v === 'sloped' ? 'sloped' : 'boxed'),
        },
        { kind: 'checkbox', label: 'Gutters and downspouts', value: f.gutters, set: (v) => (f.gutters = v) },
      ],
    },
  ];
  const r = await app.ui.dialog({
    title: 'Build Roof',
    width: '460px',
    body: (el) => {
      const p = document.createElement('p');
      p.className = 'muted';
      p.textContent =
        'Every exterior wall bears one roof plane — hip by default. A style sets the walls’ roof settings (gable ends, pitches, upper pitches); fine-tune any wall in its Roof properties. Manually drawn planes are kept.';
      el.append(p);
    },
    sections,
    buttons: [
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'Build Roof', primary: true },
    ],
  });
  if (r !== 'ok') return;
  app.store.commit((d) => {
    const s = d.settings;
    s.roofPitch = f.style === 'flat' ? rs.roofPitch : f.pitch;
    s.eaveOverhang = f.eave;
    s.gableOverhang = f.gable;
    s.roofThickness = f.thickness;
    s.roofFraming = f.framing;
    s.rafterDepth = f.rafterDepth;
    s.roofMaterial = f.material;
    s.fasciaHeight = f.fascia;
    s.soffit = f.soffit;
    s.gutters = f.gutters;
    s.autoRoof = f.auto;
    applyRoofStyle(d, f.style, f.pitch, roofSettings(s));
    rebuildNow(d);
  });
  const n = (app.store.data.roofPlanes ?? []).filter((p) => p.auto).length;
  app.ui.toast(n ? `Built ${n} roof plane${n === 1 ? '' : 's'}.` : 'No closed exterior walls to roof yet.', n ? 'success' : 'info');
}

// ---------------------------------------------------------------------------
// Commands

registerCommand({ id: 'roofs.build', label: 'Build Roof…', menu: 'Build/Roof', order: 40, separator: true, run: (app) => openBuildRoof(app) });

registerCommand({
  id: 'roofs.rebuild',
  label: 'Rebuild Roof',
  menu: 'Build/Roof',
  order: 41,
  run(app) {
    app.store.commit((d) => rebuildNow(d));
  },
});

registerCommand({
  id: 'roofs.autoRebuild',
  label: 'Auto Rebuild Roofs',
  menu: 'Build/Roof',
  order: 42,
  checked: (app) => roofSettings(app.store.data.settings).autoRoof,
  run(app) {
    const on = !roofSettings(app.store.data.settings).autoRoof;
    app.store.commit((d) => {
      d.settings.autoRoof = on;
      if (on) rebuildNow(d);
    });
  },
});

registerCommand({
  id: 'roofs.deleteAuto',
  label: 'Delete Auto Roof',
  menu: 'Build/Roof',
  order: 43,
  enabled: (app) => (app.store.data.roofPlanes ?? []).some((p) => p.auto),
  run(app) {
    app.store.commit((d) => {
      deleteAutoRoof(d);
      d.settings.autoRoof = false;
    });
    app.ui.toast('Automatic roof removed (auto rebuild is off).');
  },
});

// ---------------------------------------------------------------------------
// Wall properties: Roof section (exterior walls)

type WallRoofKind = 'hip' | 'gable' | 'dutch' | 'shed';

/** `w` and the walls continuing it in a straight line (joined end to end) among `walls`. */
export function collinearRun(walls: Wall[], w: Wall): Wall[] {
  const u = norm(sub(w.b, w.a));
  const onLine = (x: Wall): boolean => Math.abs(cross(u, norm(sub(x.b, x.a)))) < 0.01 && Math.abs(cross(u, sub(x.a, w.a))) < 0.5 && Math.abs(cross(u, sub(x.b, w.a))) < 0.5;
  const run: Wall[] = [w];
  let grown = true;
  while (grown) {
    grown = false;
    for (const x of walls) {
      if (x.levelId !== w.levelId || run.includes(x) || !onLine(x)) continue;
      if (run.some((y) => dist(y.a, x.a) < 0.5 || dist(y.a, x.b) < 0.5 || dist(y.b, x.a) < 0.5 || dist(y.b, x.b) < 0.5)) {
        run.push(x);
        grown = true;
      }
    }
  }
  return run;
}

registerProps({
  id: 'roofs-wall',
  type: 'wall',
  order: 40,
  sections(app, ref): PropSection | null {
    const w = app.store.wall(ref.id);
    if (!w) return null;
    if (!app.store.exteriorWalls(w.levelId).some((x) => x.id === w.id)) return null;
    const rs = roofSettings(app.store.data.settings);
    const r = w.roof ?? {};
    const kind: WallRoofKind = r.gable ? 'gable' : r.dutch ? 'dutch' : r.shedHigh ? 'shed' : 'hip';
    // The whole straight run of exterior wall (pieces split by interior walls) shares the roof settings.
    const run = new Set(collinearRun(app.store.exteriorWalls(w.levelId), w).map((x) => x.id));
    const edit = (fn: (x: WallRoofDirectives, wall: Wall) => void): void =>
      app.store.commit((d) => {
        const x = d.walls.find((y) => y.id === w.id);
        if (!x) return;
        const next: WallRoofDirectives = { ...(x.roof ?? {}) };
        fn(next, x);
        for (const k of Object.keys(next) as (keyof WallRoofDirectives)[]) if (next[k] === undefined || next[k] === false) delete next[k];
        for (const y of d.walls) if (run.has(y.id)) setRoof(y, { ...next });
      });
    const fields: Field[] = [
      {
        kind: 'select',
        label: 'Roof over wall',
        value: kind,
        options: [
          { value: 'hip', label: 'Hip (default)' },
          { value: 'gable', label: 'Full gable' },
          { value: 'dutch', label: 'Dutch gable' },
          { value: 'shed', label: 'High shed/gable wall' },
        ],
        set: (v) =>
          edit((x) => {
            x.gable = v === 'gable' || undefined;
            x.dutch = v === 'dutch' || undefined;
            x.shedHigh = v === 'shed' || undefined;
          }),
      },
    ];
    if (kind === 'hip' || kind === 'dutch') {
      fields.push({ kind: 'number', label: 'Pitch', value: r.pitch ?? rs.roofPitch, min: 0, max: 48, step: 0.5, unit: '/12', set: (v) => edit((x) => (x.pitch = v)) });
    }
    fields.push({
      kind: 'length',
      label: 'Overhang',
      value: r.overhang ?? (kind === 'gable' ? rs.gableOverhang : rs.eaveOverhang),
      min: 0,
      max: 96,
      set: (v) => edit((x) => (x.overhang = v)),
    });
    if (kind === 'dutch') {
      fields.push({ kind: 'length', label: 'Gable starts at', value: r.upperStart ?? defaultUpperStart(w.height), min: 0, set: (v) => edit((x) => (x.upperStart = v)) });
    }
    if (kind === 'hip' || kind === 'gable') {
      const on = !!r.upperPitch;
      fields.push({
        kind: 'checkbox',
        label: kind === 'gable' ? 'Upper pitch (half hip)' : 'Upper pitch (gambrel/mansard)',
        value: on,
        set: (v) =>
          edit((x, wall) => {
            // Half hip: a steep little hip near the top of the gable. Gambrel/mansard: a flatter upper roof.
            if (v) {
              x.upperPitch = kind === 'gable' ? Math.min(24, rs.roofPitch * 2) : Math.max(1, (x.pitch ?? rs.roofPitch) / 2);
              x.upperStart = wall.height + (kind === 'gable' ? 60 : 36);
            } else {
              x.upperPitch = undefined;
              x.upperStart = undefined;
            }
          }),
      });
      if (on) {
        fields.push({ kind: 'number', label: 'Upper pitch', value: r.upperPitch ?? rs.roofPitch, min: 0.5, max: 48, step: 0.5, unit: '/12', set: (v) => edit((x) => (x.upperPitch = v)) });
        fields.push({ kind: 'length', label: 'Starts at height', value: r.upperStart ?? defaultUpperStart(w.height), min: 0, set: (v) => edit((x) => (x.upperStart = v)) });
      }
    }
    if (w.roof) fields.push({ kind: 'button', label: 'Reset to roof defaults', run: () => edit((x) => Object.keys(x).forEach((k) => delete x[k as keyof WallRoofDirectives])) });
    if (!rs.autoRoof) {
      fields.push({ kind: 'info', label: 'Auto rebuild', value: 'Off — rebuild to see changes' });
      fields.push({ kind: 'button', label: 'Rebuild Roof', run: () => app.runCommand('roofs.rebuild') });
    }
    return { title: 'Roof', order: 40, fields };
  },
});

// ---------------------------------------------------------------------------
// Default Settings > Roofs

registerDefaultsSection({
  id: 'roofs',
  title: 'Roofs',
  order: 35,
  fields(app) {
    const rs = roofSettings(app.store.data.settings);
    const set = (fn: (d: PlanData) => void): void => app.store.commit(fn);
    return [
      { kind: 'number', label: 'Pitch', value: rs.roofPitch, min: 0, max: 24, step: 0.5, unit: '/12', set: (v) => set((d) => (d.settings.roofPitch = v)) },
      { kind: 'length', label: 'Eave overhang', value: rs.eaveOverhang, min: 0, set: (v) => set((d) => (d.settings.eaveOverhang = v)) },
      { kind: 'length', label: 'Gable overhang', value: rs.gableOverhang, min: 0, set: (v) => set((d) => (d.settings.gableOverhang = v)) },
      { kind: 'length', label: 'Roof thickness', value: rs.roofThickness, min: 1, set: (v) => set((d) => (d.settings.roofThickness = v)) },
      { kind: 'length', label: 'Rafter depth', value: rs.rafterDepth, min: 3.5, set: (v) => set((d) => (d.settings.rafterDepth = v)) },
      { kind: 'material', label: 'Roofing', value: rs.roofMaterial, set: (v) => set((d) => (d.settings.roofMaterial = v ?? 'roof-shingle-charcoal')) },
      { kind: 'length', label: 'Fascia height', value: rs.fasciaHeight, min: 1, set: (v) => set((d) => (d.settings.fasciaHeight = v)) },
      {
        kind: 'select',
        label: 'Soffits',
        value: rs.soffit,
        options: [
          { value: 'boxed', label: 'Boxed (level)' },
          { value: 'sloped', label: 'Sloped' },
        ],
        set: (v) => set((d) => (d.settings.soffit = v === 'sloped' ? 'sloped' : 'boxed')),
      },
      { kind: 'checkbox', label: 'Gutters', value: rs.gutters, set: (v) => set((d) => (d.settings.gutters = v)) },
      { kind: 'checkbox', label: 'Auto rebuild roofs', value: rs.autoRoof, set: (v) => set((d) => (d.settings.autoRoof = v)) },
    ];
  },
});
