// Framing (Chief Architect's Build > Framing): wall, floor, ceiling and roof
// framing built from the model — studs, plates, headers, cripples and rough
// sills in walls; joists, rim joists, blocking and subfloor outlines in floor
// platforms; ceiling joists under unfloored space; rafters, ridges, hips,
// valleys, subfascia, collar ties or trusses under roof planes.
//
// - Build > Framing > Build Framing… (dialog.ts): which assemblies rebuild
//   automatically, Build Framing Once, and the framing defaults per floor,
//   for walls, openings, roofs, trusses and manual framing. Build All Framing.
// - Floor and ceiling platforms split at exterior walls, Bearing Walls
//   (Wall Specification > Structure), beams and Bearing Lines; Joist Direction
//   lines set which way joists run (floors.ts).
// - The manual framing tools (tools.ts) and framing objects (objects.ts,
//   entities.ts): drawn members, blocking runs, trusses, bearing lines, joist
//   direction lines and framing reference markers; built-once and retained
//   framing is stored and edited member by member. Members of framing that
//   rebuilds automatically can be clicked and edited too (auto.ts): an edit
//   retains their assembly's framing first.
// - Shown in 3D on the 'framing' layer (3D > Framing Overview hides every
//   surface), as a framing plan in 2D (Framing Plan View), listed by the
//   estimator and the Framing Schedule.

import * as THREE from 'three';
import type { App } from '../../core/app';
import type { EntityRef } from '../../core/drawing';
import { pointInPolygon } from '../../core/geometry';
import { clipLine } from './poly';
import type { PlanData } from '../../core/model';
import { roughOpening } from '../openings/rough';
import {
  layers,
  registerBuilder3D,
  registerCommand,
  registerDefaultsSection,
  registerDrawer,
  registerEstimator,
  registerFeature,
  registerHeavyKey,
  registerLayer,
  registerMaterial,
  registerMigration,
  registerNormalizer,
  registerPick3D,
  registerProps,
  registerSchedule,
  type Field,
} from '../../core/registry';
import { registerEditTool } from '../../core/edit-tools';
import { formatLength } from '../../core/units';
import { viewColors } from '../../core/view-colors';
import { autoRef, bindAutoFraming, isAutoId, isAutoMember, resolveAuto, storedFor } from './auto';
import { dropOwners, storeOwners } from './build';
import { buildAllFraming, openBuildFraming } from './dialog';
import { ROLE_NAMES, storedCount } from './entities';
import { framingEstimate } from './estimate';
import { spacingField } from './fields';
import { floorJoistSize, hasFloorFraming } from './floors';
import { lumber, studStock, typicalSpan } from './lumber';
import { memberLength, memberRun, type Member, type MemberGroup } from './members';
import { membersEdges, membersGeometry, outlineGeometry, triangleMembers } from './mesh';
import { derivedFraming, framingModel, isLive } from './model';
import { findStored, isRetained, memberOf, migrateFramingObjects, normalizeFramingObjects } from './objects';
import { drawFramingLines, drawFramingPlan } from './plan2d';
import { framingSettings, migrateFramingSettings, normalizeFramingSettings, platformSettings } from './settings';
import { setRetained } from './build';
import { FRAMING_TOOL_IDS } from './tools';
import { ensureFramingLayerSet, FRAMING_LAYER_SET, framing3d, mutateView, setFramingPlan } from './view';
import { collinearRun, isFramedWall, wallStrip } from './walls';
import './entities';

export { buildFraming, deriveFraming, framingModel } from './model';
export type { FramingModel, Member } from './members';
export { framingSettings } from './settings';
export { FRAMING_LAYER_SET } from './view';
export { FRAMING_TOOL_IDS };

declare module '../../core/model' {
  interface PlanData {
    /**
     * 3D layer visibility saved by 3D > Framing Overview so turning it off
     * restores the view (null = the layer had no override). Not undoable.
     */
    framingOverview?: { layers: Record<string, boolean | null>; framing: boolean | null } | null;
  }
}

registerHeavyKey('framingOverview');

// ---------------------------------------------------------------------------
// Layers and materials

registerLayer({ id: 'framing', name: 'Framing', group: 'Framing', order: 90, visible: false, visible3d: false, has3d: true });
registerLayer({ id: 'framing-labels', name: 'Framing Labels', group: 'Framing', order: 91, visible: false });
registerLayer({ id: 'framing-lines', name: 'Framing, Direction Lines & Markers', group: 'Framing', order: 92 });

