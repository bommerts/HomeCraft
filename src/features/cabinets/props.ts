// The Cabinet Specification dialog [M p.668-683]: property sections placed
// in Chief's panels.
//   General           — type, filler, kind options, countertop (uniform or
//                       per-side overhang), backsplash, toe kick, options
//   Box Construction  — framed / frameless, overlay, stiles, reveal, blind
//   Front/Sides/Back  — the face item editor and Show Open options
//   Door/Drawer       — door and drawer styles, doors, hinge, hardware
//   Moldings          — crown, light rail, base molding
//   Materials         — cabinet finish
//   Label             — automatic and custom label
// Shelves and partitions get their own short General panel.

import type { App } from '../../core/app';
import { frame } from '../../core/drawing';
import { add, scale } from '../../core/geometry';
import { clone, type PlacedObject, type PlanData } from '../../core/model';
import { materialDefs, registerProps, type Field, type PropSection } from '../../core/registry';
import { formatArea, formatLength } from '../../core/units';
import { blindFor, exposureOf, findObj, isBlindCorner, runsFor, snapEnvFor } from './context';
import { faceEditorField } from './face-editor';
import { autoLabel } from './labels';
import { runOf } from './runs';
import { sinkLayout } from './shapes';
import { sideContacts } from './snap';
import {
  BACKSPLASH,
  CONSTRUCTIONS,
  COUNTER_CORNERS,
  COUNTER_EDGES,
  defaultsFamilyOf,
  DOOR_STYLES,
  doorCount,
  drawersOf,
  familyValue,
  fillerKindOf,
  hasCounterFamily,
  hasCountertop,
  hasEditableFront,
  HARDWARE,
  HARDWARE_FINISHES,
  isCabinet,
  kindById,
  kindOf,
  KINDS,
  labelOfOption,
  opt,
  OVERLAYS,
  propsOf,
  seatingOf,
  slotDefault,
  suppressesRoomMoldings,
  type Backsplash,
  type CabinetProps,
  type Construction,
  type CounterCorner,
  type CounterEdge,
  type DoorStyle,
  type Hardware,
  type KindSpec,
  type Overlay,
  type Slot,
} from './spec';

type Edit = (fn: (o: PlacedObject, d: PlanData) => void) => void;

function editor(app: App, id: string): Edit {
  return (fn) =>
    app.store.commit((d) => {
      const o = findObj(d, id);
      if (o) fn(o, d);
    });
}

export function setProp<K extends keyof CabinetProps>(o: PlacedObject, key: K, value: CabinetProps[K] | undefined): void {
  const props = (o.props ??= {}) as CabinetProps;
  if (value === undefined) delete props[key];
  else props[key] = value;
}

/** Set a slot's material on a cabinet (and drop a painted override that would hide it). */
export function setMat(d: PlanData, o: PlacedObject, slot: Slot, value: string | null): void {
  const props = (o.props ??= {}) as CabinetProps;
  const mat = { ...(props.mat ?? {}) };
  if (value) mat[slot] = value;
  else delete mat[slot];
  if (Object.keys(mat).length) props.mat = mat;
  else delete props.mat;
  delete d.materials[`${o.id}:${slot}`];
}

type Inheritable = 'counterCornerWidth' | 'toeKick' | 'crown' | 'lightRail' | 'baseMolding' | 'toeHeight' | 'toeDepth' | 'counterThickness' | 'overhang' | 'backsplashHeight' | 'stile' | 'reveal' | 'overlap';

/** The value an option would have without the cabinet's own setting (kind, plan or built-in default). */
function inherited<K extends Inheritable>(plan: PlanData, o: PlacedObject, key: K): NonNullable<CabinetProps[K]> {
  return opt(plan, { ...o, props: { ...(o.props ?? {}), [key]: undefined } }, key);
}

/** Set an option, keeping it dynamic (unset) when it equals the inherited default. */
function setDynamic<K extends Inheritable>(o: PlacedObject, d: PlanData, key: K, v: NonNullable<CabinetProps[K]>): void {
  const same = typeof v === 'number' ? Math.abs((v as number) - (inherited(d, o, key) as number)) < 1e-6 : v === inherited(d, o, key);
  setProp(o, key, same ? undefined : v);
}

