// The Build Framing dialog (Build > Framing > Build Framing…), paneled like
// Chief Architect's dialogs: BUILD FRAMING (Automatically Rebuild Framing and
// Build Framing Once check boxes), a panel per floor (its subfloor platform
// and the ceiling above it), WALL, OPENINGS, ROOF, TRUSSES and MANUAL
// FRAMING. Settings apply live inside one transaction: OK keeps them (one
// undo step) and builds what was checked under Build Framing Once; Cancel
// rolls everything back.

import type { App } from '../../core/app';
import type { Level, PlanData } from '../../core/model';
import type { Field } from '../../core/registry';
import { PaneledDialog, type PanelDef, type PanelGroup } from '../../core/ui/paneled';
import { formatLength } from '../../core/units';
import { buildOnce, dropOwners } from './build';
import { spacingField } from './fields';
import { floorJoistSize, hasFloorFraming, SUBFLOOR } from './floors';
import { autoJoistSize, IJOIST_ORDER, LUMBER, LUMBER_ORDER, lumber } from './lumber';
import { assemblyOf } from './members';
import { derivedFraming, framingModel } from './model';
import { isRetained, storedOf } from './objects';
import { ASSEMBLIES, FRAMING_DEFAULTS, framingSettings, platformSettings, type Assembly, type FramingSettings, type LevelFraming } from './settings';
import { framing3d, mutateView, setFramingPlan } from './view';

const NAMES: Record<Assembly, string> = { floor: 'Floor', ceiling: 'Ceiling', wall: 'Wall', roof: 'Roof' };

const lumberOptions = LUMBER_ORDER.filter((s) => s !== '2x3').map((s) => ({ value: s, label: s }));
const joistOptions = [...lumberOptions.filter((o) => o.value !== '2x4'), ...IJOIST_ORDER.map((s) => ({ value: s, label: LUMBER[s].label }))];
const studOptions = (auto: string): { value: string; label: string }[] => [{ value: 'auto', label: auto }, ...['2x3', '2x4', '2x6', '2x8'].map((s) => ({ value: s, label: s }))];
const bearOptions = [
  { value: 'lap', label: 'Lap (8" over the support)' },
  { value: 'butt', label: 'Butt (end to end)' },
];
const connectionOptions = [
  { value: 'standard', label: 'Standard (3 studs)' },
  { value: 'reduced', label: 'Reduced Stud (2 studs)' },
];

type SettingKey = keyof FramingSettings;

/** Commit one plan-wide framing setting. */
function setSetting<K extends SettingKey>(app: App, k: K, v: FramingSettings[K]): void {
  app.store.commit((d) => {
    (d.settings as unknown as Record<string, unknown>)[k] = JSON.parse(JSON.stringify(v));
  });
}

/** Set a per-floor override (dropped when it equals the plan default). */
function setLevel<K extends keyof LevelFraming>(app: App, levelId: string, k: K, v: LevelFraming[K], planDefault: unknown): void {
  app.store.commit((d) => {
    const l = d.levels.find((x) => x.id === levelId);
    if (!l) return;
    const f: LevelFraming = { ...(l.framing ?? {}) };
    if (v === planDefault || v === undefined) delete f[k];
    else f[k] = v;
    if (Object.keys(f).length) l.framing = f;
    else delete l.framing;
  });
}

/** Turn an assembly's automatic rebuilding on or off. Off keeps the framing it has now (built once). */
export function setAutoRebuild(app: App, a: Assembly, on: boolean): void {
  const derived = derivedFraming(app).members;
  app.store.commit((d) => {
    d.settings.framingAuto = { ...framingSettings(d.settings).framingAuto, [a]: on };
    if (on) dropOwners(d, (o) => assemblyOf(o) === a && !isRetained(d, o));
    else buildOnce(d, derived, a);
  });
}

export interface BuildRequest {
  assemblies: Assembly[];
  /** Floor / ceiling: one level id, or all. */
  floorLevel?: string;
  ceilingLevel?: string;
}

/** Build the requested assemblies once (inside a commit). Assemblies that rebuild automatically need nothing. */
export function buildFraming(app: App, req: BuildRequest): number {
  const s = framingSettings(app.store.data.settings);
  const todo = req.assemblies.filter((a) => !s.framingAuto[a]);
  if (!todo.length) return 0;
  const derived = derivedFraming(app).members;
  let n = 0;
  app.store.commit((d) => {
    for (const a of todo) {
      const level = a === 'floor' ? req.floorLevel : a === 'ceiling' ? req.ceilingLevel : undefined;
      n += buildOnce(d, derived, a, level && level !== 'all' ? (o) => o === `${a}:${level}` : undefined);
    }
  });
  return n;
}