// Simple fallbacks; the Materials feature supplies textured versions.
registerMaterial({ id: 'lumber-spf', name: 'Lumber (SPF)', category: 'Wood & Lumber', color: '#dcbf8f', roughness: 0.82 });
registerMaterial({ id: 'osb', name: 'OSB', category: 'Wood & Lumber', color: '#c79f62', roughness: 0.9 });

// ---------------------------------------------------------------------------
// Data: settings defaults, framing objects, the Framing Plan layer set

registerMigration((d: PlanData) => {
  migrateFramingSettings(d);
  migrateFramingObjects(d);
  ensureFramingLayerSet(d);
});
registerNormalizer(normalizeFramingSettings);
registerNormalizer(normalizeFramingObjects);

// ---------------------------------------------------------------------------
// 2D: the framing plan, and the framing objects (bearing lines, joist directions...)

registerDrawer({ id: 'framing', order: 65, draw: drawFramingPlan });
registerDrawer({ id: 'framing-lines', order: 66, draw: drawFramingLines });

// ---------------------------------------------------------------------------
// 3D

let edgeMaterial: THREE.LineBasicMaterial | null = null;
let lineMaterial: THREE.LineBasicMaterial | null = null;

registerBuilder3D({
  id: 'framing',
  order: 45,
  build(ctx) {
    const app = ctx.app;
    framing3d.built = app.isLayerVisible3d('framing');
    if (!framing3d.built) return;
    const model = framingModel(app);
    // Generated framing is merged per assembly (a few dozen draw calls per house);
    // stored members are meshes of their own so each can be clicked and outlined.
    const buckets = new Map<string, { members: Member[]; group: MemberGroup; levelId: string; ref?: EntityRef }>();
    for (const m of model.members) {
      const key = m.storedId ? `s|${m.storedId}` : `${m.levelId}|${m.group}|${m.ref ? `${m.ref.type}:${m.ref.id}` : ''}`;
      let b = buckets.get(key);
      if (!b) buckets.set(key, (b = { members: [], group: m.group, levelId: m.levelId, ref: m.ref }));
      b.members.push(m);
    }
    lineMaterial ??= new THREE.LineBasicMaterial({ color: '#5a3d1e', transparent: true, opacity: 0.32, depthWrite: false });
    for (const b of buckets.values()) {
      const webs: Member[] = [];
      const geo = membersGeometry(b.members, webs);
      const surface = `framing:${b.group}`;
      if (geo) ctx.add(new THREE.Mesh(geo, ctx.mat(surface, 'lumber-spf')), { layer: 'framing', ref: b.ref, levelId: b.levelId, surface });
      const webGeo = webs.length ? membersGeometry(webs) : null;
      if (webGeo) ctx.add(new THREE.Mesh(webGeo, ctx.mat('framing:web', 'osb')), { layer: 'framing', ref: b.ref, levelId: b.levelId, surface: 'framing:web' });
      // Fine dark edges so butted members read as separate pieces.
      const edges = membersEdges(b.members);
      if (edges) {
        const lines = new THREE.LineSegments(edges, lineMaterial);
        lines.userData = { layer: 'framing', levelId: b.levelId };
        ctx.add(lines, { layer: 'framing', levelId: b.levelId });
      }
    }
    // Subfloor: an outline only, so the joists stay visible.
    const byLevel = new Map<string, { pts: { x: number; y: number }[]; y: number }[]>();
    for (const p of model.platforms) {
      const list = byLevel.get(p.planLevelId) ?? [];
      list.push({ pts: p.outline, y: p.y + 0.05 });
      byLevel.set(p.planLevelId, list);
    }
    edgeMaterial ??= new THREE.LineBasicMaterial({ color: '#7a5a32', transparent: true, opacity: 0.85 });
    for (const [levelId, polys] of byLevel) {
      const geo = outlineGeometry(polys);
      if (!geo) continue;
      const lines = new THREE.LineSegments(geo, edgeMaterial);
      lines.userData = { layer: 'framing', levelId };
      ctx.add(lines, { layer: 'framing', levelId });
    }
    // Selected automatic members: hidden stand-ins carrying their refs, for the Framing Specification preview.
    for (const { ref, m } of selectedAuto(app)) {
      const mesh = proxyMesh(m, ref, ctx.mat('framing:selection', 'lumber-spf'));
      if (mesh) ctx.add(mesh, { layer: '', ref, levelId: m.levelId, shadows: false });
    }
  },
});

