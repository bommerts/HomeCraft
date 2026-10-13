// Framing objects as selectable, editable entities: 'framing-line' (Bearing
// Lines, Joist Direction lines, Framing Reference Markers, Blocking runs,
// drawn trusses) and 'framing-member' (drawn members, framing that was built
// once or retained, and automatic members with "auto:" ids, see auto.ts).
// Move, rotate, stretch by their ends, copy/paste, delete, and a
// Specification dialog for each.

import type { App } from '../../core/app';
import { add, dist, norm, scale, sub, type Vec2 } from '../../core/geometry';
import { clone, newId, type PlanData } from '../../core/model';
import { registerEntityType, registerProps, registerSnapPoints, type Field, type Handle, type PropSection, type ToolPointer } from '../../core/registry';
import { formatLength } from '../../core/units';
import { lengthDimension } from '../walls/index';
import { spacingField } from './fields';
import { IJOIST_ORDER, LUMBER, LUMBER_ORDER, lumber } from './lumber';
import { ensureStored, isAutoId, resolveAuto } from './auto';
import { setRetained } from './build';
import { memberLength, type Member, type MemberRole } from './members';
import { framingModel } from './model';
import { findLine, findStored, isRetained, LINE_NAMES, linesOf, memberOf, planEnds, setPlanEnds, storedOf, storeMember, type FramingLine, type StoredMember } from './objects';
import { joistDirectionLabel } from './plan2d';
import { framingSettings } from './settings';

export const ROLE_NAMES: Record<MemberRole, string> = {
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
  'roof-beam': 'Roof beam',
  'general-framing': 'General framing',
  lookout: 'Lookout',
};

const rot = (p: Vec2, about: Vec2, angle: number): Vec2 => {
  const c = Math.cos(angle);
  const s = Math.sin(angle);
  const x = p.x - about.x;
  const y = p.y - about.y;
  return { x: Math.round((about.x + x * c - y * s) * 1000) / 1000, y: Math.round((about.y + x * s + y * c) * 1000) / 1000 };
};

const reflectPt = (p: Vec2, a: Vec2, b: Vec2): Vec2 => {
  const u = norm(sub(b, a));
  const t = (p.x - a.x) * u.x + (p.y - a.y) * u.y;
  const foot = add(a, scale(u, t));
  return { x: 2 * foot.x - p.x, y: 2 * foot.y - p.y };
};

// ---------------------------------------------------------------------------
// Framing lines

function endHandles(app: App, get: (d: PlanData) => { a: Vec2; b: Vec2 } | undefined, set: (d: PlanData, end: 'a' | 'b', p: Vec2) => void): Handle[] {
  const cur = get(app.store.data);
  if (!cur) return [];
  return (['a', 'b'] as const).map((end) => ({
    p: { ...cur[end] },
    kind: 'corner' as const,
    cursor: 'crosshair',
    drag: () => {
      const other = { ...cur[end === 'a' ? 'b' : 'a'] };
      return {
        move(_p: Vec2, e: ToolPointer) {
          const target = e.snap({ from: other, free: e.shift }).point;
          if (dist(target, other) >= 1) set(app.store.data, end, target);
        },
      };
    },
  }));
}

