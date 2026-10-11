// Framing: wall, floor, ceiling and roof framing derived from the model —
// studs, plates, headers, cripples and rough sills in walls; joists, rim
// joists, blocking and subfloor outlines in floor platforms; ceiling joists
// under unfloored space; rafters, ridges, hips, valleys, subfascia, collar
// ties or trusses under roof planes. Shown in 3D on the 'framing' layer
// (3D > Framing Overview hides every surface), as a framing plan in 2D
// ('framing' / 'framing-labels' layers and the "Framing Plan" layer set),
// listed by the estimator and the Framing Schedule. Only the settings
// (Build > Framing > Framing Settings) are stored in the plan.

import * as THREE from 'three';
import type { App } from '../../core/app';
import type { EntityRef } from '../../core/drawing';
import type { PlanData } from '../../core/model';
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
  registerProps,
  registerSchedule,
  type Field,
  type PropSection,
} from '../../core/registry';
import { formatLength } from '../../core/units';
import { framingEstimate } from './estimate';
import { floorJoistSize, hasFloorFraming } from './floors';
import { IJOIST_ORDER, LUMBER, LUMBER_ORDER, lumber, studStock } from './lumber';
import { memberLength, memberRun, type Member, type MemberGroup } from './members';
import { membersEdges, membersGeometry, outlineGeometry } from './mesh';
import { framingModel } from './model';
import { drawFramingPlan } from './plan2d';
import { FRAMING_DEFAULTS, framingSettings, migrateFramingSettings, normalizeFramingSettings, type FramingSettings } from './settings';
import { isFramedWall, wallStrip } from './walls';

export { buildFraming, framingModel } from './model';
export type { FramingModel, Member } from './members';
export { framingSettings } from './settings';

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

// Simple fallbacks; the Materials feature supplies textured versions.
registerMaterial({ id: 'lumber-spf', name: 'Lumber (SPF)', category: 'Wood & Lumber', color: '#dcbf8f', roughness: 0.82 });
registerMaterial({ id: 'osb', name: 'OSB', category: 'Wood & Lumber', color: '#c79f62', roughness: 0.9 });

export const FRAMING_LAYER_SET = 'framing-plan';

// ---------------------------------------------------------------------------
// Data: settings defaults, the Framing Plan layer set

registerMigration((d: PlanData) => {
  migrateFramingSettings(d);
  if (!d.layerSets.some((s) => s.id === FRAMING_LAYER_SET)) {
    d.layerSets.push({
      id: FRAMING_LAYER_SET,
      name: 'Framing Plan',
      overrides: { framing: true, 'framing-labels': true, rooms: false, 'room-labels': false, objects: false },
    });
  }
});
registerNormalizer(normalizeFramingSettings);

// ---------------------------------------------------------------------------
// 2D framing plan

registerDrawer({ id: 'framing', order: 65, draw: drawFramingPlan });

// ---------------------------------------------------------------------------
// 3D

/** Was framing generated in the last 3D build? (It is skipped while the layer is hidden.) */
let builtWithFraming = false;
let edgeMaterial: THREE.LineBasicMaterial | null = null;
let lineMaterial: THREE.LineBasicMaterial | null = null;