// ---------------------------------------------------------------------------
// Selecting automatic framing members in 3D (see auto.ts)

const PROXY = 'framing-selection-proxy';

/** The selected automatic members, as they are now (live, or the stored copy an edit made). */
function selectedAuto(app: App): { ref: EntityRef; m: Member }[] {
  const out: { ref: EntityRef; m: Member }[] = [];
  for (const ref of app.selection ?? []) {
    if (ref.type !== 'framing-member' || !isAutoId(ref.id)) continue;
    const r = resolveAuto(app, ref.id);
    const m = r?.live ?? (r?.stored ? memberOf(r.stored) : undefined);
    if (m) out.push({ ref, m });
  }
  return out;
}

/**
 * An invisible copy of a member that carries its "auto:" ref: the core finds
 * meshes by ref (Specification preview), and automatic members share merged
 * meshes. Invisible, so it neither renders nor gets clicked.
 */
function proxyMesh(m: Member, ref: EntityRef, mat: THREE.Material): THREE.Mesh | null {
  const geo = membersGeometry([m]);
  if (!geo) return null;
  const mesh = new THREE.Mesh(geo, mat);
  mesh.name = PROXY;
  mesh.visible = false;
  mesh.userData = { layer: '', ref, levelId: m.levelId };
  return mesh;
}

// Clicking a member of automatically rebuilt framing in 3D selects that member
// (its merged mesh knows which member each triangle came from), as in Chief.
registerPick3D({
  id: 'framing-members',
  pick(app, hit) {
    if (app.tool !== 'select' || !hit.face) return false;
    const geo = (hit.object as THREE.Mesh).geometry as THREE.BufferGeometry | undefined;
    const tris = geo ? triangleMembers.get(geo) : undefined;
    // Vertex order is never changed (an index added later may be), so the vertex tells the triangle.
    const m = tris?.[Math.floor(hit.face.a / 3)];
    if (!m || !isAutoMember(m)) return false;
    // Stay on the current floor (a floor platform's joists belong to the floor below, and going
    // there would hide the floor they carry in 3D).
    app.editor.setSelection(autoRef(m));
    return true;
  },
});

/** Outline the selected automatic members in 3D and keep their stand-ins in the 3D model current. */
function initAutoSelection(app: App): void {
  const view = app.view3d;
  if (!view?.scene) return;
  const group = new THREE.Group();
  group.name = 'framing-selection';
  group.renderOrder = 10;
  view.scene.add(group);
  const lineMat = new THREE.LineBasicMaterial({ depthTest: false, transparent: true });
  const proxyMat = new THREE.MeshStandardMaterial({ color: '#dcbf8f', roughness: 0.82 });
  const update = (): void => {
    for (const c of group.children) (c as THREE.LineSegments).geometry.dispose();
    group.clear();
    for (const o of view.root.children.filter((c) => c.name === PROXY)) {
      view.root.remove(o);
      (o as THREE.Mesh).geometry.dispose();
    }
    if (!framing3d.built || !app.isLayerVisible3d('framing')) return;
    const sel = selectedAuto(app);
    if (!sel.length) return;
    for (const { ref, m } of sel) {
      const p = proxyMesh(m, ref, proxyMat);
      if (p) view.root.add(p);
    }
    const geo = membersEdges(sel.map((x) => x.m));
    if (!geo) return;
    lineMat.color.set(viewColors(app.prefs).selectionLine);
    const lines = new THREE.LineSegments(geo, lineMat);
    lines.renderOrder = 10;
    group.add(lines);
  };
  app.editor.onSelectionChange(update);
  app.store.onChange(() => {
    if (app.selection.length || group.children.length) update();
  });
}

// ---------------------------------------------------------------------------
// Estimating and schedule

registerEstimator({
  id: 'framing',
  estimate: (app) => framingEstimate(framingModel(app)),
  // Every member knows its floor: the Materials List lists each on its own floor.
  estimateByLevel: (app) => framingEstimate(framingModel(app), { byLevel: true }),
});