/** After building: offer to show framing when the current view hides it (Chief does the same). */
export async function offerToShowFraming(app: App): Promise<void> {
  const in3d = app.layout === '3d' || app.layout === 'walk';
  if (in3d ? app.isLayerVisible3d('framing') : app.isLayerVisible('framing')) return;
  const ok = await app.ui.confirm('Framing is not displayed in the current view. Turn on the framing layers?', 'Turn On');
  if (!ok) return;
  if (in3d) {
    mutateView(app, (d) => (d.layers3d.framing = true));
    if (!framing3d.built) app.view3d.requestRebuild();
  } else setFramingPlan(app, true);
}

function sizeLabel(size: string): string {
  return lumber(size).label;
}

/** Panels for one floor level: its subfloor platform and the ceiling above it. */
function levelPanel(app: App, level: Level, s: FramingSettings): PanelDef {
  const store = app.store;
  const groups: PanelGroup[] = [];
  const below = store.levelBelow(level.id);
  // A basement / foundation floor at the bottom is a slab: no subfloor platform to set up.
  if (hasFloorFraming(store, level, s) || (!below && level.kind === 'floor')) {
    const ps = platformSettings(s, level, 'floor');
    const auto = autoJoistSize(level.floorThickness, SUBFLOOR);
    const fields: Field[] = [];
    if (!below) {
      fields.push({
        kind: 'select',
        label: 'Build floor framing',
        value: s.frameFirstFloor,
        options: [
          { value: 'auto', label: 'Automatic (over a crawlspace)' },
          { value: 'yes', label: 'Always' },
          { value: 'no', label: 'Never (slab)' },
        ],
        set: (v) => setSetting(app, 'frameFirstFloor', v as FramingSettings['frameFirstFloor']),
      });
    }
    fields.push(
      {
        kind: 'select',
        label: 'Joists',
        value: ps.size,
        options: [{ value: 'auto', label: `Automatic (${sizeLabel(auto)})` }, ...joistOptions],
        set: (v) => setLevel(app, level.id, 'floorSize', v, s.joistSize),
      },
      spacingField('On center spacing', ps.spacing, (v) => setLevel(app, level.id, 'floorSpacing', v, s.joistSpacing)),
      { kind: 'checkbox', label: 'Rim joist', value: ps.rims, set: (v) => setLevel(app, level.id, 'rims', v, s.rimJoists) },
      { kind: 'checkbox', label: 'Blocking at mid-span', value: ps.blocking, set: (v) => setLevel(app, level.id, 'blocking', v, s.midspanBlocking) },
      { kind: 'select', label: 'Bear joists on beams and bearing walls', value: ps.bear, options: bearOptions, set: (v) => setLevel(app, level.id, 'floorBear', v as 'lap' | 'butt', s.bearJoists) },
      { kind: 'checkbox', label: 'Use framing reference', value: ps.useRef, set: (v) => setLevel(app, level.id, 'floorRef', v, s.floorFramingRef) },
      { kind: 'info', label: 'Floor structure', value: `${formatLength(level.floorThickness)}: 3/4" subfloor over ${sizeLabel(floorJoistSize(s, level))}` },
    );
    groups.push({ title: `Subfloor of ${level.name}${below ? ` (framed on ${below.name})` : ''}`, fields });
  }
  const pc = platformSettings(s, level, 'ceiling');
  // A floor whose rooms all have a floor above has no ceiling platform (the top floor always shows one).
  if (derivedFraming(app).bays.has(`ceiling:${level.id}`) || !store.levelAbove(level.id)) groups.push({
    title: `Ceiling Above ${level.name}`,
    fields: [
      { kind: 'select', label: 'Ceiling joists', value: pc.size, options: lumberOptions, set: (v) => setLevel(app, level.id, 'ceilingSize', v, s.ceilingJoistSize) },
      spacingField('On center spacing', pc.spacing, (v) => setLevel(app, level.id, 'ceilingSpacing', v, s.joistSpacing)),
      { kind: 'select', label: 'Bear joists on beams and bearing walls', value: pc.bear, options: bearOptions, set: (v) => setLevel(app, level.id, 'ceilingBear', v as 'lap' | 'butt', s.bearJoists) },
      { kind: 'checkbox', label: 'Use framing reference', value: pc.useRef, set: (v) => setLevel(app, level.id, 'ceilingRef', v, s.floorFramingRef) },
      { kind: 'info', label: 'Where', value: 'Rooms with nothing above them and no roof trusses.' },
    ],
  });
  if (!groups.length) {
    const above = store.levelAbove(level.id);
    return { name: level.name, note: above ? `This floor has no floor or ceiling platform of its own. ${above.name}'s subfloor bears on its walls: see the ${above.name} panel.` : 'This floor has no floor or ceiling platform.' };
  }
  return { name: level.name, groups };
}