registerEntityType({
  id: 'framing-line',
  title: (app, id) => {
    const l = findLine(app.store.data, id);
    return l ? LINE_NAMES[l.kind] : 'Framing Line';
  },
  exists: (app, id) => !!findLine(app.store.data, id),
  levelOf: (app, id) => findLine(app.store.data, id)?.levelId,
  layerOf: (app, id) => {
    const k = findLine(app.store.data, id)?.kind;
    return k === 'bearing-line' || k === 'joist-direction' || k === 'reference-marker' ? 'framing-lines' : 'framing';
  },
  remove(d, id) {
    if (d.framingLines) d.framingLines = d.framingLines.filter((l) => l.id !== id);
  },
  translate(d, id, delta) {
    const l = findLine(d, id);
    if (!l) return;
    l.a = add(l.a, delta);
    l.b = add(l.b, delta);
  },
  rotate(d, id, angle, about) {
    const l = findLine(d, id);
    if (!l) return;
    l.a = rot(l.a, about, angle);
    l.b = rot(l.b, about, angle);
  },
  reflect(d, id, a, b) {
    const l = findLine(d, id);
    if (!l) return;
    l.a = reflectPt(l.a, a, b);
    l.b = reflectPt(l.b, a, b);
  },
  copy: (app, id) => {
    const l = findLine(app.store.data, id);
    return l ? { framingLine: clone(l) } : null;
  },
  paste(d, data, levelId, delta) {
    const src = (data as { framingLine?: FramingLine })?.framingLine;
    if (!src?.a) return null;
    const l: FramingLine = { ...clone(src), id: newId('fl'), levelId, a: add(src.a, delta), b: add(src.b, delta) };
    (d.framingLines ??= []).push(l);
    return l.id;
  },
  handles(app, id) {
    const l = findLine(app.store.data, id);
    if (!l || l.kind === 'reference-marker') return [];
    return endHandles(
      app,
      (d) => findLine(d, id),
      (d, end, p) => {
        const x = findLine(d, id);
        if (x) x[end] = { ...p };
      },
    );
  },
  overlay(app, id, d) {
    const l = findLine(app.store.data, id);
    if (l && l.kind !== 'reference-marker') lengthDimension(app, d, l.a, l.b, 2);
  },
});

registerSnapPoints({
  id: 'framing-lines',
  points: (app, levelId) => linesOf(app.store.data).filter((l) => l.levelId === levelId).flatMap((l) => (l.kind === 'reference-marker' ? [l.a] : [l.a, l.b])),
});

const joistOptions = [
  { value: '', label: 'Platform default' },
  ...LUMBER_ORDER.filter((s) => s !== '2x3' && s !== '2x4').map((s) => ({ value: s, label: s })),
  ...IJOIST_ORDER.map((s) => ({ value: s, label: LUMBER[s].label })),
];

registerProps({
  id: 'framing-line',
  type: 'framing-line',
  order: 0,
  sections(app, ref): PropSection | null {
    const l = findLine(app.store.data, ref.id);
    if (!l) return null;
    const edit = (fn: (x: FramingLine) => void): void =>
      app.store.commit((d) => {
        const x = findLine(d, ref.id);
        if (x) fn(x);
      });
    const fields: Field[] = [];
    if (l.kind === 'reference-marker') {
      fields.push(
        { kind: 'length', label: 'X', value: l.a.x, set: (v) => edit((x) => (x.a = x.b = { x: v, y: x.a.y })) },
        { kind: 'length', label: 'Y', value: l.a.y, set: (v) => edit((x) => (x.a = x.b = { x: x.a.x, y: v })) },
        { kind: 'info', label: 'Used by', value: 'Joist layout of floors with Use Framing Reference (Build Framing), and rafters when the Roof panel says so.' },
      );
    } else {
      fields.push({
        kind: 'length',
        label: 'Length',
        value: dist(l.a, l.b),
        min: 1,
        set: (L) => edit((x) => (x.b = add(x.a, scale(norm(sub(x.b, x.a)), L)))),
      });
    }
    if (l.kind === 'joist-direction') {
      fields.push(
        { kind: 'select', label: 'Joists', value: l.size ?? '', options: joistOptions, set: (v) => edit((x) => (v ? (x.size = v) : delete x.size)) },
        {
          kind: 'checkbox',
          label: 'Custom spacing',
          value: l.spacing !== undefined,
          set: (on) => edit((x) => (on ? (x.spacing = framingSettings(app.store.data.settings).joistSpacing) : delete x.spacing)),
        },
      );
      if (l.spacing !== undefined) fields.push(spacingField('Spacing (on center)', l.spacing, (v) => edit((x) => (x.spacing = v))));
      fields.push({ kind: 'info', label: 'Label', value: joistDirectionLabel(app, l) }, { kind: 'info', label: 'Effect', value: 'Joists of the floor or ceiling platform it is drawn in run parallel to it.' });
    }
    if (l.kind === 'bearing-line') fields.push({ kind: 'info', label: 'Effect', value: 'Joists lap or butt where they cross it (Build Framing sets which).' });
    if (l.kind === 'blocking') {
      fields.push(
        {
          kind: 'select',
          label: 'Style',
          value: l.style ?? '',
          options: [
            { value: '', label: 'Plan default' },
            { value: 'inline', label: 'In Line' },
            { value: 'stagger', label: 'Stagger' },
          ],
          set: (v) => edit((x) => (v ? (x.style = v as 'inline' | 'stagger') : delete x.style)),
        },
        { kind: 'info', label: 'Blocks', value: String(framingModel(app).members.filter((m) => m.owner === `line:${l.id}`).length) },
      );
    }
    if (l.kind === 'roof-truss' || l.kind === 'girder-truss' || l.kind === 'floor-truss') {
      const ms = framingModel(app).members.filter((m) => m.owner === `line:${l.id}`);
      const bc = ms.find((m) => m.truss);
      fields.push({
        kind: 'select',
        label: 'Chords',
        value: l.size ?? '',
        options: [{ value: '', label: 'Default' }, ...['2x4', '2x6'].map((v) => ({ value: v, label: v }))],
        set: (v) => edit((x) => (v ? (x.size = v) : delete x.size)),
      });
      if (l.kind === 'girder-truss') {
        fields.push({
          kind: 'select',
          label: 'Plies',
          value: String(l.plies ?? 2),
          options: [1, 2, 3, 4].map((n) => ({ value: String(n), label: String(n) })),
          set: (v) => edit((x) => (x.plies = Number(v))),
        });
      }
      fields.push({ kind: 'info', label: 'Truss', value: bc?.truss ? bc.truss.label : l.kind === 'floor-truss' ? 'Draw it within a floor or ceiling platform.' : 'Draw it across roof planes.' });
    }
    fields.push({ kind: 'button', label: `Delete ${LINE_NAMES[l.kind]}`, danger: true, run: () => app.editor.deleteSelection() });
    return { title: LINE_NAMES[l.kind], order: 0, fields };
  },
});