registerSchedule({
  id: 'framing',
  title: 'Framing Schedule',
  order: 60,
  columns: [
    { key: 'floor', label: 'Floor' },
    { key: 'member', label: 'Member' },
    { key: 'size', label: 'Size' },
    { key: 'length', label: 'Length', align: 'right' },
    { key: 'count', label: 'Count', align: 'right' },
  ],
  rows(app) {
    const levels = app.store.data.levels;
    const rows = new Map<string, { floor: string; member: string; size: string; length: string; count: number; order: number; len: number }>();
    for (const m of framingModel(app).members) {
      const len = Math.round(memberLength(m) * 8) / 8;
      const lvIndex = levels.findIndex((l) => l.id === m.levelId);
      const key = `${m.levelId}|${m.role}|${m.size}|${len}`;
      const row = rows.get(key);
      if (row) row.count += 1;
      else
        rows.set(key, {
          floor: levels[lvIndex]?.name ?? '',
          member: ROLE_NAMES[m.role],
          size: lumber(m.size).label,
          length: formatLength(len),
          count: 1,
          order: lvIndex * 1000 + Object.keys(ROLE_NAMES).indexOf(m.role),
          len,
        });
    }
    return [...rows.values()]
      .sort((a, b) => a.order - b.order || a.size.localeCompare(b.size) || a.len - b.len)
      .map(({ floor, member, size, length, count }) => ({ floor, member, size, length, count }));
  },
});

// ---------------------------------------------------------------------------
// Default Settings > Framing (plan-wide; the Build Framing dialog has the rest)

registerDefaultsSection({
  id: 'framing',
  title: 'Framing',
  order: 50,
  fields: (app) => {
    const s = framingSettings(app.store.data.settings);
    const commit = (fn: (x: PlanData['settings']) => void): void => app.store.commit((d) => fn(d.settings));
    return [
      spacingField('Stud spacing', s.studSpacing, (v) => commit((x) => (x.studSpacing = v))),
      spacingField('Joist spacing', s.joistSpacing, (v) => commit((x) => (x.joistSpacing = v))),
      spacingField('Rafter / truss spacing', s.rafterSpacing, (v) => commit((x) => (x.rafterSpacing = v))),
      {
        kind: 'select',
        label: 'Bear joists on supports',
        value: s.bearJoists,
        options: [
          { value: 'lap', label: 'Lap (8")' },
          { value: 'butt', label: 'Butt' },
        ],
        set: (v) => commit((x) => (x.bearJoists = v as 'lap' | 'butt')),
      },
      { kind: 'button', label: 'Build Framing…', run: () => void openBuildFraming(app) },
    ];
  },
});

// ---------------------------------------------------------------------------
// Views: Framing Overview, Show Framing, Framing Plan View

/** 3D layers left on in the framing overview (besides framing). */
const OVERVIEW_KEEP = new Set(['framing', 'ground', 'terrain']);

function overviewActive(app: App): boolean {
  const stash = app.store.data.framingOverview;
  if (!stash || !app.isLayerVisible3d('framing')) return false;
  return Object.keys(stash.layers).every((id) => !app.isLayerVisible3d(id));
}

function toggleOverview(app: App): void {
  if (overviewActive(app)) {
    const stash = app.store.data.framingOverview!;
    mutateView(app, (d) => {
      for (const [id, v] of Object.entries(stash.layers)) {
        if (v === null) delete d.layers3d[id];
        else d.layers3d[id] = v;
      }
      if (stash.framing === null) delete d.layers3d.framing;
      else d.layers3d.framing = stash.framing;
      d.framingOverview = null;
    });
    app.ui.toast('Framing Overview off.');
    return;
  }
  mutateView(app, (d) => {
    // Re-entering after turning some layers back on by hand: layers still hidden keep
    // the visibility they had before the first overview.
    const old = d.framingOverview;
    const saved: Record<string, boolean | null> = {};
    for (const l of layers.all()) {
      if (!l.has3d || OVERVIEW_KEEP.has(l.id)) continue;
      const hidden = d.layers3d[l.id] === false;
      saved[l.id] = old && hidden && l.id in old.layers ? old.layers[l.id] : l.id in d.layers3d ? d.layers3d[l.id] : null;
      d.layers3d[l.id] = false;
    }
    d.framingOverview = { layers: saved, framing: old ? old.framing : 'framing' in d.layers3d ? d.layers3d.framing : null };
    d.layers3d.framing = true;
  });
  if (app.layout === 'plan') app.setLayout('3d');
  if (!framingModel(app).members.length) {
    // Chief offers the Build Framing dialog when a Framing Overview finds no framing.
    void app.ui.confirm('There is no framing in this plan yet. Open Build Framing?', 'Build Framing…').then((ok) => {
      if (ok) void openBuildFraming(app);
    });
    return;
  }
  app.ui.toast('Framing Overview: run it again to bring the walls, floors and roof back.');
}

