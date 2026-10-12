// Plumbing and HVAC layouts: pipes (cold, hot, drain, vent, gas) and ducts
// (supply, return, flex) drawn as runs on each floor with the Pipe and Duct
// tools; Mechanical/Plumbing and Mechanical/HVAC library items; Connect
// Fixtures and Connect Registers auto-routing (routed again when fixtures
// move); plumbing and HVAC schedules; estimator lines; Pipe/Duct defaults in
// Default Settings; layers (hidden in 3D until shown) with Plumbing Plan /
// HVAC Plan layer sets, and an X-ray 3D view that ghosts the building.

import './style.css';
import type { App } from '../../core/app';
import {
  materialDefs,
  registerBuilder3D,
  registerCommand,
  registerDefaultsSection,
  registerDrawer,
  registerFeature,
  registerLayer,
  registerMaterial,
  registerMigration,
  registerNormalizer,
  registerTool,
  registerToolGroup,
} from '../../core/registry';
import { isMetric } from '../../core/units';
import { applyXray, buildRuns, disposeXrayEdges, setXrayRuns, type XrayObjectLook } from './build3d';
import { MEP_ITEMS } from './catalog';
import { autoRunsOn, connectFixtures, connectRegisters, followAttachments, followFixtures } from './connect';
import { drawRun } from './draw2d';
import './entity';
import { specFields } from './fields';
import { hasPlumbing } from './fixtures';
import { ALL_KINDS, findTees, isRunKind, kindInfo, sanitizeDefaults, sanitizeRun, type RunKind } from './model';
import { showSchedule } from './schedules';
import { heightAboveFloor, runsOn } from './store';
import { defaultsId, ductTool, kindDefaults, openMepDefaults, pipeTool, setKindDefaults, toolKind } from './tools';

// ---------------------------------------------------------------------------
// Layers, tools

registerLayer({ id: 'plumbing', name: 'Plumbing', group: 'Mechanical', order: 65, has3d: true, visible3d: false });
registerLayer({ id: 'hvac', name: 'HVAC', group: 'Mechanical', order: 66, has3d: true, visible3d: false });
registerToolGroup({ id: 'plumbing', label: 'Plumbing & HVAC', order: 65 });
registerTool(pipeTool);
registerTool(ductTool);

// Fallback looks for the canonical materials used here; the Materials feature replaces them with textured ones.
const FALLBACK_MATERIALS: [string, string, string, number, number][] = [
  ['paint-blue', 'Paint, Blue', '#3d6fb6', 0.6, 0],
  ['paint-red', 'Paint, Red', '#b8332b', 0.6, 0],
  ['paint-yellow', 'Paint, Yellow', '#e2b628', 0.6, 0],
  ['paint-cream', 'Paint, Cream', '#efe6cf', 0.8, 0],
  ['paint-greige', 'Paint, Greige', '#cfc8ba', 0.75, 0],
  ['paint-gray', 'Paint, Gray', '#a7a9ab', 0.7, 0],
  ['paint-charcoal', 'Paint, Charcoal', '#3d3f42', 0.7, 0],
  ['plastic-white', 'Plastic, White', '#f1f0ec', 0.45, 0],
  ['plastic-black', 'Plastic, Black', '#222324', 0.5, 0],
  ['metal-copper', 'Copper', '#c27c50', 0.4, 0.5],
  ['metal-brass', 'Brass', '#c2a660', 0.4, 0.5],
  ['metal-galvanized', 'Galvanized Steel', '#c3c7ca', 0.5, 0.35],
  ['metal-aluminum', 'Aluminum', '#d3d6d9', 0.4, 0.4],
  ['metal-black', 'Metal, Black', '#2a2a2b', 0.55, 0.4],
  ['metal-iron', 'Cast Iron', '#4a4846', 0.75, 0.3],
  ['metal-chrome', 'Chrome', '#e3e5e7', 0.15, 0.6],
];
for (const [id, name, color, roughness, metalness] of FALLBACK_MATERIALS) {
  if (!materialDefs.get(id)) registerMaterial({ id, name, category: id.startsWith('paint') ? 'Paint' : id.startsWith('metal') ? 'Metals' : 'Plastic & Ceramic', color, roughness, metalness });
}