// ---------------------------------------------------------------------------
// Stored members

const ownerText = (app: App, owner: string): string => {
  const [kind, id] = [owner.slice(0, owner.indexOf(':')), owner.slice(owner.indexOf(':') + 1)];
  const level = (lid: string): string => app.store.level(lid)?.name ?? lid;
  if (kind === 'wall') return 'Wall framing';
  if (kind === 'floor') return `Floor platform of ${level(id)}`;
  if (kind === 'ceiling') return `Ceiling platform of ${level(id)}`;
  if (kind === 'roof') return 'Roof plane framing';
  return 'Framing';
};

/**
 * A framing-member ref as a stored member: stored members by id; automatic
 * ("auto:") members by their stored copy, or, while they still rebuild
 * automatically, a stand-in built from the live member (not in the plan).
 */
function memberView(app: App, id: string): { sm: StoredMember; live?: Member } | null {
  if (!isAutoId(id)) {
    const sm = findStored(app.store.data, id);
    return sm ? { sm } : null;
  }
  const r = resolveAuto(app, id);
  if (!r) return null;
  return r.stored ? { sm: r.stored } : { sm: storeMember(r.live, id), live: r.live };
}

/** Inside a commit: the stored member to change (an automatic member is stored first, retaining its assembly). */
function target(d: PlanData, id: string): StoredMember | undefined {
  return isAutoId(id) ? ensureStored(d, id) : findStored(d, id);
}