registerCommand({
  id: 'framing.overview',
  label: 'Framing Overview',
  menu: '3D',
  order: 40,
  separator: true,
  checked: overviewActive,
  run: toggleOverview,
});

registerCommand({
  id: 'framing.show3d',
  label: 'Show Framing',
  menu: '3D',
  order: 41,
  checked: (app) => app.isLayerVisible3d('framing'),
  run: (app) => {
    const on = !app.isLayerVisible3d('framing');
    mutateView(app, (d) => {
      d.layers3d.framing = on;
      // Hiding framing also ends a Framing Overview: bring back the layers it hid.
      if (!on && d.framingOverview) {
        for (const [id, v] of Object.entries(d.framingOverview.layers)) {
          if (v === null) delete d.layers3d[id];
          else d.layers3d[id] = v;
        }
        d.framingOverview = null;
      }
    });
  },
});

registerCommand({
  id: 'framing.settings',
  label: 'Build Framing…',
  menu: 'Build/Framing',
  order: 1,
  description: 'Choose which framing rebuilds automatically, build framing once, and set the framing defaults.',
  run: (app) => openBuildFraming(app),
});

registerCommand({
  id: 'framing.buildAll',
  label: 'Build All Framing',
  menu: 'Build/Framing',
  order: 2,
  description: 'Build or rebuild all floor, ceiling, wall and roof framing in the plan (retained framing is kept).',
  run: (app) => buildAllFraming(app),
});

registerCommand({
  id: 'framing.plan',
  label: 'Framing Plan View',
  menu: 'Build/Framing',
  order: 10,
  separator: true,
  description: 'Show the framing plan: studs, joists, rafters, headers and their labels.',
  checked: (app) => app.store.data.activeLayerSet === FRAMING_LAYER_SET,
  run: (app) => {
    const on = app.store.data.activeLayerSet !== FRAMING_LAYER_SET;
    setFramingPlan(app, on);
    if (on && app.layout === '3d') app.setLayout('split');
  },
});

registerCommand({ id: 'framing.overview2', label: 'Framing Overview (3D)', menu: 'Build/Framing', order: 11, checked: overviewActive, run: toggleOverview });

// ---------------------------------------------------------------------------
// Specification dialog sections

const plural = (n: number, word: string): string => `${n} ${word}${n === 1 ? '' : 's'}`;