/** Resize keeping the back corner on the attached (local -x) side in place. */
export function resizeAnchored(o: PlacedObject, w: number, d: number): void {
  const f0 = frame({ x: o.x, y: o.y }, o.rotation, !!o.mirrored);
  const corner = f0({ x: -o.width / 2, y: -o.depth / 2 });
  const f1 = frame({ x: 0, y: 0 }, o.rotation, !!o.mirrored);
  const off = f1({ x: -w / 2, y: -d / 2 });
  o.x = Math.round((corner.x - off.x) * 1000) / 1000;
  o.y = Math.round((corner.y - off.y) * 1000) / 1000;
  o.width = w;
  o.depth = d;
}

/** Change width keeping the side that touches a neighbour or wall in place. */
export function setWidth(d: PlanData, o: PlacedObject, w: number): void {
  const env = snapEnvFor(d, o.levelId);
  const c = sideContacts(o, env, 0.3);
  const ux = { x: Math.cos(o.rotation), y: Math.sin(o.rotation) };
  // In plan terms "left" is local -x; with mirroring the model flips but the footprint box does not.
  const anchorRight = !!c.right && !c.left;
  const shift = ((w - o.width) / 2) * (anchorRight ? -1 : 1);
  const p = add({ x: o.x, y: o.y }, scale(ux, shift));
  o.x = Math.round(p.x * 1000) / 1000;
  o.y = Math.round(p.y * 1000) / 1000;
  o.width = w;
}

const FAMILY_GROUPS: Record<string, string[]> = {
  base: KINDS.filter((k) => k.family === 'base' && k.type !== 'filler').map((k) => k.id),
  wall: KINDS.filter((k) => k.family === 'wall' && k.type !== 'filler').map((k) => k.id),
  tall: KINDS.filter((k) => k.family === 'tall' && k.type !== 'filler').map((k) => k.id),
  vanity: KINDS.filter((k) => k.family === 'vanity' || k.type === 'linen').map((k) => k.id),
  island: ['cab-island', ...KINDS.filter((k) => k.family === 'base' && k.type !== 'filler').map((k) => k.id)],
};

function familyChoices(k: KindSpec): string[] {
  if (k.type === 'filler') return [k.id];
  return FAMILY_GROUPS[k.family] ?? [k.id];
}

/** Switch a cabinet to another kind (keeps its width where sensible, style and finish). */
export function changeKind(o: PlacedObject, next: KindSpec): void {
  const prev = kindOf(o);
  const props = (o.props ??= {}) as CabinetProps;
  for (const [key, val] of Object.entries(prev?.defaultProps ?? {})) {
    if ((props as Record<string, unknown>)[key] === val) delete (props as Record<string, unknown>)[key];
  }
  for (const [key, val] of Object.entries(next.defaultProps ?? {})) {
    if ((props as Record<string, unknown>)[key] === undefined) (props as Record<string, unknown>)[key] = val;
  }
  // A custom front does not carry over to a different kind of cabinet.
  if (prev?.type !== next.type) delete props.face;
  o.catalogId = next.id;
  const square = next.type === 'corner' || next.type === 'wall-corner' || prev?.type === 'corner' || prev?.type === 'wall-corner';
  if (square || prev?.family !== next.family || o.width < Math.min(...next.widths) || o.width > Math.max(...next.widths)) o.width = next.width;
  o.depth = next.depth;
  o.height = next.height;
  o.elevation = next.elevation ?? 0;
}

/** Turn a cabinet into a filler of its family, or a filler into a standard cabinet (Filler checkbox [M p.669]). */
export function setFiller(o: PlacedObject, on: boolean): void {
  const k = kindOf(o);
  const fam = defaultsFamilyOf(k);
  if (!k || !fam) return;
  if (on && k.type !== 'filler') {
    const width = o.width;
    const keep = { x: o.x, y: o.y, depth: o.depth, height: o.height, elevation: o.elevation };
    changeKind(o, fillerKindOf(fam));
    Object.assign(o, keep);
    o.width = width;
  } else if (!on && k.type === 'filler') {
    const std = KINDS.find((x) => x.standard && defaultsFamilyOf(x) === fam)!;
    const keep = { x: o.x, y: o.y, depth: o.depth, height: o.height, elevation: o.elevation, width: o.width };
    changeKind(o, std);
    Object.assign(o, keep);
  }
}

function lengthOptions(values: number[], current: number): { value: string; label: string }[] {
  const out = values.map((v) => ({ value: String(v), label: formatLength(v) }));
  if (!values.some((v) => Math.abs(v - current) < 0.01)) out.push({ value: String(current), label: `${formatLength(current)} (custom)` });
  return out;
}

function defaultLabel<T extends string>(list: { value: T; label: string }[], v: T): string {
  return `Default (${labelOfOption(list, v).replace(/ \(.*\)$/, '')})`;
}