// ---------------------------------------------------------------------------
// Data

/**
 * Plan views keep to their own trade: the Electrical and Framing Plans hide
 * pipes and ducts, the Plumbing and HVAC Plans hide electrical connections
 * (and each other) and, like the other printed trade plans, roof planes.
 * Applied once per plan; keys the user already set stay. (The layout
 * feature's own roof patch for trade plans runs before these sets exist.)
 */
const LAYER_SET_PATCHES: Record<string, Record<string, boolean>> = {
  'electrical-plan': { plumbing: false, hvac: false },
  'framing-plan': { plumbing: false, hvac: false },
  'plumbing-plan': { hvac: false, electrical: false, 'electrical-wiring': false, roof: false, 'roof-trim': false },
  'hvac-plan': { plumbing: false, electrical: false, 'electrical-wiring': false, roof: false, 'roof-trim': false },
};
export const MEP_LAYER_SETS_VERSION = 3;

registerMigration((d) => {
  if (!Array.isArray(d.mepRuns)) d.mepRuns = [];
  // Plumbing Plan and HVAC Plan layer sets, added once per plan (deleting them sticks).
  if (!d.mepLayerSets) {
    if (!d.layerSets.some((s) => s.id === 'plumbing-plan')) d.layerSets.push({ id: 'plumbing-plan', name: 'Plumbing Plan', overrides: { ...LAYER_SET_PATCHES['plumbing-plan'] } });
    if (!d.layerSets.some((s) => s.id === 'hvac-plan')) d.layerSets.push({ id: 'hvac-plan', name: 'HVAC Plan', overrides: { ...LAYER_SET_PATCHES['hvac-plan'] } });
    d.mepLayerSets = true;
  }
  if ((d.mepLayerSetsVersion ?? 0) < MEP_LAYER_SETS_VERSION) {
    for (const [id, patch] of Object.entries(LAYER_SET_PATCHES)) {
      const set = d.layerSets.find((s) => s.id === id);
      if (!set) continue;
      for (const [layer, on] of Object.entries(patch)) if (set.overrides[layer] === undefined) set.overrides[layer] = on;
    }
    d.mepLayerSetsVersion = MEP_LAYER_SETS_VERSION;
  }
  // Pipe/Duct defaults: keep valid values only.
  const defs = d.settings.mepDefaults as unknown;
  if (defs !== undefined) {
    if (!defs || typeof defs !== 'object') delete d.settings.mepDefaults;
    else {
      const out: NonNullable<typeof d.settings.mepDefaults> = {};
      for (const [k, v] of Object.entries(defs as Record<string, unknown>)) if (isRunKind(k)) out[k] = sanitizeDefaults(k, v);
      d.settings.mepDefaults = out;
    }
  }
  if (d.mepAuto !== undefined && (!d.mepAuto || typeof d.mepAuto !== 'object' || Array.isArray(d.mepAuto))) delete d.mepAuto;
});

registerNormalizer((d) => {
  if (!d.mepRuns) return;
  const levels = new Set(d.levels.map((l) => l.id));
  d.mepRuns = d.mepRuns.filter((r) => sanitizeRun(r, levels));
  // Auto-routed runs follow their fixtures, equipment and walls; drawn runs keep their ends on the fixtures they were drawn to.
  followFixtures(d);
  followAttachments(d);
  d.mepRuns = d.mepRuns.filter((r) => r.pts.length >= 2);
});

// ---------------------------------------------------------------------------
// Plan and 3D