registerProps({
  id: 'framing-wall',
  type: 'wall',
  order: 60,
  sections(app, ref) {
    const w = app.store.wall(ref.id);
    if (!w) return null;
    const d = app.store.data;
    const owner = `wall:${w.id}`;
    const structure = {
      title: 'Framing',
      panel: 'Structure',
      order: 60,
      fields: [
        { kind: 'checkbox', label: 'Retain Wall Framing', value: !!w.retainFraming, set: (on: boolean) => setRetained(app, owner, on) },
        {
          kind: 'checkbox',
          label: 'Bearing Wall',
          value: !!w.bearing,
          set: (on: boolean) =>
            app.store.commit((x) => {
              const ww = x.walls.find((q) => q.id === w.id);
              if (!ww) return;
              // The whole straight wall, through the joints where other walls meet it.
              for (const q of collinearRun(x, ww)) {
                if (on) q.bearing = true;
                else delete q.bearing;
              }
            }),
        },
      ] as Field[],
    };
    if (!isFramedWall(d, w)) return [structure, { title: 'Framing', order: 60, collapsed: true, fields: [{ kind: 'info', label: 'Framing', value: 'Not stud-framed' }] }];
    const exterior = app.store.exteriorWalls(w.levelId).some((x) => x.id === w.id);
    const s = framingSettings(d.settings);
    const st = wallStrip(d, w, exterior, s);
    const ms = framingModel(app).members.filter((m) => m.group === 'wall' && m.owner === owner);
    const n = (...roles: Member['role'][]): number => ms.filter((m) => roles.includes(m.role)).length;
    const studs = ms.filter((m) => m.role === 'stud' || m.role === 'end-stud' || m.role === 'corner-stud');
    const precut = studs.length ? studStock(memberLength(studs[0])).label : '—';
    const headers = ms.filter((m) => m.role === 'header' && m.label).map((m) => `${m.label!.replace(' HDR', '')} × ${formatLength(memberRun(m))}`);
    const live = isLive(app.store, s, owner);
    return [
      structure,
      {
        title: 'Framing',
        order: 60,
        collapsed: true,
        fields: [
          { kind: 'info', label: 'Studs', value: `${st.size} @ ${st.spacing}" O.C.${st.typed ? ' (wall type)' : ''}` },
          { kind: 'info', label: 'Stud count', value: `${n('stud', 'end-stud', 'corner-stud')} (${precut})` },
          { kind: 'info', label: 'Openings', value: n('king', 'jack') ? `${plural(n('king'), 'king')}, ${plural(n('jack'), 'jack')}, ${plural(n('cripple'), 'cripple')}` : 'None' },
          { kind: 'info', label: 'Headers', value: headers.length ? headers.join(', ') : 'None' },
          { kind: 'info', label: 'Plates', value: `${n('bottom-plate') ? 'Bottom' : '—'} + ${s.topPlates === 2 ? 'double' : s.topPlates === 3 ? 'triple' : 'single'} top` },
          { kind: 'info', label: 'Built', value: live ? 'Rebuilds automatically' : storedCount(d, owner) ? `Stored (${storedCount(d, owner)} members)` : 'Not built' },
          { kind: 'button', label: 'Build Framing…', run: () => void openBuildFraming(app, 'Wall') },
        ],
      },
    ];
  },
});

registerProps({
  id: 'framing-opening',
  type: 'opening',
  order: 60,
  sections(app, ref) {
    const o = app.store.opening(ref.id);
    if (!o) return null;
    const ms = framingModel(app).members.filter((m) => m.ref?.type === 'opening' && m.ref.id === o.id);
    const hdr = ms.find((m) => m.role === 'header' && m.label);
    if (!hdr) return null;
    const ro = roughOpening(o);
    return {
      title: 'Framing',
      order: 60,
      collapsed: true,
      fields: [
        { kind: 'info', label: 'Header', value: `${hdr.label!.replace(' HDR', '')}, ${formatLength(memberRun(hdr))} long` },
        { kind: 'info', label: 'Rough opening', value: `${formatLength(ro.width)} × ${formatLength(ro.height)}` },
        { kind: 'info', label: 'Each side', value: `${plural(ms.filter((m) => m.role === 'jack').length / 2, 'jack')} + ${plural(ms.filter((m) => m.role === 'king').length / 2, 'king')}` },
      ],
    };
  },
});