function headerFields(app: App, s: FramingSettings): Field[] {
  const table = s.headerTable;
  const out: Field[] = [];
  const write = (rows: FramingSettings['headerTable']): void => setSetting(app, 'headerTable', [...rows].sort((a, b) => a.upTo - b.upTo));
  table.forEach((row, i) => {
    const last = i === table.length - 1;
    if (!last) {
      out.push({ kind: 'length', label: 'Openings up to', value: row.upTo, min: 6, max: 600, set: (v) => write(table.map((r, k) => (k === i ? { ...r, upTo: v } : r))) });
    }
    out.push({
      kind: 'select',
      label: last ? 'Wider openings' : 'Header',
      value: row.size,
      options: lumberOptions.filter((o) => o.value !== '2x4'),
      set: (v) => write(table.map((r, k) => (k === i ? { ...r, size: v } : r))),
    });
  });
  return out;
}

function panels(app: App, once: Record<Assembly, boolean> & { floorLevel: string; ceilingLevel: string }, refresh: () => void): PanelDef[] {
  const d: PlanData = app.store.data;
  const s = framingSettings(d.settings);
  const set = <K extends SettingKey>(k: K) => (v: FramingSettings[K]): void => setSetting(app, k, v);
  const stored = storedOf(d);
  const built = stored.filter((m) => m.owner).length;
  const drawn = stored.length - built;
  const levelOptions = [{ value: 'all', label: 'All Floors' }, ...d.levels.map((l) => ({ value: l.id, label: l.name }))];
  const onceFields: Field[] = [];
  for (const a of ASSEMBLIES) {
    if (s.framingAuto[a]) {
      onceFields.push({ kind: 'info', label: NAMES[a], value: 'Rebuilds automatically' });
      continue;
    }
    onceFields.push({
      kind: 'checkbox',
      label: NAMES[a],
      value: once[a],
      set: (v) => {
        once[a] = v;
        refresh();
      },
    });
    if ((a === 'floor' || a === 'ceiling') && once[a]) {
      const key = a === 'floor' ? 'floorLevel' : 'ceilingLevel';
      onceFields.push({
        kind: 'select',
        label: `${NAMES[a]} framing for`,
        value: once[key],
        options: levelOptions,
        set: (v) => {
          once[key] = v;
          refresh();
        },
      });
    }
  }
  const model = framingModel(app);
  const list: PanelDef[] = [
    {
      name: 'Build Framing',
      groups: [
        {
          title: 'Automatically Rebuild Framing',
          fields: [
            ...ASSEMBLIES.map(
              (a): Field => ({
                kind: 'checkbox',
                label: NAMES[a],
                value: s.framingAuto[a],
                set: (v) => setAutoRebuild(app, a, v),
              }),
            ),
            { kind: 'info', label: 'When unchecked', value: 'The framing stays as built until you build it again.' },
          ],
        },
        { title: 'Build Framing Once', fields: onceFields },
        {
          title: 'Framing in this plan',
          fields: [
            { kind: 'info', label: 'Members', value: `${model.members.length}` },
            { kind: 'info', label: 'Stored', value: built || drawn ? `${built} built or retained, ${drawn} drawn` : 'None (all rebuilt automatically)' },
          ],
        },
      ],
    },
  ];
  for (const level of d.levels) list.push(levelPanel(app, level, s));
  list.push(
    {
      name: 'Wall',
      groups: [
        {
          title: 'Studs',
          fields: [
            spacingField('Spacing (on center)', s.studSpacing, set('studSpacing')),
            { kind: 'select', label: 'Exterior wall studs', value: s.exteriorStudSize, options: studOptions('Automatic (wall type or thickness)'), set: set('exteriorStudSize') },
            { kind: 'select', label: 'Interior wall studs', value: s.interiorStudSize, options: studOptions('Automatic (wall type or thickness)'), set: set('interiorStudSize') },
            { kind: 'info', label: 'Wall types', value: "A wall type's framing layer sets its stud size and spacing." },
          ],
        },
        {
          title: 'Wall Connections',
          fields: [
            { kind: 'select', label: 'Wall corners', value: s.wallCorners, options: connectionOptions, set: (v) => setSetting(app, 'wallCorners', v as 'standard' | 'reduced') },
            { kind: 'select', label: 'Wall intersections', value: s.wallIntersections, options: connectionOptions, set: (v) => setSetting(app, 'wallIntersections', v as 'standard' | 'reduced') },
          ],
        },
        {
          title: 'Plates',
          fields: [
            {
              kind: 'select',
              label: 'Top plate count',
              value: String(s.topPlates),
              options: ['1', '2', '3'].map((n) => ({ value: n, label: n })),
              set: (v) => setSetting(app, 'topPlates', Number(v)),
            },
            {
              kind: 'select',
              label: 'Bottom plate count',
              value: String(s.bottomPlates),
              options: ['1', '2'].map((n) => ({ value: n, label: n })),
              set: (v) => setSetting(app, 'bottomPlates', Number(v)),
            },
          ],
        },
        {
          title: 'Include Automatic Blocking',
          fields: [
            { kind: 'checkbox', label: 'Exterior walls', value: s.wallBlockingExt, set: set('wallBlockingExt') },
            { kind: 'checkbox', label: 'Interior walls', value: s.wallBlockingInt, set: set('wallBlockingInt') },
            { kind: 'info', label: 'Height', value: 'Half-way up each wall, staggered.' },
          ],
        },
      ],
    },
    {
      name: 'Openings',
      groups: [
        {
          title: 'Headers',
          fields: [
            {
              kind: 'select',
              label: 'Plies',
              value: String(s.headerPlies),
              options: [1, 2, 3].map((n) => ({ value: String(n), label: `${n} (e.g. ${n}-2x10)` })),
              set: (v) => setSetting(app, 'headerPlies', Number(v)),
            },
          ],
        },
        { title: 'Header Sizes (by rough opening width)', fields: headerFields(app, s) },
      ],
    },
    {
      name: 'Roof',
      groups: [
        {
          title: 'Roof',
          fields: [
            spacingField('Rafter / truss spacing', s.rafterSpacing, set('rafterSpacing')),
            { kind: 'checkbox', label: 'Use framing reference', value: s.roofFramingRef, set: set('roofFramingRef') },
            { kind: 'checkbox', label: 'Collar ties', value: s.collarTies, set: set('collarTies') },
          ],
        },
        {
          title: 'Roof Size',
          fields: [
            { kind: 'checkbox', label: 'Ridge board', value: s.ridgeBoard, set: set('ridgeBoard') },
            { kind: 'checkbox', label: 'Eave subfascia', value: s.subfascia, set: set('subfascia') },
            { kind: 'checkbox', label: 'Lookouts (gable overhangs)', value: s.lookouts, set: set('lookouts') },
            spacingField('Lookout spacing', s.lookoutSpacing, set('lookoutSpacing')),
            { kind: 'info', label: 'Rafters', value: "Sized from each roof plane's rafter depth; planes framed with trusses get trusses." },
          ],
        },
      ],
    },
    {
      name: 'Trusses',
      groups: [
        {
          title: 'Truss Defaults',
          fields: [
            {
              kind: 'select',
              label: 'Chords and webs',
              value: s.trussChord,
              options: ['2x4', '2x6'].map((v) => ({ value: v, label: v })),
              set: (v) => setSetting(app, 'trussChord', v),
            },
            { kind: 'info', label: 'Note', value: 'Trusses are not engineered: have them designed by a truss supplier.' },
          ],
        },
      ],
    },
    {
      name: 'Manual Framing',
      groups: [
        {
          title: 'General Framing',
          fields: [{ kind: 'select', label: 'Size', value: s.generalFramingSize, options: lumberOptions, set: set('generalFramingSize') }],
        },
        {
          title: 'Roof Beam',
          fields: [
            { kind: 'select', label: 'Size', value: s.roofBeamSize, options: lumberOptions.filter((o) => o.value !== '2x4'), set: set('roofBeamSize') },
            {
              kind: 'select',
              label: 'Plies',
              value: String(s.roofBeamPlies),
              options: [1, 2, 3, 4].map((n) => ({ value: String(n), label: String(n) })),
              set: (v) => setSetting(app, 'roofBeamPlies', Number(v)),
            },
          ],
        },
        {
          title: 'Blocking',
          fields: [
            {
              kind: 'select',
              label: 'Blocking style',
              value: s.blockingStyle,
              options: [
                { value: 'inline', label: 'In Line' },
                { value: 'stagger', label: 'Stagger' },
              ],
              set: (v) => setSetting(app, 'blockingStyle', v as 'inline' | 'stagger'),
            },
          ],
        },
      ],
    },
  );
  return list;
}