registerBuilder3D({
  id: 'framing',
  order: 45,
  build(ctx) {
    const app = ctx.app;
    builtWithFraming = app.isLayerVisible3d('framing');
    if (!builtWithFraming) return;
    const model = framingModel(app);
    const buckets = new Map<string, { members: Member[]; group: MemberGroup; levelId: string; ref?: EntityRef }>();
    for (const m of model.members) {
      const key = `${m.levelId}|${m.group}|${m.ref ? `${m.ref.type}:${m.ref.id}` : ''}`;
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
  },
});

// ---------------------------------------------------------------------------
// Estimating and schedule

registerEstimator({ id: 'framing', estimate: (app) => framingEstimate(framingModel(app)) });

const ROLE_NAMES: Record<Member['role'], string> = {
  stud: 'Stud',
  'end-stud': 'Stud (end)',
  'corner-stud': 'Stud (corner/backing)',
  king: 'King stud',
  jack: 'Jack stud',
  cripple: 'Cripple',
  'bottom-plate': 'Bottom plate',
  'top-plate': 'Top plate',
  header: 'Header ply',
  'rough-sill': 'Rough sill',
  'floor-joist': 'Floor joist',
  'rim-joist': 'Rim joist',
  blocking: 'Blocking',
  'trimmer-joist': 'Trimmer joist',
  'hole-header': 'Header (floor/roof opening)',
  'ceiling-joist': 'Ceiling joist',
  rafter: 'Rafter',
  ridge: 'Ridge board',
  hip: 'Hip rafter',
  valley: 'Valley rafter',
  subfascia: 'Subfascia',
  'collar-tie': 'Collar tie',
  'truss-chord': 'Truss chord',
  'truss-web': 'Truss web',
};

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
// Settings dialog

const studOptions = (auto: string): { value: string; label: string }[] => [
  { value: 'auto', label: auto },
  ...['2x3', '2x4', '2x6', '2x8'].map((s) => ({ value: s, label: s })),
];
const lumberOptions = LUMBER_ORDER.filter((s) => s !== '2x3').map((s) => ({ value: s, label: s }));
const joistOptions = [
  { value: 'auto', label: 'Automatic (fits the floor thickness)' },
  ...lumberOptions.filter((o) => o.value !== '2x4'),
  ...IJOIST_ORDER.map((s) => ({ value: s, label: LUMBER[s].label })),
];

function settingsSections(draft: FramingSettings): PropSection[] {
  const set = <K extends keyof FramingSettings>(k: K) => (v: FramingSettings[K]): void => {
    draft[k] = v;
  };
  const header: Field[] = [];
  draft.headerTable.forEach((row, i) => {
    const last = i === draft.headerTable.length - 1;
    if (!last) {
      header.push({
        kind: 'length',
        label: `Openings up to`,
        value: row.upTo,
        min: 6,
        set: (v) => {
          draft.headerTable[i] = { ...draft.headerTable[i], upTo: v };
        },
      });
    }
    header.push({
      kind: 'select',
      label: last ? 'Wider openings' : `  … header`,
      value: row.size,
      options: lumberOptions.filter((o) => o.value !== '2x4'),
      set: (v) => {
        draft.headerTable[i] = { ...draft.headerTable[i], size: v };
      },
    });
  });
  return [
    {
      title: 'Walls',
      fields: [
        { kind: 'length', label: 'Stud spacing (on centre)', value: draft.studSpacing, min: 8, max: 48, set: set('studSpacing') },
        { kind: 'select', label: 'Exterior wall studs', value: draft.exteriorStudSize, options: studOptions('Automatic (wall type, else 2x6 in walls 6" or thicker)'), set: set('exteriorStudSize') },
        { kind: 'select', label: 'Interior wall studs', value: draft.interiorStudSize, options: studOptions('Automatic (wall type, else 2x4 in walls under 6")'), set: set('interiorStudSize') },
        {
          kind: 'select',
          label: 'Top plates',
          value: String(draft.topPlates),
          options: [
            { value: '1', label: 'Single' },
            { value: '2', label: 'Double' },
            { value: '3', label: 'Triple' },
          ],
          set: (v) => (draft.topPlates = Number(v)),
        },
        {
          kind: 'select',
          label: 'Bottom plates',
          value: String(draft.bottomPlates),
          options: [
            { value: '1', label: 'Single' },
            { value: '2', label: 'Double' },
          ],
          set: (v) => (draft.bottomPlates = Number(v)),
        },
        { kind: 'info', label: 'Wall types', value: 'A wall type\'s framing layer sets its stud size and spacing.' },
      ],
    },
    {
      title: 'Headers',
      fields: [
        {
          kind: 'select',
          label: 'Plies',
          value: String(draft.headerPlies),
          options: [1, 2, 3].map((n) => ({ value: String(n), label: `${n} (e.g. ${n}-2x10)` })),
          set: (v) => (draft.headerPlies = Number(v)),
        },
        ...header,
      ],
    },
    {
      title: 'Floors & Ceilings',
      fields: [
        { kind: 'length', label: 'Joist spacing (on centre)', value: draft.joistSpacing, min: 8, max: 48, set: set('joistSpacing') },
        { kind: 'select', label: 'Floor joists', value: draft.joistSize, options: joistOptions, set: set('joistSize') },
        { kind: 'select', label: 'Ceiling joists', value: draft.ceilingJoistSize, options: lumberOptions, set: set('ceilingJoistSize') },
        { kind: 'checkbox', label: 'Rim joists', value: draft.rimJoists, set: set('rimJoists') },
        { kind: 'checkbox', label: 'Blocking at mid-span', value: draft.midspanBlocking, set: set('midspanBlocking') },
        {
          kind: 'select',
          label: 'Lowest floor platform',
          value: draft.frameFirstFloor,
          options: [
            { value: 'auto', label: 'Automatic (framed over a crawlspace)' },
            { value: 'yes', label: 'Always framed' },
            { value: 'no', label: 'Slab (not framed)' },
          ],
          set: (v) => (draft.frameFirstFloor = v as FramingSettings['frameFirstFloor']),
        },
      ],
    },
    {
      title: 'Roof',
      fields: [
        { kind: 'length', label: 'Rafter / truss spacing', value: draft.rafterSpacing, min: 8, max: 48, set: set('rafterSpacing') },
        { kind: 'checkbox', label: 'Collar ties', value: draft.collarTies, set: set('collarTies') },
        { kind: 'info', label: 'Rafters', value: 'Sized from each roof plane\'s rafter depth; planes framed with trusses get trusses.' },
      ],
    },
  ];
}

async function openFramingSettings(app: App): Promise<void> {
  const draft: FramingSettings = JSON.parse(JSON.stringify(framingSettings(app.store.data.settings)));
  const r = await app.ui.dialog({
    title: 'Framing Settings',
    width: '520px',
    body: (el) => {
      const p = document.createElement('p');
      p.className = 'muted';
      p.textContent = 'Framing is generated from the walls, floors and roof planes whenever it is shown (3D > Framing Overview, or the Framing layers). These settings are saved with the plan.';
      el.append(p);
    },
    sections: settingsSections(draft),
    buttons: [
      { id: 'defaults', label: 'Reset to Defaults' },
      { id: 'cancel', label: 'Cancel' },
      { id: 'ok', label: 'Apply', primary: true },
    ],
  });
  if (r === 'defaults') {
    app.store.commit((d) => Object.assign(d.settings, JSON.parse(JSON.stringify(FRAMING_DEFAULTS))));
    app.ui.toast('Framing settings reset to defaults.');
    return;
  }
  if (r !== 'ok') return;
  draft.headerTable = draft.headerTable.map((row, i, all) => (i === all.length - 1 ? { ...row, upTo: 9999 } : row)).sort((a, b) => a.upTo - b.upTo);
  app.store.commit((d) => Object.assign(d.settings, JSON.parse(JSON.stringify(draft))));
}

registerDefaultsSection({
  id: 'framing',
  title: 'Framing',
  order: 50,
  fields: (app) => {
    const s = framingSettings(app.store.data.settings);
    const commit = (fn: (x: PlanData['settings']) => void): void => app.store.commit((d) => fn(d.settings));
    return [
      { kind: 'length', label: 'Stud spacing', value: s.studSpacing, min: 8, max: 48, set: (v) => commit((x) => (x.studSpacing = v)) },
      { kind: 'length', label: 'Joist spacing', value: s.joistSpacing, min: 8, max: 48, set: (v) => commit((x) => (x.joistSpacing = v)) },
      { kind: 'length', label: 'Rafter / truss spacing', value: s.rafterSpacing, min: 8, max: 48, set: (v) => commit((x) => (x.rafterSpacing = v)) },
      { kind: 'info', label: 'More', value: 'Build > Framing > Framing Settings…' },
    ];
  },
});

// ---------------------------------------------------------------------------
// Views: Framing Overview, Show Framing, Framing Plan

/** 3D layers left on in the framing overview (besides framing). */
const OVERVIEW_KEEP = new Set(['framing', 'ground', 'terrain']);

function overviewActive(app: App): boolean {
  const stash = app.store.data.framingOverview;
  if (!stash || !app.isLayerVisible3d('framing')) return false;
  return Object.keys(stash.layers).every((id) => !app.isLayerVisible3d(id));
}

/** Change 3D layer visibility (not undoable) and refresh the 3D view and panels. */
function mutate3d(app: App, fn: (d: PlanData) => void): void {
  const before = app.store.revision;
  app.store.mutateWithoutHistory(fn);
  if (app.isLayerVisible3d('framing') && !builtWithFraming) app.view3d.requestRebuild();
  app.view3d.acceptRevision(before);
  app.ui.refreshPanels();
}

function toggleOverview(app: App): void {
  if (overviewActive(app)) {
    const stash = app.store.data.framingOverview!;
    mutate3d(app, (d) => {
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
  mutate3d(app, (d) => {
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
    mutate3d(app, (d) => {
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

let layerSetBeforePlan: string | null = null;

registerCommand({
  id: 'framing.settings',
  label: 'Framing Settings…',
  menu: 'Build/Framing',
  order: 1,
  run: (app) => openFramingSettings(app),
});

registerCommand({
  id: 'framing.plan',
  label: 'Framing Plan (2D)',
  menu: 'Build/Framing',
  order: 10,
  separator: true,
  checked: (app) => app.store.data.activeLayerSet === FRAMING_LAYER_SET,
  run: (app) => {
    const d0 = app.store.data;
    const on = d0.activeLayerSet === FRAMING_LAYER_SET;
    const back = layerSetBeforePlan && d0.layerSets.some((s) => s.id === layerSetBeforePlan) ? layerSetBeforePlan : d0.layerSets.find((s) => s.id !== FRAMING_LAYER_SET)?.id;
    if (!on) layerSetBeforePlan = d0.activeLayerSet;
    mutate3d(app, (d) => {
      if (on) d.activeLayerSet = back ?? d.layerSets[0].id;
      else {
        if (!d.layerSets.some((s) => s.id === FRAMING_LAYER_SET)) {
          d.layerSets.push({ id: FRAMING_LAYER_SET, name: 'Framing Plan', overrides: { framing: true, 'framing-labels': true, rooms: false, 'room-labels': false, objects: false } });
        }
        d.activeLayerSet = FRAMING_LAYER_SET;
      }
    });
    if (!on && app.layout === '3d') app.setLayout('split');
  },
});

registerCommand({ id: 'framing.overview2', label: 'Framing Overview (3D)', menu: 'Build/Framing', order: 11, checked: overviewActive, run: toggleOverview });

// ---------------------------------------------------------------------------
// Property panel sections

const plural = (n: number, word: string): string => `${n} ${word}${n === 1 ? '' : 's'}`;

registerProps({
  id: 'framing-wall',
  type: 'wall',
  order: 60,
  sections(app, ref) {
    const w = app.store.wall(ref.id);
    if (!w) return null;
    const d = app.store.data;
    if (!isFramedWall(d, w)) return { title: 'Framing', order: 60, collapsed: true, fields: [{ kind: 'info', label: 'Framing', value: 'Not stud-framed' }] };
    const exterior = app.store.exteriorWalls(w.levelId).some((x) => x.id === w.id);
    const st = wallStrip(d, w, exterior, framingSettings(d.settings));
    const ms = framingModel(app).members.filter((m) => m.group === 'wall' && (m.ref?.id === w.id || (m.ref?.type === 'opening' && app.store.opening(m.ref.id)?.wallId === w.id)));
    const n = (...roles: Member['role'][]): number => ms.filter((m) => roles.includes(m.role)).length;
    const studs = ms.filter((m) => m.role === 'stud' || m.role === 'end-stud' || m.role === 'corner-stud');
    const precut = studs.length ? studStock(memberLength(studs[0])).label : '—';
    const headers = ms.filter((m) => m.role === 'header' && m.label).map((m) => `${m.label!.replace(' HDR', '')} × ${formatLength(memberRun(m))}`);
    return {
      title: 'Framing',
      order: 60,
      collapsed: true,
      fields: [
        { kind: 'info', label: 'Studs', value: `${st.size} @ ${st.spacing}" O.C.${st.typed ? ' (wall type)' : ''}` },
        { kind: 'info', label: 'Stud count', value: `${n('stud', 'end-stud', 'corner-stud')} (${precut})` },
        { kind: 'info', label: 'Openings', value: n('king', 'jack') ? `${plural(n('king'), 'king')}, ${plural(n('jack'), 'jack')}, ${plural(n('cripple'), 'cripple')}` : 'None' },
        { kind: 'info', label: 'Headers', value: headers.length ? headers.join(', ') : 'None' },
        { kind: 'info', label: 'Plates', value: `${n('bottom-plate') ? 'Bottom' : '—'} + ${framingSettings(d.settings).topPlates === 2 ? 'double' : framingSettings(d.settings).topPlates === 3 ? 'triple' : 'single'} top` },
        { kind: 'button', label: 'Framing Settings…', run: () => void openFramingSettings(app) },
      ],
    };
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
    const isDoor = o.kind === 'door' || (o.kind === 'opening' && o.sill < 1);
    const gap = isDoor ? 1 : 0.5;
    return {
      title: 'Framing',
      order: 60,
      collapsed: true,
      fields: [
        { kind: 'info', label: 'Header', value: `${hdr.label!.replace(' HDR', '')}, ${formatLength(memberRun(hdr))} long` },
        { kind: 'info', label: 'Rough opening', value: `${formatLength(o.width + 2 * gap)} × ${formatLength(o.height + (isDoor ? gap : 2 * gap))}` },
        { kind: 'info', label: 'Each side', value: `${plural(ms.filter((m) => m.role === 'jack').length / 2, 'jack')} + 1 king` },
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
    const s = framingSettings(app.store.data.settings);
    const ms = framingModel(app).members.filter((m) => m.ref?.type === 'room' && m.ref.id === room.id);
    const floor = ms.filter((m) => m.role === 'floor-joist');
    const ceiling = ms.filter((m) => m.role === 'ceiling-joist');
    const fields: Field[] = [];
    if (hasFloorFraming(app.store, level, s)) {
      const size = lumber(floorJoistSize(s, level)).label;
      fields.push({ kind: 'info', label: 'Floor joists', value: floor.length ? `${floor.length} × ${size} @ ${s.joistSpacing}" O.C., ${formatLength(Math.max(...floor.map(memberRun)))} span` : `${size} (none here)` });
    } else fields.push({ kind: 'info', label: 'Floor', value: 'On slab / foundation' });
    fields.push({
      kind: 'info',
      label: 'Ceiling joists',
      value: ceiling.length ? `${ceiling.length} × ${lumber(s.ceilingJoistSize).label} @ ${s.joistSpacing}" O.C.` : 'None (floor or trusses above)',
    });
    return { title: 'Framing', order: 60, collapsed: true, fields };
  },
});

// ---------------------------------------------------------------------------
// Feature start-up

registerFeature({
  id: 'framing',
  init(app) {
    // Framing is only generated while its 3D layer is visible: build it when the layer is turned on.
    app.store.onChange(() => {
      if (!builtWithFraming && app.isLayerVisible3d('framing')) app.view3d.requestRebuild();
    });
  },
});