registerDrawer({
  id: 'plumbing-hvac',
  order: 55,
  draw(app, d, level, opts) {
    if (opts.ghost) return;
    const runs = runsOn(app, level.id);
    if (!runs.length) return;
    const tees = new Map<string, { x: number; y: number }[]>();
    for (const t of findTees(runs)) tees.set(t.runId, [...(tees.get(t.runId) ?? []), t.at]);
    const metric = isMetric();
    // Ducts first so pipes read on top of them.
    const sorted = [...runs].sort((a, b) => Number(kindInfo(a.kind).family === 'pipe') - Number(kindInfo(b.kind).family === 'pipe'));
    for (const r of sorted) {
      d.with({ layer: kindInfo(r.kind).layer, ref: { type: 'run', id: r.id }, pick: 3 }, () =>
        drawRun(d, r, { zoom: opts.zoom, metric, tees: tees.get(r.id), heightAboveFloor: heightAboveFloor(app, r) }),
      );
    }
  },
});

registerBuilder3D({
  id: 'plumbing-hvac',
  order: 55,
  build: (ctx) => buildRuns(ctx, ctx.plan.mepRuns ?? []),
});

// ---------------------------------------------------------------------------
// Pipe and Duct defaults (Default Settings > Plumbing and HVAC)

ALL_KINDS.forEach((kind, i) => {
  const info = kindInfo(kind);
  registerDefaultsSection({
    id: defaultsId(kind),
    title: info.title,
    order: 650 + i,
    path: ['Plumbing and HVAC', info.title],
    keywords: ['plumbing', 'hvac', info.family, info.label.toLowerCase(), 'size', 'material'],
    // Every field but the system picker (a section is one system).
    fields: (app) => specFields(kindDefaults(app.store.data, kind), (patch) => setKindDefaults(app, kind, patch), { resetSizeOnKind: false }).slice(1),
  });
});

// ---------------------------------------------------------------------------
// Commands

let xray = false;
let joistHintShown = false;

function set3d(app: App, layer: string, on: boolean): void {
  const before = app.store.revision;
  app.store.mutateWithoutHistory((d) => {
    d.layers3d[layer] = on;
  });
  app.view3d.acceptRevision(before);
  app.ui.refreshPanels();
}

function toggle3d(app: App, layer: 'plumbing' | 'hvac'): void {
  const on = !app.isLayerVisible3d(layer);
  set3d(app, layer, on);
  if (on && !xray && !joistHintShown && runsOn(app, app.levelId).some((r) => r.elevation !== 'custom')) {
    joistHintShown = true;
    app.ui.toast('Runs in floor joists and ceilings are hidden inside the structure: 3D > Plumbing & HVAC X-Ray shows them through the building.');
  }
}

/** Start the Pipe/Duct tool with a given system. */
function drawKind(app: App, kind: RunKind): void {
  const family = kindInfo(kind).family;
  toolKind[family] = kind;
  app.setTool(family === 'duct' ? 'duct' : 'pipe');
  app.ui.refreshPanels();
}

const PIPE_MENU: [RunKind, string][] = [
  ['cold', 'Cold Water Pipe'],
  ['hot', 'Hot Water Pipe'],
  ['drain', 'Drain Pipe'],
  ['vent', 'Vent Pipe'],
  ['gas', 'Gas Pipe'],
];
PIPE_MENU.forEach(([kind, label], i) => registerCommand({ id: `plumbing.draw.${kind}`, label, menu: 'Build/Plumbing', order: 61 + i * 0.1, separator: i === 0, run: (app) => drawKind(app, kind) }));

const DUCT_MENU: [RunKind, string][] = [
  ['supply-duct', 'Supply Duct'],
  ['return-duct', 'Return Duct'],
  ['flex-duct', 'Flex Duct'],
];
DUCT_MENU.forEach(([kind, label], i) => registerCommand({ id: `hvac.draw.${kind}`, label, menu: 'Build/HVAC', order: 61 + i * 0.1, separator: i === 0, run: (app) => drawKind(app, kind) }));