export function materialName(id: string): string {
  return materialDefs.get(id)?.name ?? id;
}

/** The plan-dependent front context of a cabinet (blind portions, exposed ends). */
export function frontContext(plan: PlanData, o: PlacedObject): { blind: { left: number; right: number }; exposure: { left: boolean; right: boolean; back: boolean } } {
  return { blind: blindFor(plan, o), exposure: exposureOf(plan, o) };
}

function cabinetSections(app: App, o: PlacedObject): PropSection[] {
  const k = kindOf(o)!;
  const plan = app.store.data;
  const edit = editor(app, o.id);
  const p = propsOf(o);
  const fam = defaultsFamilyOf(k) ?? 'base';
  const sections: PropSection[] = [];
  const filler = k.type === 'filler';

  // ======== General: Cabinet Style and kind options
  const f: Field[] = [];
  const choices = familyChoices(k);
  if (choices.length > 1) {
    f.push({
      kind: 'select',
      label: 'Cabinet type',
      value: k.id,
      options: choices.map((id) => ({ value: id, label: kindById(id)!.name })),
      set: (v) => {
        const next = kindById(v);
        if (next && next.id !== k.id) edit((x) => changeKind(x, next));
      },
    });
  }
  if (k.family === 'base' || k.family === 'wall' || k.family === 'tall') {
    const special = ['corner', 'wall-corner', 'end', 'shelf-end', 'oven', 'fridge', 'linen'].includes(k.type);
    if (!special) f.push({ kind: 'checkbox', label: 'Filler', value: filler, set: (v) => edit((x) => setFiller(x, v)) });
  }
  f.push({
    kind: 'select',
    label: 'Standard width',
    value: String(o.width),
    options: lengthOptions(k.widths, o.width),
    set: (v) => edit((x, d) => setWidth(d, x, Number(v))),
  });
  if (k.heights) {
    f.push({
      kind: 'select',
      label: 'Standard height',
      value: String(o.height),
      options: lengthOptions(k.heights, o.height),
      set: (v) => edit((x) => (x.height = Number(v))),
    });
  }
  if (k.type === 'corner') {
    f.push({
      kind: 'select',
      label: 'Corner type',
      value: p.cornerType ?? 'lazy-susan',
      options: [
        { value: 'lazy-susan', label: 'Lazy Susan (L-shaped)' },
        { value: 'blind', label: 'Blind corner' },
      ],
      set: (v) =>
        edit((x) => {
          setProp(x, 'cornerType', v as CabinetProps['cornerType']);
          // Keep the corner (back, attached side) where it is.
          if (v === 'blind') resizeAnchored(x, Math.max(x.width, 42), 24);
          else resizeAnchored(x, 36, 36);
        }),
    });
  }
  if (k.type === 'sink') {
    f.push({
      kind: 'select',
      label: 'Sink',
      value: p.sink ?? 'double',
      options: [
        { value: 'single', label: 'Single bowl (drop-in)' },
        { value: 'double', label: 'Double bowl (drop-in)' },
        { value: 'undermount', label: 'Undermount' },
        { value: 'farmhouse', label: 'Farmhouse (apron front)' },
        { value: 'none', label: 'None' },
      ],
      set: (v) => edit((x) => setProp(x, 'sink', v as CabinetProps['sink'])),
    });
  }
  if (k.family === 'vanity') {
    f.push({
      kind: 'select',
      label: k.type === 'vanity-double' ? 'Sinks' : 'Sink',
      value: p.vanitySink ?? 'undermount',
      options: [
        { value: 'undermount', label: 'Undermount oval' },
        { value: 'integrated', label: 'Integrated top' },
        { value: 'vessel', label: 'Vessel bowl' },
        { value: 'none', label: 'None' },
      ],
      set: (v) => edit((x) => setProp(x, 'vanitySink', v as CabinetProps['vanitySink'])),
    });
  }
  if (k.type === 'island') {
    f.push({
      kind: 'select',
      label: 'In the top',
      value: p.fixture ?? 'none',
      options: [
        { value: 'none', label: 'Nothing (prep / seating)' },
        { value: 'sink', label: 'Sink' },
        { value: 'cooktop', label: 'Cooktop' },
      ],
      set: (v) => edit((x) => setProp(x, 'fixture', v as CabinetProps['fixture'])),
    });
    if (p.fixture === 'sink') {
      f.push({
        kind: 'select',
        label: 'Sink',
        value: p.sink && p.sink !== 'farmhouse' && p.sink !== 'none' ? p.sink : 'undermount',
        options: [
          { value: 'undermount', label: 'Undermount' },
          { value: 'single', label: 'Single bowl (drop-in)' },
          { value: 'double', label: 'Double bowl (drop-in)' },
        ],
        set: (v) => edit((x) => setProp(x, 'sink', v as CabinetProps['sink'])),
      });
    }
    f.push({ kind: 'length', label: 'Seating overhang', value: seatingOf(o), min: 0, max: Math.max(0, o.depth - 12), set: (v) => edit((x) => setProp(x, 'seating', Math.max(0, v))) });
  }
  if (sinkLayout(o)) f.push({ kind: 'checkbox', label: 'Faucet', value: p.faucet !== false, set: (v) => edit((x) => setProp(x, 'faucet', v ? undefined : false)) });
  if (k.type === 'wall-microwave') f.push({ kind: 'checkbox', label: 'Over-the-range microwave', value: p.microwave !== false, set: (v) => edit((x) => setProp(x, 'microwave', v)) });
  if (k.type === 'fridge') f.push({ kind: 'length', label: 'Panel thickness', value: p.panel ?? 1.5, min: 0.5, max: 3, set: (v) => edit((x) => setProp(x, 'panel', v)) });
  f.push({ kind: 'info', label: 'Height with counter', value: hasCountertop(plan, o) ? formatLength(o.height + opt(plan, o, 'counterThickness')) : formatLength(o.height) });
  sections.push({ title: 'Cabinet', order: 1, panel: 'General', fields: f });

  // ======== General: Countertop
  if (hasCounterFamily(k)) {
    const cf: Field[] = [];
    const on = hasCountertop(plan, o);
    cf.push({ kind: 'checkbox', label: 'Countertop', value: on, set: (v) => edit((x) => setProp(x, 'countertop', v ? undefined : false)) });
    if (on) {
      const run = runOf(runsFor(app, o.levelId), o.id);
      const runIds = run?.members ?? [o.id];
      const forRun = (fn: (m: PlacedObject, d: PlanData) => void): void =>
        app.store.commit((d) => {
          for (const id of runIds) {
            const m = findObj(d, id);
            if (m) fn(m, d);
          }
        });
      if (run && run.members.length > 1) cf.push({ kind: 'info', label: 'Run', value: `${run.members.length} cabinets, ${formatArea(run.area)}` });
      else if (run) cf.push({ kind: 'info', label: 'Area', value: formatArea(run.area) });
      else cf.push({ kind: 'info', label: 'Countertop', value: 'Replaced by a custom countertop' });
      cf.push({
        kind: 'material',
        label: runIds.length > 1 ? 'Material (whole run)' : 'Material',
        value: p.mat?.countertop ?? plan.materials[`${o.id}:countertop`] ?? null,
        set: (v) => forRun((m, d) => setMat(d, m, 'countertop', v)),
      });
      cf.push({ kind: 'length', label: 'Thickness', value: opt(plan, o, 'counterThickness'), min: 0.25, max: 6, set: (v) => forRun((m, d) => setDynamic(m, d, 'counterThickness', v)) });
      cf.push({
        kind: 'select',
        label: 'Edge profile',
        value: p.counterEdge ?? '',
        options: [{ value: '', label: defaultLabel(COUNTER_EDGES, familyValue(plan, 'base', 'counterEdge')) }, ...COUNTER_EDGES],
        set: (v) => forRun((m) => setProp(m, 'counterEdge', (v || undefined) as CounterEdge | undefined)),
      });
      cf.push({
        kind: 'select',
        label: 'Corner treatment',
        value: p.counterCorner ?? '',
        options: [{ value: '', label: defaultLabel(COUNTER_CORNERS, familyValue(plan, 'base', 'counterCorner')) }, ...COUNTER_CORNERS],
        set: (v) => edit((x) => setProp(x, 'counterCorner', (v || undefined) as CounterCorner | undefined)),
      });
      if (opt(plan, o, 'counterCorner') !== 'none') {
        cf.push({ kind: 'length', label: 'Corner width', value: opt(plan, o, 'counterCornerWidth'), min: 0.25, max: 24, set: (v) => edit((x, d) => setDynamic(x, d, 'counterCornerWidth', v)) });
      }
      const uniform = !p.overhangSides;
      cf.push({
        kind: 'checkbox',
        label: 'Uniform overhang',
        value: uniform,
        set: (v) =>
          edit((x, d) => {
            if (v) setProp(x, 'overhangSides', undefined);
            else {
              const u = opt(d, x, 'overhang');
              setProp(x, 'overhangSides', { front: u, back: u, left: u, right: u });
            }
          }),
      });
      if (uniform) cf.push({ kind: 'length', label: 'Overhang', value: opt(plan, o, 'overhang'), min: 0, max: 24, set: (v) => edit((x, d) => setDynamic(x, d, 'overhang', v)) });
      else {
        for (const side of ['front', 'back', 'left', 'right'] as const) {
          cf.push({
            kind: 'length',
            label: `${side.charAt(0).toUpperCase()}${side.slice(1)} overhang`,
            value: p.overhangSides?.[side] ?? opt(plan, o, 'overhang'),
            min: 0,
            max: 24,
            set: (v) => edit((x) => setProp(x, 'overhangSides', { ...(propsOf(x).overhangSides ?? {}), [side]: Math.max(0, v) })),
          });
        }
        cf.push({ kind: 'info', label: '', value: 'Overhangs do not generate on sides against a wall, an appliance or another cabinet.' });
      }
    }
    sections.push({ title: 'Countertop', order: 2, panel: 'General', fields: cf });

    // ======== General: Backsplash
    if (on) {
      const run = runOf(runsFor(app, o.levelId), o.id);
      const runIds = run?.members ?? [o.id];
      const forRun = (fn: (m: PlacedObject, d: PlanData) => void): void =>
        app.store.commit((d) => {
          for (const id of runIds) {
            const m = findObj(d, id);
            if (m) fn(m, d);
          }
        });
      const bf: Field[] = [];
      bf.push({
        kind: 'select',
        label: 'Backsplash',
        value: p.backsplash ?? '',
        options: [{ value: '', label: defaultLabel(BACKSPLASH, familyValue(plan, 'base', 'backsplash')) }, ...BACKSPLASH],
        set: (v) => forRun((m) => setProp(m, 'backsplash', (v || undefined) as Backsplash | undefined)),
      });
      if (opt(plan, o, 'backsplash') === '4in') {
        bf.push({ kind: 'length', label: 'Height', value: opt(plan, o, 'backsplashHeight'), min: 0.25, max: 48, set: (v) => forRun((m, d) => setDynamic(m, d, 'backsplashHeight', v)) });
      }
      if (opt(plan, o, 'backsplash') !== 'none') {
        bf.push({
          kind: 'material',
          label: runIds.length > 1 ? 'Backsplash material (run)' : 'Backsplash material',
          value: p.mat?.backsplash ?? plan.materials[`${o.id}:backsplash`] ?? null,
          set: (v) => forRun((m, d) => setMat(d, m, 'backsplash', v)),
        });
      }
      sections.push({ title: 'Backsplash', order: 3, panel: 'General', fields: bf });
    }
  }

  // ======== General: Toe Kick
  if (k.family !== 'wall' && k.type !== 'fridge') {
    const tf: Field[] = [];
    const on = opt(plan, o, 'toeKick');
    tf.push({ kind: 'checkbox', label: 'Toe kick', value: on, set: (v) => edit((x, d) => setDynamic(x, d, 'toeKick', v)) });
    if (on) {
      tf.push({ kind: 'length', label: 'Toe kick height', value: opt(plan, o, 'toeHeight'), min: 0, max: 12, set: (v) => edit((x, d) => setDynamic(x, d, 'toeHeight', v)) });
      tf.push({ kind: 'length', label: 'Toe kick depth', value: opt(plan, o, 'toeDepth'), min: 0, max: 12, set: (v) => edit((x, d) => setDynamic(x, d, 'toeDepth', v)) });
      if (k.type !== 'filler') tf.push({ kind: 'checkbox', label: 'Flat sides', value: !!p.flatSides, set: (v) => edit((x) => setProp(x, 'flatSides', v || undefined)) });
    }
    sections.push({ title: 'Toe Kick', order: 4, panel: 'General', fields: tf });
  }

  // ======== General: Options
  sections.push({
    title: 'Options',
    order: 5,
    panel: 'General',
    fields: [
      { kind: 'checkbox', label: 'Suppress Automatic Fillers', value: !!p.noAutoFillers, set: (v) => edit((x) => setProp(x, 'noAutoFillers', v || undefined)) },
      {
        kind: 'checkbox',
        label: 'Suppress Adjacent Room Moldings',
        value: suppressesRoomMoldings(o),
        set: (v) =>
          edit((x) => {
            setProp(x, 'suppressRoomMoldings', undefined);
            if (suppressesRoomMoldings(x) !== v) setProp(x, 'suppressRoomMoldings', v);
          }),
      },
    ],
  });

  // ======== Box Construction
  if (!filler) {
    const bc: Field[] = [];
    const cons = opt(plan, o, 'construction');
    bc.push({
      kind: 'select',
      label: 'Construction',
      value: p.construction ?? '',
      options: [{ value: '', label: defaultLabel(CONSTRUCTIONS, familyValue(plan, fam, 'construction')) }, ...CONSTRUCTIONS],
      set: (v) => edit((x) => setProp(x, 'construction', (v || undefined) as Construction | undefined)),
    });
    if (cons === 'framed') {
      bc.push({
        kind: 'select',
        label: 'Door/Drawer overlay',
        value: p.overlay ?? '',
        options: [{ value: '', label: defaultLabel(OVERLAYS, familyValue(plan, fam, 'overlay')) }, ...OVERLAYS],
        set: (v) => edit((x) => setProp(x, 'overlay', (v || undefined) as Overlay | undefined)),
      });
      bc.push({ kind: 'length', label: 'Stiles / separation', value: opt(plan, o, 'stile'), min: 0.5, max: 4, set: (v) => edit((x, d) => setDynamic(x, d, 'stile', v)) });
      if (opt(plan, o, 'overlay') === 'traditional') bc.push({ kind: 'length', label: 'Overlap', value: opt(plan, o, 'overlap'), min: 0, max: 2, set: (v) => edit((x, d) => setDynamic(x, d, 'overlap', v)) });
    }
    if (cons === 'frameless' || opt(plan, o, 'overlay') === 'full') {
      bc.push({ kind: 'length', label: 'Reveal', value: opt(plan, o, 'reveal'), min: 0, max: 1, set: (v) => edit((x, d) => setDynamic(x, d, 'reveal', v)) });
    }
    const blind = blindFor(plan, o);
    if (blind.left > 0.5 || blind.right > 0.5) {
      const parts: string[] = [];
      if (blind.left > 0.5) parts.push(`${formatLength(blind.left)} on the left`);
      if (blind.right > 0.5) parts.push(`${formatLength(blind.right)} on the right`);
      bc.push({ kind: 'info', label: 'Blind', value: `${parts.join(' and ')} (hidden by the cabinet butting into it)` });
    }
    sections.push({ title: 'Box Construction', order: 6, panel: 'Box Construction', fields: bc });
  }

  // ======== Front/Sides/Back
  const fixedOpen = k.type === 'shelf-end' || k.type === 'wall-open';
  if (!filler) {
    sections.push({
      title: 'Face Items',
      order: 7,
      panel: 'Front/Sides/Back',
      fields: [faceEditorField({ app, objectId: o.id, ctx: (pl, x) => frontContext(pl, x) })],
    });
    if (!fixedOpen) {
      sections.push({
        title: 'Show Open',
        order: 8,
        panel: 'Front/Sides/Back',
        fields: [
          { kind: 'checkbox', label: 'Doors', value: !!p.openDoors, set: (v) => edit((x) => setProp(x, 'openDoors', v || undefined)) },
          { kind: 'checkbox', label: 'Drawers', value: !!p.openDrawers, set: (v) => edit((x) => setProp(x, 'openDrawers', v || undefined)) },
          { kind: 'number', label: 'Swing angle', unit: '°', value: p.swingAngle ?? 90, min: 0, max: 180, step: 5, set: (v) => edit((x) => setProp(x, 'swingAngle', Math.round(v) === 90 ? undefined : Math.max(0, Math.min(180, v)))) },
        ],
      });
    }
  }

  // ======== Door/Drawer
  if (!filler) {
    const df: Field[] = [];
    if (fixedOpen) df.push({ kind: 'info', label: 'Front', value: 'Open shelves' });
    else {
      df.push({
        kind: 'select',
        label: 'Door style',
        value: p.doorStyle ?? '',
        options: [{ value: '', label: defaultLabel(DOOR_STYLES, kindOf(o)?.defaultProps?.doorStyle ?? familyValue(plan, fam, 'doorStyle')) }, ...DOOR_STYLES],
        set: (v) => edit((x) => setProp(x, 'doorStyle', (v || undefined) as DoorStyle | undefined)),
      });
      df.push({
        kind: 'select',
        label: 'Drawer style',
        value: p.drawerStyle ?? '',
        options: [{ value: '', label: 'Default' }, ...DOOR_STYLES.filter((x) => x.value !== 'open' && x.value !== 'glass')],
        set: (v) => edit((x) => setProp(x, 'drawerStyle', (v || undefined) as DoorStyle | undefined)),
      });
      const custom = !!p.face?.length;
      if (k.type !== 'drawer' && k.type !== 'corner' && !custom) {
        df.push({
          kind: 'select',
          label: 'Doors',
          value: String(p.doors ?? 'auto'),
          options: [
            { value: 'auto', label: 'Auto (by the Auto Door Threshold)' },
            { value: '1', label: 'One door' },
            { value: '2', label: 'Two doors' },
          ],
          set: (v) => edit((x) => setProp(x, 'doors', v === 'auto' ? undefined : (Number(v) as 1 | 2))),
        });
      }
      const openingW = k.type === 'fridge' ? o.width - 3 : o.width;
      if (!custom && doorCount(o, openingW, plan) === 1 && k.type !== 'corner' && k.type !== 'end' && k.type !== 'drawer') {
        df.push({
          kind: 'select',
          label: 'Hinge side',
          value: p.hinge ?? 'right',
          options: [
            { value: 'left', label: 'Left' },
            { value: 'right', label: 'Right' },
          ],
          set: (v) => edit((x) => setProp(x, 'hinge', v as 'left' | 'right')),
        });
      }
      if (!custom && (k.type === 'base' || k.type === 'drawer' || k.type === 'island')) {
        df.push({
          kind: 'number',
          label: 'Drawers',
          value: drawersOf(o),
          min: k.type === 'drawer' ? 1 : 0,
          max: 4,
          step: 1,
          set: (v) =>
            edit((x) => {
              const n = Math.max(k.type === 'drawer' ? 1 : 0, Math.min(4, Math.round(v)));
              setProp(x, 'drawers', n === drawersOf({ ...x, props: { ...(x.props ?? {}), drawers: undefined } }) ? undefined : n);
            }),
        });
      }
      if (custom) df.push({ kind: 'info', label: 'Layout', value: 'Custom (Front/Sides/Back panel)' });
      df.push({
        kind: 'select',
        label: 'Hardware',
        value: p.hardware ?? '',
        options: [{ value: '', label: defaultLabel(HARDWARE, familyValue(plan, fam, 'hardware')) }, ...HARDWARE],
        set: (v) => edit((x) => setProp(x, 'hardware', (v || undefined) as Hardware | undefined)),
      });
      if (opt(plan, o, 'hardware') !== 'none') {
        const cur = p.mat?.hardware ?? '';
        df.push({
          kind: 'select',
          label: 'Hardware finish',
          value: cur,
          options: [
            { value: '', label: `Default (${materialName(slotDefault(plan, { ...o, props: { ...p, mat: { ...(p.mat ?? {}), hardware: undefined } } }, 'hardware'))})` },
            ...HARDWARE_FINISHES,
            ...(cur && !HARDWARE_FINISHES.some((h) => h.value === cur) ? [{ value: cur, label: materialName(cur) }] : []),
          ],
          set: (v) => edit((x, d) => setMat(d, x, 'hardware', v || null)),
        });
      }
    }
    sections.push({ title: 'Doors & Drawers', order: 9, panel: 'Door/Drawer', fields: df });
  }

  // ======== Moldings [M p.663]: crown and light rail on wall and full height cabinets, base molding on base and full height ones
  if (k.type !== 'fridge') {
    const mf: Field[] = [];
    if (k.family === 'wall' || k.family === 'tall') mf.push({ kind: 'checkbox', label: 'Crown molding', value: opt(plan, o, 'crown'), set: (v) => edit((x, d) => setDynamic(x, d, 'crown', v)) });
    if (k.family === 'wall') mf.push({ kind: 'checkbox', label: 'Light rail', value: opt(plan, o, 'lightRail'), set: (v) => edit((x, d) => setDynamic(x, d, 'lightRail', v)) });
    if (k.family !== 'wall') {
      mf.push({ kind: 'checkbox', label: 'Base molding', value: opt(plan, o, 'baseMolding'), set: (v) => edit((x, d) => setDynamic(x, d, 'baseMolding', v)) });
      mf.push({ kind: 'info', label: '', value: 'Base molding runs along the bottom of the front and exposed ends, on the toe kick when there is one.' });
    }
    if (mf.length) sections.push({ title: 'Moldings', order: 10, panel: 'Moldings', fields: mf });
  }

  // ======== Materials
  sections.push({
    title: 'Finish',
    order: 11,
    panel: 'Materials',
    fields: [
      {
        kind: 'material',
        label: 'Cabinet finish',
        value: p.mat?.door ?? plan.materials[`${o.id}:door`] ?? null,
        set: (v) =>
          edit((x, d) => {
            setMat(d, x, 'door', v);
            setMat(d, x, 'box', v);
          }),
      },
      {
        kind: 'button',
        label: 'Apply style & finish to all cabinets',
        run: () => {
          const src = clone(o);
          app.store.commit((d) => {
            for (const m of d.objects) {
              if (m.id === src.id || !isCabinet(m)) continue;
              const sp = propsOf(src);
              const fixed = kindOf(m)?.type === 'shelf-end' || kindOf(m)?.type === 'wall-open';
              if (!fixed) setProp(m, 'doorStyle', sp.doorStyle);
              setProp(m, 'drawerStyle', sp.drawerStyle);
              setProp(m, 'hardware', sp.hardware);
              for (const slot of ['door', 'box', 'hardware'] as Slot[]) setMat(d, m, slot, sp.mat?.[slot] ?? d.materials[`${src.id}:${slot}`] ?? null);
            }
          });
          app.ui.toast('Style and finish applied to every cabinet.', 'success');
        },
      },
    ],
  });

  // ======== Label
  const auto = autoLabel(o, plan, { ...frontContext(plan, o), blindCorner: isBlindCorner(plan, o) });
  sections.push({
    title: 'Label',
    order: 12,
    panel: 'Label',
    fields: [
      { kind: 'info', label: 'Automatic label', value: auto || '(none)' },
      {
        kind: 'text',
        label: 'Custom label',
        value: o.label ?? '',
        set: (v) =>
          edit((x) => {
            x.label = v.trim() || undefined;
          }),
      },
      { kind: 'info', label: '', value: 'Labels show on the Cabinet Labels layer. Leave the custom label empty to use the automatic one.' },
    ],
  });
  return sections;
}