registerEntityType({
  id: 'framing-member',
  title: (app, id) => {
    const m = memberView(app, id)?.sm;
    return m ? `${ROLE_NAMES[m.role] ?? 'Framing'} (${lumber(m.size).label})` : 'Framing Member';
  },
  exists: (app, id) => !!memberView(app, id),
  // An automatic member of a wall merged into another (Auto Merge Collinear Walls): the merged wall's member in its place.
  mergedId(app, id) {
    const m = /^auto:wall:([^|]+)\|/.exec(id);
    const into = m ? app.store.wallMergedInto(m[1]) : undefined;
    return into ? `auto:wall:${into}|${id.slice(m![0].length)}` : undefined;
  },
  levelOf: (app, id) => {
    const m = memberView(app, id)?.sm;
    return m ? m.planLevelId ?? m.levelId : undefined;
  },
  layerOf: () => 'framing',
  remove(d, id) {
    const m = target(d, id);
    if (m && d.framingMembers) d.framingMembers = d.framingMembers.filter((x) => x.id !== m.id);
  },
  translate(d, id, delta) {
    const m = target(d, id);
    if (!m) return;
    const [a, b] = planEnds(m);
    setPlanEnds(m, add(a, delta), add(b, delta));
  },
  rotate(d, id, angle, about) {
    const m = target(d, id);
    if (!m) return;
    const [a, b] = planEnds(m);
    setPlanEnds(m, rot(a, about, angle), rot(b, about, angle));
    // Turn the depth direction with it (it is horizontal for studs and plates).
    const dd = { x: m.g[8], y: m.g[10] };
    const r = rot(dd, { x: 0, y: 0 }, angle);
    m.g[8] = r.x;
    m.g[10] = r.y;
  },
  reflect(d, id, a, b) {
    const m = target(d, id);
    if (!m) return;
    const [p, q] = planEnds(m);
    setPlanEnds(m, reflectPt(p, a, b), reflectPt(q, a, b));
  },
  copy: (app, id) => {
    const m = memberView(app, id)?.sm;
    return m ? { framingMember: clone(m) } : null;
  },
  paste(d, data, levelId, delta) {
    const src = (data as { framingMember?: StoredMember })?.framingMember;
    if (!src?.g) return null;
    // A copy is drawn framing: no longer part of the assembly it was built from.
    const m: StoredMember = { ...clone(src), id: newId('fm'), levelId };
    delete m.owner;
    delete m.planLevelId;
    const [a, b] = planEnds(m);
    setPlanEnds(m, add(a, delta), add(b, delta));
    (d.framingMembers ??= []).push(m);
    return m.id;
  },
  handles(app, id) {
    const m = memberView(app, id)?.sm;
    if (!m) return [];
    const [a, b] = planEnds(m);
    if (dist(a, b) < 1) return [];
    return endHandles(
      app,
      () => {
        const x = memberView(app, id)?.sm;
        if (!x) return undefined;
        const [pa, pb] = planEnds(x);
        return { a: pa, b: pb };
      },
      (d, end, p) => {
        const x = target(d, id);
        if (!x) return;
        const [pa, pb] = planEnds(x);
        setPlanEnds(x, end === 'a' ? p : pa, end === 'b' ? p : pb);
      },
    );
  },
  overlay(app, id, d) {
    const m = memberView(app, id)?.sm;
    if (!m) return;
    const [a, b] = planEnds(m);
    if (dist(a, b) >= 1) lengthDimension(app, d, a, b, m.g[6] ?? 1.5);
  },
});

const sizeOptions = [...LUMBER_ORDER.map((s) => ({ value: s, label: s })), ...IJOIST_ORDER.map((s) => ({ value: s, label: LUMBER[s].label }))];
const ROLE_CHOICES: MemberRole[] = ['floor-joist', 'ceiling-joist', 'rim-joist', 'blocking', 'rafter', 'ridge', 'hip', 'valley', 'roof-beam', 'collar-tie', 'subfascia', 'general-framing', 'stud', 'king', 'jack', 'cripple', 'top-plate', 'bottom-plate', 'header', 'rough-sill', 'trimmer-joist', 'hole-header', 'truss-chord', 'truss-web', 'end-stud', 'corner-stud'];