registerCommand({ id: 'plumbing.connect', label: 'Connect Fixtures…', menu: 'Build/Plumbing', order: 63, separator: true, run: (app) => connectFixtures(app) });
registerCommand({ id: 'hvac.connect', label: 'Connect Registers…', menu: 'Build/HVAC', order: 63.5, run: (app) => connectRegisters(app) });
registerCommand({
  id: 'plumbing.removeAuto',
  label: 'Remove Auto-Routed Pipes',
  menu: 'Build/Plumbing',
  order: 64,
  enabled: (app) => autoRunsOn(app, app.levelId).length > 0,
  run(app) {
    const runs = autoRunsOn(app, app.levelId);
    const ducts = runs.filter((r) => kindInfo(r.kind).family === 'duct').length;
    const pipes = runs.length - ducts;
    app.store.commit((d) => {
      d.mepRuns = (d.mepRuns ?? []).filter((r) => !(r.auto && r.levelId === app.levelId));
      if (d.mepAuto) delete d.mepAuto[app.levelId];
    });
    const parts = [pipes ? `${pipes} pipe${pipes === 1 ? '' : 's'}` : '', ducts ? `${ducts} duct${ducts === 1 ? '' : 's'}` : ''].filter(Boolean);
    app.ui.toast(`Removed ${parts.join(' and ')} routed by Connect Fixtures and Connect Registers.`, 'success');
  },
});
registerCommand({
  id: 'plumbing.defaults',
  label: 'Plumbing and HVAC Defaults…',
  menu: 'Build/Plumbing',
  order: 65,
  run: (app) => openMepDefaults(app, app.tool === 'duct' ? toolKind.duct : toolKind.pipe),
});
registerCommand({ id: 'plumbing.schedule', label: 'Plumbing Fixture Schedule…', menu: 'Build/Plumbing', order: 66, separator: true, run: (app) => showSchedule(app, 'plumbing-fixture-schedule') });
registerCommand({ id: 'hvac.schedule', label: 'HVAC Schedule…', menu: 'Build/HVAC', order: 66, separator: true, run: (app) => showSchedule(app, 'hvac-schedule') });

registerCommand({ id: 'plumbing.show3d', label: 'Show Plumbing', menu: '3D', order: 60, separator: true, checked: (app) => app.isLayerVisible3d('plumbing'), run: (app) => toggle3d(app, 'plumbing') });
registerCommand({ id: 'hvac.show3d', label: 'Show HVAC', menu: '3D', order: 61, checked: (app) => app.isLayerVisible3d('hvac'), run: (app) => toggle3d(app, 'hvac') });
registerCommand({
  id: 'mep.xray',
  label: 'Plumbing & HVAC X-Ray',
  menu: '3D',
  order: 62,
  checked: () => xray,
  run(app) {
    xray = !xray;
    setXrayRuns(xray);
    if (xray) {
      if (!app.isLayerVisible3d('plumbing')) set3d(app, 'plumbing', true);
      if (!app.isLayerVisible3d('hvac')) set3d(app, 'hvac', true);
    }
    app.view3d.requestRebuild();
    app.ui.toast(xray ? 'X-ray on: the building is ghosted so pipes and ducts show through, colour-coded as in the plan.' : 'X-ray off.');
  },
});

/** X-ray look of a library object: mechanical equipment solid, plumbing fixtures a firm ghost, the rest faint. */
function xrayLook(app: App, id: string): XrayObjectLook {
  const o = app.store.data.objects.find((x) => x.id === id);
  if (!o) return 'ghost';
  if (MEP_ITEMS.has(o.catalogId)) return 'solid';
  return hasPlumbing(o) ? 'fixture' : 'ghost';
}

registerFeature({
  id: 'plumbing-hvac',
  init(app) {
    app.view3d.onRebuild.push(() => {
      // The previous build's edge lines went with its root.
      disposeXrayEdges();
      if (!xray) return;
      const b = app.view3d.bounds;
      applyXray(app.view3d.root, app.view3d.ground, (id) => xrayLook(app, id), b.isEmpty() ? undefined : b.min.y);
    });
  },
});