registerProps({
  id: 'framing-room',
  type: 'room',
  order: 60,
  sections(app, ref) {
    const room = app.store.room(ref.id);
    if (!room) return null;
    const level = app.store.level(room.levelId);
    if (!level) return null;
    const store = app.store;
    const s = framingSettings(store.data.settings);
    const model = framingModel(app);
    // Joists that pass over the room (they may run on across other rooms).
    const overRoom = (m: Member): boolean => {
      const a = { x: m.a.x, y: m.a.z };
      const L = memberRun(m);
      if (L < 1) return false;
      const dir = { x: (m.b.x - m.a.x) / L, y: (m.b.z - m.a.z) / L };
      return clipLine(a, dir, room.center).some((iv) => Math.min(L, iv.t1) - Math.max(0, iv.t0) > 6);
    };
    const ms = model.members.filter((m) => (m.role === 'floor-joist' || m.role === 'ceiling-joist') && (m.owner === `floor:${level.id}` || m.owner === `ceiling:${level.id}`) && overRoom(m));
    const fields: Field[] = [];
    // The bay of a platform the room is in: its direction and longest span.
    const bayAt = (owner: string) => {
      const p = room.inner.length ? room.inner[0] : room.center[0];
      const bays = model.bays.get(owner) ?? [];
      return bays.find((b) => b.pieces.some((pc) => pc.region.roomId === room.id)) ?? bays.find((b) => b.pieces.some((pc) => pointInPolygon(p, pc.poly)));
    };
    const direction = (dir: { x: number; y: number }): string => (Math.abs(dir.x) > 0.92 ? 'left to right' : Math.abs(dir.y) > 0.92 ? 'top to bottom' : 'on an angle');
    const describe = (kind: 'floor' | 'ceiling', members: Member[], owner: string, platformSize: string, platformSpacing: number): void => {
      const label = kind === 'floor' ? 'Floor joists' : 'Ceiling joists';
      if (!members.length) return;
      const bay = bayAt(owner);
      // A Joist Direction line in the bay may set its own size and spacing.
      const size = bay?.size ?? platformSize;
      const spacing = bay?.spacing ?? platformSpacing;
      const span = Math.max(...members.map(memberRun));
      fields.push({ kind: 'info', label, value: `${members.length} × ${lumber(size).label} @ ${spacing}" O.C., ${formatLength(span)} longest` });
      if (bay) fields.push({ kind: 'info', label: 'Direction', value: `${direction(bay.dir)}${bay.jd ? ' (Joist Direction line)' : ' (shortest span)'}` });
      const max = typicalSpan(size, spacing, kind);
      if (max && span > max + 1) {
        fields.push({
          kind: 'info',
          label: 'Long span',
          value: `Over the typical ${formatLength(Math.round(max))} for ${lumber(size).label} @ ${spacing}". Specify a Bearing Wall ${kind === 'floor' ? 'on the floor below' : 'on this floor'}, or draw a beam or a Bearing Line.`,
        });
      }
    };
    const floorOwner = `floor:${level.id}`;
    const ceilingOwner = `ceiling:${level.id}`;
    if (hasFloorFraming(store, level, s)) {
      const ps = platformSettings(s, level, 'floor');
      const floor = ms.filter((m) => m.role === 'floor-joist' && m.owner === floorOwner);
      if (floor.length) describe('floor', floor, floorOwner, floorJoistSize(s, level), ps.spacing);
      else fields.push({ kind: 'info', label: 'Floor joists', value: `${lumber(floorJoistSize(s, level)).label} (none here)` });
    } else fields.push({ kind: 'info', label: 'Floor', value: 'On slab / foundation' });
    const pc = platformSettings(s, level, 'ceiling');
    const ceiling = ms.filter((m) => m.role === 'ceiling-joist');
    if (ceiling.length) describe('ceiling', ceiling, ceilingOwner, pc.size, pc.spacing);
    else fields.push({ kind: 'info', label: 'Ceiling joists', value: 'None (floor or trusses above)' });
    fields.push(
      { kind: 'checkbox', label: 'Retain Floor Framing', value: isRetained(store.data, floorOwner), set: (on) => setRetained(app, floorOwner, on) },
      { kind: 'checkbox', label: 'Retain Ceiling Framing', value: isRetained(store.data, ceilingOwner), set: (on) => setRetained(app, ceilingOwner, on) },
      { kind: 'info', label: 'Retain', value: `Applies to the whole ${level.name} floor or ceiling platform.` },
      { kind: 'button', label: 'Build Framing…', run: () => void openBuildFraming(app, level.name) },
    );
    return { title: 'Framing', order: 60, collapsed: true, fields };
  },
});

registerProps({
  id: 'framing-roof-plane',
  type: 'roofPlane',
  order: 70,
  sections(app, ref) {
    const plane = (app.store.data.roofPlanes ?? []).find((p) => p.id === ref.id);
    if (!plane) return null;
    const owner = `roof:${plane.id}`;
    const ms = framingModel(app).members.filter((m) => m.owner === owner);
    const rafters = ms.filter((m) => m.role === 'rafter');
    return {
      title: 'Framing',
      panel: 'Structure',
      order: 70,
      fields: [
        { kind: 'info', label: 'Framing', value: plane.framing === 'trusses' ? 'Trusses' : rafters.length ? `${rafters.length} × ${lumber(rafters[0].size).label} rafters` : 'Rafters' },
        { kind: 'checkbox', label: 'Retain Framing', value: isRetained(app.store.data, owner), set: (on) => setRetained(app, owner, on) },
      ],
    };
  },
});

// ---------------------------------------------------------------------------
// Edit Toolbar: Build Framing for Selected Object(s)