registerProps({
  id: 'framing-member',
  type: 'framing-member',
  order: 0,
  sections(app, ref): PropSection | null {
    const view = memberView(app, ref.id);
    if (!view) return null;
    const { sm, live } = view;
    const resolved = live ?? framingModel(app).members.find((x) => x.storedId === sm.id) ?? memberOf(sm);
    const edit = (fn: (x: StoredMember) => void): void =>
      app.store.commit((d) => {
        const x = target(d, ref.id);
        if (x) fn(x);
      });
    const [a, b] = planEnds(sm);
    const vertical = dist(a, b) < 1;
    /** Top of the member at an end (absolute height); typing one stops it following its platform / roof. */
    const topAt = (i: 0 | 3): number => {
      const y = i === 0 ? resolved.a.y : resolved.b.y;
      // The top surface right above the centre line: half the depth measured plumb.
      return y + resolved.depth / 2 / Math.max(0.2, Math.abs(resolved.depthDir.y));
    };
    const setTop = (i: 0 | 3, v: number): void =>
      edit((x) => {
        const cur = topAt(i);
        // Freeze the resolved heights first, then move this end.
        x.g[1] = resolved.a.y;
        x.g[4] = resolved.b.y;
        x.g[8] = resolved.depthDir.x;
        x.g[9] = resolved.depthDir.y;
        x.g[10] = resolved.depthDir.z;
        x.g[i + 1] += v - cur;
        delete x.follow;
      });
    const fields: Field[] = [
      { kind: 'select', label: 'Role', value: sm.role, options: ROLE_CHOICES.map((r) => ({ value: r, label: ROLE_NAMES[r] })), set: (v) => edit((x) => (x.role = v as MemberRole)) },
      {
        kind: 'select',
        label: 'Size',
        value: LUMBER[sm.size] ? sm.size : '2x4',
        options: sizeOptions,
        set: (v) =>
          edit((x) => {
            // A built-up roof beam is as wide as its plies; header plies are separate members.
            x.size = v;
            x.g[6] = LUMBER[v].width * (x.role === 'roof-beam' ? x.plies ?? 1 : 1);
            x.g[7] = LUMBER[v].depth;
          }),
      },
      { kind: 'length', label: 'Width', value: sm.g[6], min: 0.25, max: 48, set: (v) => edit((x) => (x.g[6] = v)) },
      { kind: 'length', label: 'Depth', value: sm.g[7], min: 0.25, max: 48, set: (v) => edit((x) => (x.g[7] = v)) },
    ];
    if (!vertical) {
      fields.push({ kind: 'length', label: 'Length', value: dist(a, b), min: 1, set: (L) => edit((x) => setPlanEnds(x, a, add(a, scale(norm(sub(b, a)), L)))) });
      fields.push({ kind: 'length', label: 'Start top height', value: topAt(0), set: (v) => setTop(0, v) }, { kind: 'length', label: 'End top height', value: topAt(3), set: (v) => setTop(3, v) });
    } else {
      fields.push({ kind: 'length', label: 'Bottom height', value: Math.min(sm.g[1], sm.g[4]), set: (v) => edit((x) => {
        const lo = Math.min(x.g[1], x.g[4]);
        x.g[1] += v - lo;
        x.g[4] += v - lo;
      }) });
      fields.push({ kind: 'info', label: 'Height', value: formatLength(memberLength(resolved)) });
    }
    if (sm.follow) {
      fields.push({
        kind: 'checkbox',
        label: sm.follow === 'roof' ? 'Follow the roof plane' : 'Follow the floor/ceiling platform',
        value: true,
        set: (on) => {
          if (!on) setTop(0, topAt(0));
        },
      });
    }
    if (sm.owner) {
      const owner = sm.owner;
      fields.push({ kind: 'info', label: 'Built from', value: ownerText(app, owner) });
      fields.push({
        kind: 'checkbox',
        label: 'Retain Framing',
        value: !live && isRetained(app.store.data, owner),
        set: (on) => {
          // Retaining from an automatic member stores it first so this dialog keeps showing it.
          if (on && live) app.store.commit((d) => void ensureStored(d, ref.id));
          else setRetained(app, owner, on);
        },
      });
      fields.push({
        kind: 'info',
        label: 'Note',
        value: live
          ? 'Rebuilds automatically with its assembly. Changing, moving or deleting it retains that framing, so the change is kept.'
          : isRetained(app.store.data, owner)
            ? 'Kept when framing is rebuilt (Retain Framing).'
            : 'Building this framing again replaces it, unless Retain Framing is checked.',
      });
    } else fields.push({ kind: 'info', label: 'Drawn', value: 'Not affected when automatic framing is built or rebuilt.' });
    fields.push({ kind: 'button', label: 'Delete member', danger: true, run: () => app.editor.deleteSelection() });
    return { title: 'Framing', order: 0, fields };
  },
});

/** Stored members of an owner (for Retain Framing info). */
export function storedCount(d: PlanData, owner: string): number {
  return storedOf(d).filter((m) => m.owner === owner).length;
}