let open = false;

/** Build > Framing > Build Framing… */
export function openBuildFraming(app: App, initialPanel?: string): Promise<void> {
  if (open) return Promise.resolve();
  open = true;
  const store = app.store;
  if (store.previewing) app.editor.cancelPending();
  store.beginTransaction();
  const once = { floor: false, ceiling: false, wall: false, roof: false, floorLevel: 'all', ceilingLevel: 'all' };
  return new Promise((resolve) => {
    let done = false;
    const finish = async (ok: boolean): Promise<void> => {
      if (done) return;
      done = true;
      unsubscribe();
      let built = 0;
      if (ok) {
        try {
          built = buildFraming(app, { assemblies: ASSEMBLIES.filter((a) => once[a]), floorLevel: once.floorLevel, ceilingLevel: once.ceilingLevel });
        } catch (err) {
          console.error('Build Framing failed', err);
          app.ui.toast('Building framing failed — see the console.', 'error');
        }
        store.commitTransaction();
      } else store.rollbackTransaction();
      dlg.close();
      open = false;
      app.editor.requestDraw();
      app.ui.refreshPanels();
      if (ok && built) {
        app.ui.toast(`Framing built: ${built} members.`, 'success');
        await offerToShowFraming(app);
      }
      resolve();
    };
    const dlg = new PaneledDialog({
      title: 'Build Framing',
      key: 'framing-build',
      className: 'framing-build-dialog',
      width: 760,
      height: 560,
      initialPanel,
      panels: () => {
        try {
          return panels(app, once, () => dlg.refresh());
        } catch (err) {
          console.error('Build Framing panels failed', err);
          return [{ name: 'Build Framing', note: 'This dialog failed to load. See the console for details.' }];
        }
      },
      onOk: () => void finish(true),
      onCancel: () => void finish(false),
      onHelp: () =>
        void app.ui.dialog({
          title: 'Help: Build Framing',
          body:
            'Automatically Rebuild Framing: framing of the checked assemblies follows the model as you edit it. Uncheck one to keep its framing as built until Build Framing Once (or Build > Framing > Build All Framing) rebuilds it.\n\n' +
            'Every member can be clicked, opened (Framing Specification), moved and deleted. Changing a member of framing that rebuilds automatically retains the framing of its wall, floor or ceiling platform or roof plane, so the change is kept.\n\n' +
            'Joists in each floor or ceiling platform run the shortest way between exterior walls, Bearing Walls (Wall Specification > Structure), Floor/Ceiling Beams and Bearing Lines, unless a Joist Direction line is drawn in the platform. Joists lap 8" or butt over those supports.\n\n' +
            'Walls, rooms and roof planes with Retain Framing checked keep their framing when it is rebuilt.',
        }),
    });
    const unsubscribe = store.onChange(() => !done && dlg.refresh());
  });
}

/** Build > Framing > Build All Framing: build every assembly that does not rebuild automatically. */
export async function buildAllFraming(app: App): Promise<void> {
  const n = buildFraming(app, { assemblies: [...ASSEMBLIES] });
  const s = framingSettings(app.store.data.settings);
  const autos = ASSEMBLIES.filter((a) => s.framingAuto[a]);
  app.ui.toast(n ? `Framing built: ${n} members.` : autos.length === 4 ? 'Framing is up to date (it rebuilds automatically).' : 'Framing is up to date.', 'success');
  await offerToShowFraming(app);
}

export { FRAMING_DEFAULTS };