/** Shelves and partitions: size comes from the core General fields; toe kick and finish here. */
function shelfSections(app: App, o: PlacedObject): PropSection[] {
  const k = kindOf(o)!;
  const plan = app.store.data;
  const edit = editor(app, o.id);
  const p = propsOf(o);
  const out: PropSection[] = [];
  const f: Field[] = [{ kind: 'info', label: 'Type', value: k.typeLabel }];
  if (k.family === 'partition') {
    f.push({ kind: 'checkbox', label: 'Toe kick', value: p.toeKick === true, set: (v) => edit((x) => setProp(x, 'toeKick', v || undefined)) });
    if (p.toeKick) {
      f.push({ kind: 'length', label: 'Toe kick height', value: opt(plan, o, 'toeHeight'), min: 0, max: 12, set: (v) => edit((x, d) => setDynamic(x, d, 'toeHeight', v)) });
      f.push({ kind: 'length', label: 'Toe kick depth', value: opt(plan, o, 'toeDepth'), min: 0, max: 12, set: (v) => edit((x, d) => setDynamic(x, d, 'toeDepth', v)) });
    }
  }
  out.push({ title: k.name, order: 1, panel: 'General', fields: f });
  out.push({
    title: 'Finish',
    order: 11,
    panel: 'Materials',
    fields: [{ kind: 'material', label: 'Material', value: p.mat?.box ?? plan.materials[`${o.id}:box`] ?? null, set: (v) => edit((x, d) => setMat(d, x, 'box', v)) }],
  });
  // Shelves and partitions have no automatic label, but can show a custom one on the Cabinet Labels layer [M p.655].
  out.push({
    title: 'Label',
    order: 12,
    panel: 'Label',
    fields: [
      { kind: 'info', label: 'Automatic label', value: '(none)' },
      {
        kind: 'text',
        label: 'Custom label',
        value: o.label ?? '',
        set: (v) =>
          edit((x) => {
            x.label = v.trim() || undefined;
          }),
      },
    ],
  });
  return out;
}

registerProps({
  id: 'cabinets',
  type: 'object',
  order: 1,
  sections(app, ref) {
    const o = app.store.object(ref.id);
    if (!o || !isCabinet(o)) return null;
    const k = kindOf(o);
    if (k?.family === 'shelf' || k?.family === 'partition') return shelfSections(app, o);
    return cabinetSections(app, o);
  },
});

/** Does the cabinet have a front the face item editor can change? */
export function editableFront(o: PlacedObject): boolean {
  return hasEditableFront(kindOf(o));
}