/** Assembly owners a selection frames. */
function ownersOfSelection(app: App, refs: EntityRef[]): string[] {
  const out: string[] = [];
  for (const r of refs) {
    if (r.type === 'wall') out.push(`wall:${r.id}`);
    else if (r.type === 'roofPlane') out.push(`roof:${r.id}`);
    else if (r.type === 'room') {
      const room = app.store.room(r.id);
      if (room) out.push(`floor:${room.levelId}`, `ceiling:${room.levelId}`);
    }
  }
  return [...new Set(out)];
}

registerEditTool({
  id: 'framing.buildSelected',
  label: 'Build Framing for Selected Object(s)',
  icon: 'framing.settings',
  order: 330,
  types: ['wall', 'room', 'roofPlane'],
  description: 'Build or rebuild the framing of the selected walls, rooms (their floor and ceiling platforms) or roof planes.',
  enabled: (app, refs) => ownersOfSelection(app, refs).some((o) => !isRetained(app.store.data, o)),
  run: (app, refs) => {
    const owners = new Set(ownersOfSelection(app, refs).filter((o) => !isRetained(app.store.data, o)));
    const s = framingSettings(app.store.data.settings);
    const frozen = new Set([...owners].filter((o) => !isLive(app.store, s, o)));
    if (!frozen.size) {
      app.ui.toast('This framing rebuilds automatically, so it is already up to date.');
      return;
    }
    const derived = derivedFraming(app).members;
    let n = 0;
    app.store.commit((d) => (n = storeOwners(d, derived, frozen)));
    app.ui.toast(`Framing built: ${n} members.`, 'success');
  },
});

/** Wall, platform or roof plane owners of selected built framing members (drawn members have none). */
function parentOwners(app: App, refs: EntityRef[]): string[] {
  const out = new Set<string>();
  for (const r of refs) {
    if (r.type !== 'framing-member') continue;
    const owner = findStored(app.store.data, r.id)?.owner;
    if (owner && !isRetained(app.store.data, owner)) out.add(owner);
  }
  return [...out];
}

registerEditTool({
  id: 'framing.buildParent',
  label: 'Build Framing for Parent Object(s)',
  icon: 'framing.settings',
  order: 331,
  types: ['framing-member'],
  description: 'Rebuild the framing of the wall, floor or ceiling platform, or roof plane the selected framing members were built for. Edits to that framing are replaced.',
  enabled: (app, refs) => parentOwners(app, refs).length > 0,
  run: (app, refs) => {
    const owners = new Set(parentOwners(app, refs));
    if (!owners.size) return;
    const derived = derivedFraming(app).members;
    let n = 0;
    app.store.commit((d) => {
      // An owner that produces no framing any more just loses its old members.
      const producing = new Set([...owners].filter((o) => derived.some((m) => m.owner === o)));
      dropOwners(d, (o) => owners.has(o) && !producing.has(o));
      n = storeOwners(d, derived, producing);
    });
    app.select(null);
    app.ui.toast(`Framing rebuilt: ${n} members.`, 'success');
  },
});

// ---------------------------------------------------------------------------
// Feature start-up

/**
 * Once an edit has stored a selected automatic member, select the stored
 * member itself (so the plan outlines it), after the drag or dialog is over.
 */
function followStoredCopies(app: App): void {
  const store = app.store;
  if (store.previewing || store.inTransaction) return;
  const sel = app.selection ?? [];
  if (!sel.some((r) => r.type === 'framing-member' && isAutoId(r.id))) return;
  let changed = false;
  const next = sel.map((r) => {
    const sm = r.type === 'framing-member' && isAutoId(r.id) ? storedFor(store.data, r.id) : undefined;
    if (!sm) return r;
    changed = true;
    return { type: 'framing-member', id: sm.id };
  });
  if (changed) app.select(next);
}

registerFeature({
  id: 'framing',
  init(app) {
    bindAutoFraming(app);
    app.store.onChange(() => followStoredCopies(app));
    // Framing is only generated while its 3D layer is visible: build it when the layer is turned on.
    app.store.onChange(() => {
      if (!framing3d.built && app.isLayerVisible3d('framing')) app.view3d.requestRebuild();
    });
    try {
      initAutoSelection(app);
    } catch (err) {
      console.error('Framing selection outline failed', err);
    }
  },
});
